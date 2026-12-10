//! Screen forms: the short upper-case text a page shows where the
//! narration says the full sentence (the WeatherSTAR split, docs/08
//! "Display forms"). Each is built from typed fields, never by cutting
//! prose: whole words are set on lines of at most `LINE_CHARS`, and a form
//! that needs more lines than allowed is not made at all.

use station_contracts::publication::{AdvisoryItem, NewsItem, Publication};
use station_contracts::scene::{ConsumerDisplay, ConsumerItem};

/// Characters on one screen line of a text page (the renderer's item
/// pages, `crates/renderer/src/pages/item.rs`, about 32 characters).
pub const LINE_CHARS: usize = 32;
/// Lines a title may take.
pub const TITLE_LINES: usize = 4;
/// Lines a detail may take.
pub const DETAIL_LINES: usize = 3;

/// `parts` in upper case, each starting a new line and wrapped on word
/// boundaries; `None` when a word is longer than a line or the lines are
/// more than `max_lines`.
#[must_use]
pub fn lines(parts: &[&str], max_lines: usize) -> Option<String> {
    let mut out: Vec<String> = Vec::new();
    for part in parts {
        let mut line = String::new();
        for word in part.split_whitespace() {
            let word = word.to_uppercase();
            if word.chars().count() > LINE_CHARS {
                return None;
            }
            if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > LINE_CHARS {
                out.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(&word);
        }
        if !line.is_empty() {
            out.push(line);
        }
    }
    (!out.is_empty() && out.len() <= max_lines).then(|| out.join("\n"))
}

/// The display names of `credit_ids`, each once, in order.
fn names(publication: &Publication, credit_ids: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in credit_ids.iter().filter_map(|id| publication.credit(id)) {
        if !out.contains(&c.display_name) {
            out.push(c.display_name.clone());
        }
    }
    out
}

/// "CVE-2026-1", or "CVE-2026-1 +2 MORE".
fn identifiers(ids: &[String]) -> Option<String> {
    let first = ids.first()?;
    Some(match ids.len() {
        1 => first.clone(),
        n => format!("{first} +{} more", n - 1),
    })
}

/// "MICROSOFT MSRC ADVISORY", then its CVE ids, else its own id.
#[must_use]
pub fn advisory(publication: &Publication, item: &AdvisoryItem) -> Option<String> {
    let issuer = names(publication, &item.credit_ids).into_iter().next()?;
    let ids = identifiers(&item.cve_ids).unwrap_or_else(|| item.advisory_id.clone());
    lines(&[&format!("{issuer} advisory"), &ids], TITLE_LINES)
}

/// "REPORTED BY THE RECORD" (or "BY 2 OUTLETS"), then the CVE ids named.
#[must_use]
pub fn news(publication: &Publication, item: &NewsItem) -> Option<String> {
    let outlets = names(publication, &item.credit_ids);
    let by = match outlets.as_slice() {
        [] => return None,
        [one] => format!("reported by {one}"),
        many => format!("reported by {} outlets", many.len()),
    };
    match identifiers(&item.cve_ids) {
        Some(ids) => lines(&[&by, &ids], TITLE_LINES),
        None => lines(&[&by], TITLE_LINES),
    }
}

/// The category and issuer, the CVE count, and the library's screen
/// action; `None` without a reviewed screen action.
#[must_use]
pub fn consumer(
    publication: &Publication,
    advisory: &AdvisoryItem,
    item: &ConsumerItem,
) -> Option<ConsumerDisplay> {
    let advice = advisory.consumer.as_ref()?;
    let issuer = names(publication, &item.issuer_credit_ids)
        .into_iter()
        .next()?;
    let title = lines(
        &[
            &format!("{} advisory", advice.category),
            &format!("from {issuer}"),
        ],
        TITLE_LINES,
    )?;
    let body = match item.cve_ids.len() {
        0 => None,
        1 => Some(lines(&["covers 1 CVE"], 1)?),
        n => Some(lines(&[&format!("covers {n} CVEs")], 1)?),
    };
    let action = lines(&[advice.display_action.as_deref()?], 1)?;
    Some(ConsumerDisplay {
        title,
        body,
        action,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_words_wrap_and_a_form_that_does_not_fit_is_not_made() {
        assert_eq!(
            lines(&["isolated disruption for enterprise organizations"], 2).as_deref(),
            Some("ISOLATED DISRUPTION FOR\nENTERPRISE ORGANIZATIONS")
        );
        assert_eq!(
            lines(&["Microsoft MSRC advisory", "CVE-2026-122215"], 4).as_deref(),
            Some("MICROSOFT MSRC ADVISORY\nCVE-2026-122215")
        );
        assert_eq!(
            lines(&["isolated disruption for enterprise organizations"], 1),
            None
        );
        assert_eq!(
            lines(&["a-word-longer-than-thirty-two-characters"], 4),
            None
        );
        assert_eq!(lines(&[""], 4), None);
    }
}
