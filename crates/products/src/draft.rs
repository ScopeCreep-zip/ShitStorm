//! Pages before they are given a frame range, and what a page body asks
//! of a viewer: its words to read and whether it must carry a credit.

use station_contracts::scene::{Page, PageBody};

use crate::sourced::{Credits, Sourced, word_count};

/// A page before it is given a frame range.
#[derive(Debug, Clone)]
pub(crate) struct Draft {
    pub(crate) title: String,
    pub(crate) body: PageBody,
    pub(crate) credits: Credits,
}

impl Draft {
    pub(crate) fn local(title: impl Into<String>, body: PageBody) -> Self {
        Self::sourced(title, body, Credits::default())
    }

    pub(crate) fn sourced(title: impl Into<String>, body: PageBody, credits: Credits) -> Self {
        Self {
            title: title.into(),
            body,
            credits,
        }
    }

    /// A page back into a draft, keeping its resolved credits.
    pub(crate) fn from_page(page: Page) -> Self {
        Self {
            title: page.title,
            body: page.body,
            credits: Credits {
                display: page.credits,
                spoken: page.spoken_credits,
                as_of: page.as_of_unix,
                ids: page.credit_ids,
                evidence: page.evidence_ids,
                expires: page.expires_unix,
                claims: page.claims,
            },
        }
    }

    pub(crate) fn into_page(self, start_frame: u64, end_frame: u64) -> Page {
        Page {
            start_frame,
            end_frame,
            title: self.title,
            body: self.body,
            credits: self.credits.display,
            spoken_credits: self.credits.spoken,
            as_of_unix: self.credits.as_of,
            credit_ids: self.credits.ids,
            evidence_ids: self.credits.evidence,
            expires_unix: self.credits.expires,
            claims: self.credits.claims,
        }
    }
}

/// True for bodies that state sourced facts and so must carry a credit.
#[must_use]
pub fn needs_credit(body: &PageBody) -> bool {
    !matches!(
        body,
        PageBody::Ident { .. }
            | PageBody::Tip { .. }
            | PageBody::UpNext { .. }
            | PageBody::SourceStatus { .. }
    )
}

pub(crate) fn body_words(body: &PageBody) -> u64 {
    match body {
        PageBody::Ident { tagline } => 2 + word_count(tagline),
        PageBody::Conditions { rows } => rows.iter().map(Sourced::words).sum(),
        PageBody::Incidents { items } => items.iter().map(Sourced::words).sum(),
        PageBody::Outages { items } => items.iter().map(Sourced::words).sum(),
        PageBody::Vulnerabilities { cards } => cards.iter().map(Sourced::words).sum(),
        PageBody::Patches { items } => items.iter().map(Sourced::words).sum(),
        PageBody::Advisories { items } => items.iter().map(Sourced::words).sum(),
        PageBody::ConsumerAdvisories { items } => items.iter().map(Sourced::words).sum(),
        PageBody::News { items } => items.iter().map(Sourced::words).sum(),
        PageBody::Media { items } => items.iter().map(Sourced::words).sum(),
        PageBody::Trend { trend } => trend.words(),
        PageBody::History { page } => crate::history::words(page),
        PageBody::Tip { heading, text, .. } => word_count(heading) + word_count(text),
        PageBody::UpNext { entries } => 3 * entries.len() as u64,
        PageBody::SourceStatus { sources, .. } => 12 + 4 * sources.len() as u64,
        PageBody::Bulletin { item } => item.words(),
        PageBody::Correction { item } => item.words(),
        PageBody::LocalForecast { forecast } => {
            forecast.alert.as_ref().map_or(0, |a| word_count(&a.text))
                + forecast
                    .periods
                    .iter()
                    .map(|p| {
                        word_count(&p.label)
                            + p.lines.iter().map(|l| word_count(&l.text)).sum::<u64>()
                    })
                    .sum::<u64>()
        }
        PageBody::ExtendedForecast { forecast } => forecast
            .panels
            .iter()
            .map(|p| {
                word_count(&p.day_label)
                    + word_count(&p.condition)
                    + p.figures.iter().map(|f| word_count(f)).sum::<u64>()
            })
            .sum(),
        // Spoken: the conditions and the action (narration's recap).
        PageBody::Recap {
            conditions, action, ..
        } => {
            conditions.iter().map(Sourced::words).sum::<u64>()
                + action.as_deref().map_or(0, Sourced::words)
        }
    }
}
