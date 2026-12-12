//! The alert/correction strip (04 z80 "Alert/correction strip"; 05 "The
//! correction strip is an overlay, not a mandatory full-screen slot"; R06,
//! R11): it sits over routine content at the foot of the panel, above the
//! footer's first line and clear of the caption band (z75) and the lower
//! display line, while a correction is active or an urgent notice is in
//! force.
//!
//! A correction is one sentence holding the earlier claim and the corrected
//! one, ending with its sources ("CVE-1: CVSS 3.1 base score corrected from
//! 9.8 to 7.2 (CVE Program)"), held still; an alert names its scope,
//! headline and issuer. Each part is one whole statement, shown for at least
//! the minimum page time; a statement is never broken into line-sized
//! fragments shown seconds apart (docs/08 C12 "Correction strip"). A
//! statement wider than the strip is held at its start, moved left at a
//! reading pace until its end is in view, and held again, so it is read
//! whole and nothing is cut; under reduced motion it is paged as whole
//! lines instead, as the lower display line is. With both a correction and an alert their
//! statements alternate in one cycle. The parts are rendered once per
//! notice; a frame only copies a window of one in. An alert shows from its
//! plan's `from_frame`, so a notice in a plan swapped in mid-block is on
//! screen at the next frame boundary.

use crate::canvas::{ALERT_RED, CREAM, GOLD, INK, Painter, Rgb, WHITE};
use crate::pages::cg::upper;
use crate::{Renderer, SAFE_LEFT, SAFE_RIGHT, STRIP_BOTTOM, STRIP_TOP, WIDTH, text};
use station_contracts::publication::CorrectionItem;
use station_contracts::scene::{AlertNotice, BlockPlan, PageBody};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

const STRIP_LEFT: usize = SAFE_LEFT as usize + 8;
const STRIP_WIDTH: usize = (SAFE_RIGHT - SAFE_LEFT) as usize - 16;
const STRIP_HEIGHT: usize = (STRIP_BOTTOM - STRIP_TOP) as usize;
/// The credits band's 36 px role: the strip is read at the same distance.
const STRIP_PX: f32 = crate::geometry::TICKER_PX;
const CORRECTION_TAG: &str = "CORRECTION";
const ALERT_TAG: &str = "ALERT";
/// Each part stays on screen for at least the minimum page time (04 §4).
const PART_SECONDS: u64 = 6;
/// A statement wider than the strip is still at its start and at its end
/// for this long, and moves at `PAN_PX_PER_SECOND` between.
const HOLD_SECONDS: u64 = 2;
const PAN_PX_PER_SECOND: u64 = 120;
/// Widest statement drawn, in pixels. Statements are bounded by the
/// publication contract; this only keeps a malformed one from allocating
/// without limit.
const MAX_TEXT_WIDTH: f32 = 16_000.0;
/// Lines a statement is paged into under reduced motion, with the same
/// bound.
const MAX_PAGED_LINES: usize = 32;
/// Cream kept clear at the strip's right end.
const EDGE: usize = 24;

/// One statement drawn whole: the strip's tag and field, and the text on a
/// line as wide as it needs.
struct Part {
    /// The strip as it stands at the part's start, `STRIP_WIDTH` wide.
    head: Vec<u8>,
    /// The text column's whole line, `text_width` wide.
    text: Vec<u8>,
    text_width: usize,
    frames: u64,
}

pub(super) struct CorrectionStrip {
    key: u64,
    parts: Vec<Part>,
    /// Where the text column starts in the strip.
    column: usize,
}

/// The correction a block carries, if any: the strip is on screen for the
/// whole block that airs it.
pub fn active_correction(plan: &BlockPlan) -> Option<&CorrectionItem> {
    plan.scenes
        .iter()
        .flat_map(|scene| &scene.pages)
        .find_map(|page| match &page.body {
            PageBody::Correction { item } => Some(item),
            _ => None,
        })
}

