//! Scenes with a structure of their own: Security on the 8s (fixed parts
//! from the flavor contract) and station continuity (corrections first).

use station_contracts::Fallback;
use station_contracts::publication::{CurrentCondition, ScopeAssessment, ThreatOutlook};
use station_contracts::scene::{Page, PageBody, Scene};
use station_playout::Cue;

use crate::sourced::Credits;
use crate::tile::SceneInfo;
use crate::{Audience, Compiler, Draft};

/// The most candidates a briefing part has: its record, then a stand-in.
const PART_CHOICES: usize = 2;

fn first(drafts: Vec<Draft>) -> Option<Draft> {
    drafts.into_iter().next()
}

/// The audience whose known statement is strongest: an observed event
/// first, then the strongest outlook, then a known condition. An unknown
/// is not a finding to recap: with every audience unknown, `None`, and the
/// recap leaves conditions out rather than restate "unknown".
pub(crate) fn strongest_known(rows: &[ScopeAssessment]) -> Option<ScopeAssessment> {
    let event = |c: CurrentCondition| match c {
        CurrentCondition::SevereObserved => 3,
        CurrentCondition::LocalizedIncident => 2,
        CurrentCondition::Recovering => 1,
        _ => 0,
    };
    let outlook = |o: ThreatOutlook| match o {
        ThreatOutlook::SevereThreatWarning => 4,
        ThreatOutlook::ScopedWarning => 3,
        ThreatOutlook::Watch => 2,
        ThreatOutlook::ResearchAdvisory => 1,
        ThreatOutlook::Unknown => 0,
    };
    rows.iter()
        .filter(|r| r.current != CurrentCondition::Unknown || r.outlook != ThreatOutlook::Unknown)
        // The first of equals: the board's own order.
        .rev()
        .max_by_key(|r| {
            (
                event(r.current),
                outlook(r.outlook),
                r.current != CurrentCondition::Unknown,
            )
        })
        .cloned()
}

