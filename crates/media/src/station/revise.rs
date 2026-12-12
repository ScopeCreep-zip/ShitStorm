//! A new revision compiled into the block on air and the next one.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use station_contracts::publication::Publication;
use station_contracts::scene::Substitution;

use super::plan::{Prepared, next_page_start, takeover_frame, urgent_ids};
use super::schedule::{Schedule, content_digest};

impl Schedule {
    /// Compile `publication` into the block on air and the next one.
    ///
    /// The block on air changes over at the next scene start at least a
    /// second ahead: the scenes that have begun two seconds ahead are held
    /// to the old plan's frames, so the new plan's next scene starts where
    /// the old one's does. A new correction re-paces the scene on air and
    /// takes the new plan's next page boundary at once; a new urgent
    /// bulletin re-paces it too and takes over from the frame its alert
    /// starts (the product compiler inserts the full-screen bulletin at the
    /// next eligible boundary after it). The next block is replaced whole,
    /// starting where the block on air now ends, and is compiled before
    /// the takeover is put in place, so the two go into the schedule
    /// together: the timeline Up next reads its times from never has a
    /// next block that does not follow the block on air (docs/08 "Up next
    /// times"). Old-revision speech after the takeover is faded or dropped
    /// and its queued requests withdrawn.
    ///
    /// A revision that airs what the block's plan was compiled from
    /// (`Publication::content_digest`), while that plan stays valid to the
    /// block's end, is not compiled: the plan airs on, and the as-aired log
    /// keeps naming the revision it was compiled from (docs/08 "Revision
    /// churn").
    pub fn revise(&self, publication: &Publication) {
        let fps = self.inputs.fps;
        let Some((current, _, _)) = self.locate(self.on_air.load(Ordering::Relaxed)) else {
            return;
        };
        let content = content_digest(publication);
        let fresh_urgent = urgent_ids(Some(publication));
        for block_index in [current, current + 1] {
            let Some(old) = self.get(block_index) else {
                continue;
            };
            let top = old.layer(u64::MAX);
            if top.live.plan.publication_id.as_deref() == Some(publication.publication_id.as_str())
                && top.live.plan.publication_revision == Some(publication.revision)
            {
                continue;
            }
            // A plan compiled without its publication (one already
            // expired) is never kept for a revision that is current.
            if let Some(kept) = top.live.plan.publication_revision
                && content.is_some()
                && top.content == content
                && top.live_until >= top.frames()
            {
                eprintln!(
                    "station: revision {}: nothing on air changes, kept plan of revision {kept} in block {block_index}",
                    publication.revision
                );
                continue;
            }
            let urgent = fresh_urgent.iter().any(|id| !top.urgent.contains(id));
            let (start, held, from_unix) = if block_index == current {
                let frame = self
                    .on_air
                    .load(Ordering::Relaxed)
                    .saturating_sub(old.start_frame);
                // Whole seconds: the compiler's clock is Unix seconds.
                let from = (frame + 2 * fps).div_ceil(fps) * fps;
                let held: Vec<(u64, u64)> = old
                    .scene_spans()
                    .into_iter()
                    .take_while(|(s, e)| if urgent { *e <= from } else { *s <= from })
                    .collect();
                let start = (old.start_frame, old.start_unix());
                (start, held, (old.start_unix() + from / fps).cast_signed())
            } else {
                let Some(on) = self.get(current) else {
                    continue;
                };
                let (start, _) = self.next_start(&on);
                (start, Vec::new(), start.1.cast_signed())
            };
            let previous = block_index.checked_sub(1).and_then(|b| self.get(b));
            let history = self.inputs.history(previous.as_deref());
            let mut fresh = self.inputs.prepare(
                block_index,
                start,
                &held,
                Some(publication),
                &history,
                from_unix,
            );
            // The next block as it follows the new plan of the block on air.
            let following = (block_index == current).then(|| {
                let (start, _) = self.next_start(&fresh);
                let history = self.inputs.history(Some(&fresh));
                let unix = start.1.cast_signed();
                self.inputs
                    .prepare(current + 1, start, &[], Some(publication), &history, unix)
            });
            // Read the position again: compiling took time.
            let on_air = self.on_air.load(Ordering::Relaxed);
            if on_air >= old.end_frame() {
                continue;
            }
            if block_index == current {
                let frame = on_air.saturating_sub(old.start_frame);
                let Some((swap, why)) = self.takeover(top, &fresh, frame, &fresh_urgent) else {
                    eprintln!(
                        "station: revision {} arrived with no scene boundary left in block {block_index}; \
                         it airs from the next block",
                        publication.revision
                    );
                    continue;
                };
                // An alert already on air stays up across the takeover.
                if let (Some(new), Some(was)) = (&mut fresh.live.plan.alert, &top.live.plan.alert)
                    && new.bulletin_id == was.bulletin_id
                {
                    new.from_frame = new.from_frame.min(was.from_frame);
                }
                fresh.swap_frame = swap;
                fresh.before = Some(Arc::clone(&old));
                fresh.takeover = Some(why);
                eprintln!(
                    "station: revision {} takes over block {block_index} at frame {swap} ({why:?})",
                    publication.revision
                );
            }
            let mut replaced = vec![(block_index, Some(old), fresh)];
            if let Some(following) = following {
                replaced.push((current + 1, self.get(current + 1), following));
            }
            let mut fresh = Vec::new();
            for (index, old, new) in replaced {
                new.publish_clips();
                if let Some(old) = old {
                    self.withdraw_superseded(&old, &new);
                }
                fresh.push((index, Arc::new(new)));
            }
            self.insert_all(fresh);
            if block_index == current {
                self.record(current);
            }
        }
        // The block on air may now end elsewhere: the next one follows it.
        self.ensure_next(current);
    }

    /// Where and why `fresh` takes over the block on air from `top` after
    /// block frame `frame`; `None` with no boundary left in the block.
    fn takeover(
        &self,
        top: &Prepared,
        fresh: &Prepared,
        frame: u64,
        fresh_urgent: &[String],
    ) -> Option<(u64, Substitution)> {
        let fps = self.inputs.fps;
        let alert = fresh
            .live
            .plan
            .alert
            .as_ref()
            .filter(|a| {
                fresh_urgent
                    .iter()
                    .filter(|id| !top.urgent.contains(id))
                    .any(|id| *id == format!("bulletin:{}", a.bulletin_id))
            })
            .map(|a| a.from_frame.max(frame + 2));
        let correction = fresh_urgent
            .iter()
            .any(|id| id.starts_with("correction:") && !top.urgent.contains(id));
        let (swap, why) = match alert {
            Some(at) => (Some(at), Substitution::UrgentTakeover),
            None if correction => (
                next_page_start(&fresh.live.plan, frame + fps).or(Some(frame + fps)),
                Substitution::UrgentTakeover,
            ),
            None => (
                takeover_frame(&top.live.plan, &fresh.live.plan, frame + fps),
                Substitution::RevisionTakeover,
            ),
        };
        let ends = top.frames().min(fresh.frames());
        swap.filter(|s| *s < ends).map(|s| (s, why))
    }
}
