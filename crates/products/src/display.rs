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
    lines_within(parts, LINE_CHARS, max_lines)
}

/// As `lines`, on lines of at most `width` characters.
#[must_use]
pub fn lines_within(parts: &[&str], width: usize, max_lines: usize) -> Option<String> {
    let mut out: Vec<String> = Vec::new();
    for part in parts {
        let mut line = String::new();
        for word in part.split_whitespace() {
            let word = word.to_uppercase();
            if word.chars().count() > width {
                return None;
            }
            if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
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

/// What a card states, fullest form first, product and status before the
/// reference (the agency order): the product with "known exploited" when
/// catalogued, the CVE with its CVSS base score, then the listing and US
/// due dates. Only the card's own fields; a fact it does not state is not
/// shown. A due date always names whom it binds: KEV due dates bind US
/// federal agencies alone.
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
    let dates = match (&listed, &due) {
        (Some(l), Some(d)) => Some(format!("listed {l} · US due {d}")),
        (Some(l), None) => Some(format!("listed {l}")),
        (None, Some(d)) => Some(format!("US due {d}")),
        (None, None) => None,
    };
    let product = card.product_label();
    let exploited = listed.is_some().then(|| "known exploited".to_string());
    // "KNOWN EXPLOITED" runs on after the product, or takes its own line
    // when it would break across two.
    let joined = match (&product, &exploited) {
        (Some(p), Some(e)) => {
            let line = format!("{p}: {e}");
            match lines(&[&line], TITLE_LINES) {
                Some(set)
                    if set
                        .lines()
                        .any(|l| l.ends_with(": KNOWN") || l == "EXPLOITED") =>
                {
                    vec![format!("{p}:"), e.clone()]
                }
                _ => vec![line],
            }
        }
        _ => product.iter().chain(&exploited).cloned().collect(),
    };
    let apart: Vec<String> = product.into_iter().chain(exploited).collect();
    [joined, apart]
        .into_iter()
        .map(|head| {
            head.into_iter()
                .chain([id.clone()])
                .chain(dates.clone())
                .collect()
        })
        .collect()
}

/// The story's kicker: up to two outlets by name and the date, on at most
/// two lines; a third outlet is named in the credits and the narration,
/// never counted on screen. `None` without an outlet.
#[must_use]
pub fn news_kicker(publication: &Publication, item: &NewsItem) -> Option<String> {
    let outlets = names(publication, &item.credit_ids);
    let named = joined(outlets.get(..2.min(outlets.len()))?);
    if named.is_empty() {
        return None;
    }
    let date = item
        .published_unix
        .and_then(|t| crate::time::day_month(&crate::time::iso_date(t)));
    let text = match date {
        Some(date) => format!("{named} · {date}"),
        None => named,
    };
    lines(&[&text], 2)
}

/// The story's screen form under its kicker: for a structured brief whose
/// CVE the publication carries a card for, the card's facts (`card`);
/// otherwise the headline whole. Never an outlet count. `None` when no
/// form fits beside the kicker: the story is refused, never shown without
/// its headline.
#[must_use]
pub fn news(
    publication: &Publication,
    item: &NewsItem,
    card: Option<&VulnerabilityCard>,
) -> Option<(String, String)> {
    let kicker = news_kicker(publication, item)?;
    let room = ITEM_TITLE_LINES + 1 - kicker.lines().count();
    let leads = match card {
        Some(card) => fact_forms(card),
        None => vec![vec![item.title.clone()]],
    };
    let body = leads.iter().find_map(|lead| {
        let parts: Vec<&str> = lead.iter().map(String::as_str).collect();
        lines(&parts, room)
    })?;
    Some((kicker, body))
}

/// Lines of a consumer page: the kicker and up to five more, so the page
/// fits under a correction strip and never depends on the strip being down.
const CONSUMER_PAGE_LINES: usize = ITEM_TITLE_LINES + 1;

/// A consumer advisory's pages: the issuer and date as the kicker, what
/// is affected as the advisory's own title names it (the model, product
/// and versions; else the product the library names), and the reviewed
/// action whole. When title and action do not fit one page, the action
/// takes a continuation page under the same kicker; the library's
/// one-line screen form stands in only for an action longer than a page.
/// Never the category in place of the product, and no CVE count or score.
/// Empty when no form fits, and the page shows the claims as published.
#[must_use]
pub fn consumer(
    publication: &Publication,
    advisory: &AdvisoryItem,
    item: &ConsumerItem,
) -> Vec<ConsumerDisplay> {
    consumer_pages(publication, advisory, item).unwrap_or_default()
}

fn consumer_pages(
    publication: &Publication,
    advisory: &AdvisoryItem,
    item: &ConsumerItem,
) -> Option<Vec<ConsumerDisplay>> {
    let advice = advisory.consumer.as_ref()?;
    let issuer = names(publication, &item.issuer_credit_ids)
        .into_iter()
        .next()?;
    let kicker = match item
        .published_unix
        .and_then(|t| crate::time::day_month(&crate::time::iso_date(t)))
    {
        Some(date) => format!("{issuer} · {date}"),
        None => issuer,
    };
    let kicker = lines(&[&kicker], 1)?;
    let body = CONSUMER_PAGE_LINES - 1;
    let title = lines(&[&advisory.title], TITLE_LINES)
        .or_else(|| lines(&[advice.product.as_deref()?], TITLE_LINES))?;
    let whole = item
        .actions
        .iter()
        .map(|c| c.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let action =
        lines(&[&whole], body).or_else(|| lines(&[advice.display_action.as_deref()?], 1))?;
    let count = |text: &str| text.lines().count();
    Some(if count(&title) + count(&action) <= body {
        vec![ConsumerDisplay {
            kicker,
            title: Some(title),
            action: Some(action),
        }]
    } else {
        vec![
            ConsumerDisplay {
                kicker: kicker.clone(),
                title: Some(title),
                action: None,
            },
            ConsumerDisplay {
                kicker,
                title: None,
                action: Some(action),
            },
        ]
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