impl Compiler<'_> {
    /// What holds now from the Local Forecast, for the briefing's
    /// conditions part: as many of its lines as can be shown in frames
    /// `start..end` after `pages`. `None` when not even one can, and the
    /// conditions board takes the part; trials are not logged as refusals
    /// because the board replaces them and the conditions slot carries
    /// the whole part.
    fn briefing_forecast(
        &mut self,
        info: SceneInfo<'_>,
        pages: &[Page],
        start: u64,
        end: u64,
    ) -> Option<Draft> {
        let draft = first(self.local_forecast(crate::views::Horizon::Now))
            .filter(|d| !d.credits.display.is_empty())?;
        self.forecast_page_in(info, pages, &draft, (start, end))
    }

    /// `draft` as one page in frames `start..end` after `pages`, halved to
    /// its first half until the presenter admits it: a briefing part is
    /// one fixed page, so it keeps only what that page can show and never
    /// a "not shown" remainder (docs/08 "Briefing parts"). Only the final
    /// refusal, of a page of one item, is logged.
    fn briefing_page(
        &mut self,
        info: SceneInfo<'_>,
        pages: &[Page],
        mut draft: Draft,
        (start, end): (u64, u64),
    ) -> Option<Page> {
        loop {
            let mut trial = pages.to_vec();
            trial.push(draft.clone().into_page(start, end));
            let check = self.page_check(info, &trial, trial.len() - 1);
            if self.presenter.check(&check).is_ok() {
                return trial.pop();
            }
            let Some((first, _)) = self.split(&draft) else {
                self.admits(info, &trial, trial.len() - 1);
                return None;
            };
            draft = first;
        }
    }

    /// Candidate `choice` (below `PART_CHOICES`) of briefing part `index`,
    /// `None` when it has nothing to show. Built only when asked for, so a
    /// tip is drawn from the rotation only when the part needs it.
    fn briefing_choice(
        &mut self,
        index: usize,
        choice: usize,
        last: bool,
        info: SceneInfo<'_>,
        pages: &[Page],
        start: u64,
        end: u64,
    ) -> Option<Draft> {
        match (index, choice) {
            (0, 0) => Some(Draft::local(
                self.title(info.product_id),
                PageBody::Ident {
                    tagline: self.station.tagline.clone(),
                },
            )),
            // The Local Forecast leads the conditions part; the board airs
            // when the forecast cannot be shown in the part.
            (1, 0) => self.briefing_forecast(info, pages, start, end),
            (1, 1) => self.conditions(&self.title("conditions")).and_then(first),
            (2, 0) => self
                .vulnerabilities(&self.title("vulnerabilities"))
                .and_then(first),
            (2, 1) => self.advisories("Official advisories").and_then(first),
            (3, 0) => self.deadline_action("Defensive action"),
            (3, 1) => first(self.tips("Defensive action", Audience::Education, 1)),
            (_, 0) if last => self.recap(pages),
            // Extra parts in a longer flavor carry reviewed guidance.
            (_, 0) if index > 3 => {
                first(self.tips(&self.title(info.product_id), Audience::Education, 1))
            }
            _ => None,
        }
    }

    /// The recap part: the items the briefing's data parts aired, one line
    /// each, credited to their own sources. `None` when no data part aired
    /// a record, so the part shows its fallback instead.
    fn recap(&self, aired: &[Page]) -> Option<Draft> {
        let publication = self.live?;
        let mut credits = Credits::default();
        let (mut conditions, mut vulnerability, mut advisory) = (Vec::new(), None, None);
        let (mut action, mut guidance) = (None, None);
        for page in aired {
            match &page.body {
                // The forecast restates the conditions board; the recap
                // repeats the board's strongest known statement, as after
                // a board page (docs/08 "Recap").
                PageBody::LocalForecast { .. } if conditions.is_empty() => {
                    let board: Vec<ScopeAssessment> = self
                        .conditions("")
                        .unwrap_or_default()
                        .into_iter()
                        .filter_map(|d| match d.body {
                            PageBody::Conditions { rows } => Some(rows),
                            _ => None,
                        })
                        .flatten()
                        .collect();
                    if let Some(row) = strongest_known(&board) {
                        credits.add(publication, &row);
                        conditions = vec![row];
                    }
                }
                PageBody::Conditions { rows } if conditions.is_empty() => {
                    if let Some(row) = strongest_known(rows) {
                        credits.add(publication, &row);
                        conditions = vec![row];
                    }
                }
                PageBody::Vulnerabilities { cards } if vulnerability.is_none() => {
                    vulnerability = cards.first().cloned().map(Box::new);
                    if let Some(c) = &vulnerability {
                        credits.add(publication, &**c);
                    }
                }
                PageBody::Advisories { items } if advisory.is_none() => {
                    advisory = items.first().cloned().map(Box::new);
                    if let Some(a) = &advisory {
                        credits.add(publication, &**a);
                    }
                }
                PageBody::Patches { items } if action.is_none() => {
                    action = items.first().cloned().map(Box::new);
                    if let Some(p) = &action {
                        credits.add(publication, &**p);
                    }
                }
                PageBody::Tip { heading, .. } if guidance.is_none() => {
                    guidance = Some(heading.clone());
                }
                _ => {}
            }
        }
        if conditions.is_empty()
            && vulnerability.is_none()
            && advisory.is_none()
            && action.is_none()
        {
            return None;
        }
        Some(Draft::sourced(
            "Recap",
            PageBody::Recap {
                conditions,
                vulnerability,
                advisory,
                action,
                guidance,
            },
            credits,
        ))
    }

    /// Security on the 8s: fixed parts from the flavor contract, in order
    /// intro, conditions, vulnerabilities or advisories, defensive action,
    /// recap. A part without eligible, presentable data shows the cue's
    /// fallback for exactly its own duration; a source-status fallback
    /// paginates inside the part (its pages rotate with the block, so every
    /// page airs over successive blocks).
    pub(crate) fn briefing(&mut self, cue: &Cue) -> Scene {
        let title = self.title(&cue.product_id);
        let parts = self.design.flavor.briefing_parts_seconds.clone();
        let mut pages: Vec<Page> = Vec::new();
        let mut fell_back = false;
        let mut cursor = cue.start_frame;
        let info = SceneInfo {
            product_id: &cue.product_id,
            template: &cue.template,
            fallback: None,
        };

        for (index, seconds) in parts.iter().enumerate() {
            let last = index + 1 == parts.len();
            let end = if last {
                cue.end_frame
            } else {
                (cursor + u64::from(*seconds) * self.fps).min(cue.end_frame)
            };
            if end <= cursor {
                continue;
            }
            // A part's candidates are tried in order of preference and the
            // first the presenter admits airs, so a record that cannot be
            // shown gives way to the next candidate, not to the fallback.
            let mut observed = false;
            let mut aired = false;
            for choice in 0..PART_CHOICES {
                let candidate =
                    self.briefing_choice(index, choice, last, info, &pages, cursor, end);
                let Some(draft) = candidate else { continue };
                if crate::needs_credit(&draft.body) {
                    if draft.credits.display.is_empty() {
                        continue;
                    }
                    observed = true;
                }
                if let Some(page) = self.briefing_page(info, &pages, draft, (cursor, end)) {
                    pages.push(page);
                    aired = true;
                    break;
                }
            }
            if aired {
                cursor = end;
                continue;
            }
            fell_back = true;
            // Name the part that is missing, not the briefing as a whole.
            let part_product = match (cue.fallback, index) {
                (Fallback::SourceStatus, 2) => "vulnerabilities",
                (Fallback::SourceStatus, 3) => "patch",
                (Fallback::SourceStatus, _) => "conditions",
                _ => cue.product_id.as_str(),
            };
            let (fallback, drafts) = if observed {
                // Source status says nothing is observed, which is untrue
                // of a part whose records exist but cannot be shown: local
                // continuity takes the part instead.
                let tips = self.tips(&title, Audience::Education, 1);
                (Fallback::Continuity, tips)
            } else if cue.fallback == Fallback::SourceStatus {
                let part_title = self.title(part_product);
                (cue.fallback, self.source_status(part_product, &part_title))
            } else {
                let part_cue = Cue {
                    start_frame: cursor,
                    end_frame: end,
                    ..cue.clone()
                };
                (
                    cue.fallback,
                    self.fallback_drafts(&part_cue, &cue.product_id),
                )
            };
            let fallback_info = SceneInfo {
                fallback: Some(fallback),
                ..info
            };
            let mut part = self.tile(fallback_info, cursor, end, drafts);
            if part.is_empty() {
                part.push(self.ident().into_page(cursor, end));
            }
            pages.extend(part);
            cursor = end;
        }
        if pages.is_empty() {
            // A flavor with no briefing parts: fill the slot with the fallback.
            fell_back = true;
            let drafts = self.fallback_drafts(cue, &cue.product_id);
            let fallback_info = SceneInfo {
                fallback: Some(cue.fallback),
                ..info
            };
            pages = self.tile(fallback_info, cue.start_frame, cue.end_frame, drafts);
        } else if let Some(page) = pages.last_mut() {
            page.end_frame = cue.end_frame;
        }
        Self::finish(
            cue,
            cue.product_id.clone(),
            cue.template.clone(),
            fell_back.then_some(cue.fallback),
            pages,
        )
    }

    /// Station continuity: any corrections first, then a reviewed tip.
    pub(crate) fn continuity(&mut self, cue: &Cue) -> Scene {
        let title = self.title(&cue.product_id);
        let frames = cue.end_frame - cue.start_frame;
        let mut drafts = Vec::new();
        if let Some(publication) = self.live {
            for item in self.corrections() {
                let credits = Credits::of(publication, std::slice::from_ref(&item));
                drafts.push(Draft::sourced(
                    self.title("correction"),
                    PageBody::Correction { item },
                    credits,
                ));
            }
        }
        let tip_frames = if drafts.is_empty() { frames } else { 1 };
        drafts.extend(self.tips(&title, Audience::Continuity, tip_frames));
        let info = SceneInfo {
            product_id: &cue.product_id,
            template: &cue.template,
            fallback: None,
        };
        let mut pages = self.tile(info, cue.start_frame, cue.end_frame, drafts);
        if pages.is_empty() {
            pages.push(self.ident().into_page(cue.start_frame, cue.end_frame));
        }
        Self::finish(
            cue,
            cue.product_id.clone(),
            cue.template.clone(),
            None,
            pages,
        )
    }
}