/// The block's correction with the display names of its sources (the
/// correction page's credits), which the strip's sentence ends with.
pub(crate) fn correction_with_sources(plan: &BlockPlan) -> Option<(&CorrectionItem, &[String])> {
    plan.scenes
        .iter()
        .flat_map(|scene| &scene.pages)
        .find_map(|page| match &page.body {
            PageBody::Correction { item } => Some((item, page.credits.as_slice())),
            _ => None,
        })
}

/// The block's urgent notice, from its first frame until it expires.
pub fn active_alert(plan: &BlockPlan, frame_in_block: u64, now_unix: i64) -> Option<&AlertNotice> {
    plan.alert
        .as_ref()
        .filter(|a| frame_in_block >= a.from_frame && now_unix < a.expires_unix)
}

/// One strip line: its tag, the tag's colours and the text.
struct Line {
    tag: &'static str,
    field: Rgb,
    ink: Rgb,
    text: String,
}

impl Renderer {
    /// Copy the current strip part into the frame.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the pan offset is clamped to the statement's width, a usize"
    )]
    pub(super) fn draw_strip(
        &mut self,
        correction: Option<(&CorrectionItem, &[String])>,
        alert: Option<&AlertNotice>,
        absolute_frame: u64,
        out: &mut [u8],
    ) {
        let mut hasher = DefaultHasher::new();
        correction
            .map(|(c, sources)| {
                (
                    &c.correction_id,
                    &c.withdrawn,
                    &c.replacement,
                    c.issued_unix,
                    sources,
                )
            })
            .hash(&mut hasher);
        alert
            .map(|a| (&a.bulletin_id, a.scope.label(), &a.headline, &a.issuer))
            .hash(&mut hasher);
        let key = hasher.finish();
        if self.strip.as_ref().is_none_or(|s| s.key != key) {
            self.strip = Some(self.build_strip(correction, alert, key));
        }
        let Some(strip) = self.strip.as_ref().filter(|s| !s.parts.is_empty()) else {
            return;
        };
        let cycle: u64 = strip.parts.iter().map(|p| p.frames).sum();
        let mut at_frame = absolute_frame % cycle.max(1);
        let Some(part) = strip.parts.iter().find(|p| {
            let here = at_frame < p.frames;
            if !here {
                at_frame -= p.frames;
            }
            here
        }) else {
            return;
        };
        let fps = self.fps.max(1);
        let room = STRIP_WIDTH - strip.column - EDGE;
        let overflow = part.text_width.saturating_sub(room);
        let moving = at_frame.saturating_sub(HOLD_SECONDS * fps);
        let offset = ((moving * PAN_PX_PER_SECOND / fps) as usize).min(overflow);
        for row in 0..STRIP_HEIGHT {
            let at = ((STRIP_TOP as usize + row) * WIDTH + STRIP_LEFT) * 4;
            let line = &mut out[at..at + STRIP_WIDTH * 4];
            line.copy_from_slice(&part.head[row * STRIP_WIDTH * 4..][..STRIP_WIDTH * 4]);
            if overflow > 0 {
                let src = &part.text[(row * part.text_width + offset) * 4..][..room * 4];
                line[strip.column * 4..][..room * 4].copy_from_slice(src);
            }
        }
    }

    /// Both tags share the wider tag's width so the text column is fixed.
    fn tag_width(&mut self) -> f32 {
        let widest = [CORRECTION_TAG, ALERT_TAG]
            .iter()
            .map(|tag| self.fonts.width(tag, STRIP_PX))
            .fold(0.0, f32::max);
        widest.ceil() + 40.0
    }

    /// One line per statement; under reduced motion, which never moves
    /// the strip, a statement wider than the strip is paged instead, as
    /// the lower display line is: its whole lines in turn, broken between
    /// words.
    #[expect(clippy::cast_precision_loss, reason = "the strip is 1712 pixels wide")]
    fn strip_lines(
        &mut self,
        tag: &'static str,
        (field, ink): (Rgb, Rgb),
        statements: &[String],
    ) -> Vec<Line> {
        let room = (STRIP_WIDTH - EDGE) as f32 - self.tag_width() - 20.0;
        let mut lines = Vec::new();
        for statement in statements {
            let statement = upper(&text::clean(statement));
            let texts = if self.reduced_motion {
                self.fonts
                    .wrap(&statement, STRIP_PX, &[room], MAX_PAGED_LINES)
                    .0
            } else {
                vec![statement]
            };
            lines.extend(texts.into_iter().map(|text| Line {
                tag,
                field,
                ink,
                text,
            }));
        }
        lines
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss,
        reason = "the strip is 1712x40 pixels; tag and text widths are positive and below MAX_TEXT_WIDTH"
    )]
    fn build_strip(
        &mut self,
        correction: Option<(&CorrectionItem, &[String])>,
        alert: Option<&AlertNotice>,
        key: u64,
    ) -> CorrectionStrip {
        let mut corrections = Vec::new();
        if let Some((item, sources)) = correction {
            // One sentence holding old and new, held still; it moves only
            // when wider than the strip (docs/08 C12 "Correction strip").
            let mut statement = item.sentence();
            if !sources.is_empty() {
                statement = format!("{statement} ({})", sources.join(", "));
            }
            corrections = self.strip_lines(CORRECTION_TAG, (GOLD, INK), &[statement]);
        }
        let mut alerts = Vec::new();
        if let Some(notice) = alert {
            let statement = format!(
                "Scope: {}. {} - {}",
                notice.scope.label(),
                notice.headline,
                notice.issuer
            );
            alerts = self.strip_lines(ALERT_TAG, (ALERT_RED, WHITE), &[statement]);
        }
        let mut lines = Vec::with_capacity(corrections.len() + alerts.len());
        let (mut corrections, mut alerts) = (corrections.into_iter(), alerts.into_iter());
        loop {
            let (next_c, next_a) = (corrections.next(), alerts.next());
            if next_c.is_none() && next_a.is_none() {
                break;
            }
            lines.extend(next_c);
            lines.extend(next_a);
        }
        let tag_width = self.tag_width();
        let column = tag_width as usize + 20;
        let room = STRIP_WIDTH - column - EDGE;
        let fps = self.fps.max(1);
        let h = STRIP_HEIGHT as i32;
        let baseline = h as f32 / 2.0 + STRIP_PX * 0.35;
        let mut parts = Vec::with_capacity(lines.len());
        for line in &lines {
            let mut head = vec![0u8; STRIP_WIDTH * STRIP_HEIGHT * 4];
            let mut p = Painter::new(&mut head, STRIP_WIDTH, STRIP_HEIGHT, &mut self.fonts);
            let w = STRIP_WIDTH as i32;
            p.rect(0, 0, w, h, CREAM);
            p.rect(0, 0, tag_width as i32, h, line.field);
            p.rect(0, h - 3, w, 3, line.field);
            p.text_flat(line.tag, 20.0, baseline, STRIP_PX, line.ink);
            p.text_flat(&line.text, column as f32, baseline, STRIP_PX, INK);
            // Lettering never runs to the strip's edge.
            p.rect(w - EDGE as i32, 0, EDGE as i32, h - 3, CREAM);
            let width = self.fonts.width(&line.text, STRIP_PX).min(MAX_TEXT_WIDTH);
            let text_width = (width.ceil() as usize).max(room);
            let mut text = vec![0u8; text_width * STRIP_HEIGHT * 4];
            let mut p = Painter::new(&mut text, text_width, STRIP_HEIGHT, &mut self.fonts);
            p.rect(0, 0, text_width as i32, h, CREAM);
            p.rect(0, h - 3, text_width as i32, 3, line.field);
            p.text_flat(&line.text, 0.0, baseline, STRIP_PX, INK);
            let overflow = (text_width - room) as u64;
            let pan = overflow.div_ceil(PAN_PX_PER_SECOND) * fps;
            let frames = (2 * HOLD_SECONDS * fps + pan).max(PART_SECONDS * fps);
            parts.push(Part {
                head,
                text,
                text_width,
                frames,
            });
        }
        CorrectionStrip { key, parts, column }
    }
}
