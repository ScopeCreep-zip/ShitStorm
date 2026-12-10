use super::cg::upper;
use super::chrome::{DOT, day_month};
use super::item::{COLUMN, Item, item_page, sentences};
use crate::canvas::Painter;
use station_contracts::publication::{AdvisoryItem, NewsItem};
use station_contracts::scene::{ConsumerItem, Page};

/// The issuing source, when the page names exactly one; with several, each
/// item's source is not known here and the footer lists them all.
fn single_source(page: &Page) -> Option<String> {
    match page.credits.as_slice() {
        [one] => Some(crate::text::clean(one)),
        _ => None,
    }
}

/// The date alone: the kicker is one line, and the credits band gives the
/// time the reports were current.
fn when(unix: Option<i64>) -> String {
    unix.map_or_else(|| "DATE NOT STATED".to_string(), |t| upper(&day_month(t)))
}

/// Heading line: identifier, issuing source and date, as published.
fn heading(id: Option<&str>, source: Option<&str>, unix: Option<i64>) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(id) = id {
        parts.push(id.to_string());
    }
    if let Some(source) = source {
        parts.push(source.to_string());
    }
    parts.push(when(unix));
    parts.join(DOT)
}

/// The text with its CVE identifiers in brackets, whole; identifiers the
/// text already names are not repeated.
fn with_ids(text: &str, ids: &[String]) -> String {
    let upper = text.to_ascii_uppercase();
    let named: Vec<&str> = upper
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .collect();
    let ids: Vec<&str> = ids
        .iter()
        .map(String::as_str)
        .filter(|id| !named.contains(&id.to_ascii_uppercase().as_str()))
        .collect();
    if ids.is_empty() {
        text.to_string()
    } else {
        format!("{text} ({})", ids.join(", "))
    }
}

/// An advisory: the products display form (issuer and identifiers) when
/// it has one, else the identifier over the title; a reviewed consumer
/// action's screen form under it.
fn advisory_item(item: &AdvisoryItem) -> Item {
    let detail = item
        .consumer
        .as_ref()
        .and_then(|c| c.display_action.clone())
        .into_iter()
        .collect();
    match &item.display {
        Some(display) => Item {
            kicker: None,
            title: display.clone(),
            detail,
        },
        // The identifier alone: the issuer is in the credits band, and the
        // title keeps every line the page has left.
        None => Item {
            kicker: Some(item.advisory_id.clone()),
            title: with_ids(&item.title, &item.cve_ids),
            detail,
        },
    }
}

/// A consumer advisory: the issuer and date in gold, what is affected as
/// the advisory names it as the big lines, then the reviewed action whole;
/// a continuation page carries the kicker and the action. Without a
/// display form, the station's title claim, the action and the body.
fn consumer_item(item: &ConsumerItem) -> Item {
    if let Some(display) = &item.display {
        return Item {
            kicker: Some(display.kicker.clone()),
            title: display.title.clone().unwrap_or_default(),
            detail: display
                .action
                .iter()
                .map(|a| a.replace('\n', " "))
                .collect(),
        };
    }
    Item {
        kicker: None,
        title: item.title.clone(),
        detail: item
            .actions
            .iter()
            .map(|c| &c.text)
            .chain(item.body.iter())
            .flat_map(|text| sentences(text))
            .collect(),
    }
}

fn news_item(item: &NewsItem, page: &Page) -> Item {
    Item {
        kicker: Some(
            item.kicker.clone().unwrap_or_else(|| {
                heading(None, single_source(page).as_deref(), item.published_unix)
            }),
        ),
        title: item
            .display
            .clone()
            .unwrap_or_else(|| with_ids(&item.title, &item.cve_ids)),
        detail: Vec::new(),
    }
}

/// A plain-language advisory (R08): its identifier in gold, then the
/// advisory as the big lines.
pub(super) fn advisories(p: &mut Painter, items: &[AdvisoryItem]) {
    if let Some(item) = items.first() {
        item_page(p, &advisory_item(item), COLUMN);
    }
}

/// A consumer advisory (R08): the station's title, then the scope and
/// the reviewed action in a few short lines.
pub(super) fn consumer(p: &mut Painter, items: &[ConsumerItem]) {
    if let Some(item) = items.first() {
        item_page(p, &consumer_item(item), COLUMN);
    }
}

/// A text-led brief (R08, R04): source and time in gold, the headline as
/// the big lines.
pub(super) fn news(p: &mut Painter, items: &[NewsItem], page: &Page) {
    if let Some(item) = items.first() {
        item_page(p, &news_item(item, page), COLUMN);
    }
}

/// Reviewed guidance (R08): the
/// heading as the big lines, the guidance as the short lines.
pub(super) fn tip(p: &mut Painter, heading: &str, text: &str, display: Option<&str>) {
    let detail = match display {
        // The reviewed screen form, one short line each.
        Some(display) => display.lines().map(str::to_string).collect(),
        None => sentences(text),
    };
    let item = Item {
        kicker: None,
        title: heading.to_string(),
        detail,
    };
    item_page(p, &item, COLUMN);
}

#[cfg(test)]
mod tests {
    use super::{heading, with_ids};

    #[test]
    fn identifiers_the_text_names_are_not_repeated() {
        let ids = vec!["CVE-2026-142748".to_string(), "CVE-2026-0001".to_string()];
        assert_eq!(
            with_ids("CISA added cve-2026-142748 to its list.", &ids),
            "CISA added cve-2026-142748 to its list. (CVE-2026-0001)"
        );
        assert_eq!(
            with_ids("Covers CVE-2026-1427480.", &ids[..1]),
            "Covers CVE-2026-1427480. (CVE-2026-142748)",
            "a longer identifier is a different one"
        );
        assert_eq!(with_ids("No ids here.", &[]), "No ids here.");
    }

    #[test]
    fn heading_line_keeps_the_identifier_as_published() {
        let line = heading(Some("ex-cert-2099-004"), Some("Example CERT"), None);
        assert!(line.starts_with("ex-cert-2099-004"), "{line}");
        assert!(line.ends_with("DATE NOT STATED"), "{line}");
    }
}
