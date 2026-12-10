//! Screen forms: the short upper-case text a page shows where the
//! narration says the full sentence (the WeatherSTAR split, docs/08
//! "Display forms"). Each is built from typed fields, never by cutting
//! prose: whole words are set on lines of at most `LINE_CHARS`, and a form
//! that needs more lines than allowed is not made at all.

use station_contracts::publication::{AdvisoryItem, NewsItem, Publication, VulnerabilityCard};
use station_contracts::scene::{ConsumerDisplay, ConsumerItem};

use crate::sourced::has_credit;

/// Characters on one screen line of a text page (the renderer's item
/// pages, `crates/renderer/src/pages/item.rs`, about 32 characters).
pub const LINE_CHARS: usize = 32;
/// Lines a title may take.
pub const TITLE_LINES: usize = 4;
/// Lines a detail may take.
pub const DETAIL_LINES: usize = 3;
/// Lines under the kicker of a one-item text page: the renderer's item
/// page holds seven period lines, six with a correction strip up, and the
/// kicker takes one.
pub const ITEM_TITLE_LINES: usize = 5;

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

/// "MICROSOFT MSRC ADVISORY", then the facts of `card`, the card of its
/// one CVE, whose credits the page then carries; `None` when they do not
/// fit beside the issuer.
#[must_use]
pub fn advisory_facts(
    publication: &Publication,
    item: &AdvisoryItem,
    card: &VulnerabilityCard,
) -> Option<String> {
    let issuer = names(publication, &item.credit_ids).into_iter().next()?;
    let head = format!("{issuer} advisory");
    fact_forms(card).iter().find_map(|lead| {
        let parts: Vec<&str> = std::iter::once(head.as_str())
            .chain(lead.iter().map(String::as_str))
            .collect();
        lines(&parts, ITEM_TITLE_LINES)
    })
}

/// "A", "A and B", "A, B and C".
fn joined(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

/// Ways to name the outlets on screen, fullest first: every name, then
/// the first and how many more.
fn outlet_forms(outlets: &[String]) -> Vec<String> {
    match outlets {
        [] => Vec::new(),
        [_] => vec![
            format!("reported by {}", joined(outlets)),
            format!("by {}", joined(outlets)),
        ],
        [first, rest @ ..] => vec![
            format!("reported by {}", joined(outlets)),
            format!("by {}", joined(outlets)),
            format!("by {first} and {} more", rest.len()),
        ],
    }
}

/// The credited card the publication holds for the first of `cve_ids`
/// that has one.
#[must_use]
pub fn card_for<'a>(
    publication: &'a Publication,
    cve_ids: &[String],
) -> Option<&'a VulnerabilityCard> {
    cve_ids.iter().find_map(|id| {
        publication
            .views
            .vulnerabilities
            .iter()
            .find(|c| c.cve_id.eq_ignore_ascii_case(id) && has_credit(publication, *c))
    })
}

/// What a card states, fullest form first: the product, the CVE with its
/// CVSS base score, the known-exploited listing date and the due date.
/// Only the card's own fields; a fact it does not state is not shown.
fn fact_forms(card: &VulnerabilityCard) -> Vec<Vec<String>> {
    let id = match card.cvss_score {
        Some(score) => format!("{} · CVSS {score:.1}", card.cve_id),
        None => card.cve_id.clone(),
    };
    let listed = card
        .kev_date_added
        .as_deref()
        .and_then(crate::time::day_month);
    let due = card
        .kev_due_date
        .as_deref()
        .and_then(crate::time::day_month);
    let head: Vec<String> = card.product_label().into_iter().chain([id]).collect();
    let mut full = head.clone();
    full.extend(listed.as_ref().map(|d| format!("known exploited {d}")));
    full.extend(due.as_ref().map(|d| format!("due {d}")));
    let mut forms = vec![full];
    if let (Some(listed), Some(due)) = (listed, due) {
        let mut short = head;
        short.push(format!("exploited {listed} · due {due}"));
        forms.push(short);
    }
    forms
}

/// The story's screen form: for a structured brief whose CVE the
/// publication carries a card for, the card's facts (`card`); otherwise
/// the headline whole. Then the outlets by name where they fit, else the
/// first and how many more. A single outlet the page's kicker already
/// names (no card credits beside it), or one the headline names, is not
/// repeated. `None` when no form fits `ITEM_TITLE_LINES`: the story is
/// refused, never shown without its headline.
#[must_use]
pub fn news(
    publication: &Publication,
    item: &NewsItem,
    card: Option<&VulnerabilityCard>,
) -> Option<String> {
    let outlets = names(publication, &item.credit_ids);
    if outlets.is_empty() {
        return None;
    }
    let leads = match card {
        Some(card) => fact_forms(card),
        None => vec![vec![item.title.clone()]],
    };
    let title = item.title.to_lowercase();
    let named = outlets.iter().all(|o| title.contains(&o.to_lowercase()));
    let by = if card.is_none() && (named || outlets.len() == 1) {
        vec![None]
    } else {
        outlet_forms(&outlets).into_iter().map(Some).collect()
    };
    // Names before detail: a shorter fact form is tried before the
    // outlets are counted rather than named.
    by.iter().find_map(|by| {
        leads.iter().find_map(|lead| {
            let parts: Vec<&str> = lead
                .iter()
                .map(String::as_str)
                .chain(by.as_deref())
                .collect();
            lines(&parts, ITEM_TITLE_LINES)
        })
    })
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
