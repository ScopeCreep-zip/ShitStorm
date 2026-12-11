//! The lower display line: attributed entries from the live publication in
//! the forecast voice (the lexicon's words for the conditions, the EPSS
//! chance, the weekly trend, KEV listings and provider incidents), or, with
//! nothing to report, source-status and evergreen lines phrased for viewers
//! (05 "Programming clock": "For empty lists substitute explicit
//! source-status or evergreen guidance").
//!
//! Statements are never shortened. A statement longer than an entry is
//! split at sentence ends into consecutive whole entries, each ending with
//! its source; a sentence longer than an entry stays whole, since a clause
//! cut at its colon aired as "An exploitation watch for Fortinet
//! FortiAnalyzer and FortiManager: - The Hacker News" (docs/08 "Whole
//! sentences"). The entry limit counts statements, so a split statement is
//! never left half on air.

use crate::forecast::{incident_ticker_text, kev_ticker, ticker_statements};
use crate::sourced::Credits;
use crate::{Audience, Compiler, LIMITS};

/// Evergreen tips on the line when there is nothing to report.
const TICKER_TIPS: usize = 3;

/// The pieces of `statement` at sentence ends, each no longer than `room`
/// characters where a sentence end allows; a longer sentence is a piece of
/// its own. Joining the pieces with spaces gives the statement back.
fn pieces(statement: &str, room: usize) -> Vec<String> {
    let words: Vec<&str> = statement.split_whitespace().collect();
    let len = |ws: &[&str]| ws.iter().map(|w| w.chars().count() + 1).sum::<usize>();
    let mut out = Vec::new();
    let mut start = 0;
    while start < words.len() {
        let rest = &words[start..];
        let ends: Vec<usize> = (1..rest.len())
            .filter(|&i| station_contracts::sentence::ends_sentence(rest[i - 1]))
            .collect();
        // The last sentence end that keeps the piece in room; else the
        // first sentence end; else the rest whole.
        let cut = if len(rest) <= room + 1 {
            rest.len()
        } else {
            ends.iter()
                .rev()
                .copied()
                .find(|&i| len(&rest[..i]) <= room + 1)
                .or_else(|| ends.first().copied())
                .unwrap_or(rest.len())
        };
        out.push(rest[..cut].join(" "));
        start += cut;
    }
    out
}

/// One statement as whole entries, each ending with the source names.
fn entries(statement: &str, sources: &[String]) -> Vec<String> {
    let suffix = format!(" - {}", sources.join(", "));
    let room = LIMITS
        .ticker_entry_chars
        .saturating_sub(suffix.chars().count());
    pieces(statement, room)
        .into_iter()
        .map(|piece| format!("{piece}{suffix}"))
        .collect()
}

impl Compiler<'_> {
    pub(crate) fn ticker(&mut self) -> Vec<String> {
        let mut statements = self.sourced_statements();
        if statements.is_empty() {
            statements = self.no_report_statements();
        }
        // The on-air guard: a statement that would air a raw vector or a
        // count where names fit is refused by name.
        let rejected = &mut self.rejected;
        statements.retain(|group| {
            let Some(reason) = group
                .iter()
                .find_map(|e| station_contracts::on_air::refusal(e))
            else {
                return true;
            };
            rejected.push(station_contracts::scene::RejectedPage {
                product_id: "ticker".into(),
                title: group.join(" "),
                evidence_ids: Vec::new(),
                reasons: vec![reason],
            });
            false
        });
        statements.truncate(LIMITS.ticker_entries);
        statements.into_iter().flatten().collect()
    }

    /// Each sourced statement as its group of entries.
    fn sourced_statements(&self) -> Vec<Vec<String>> {
        let Some(publication) = self.live else {
            return Vec::new();
        };
        // An unknown audience with no source behind it is the station's
        // own statement of what it cannot see.
        let station = &self.station.name;
        let sources = |credits: Credits| {
            if credits.display.is_empty() {
                vec![station.clone()]
            } else {
                credits.display
            }
        };
        let mut out = Vec::new();

        for item in self.corrections() {
            // Lead with what is now stated; the withdrawn text is on the page.
            let statement = match &item.replacement {
                Some(replacement) => format!("Correction: {replacement}"),
                None => format!("Correction: withdrawn: {}", item.withdrawn),
            };
            let credits = Credits::of(publication, std::slice::from_ref(&item));
            out.push(entries(&statement, &sources(credits)));
        }

        for (statement, credits) in ticker_statements(publication) {
            out.push(entries(&statement, &sources(credits)));
        }

        let kev = self
            .vulnerability_cards()
            .into_iter()
            .filter(|c| c.kev_date_added.is_some());
        for card in kev.take(LIMITS.ticker_kev) {
            let (statement, credits) = kev_ticker(publication, &card);
            out.push(entries(&statement, &sources(credits)));
        }

        for item in self
            .incident_items()
            .into_iter()
            .take(LIMITS.ticker_incidents)
        {
            let statement = incident_ticker_text(&item);
            let credits = Credits::of(publication, std::slice::from_ref(&item));
            out.push(entries(&statement, &sources(credits)));
        }

        for (item, _) in self.news_items().into_iter().take(LIMITS.ticker_headlines) {
            let credits = sources(Credits::of(publication, std::slice::from_ref(&item)));
            let title = item.title.trim();
            // A brief that names every outlet it credits, in one entry, is
            // already attributed: no " - Outlet" repeat.
            let whole = pieces(title, LIMITS.ticker_entry_chars);
            if whole.len() == 1 && credits.iter().all(|c| title.contains(c.as_str())) {
                out.push(whole);
            } else {
                out.push(entries(title, &credits));
            }
        }
        out
    }

    /// Nothing to report: say so without implying safety, then reviewed
    /// general guidance, rotating with the block.
    fn no_report_statements(&mut self) -> Vec<Vec<String>> {
        let station = std::slice::from_ref(&self.station.name);
        let mut out = vec![entries(
            "Calm, with no new reports from monitored sources. No report is not the same as no risk.",
            station,
        )];
        let frames = TICKER_TIPS as u64 * crate::TIP_PAGE_SECONDS * self.fps;
        let tips = self.tips("", Audience::Continuity, frames);
        let mut tip_texts: Vec<(String, String)> = tips
            .into_iter()
            .filter_map(|d| match d.body {
                station_contracts::scene::PageBody::Tip { heading, text, .. } => {
                    Some((heading, text))
                }
                _ => None,
            })
            .collect();
        tip_texts.truncate(TICKER_TIPS);
        for (heading, text) in tip_texts {
            let heading = heading.trim().trim_end_matches('.');
            out.push(entries(
                &format!("Tip: {heading}. {}", text.trim()),
                station,
            ));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_statements_split_into_whole_entries_never_cut() {
        let statement = "Turn on automatic updates for your phone, computer, browser and apps. \
                         Most attacks on home devices use flaws that already have a fix available.";
        let parts = entries(statement, &["Station".to_string()]);
        assert_eq!(parts.len(), 1, "fits one entry: {parts:?}");
        let long = format!("{statement} {statement}");
        let parts = entries(&long, &["Station".to_string()]);
        assert!(parts.len() >= 2, "{parts:?}");
        assert!(parts.iter().all(|p| p.ends_with(" - Station")));
        assert!(parts.iter().all(|p| !p.contains('\u{2026}')));
        let rejoined: Vec<String> = parts
            .iter()
            .map(|p| p.trim_end_matches(" - Station").to_string())
            .collect();
        assert_eq!(rejoined.join(" "), long);
        // Each piece ends a sentence, so no entry reads as a fragment.
        assert!(rejoined.iter().all(|p| p.ends_with('.')), "{rejoined:?}");
    }

    #[test]
    fn an_abbreviation_does_not_end_a_piece() {
        let statement = "CISA gave U.S. federal agencies until December 12 to fix it. \
                         Apply the vendor's mitigations.";
        let parts = pieces(statement, 20);
        assert_eq!(
            parts,
            [
                "CISA gave U.S. federal agencies until December 12 to fix it.",
                "Apply the vendor's mitigations."
            ]
        );
    }
}
