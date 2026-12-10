use super::cg::{Block, LEADING, TEXT_WIDTH, draw_lines, flow, upper};
use super::chrome::{DOT, LEFT, RIGHT, SECONDARY_PX, TOP, day_month};
use crate::assets::Icon;
use crate::canvas::{CREAM, Painter, TITLE_YELLOW, WHITE};
use crate::text::Fonts;
use station_contracts::publication::{AdvisoryItem, NewsItem};
use station_contracts::scene::{ConsumerItem, Page};
use station_products::time;

/// First baseline of a text page.
const FIRST: f32 = TOP + 50.0;
/// Room kept at the top right for the small period illustration (R14).
const ICON_ROOM: f32 = 110.0;
const ICON_SCALE: usize = 3;

/// The issuing source, when the page names exactly one; with several, each
/// item's source is not known here and the footer lists them all.
fn single_source(page: &Page) -> Option<String> {
    match page.credits.as_slice() {
        [one] => Some(crate::text::clean(one)),
        _ => None,
    }
}

fn when(unix: Option<i64>) -> String {
    unix.map_or_else(
        || "TIME NOT STATED".to_string(),
        |t| format!("{} {}", time::clock_hm(t), upper(&day_month(t))),
    )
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

fn advisory_blocks(items: &[AdvisoryItem], page: &Page) -> Vec<Block> {
    let source = single_source(page);
    items
        .iter()
        .map(|item| Block {
            text: with_ids(&item.title, &item.cve_ids),
            heading: heading(
                Some(&item.advisory_id),
                source.as_deref(),
                item.published_unix,
            ),
            heading_color: TITLE_YELLOW,
            text_color: WHITE,
        })
        .collect()
}

/// A consumer advisory: the station's title claim as the heading, then
/// its body and the reviewed action.
fn consumer_blocks(items: &[ConsumerItem]) -> Vec<Block> {
    items
        .iter()
        .map(|item| Block {
            heading: item.title.clone(),
            text: item
                .body
                .iter()
                .chain(item.actions.iter().map(|c| &c.text))
                .cloned()
                .collect::<Vec<_>>()
                .join(" "),
            heading_color: TITLE_YELLOW,
            text_color: WHITE,
        })
        .collect()
}

fn news_blocks(items: &[NewsItem], page: &Page) -> Vec<Block> {
    let source = single_source(page);
    items
        .iter()
        .map(|item| Block {
            text: with_ids(&item.title, &item.cve_ids),
            heading: heading(None, source.as_deref(), item.published_unix),
            heading_color: TITLE_YELLOW,
            text_color: WHITE,
        })
        .collect()
}

pub(super) fn advisories_fitted(fonts: &mut Fonts, items: &[AdvisoryItem], page: &Page) -> usize {
    flow(
        fonts,
        &advisory_blocks(items, page),
        FIRST,
        TEXT_WIDTH - ICON_ROOM,
    )
    .1
}

pub(super) fn consumer_fitted(fonts: &mut Fonts, items: &[ConsumerItem]) -> usize {
    flow(
        fonts,
        &consumer_blocks(items),
        FIRST,
        TEXT_WIDTH - ICON_ROOM,
    )
    .1
}

pub(super) fn news_fitted(fonts: &mut Fonts, items: &[NewsItem], page: &Page) -> usize {
    flow(fonts, &news_blocks(items, page), FIRST, TEXT_WIDTH).1
}

/// The small period illustration at the top right (R14).
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "loaded sprites are at most 256px per side at scale three"
)]
fn period_icon(p: &mut Painter, icon: Option<&Icon>) {
    if let Some(icon) = icon {
        let x = RIGHT as i32 - (icon.width * ICON_SCALE) as i32;
        p.icon(icon, x, TOP as i32 + 8, ICON_SCALE);
    }
}

/// Plain-language advisories (R08, R14): a heading line with identifier,
/// issuing source and date, then the advisory in fixed-leading upper-case
/// text, a half line between items.
pub(super) fn advisories(
    p: &mut Painter,
    items: &[AdvisoryItem],
    page: &Page,
    icon: Option<&Icon>,
) {
    period_icon(p, icon);
    let (lines, _) = flow(
        p.fonts,
        &advisory_blocks(items, page),
        FIRST,
        TEXT_WIDTH - ICON_ROOM,
    );
    draw_lines(p, &lines, LEFT);
}

/// Consumer advisories (R08, R14): the station's title line, then the
/// advisory's scope and the reviewed action, a half line between items.
pub(super) fn consumer(p: &mut Painter, items: &[ConsumerItem], icon: Option<&Icon>) {
    period_icon(p, icon);
    let (lines, _) = flow(
        p.fonts,
        &consumer_blocks(items),
        FIRST,
        TEXT_WIDTH - ICON_ROOM,
    );
    draw_lines(p, &lines, LEFT);
}

/// Text-led brief (R08, R04): source and time in the heading line.
pub(super) fn news(p: &mut Painter, items: &[NewsItem], page: &Page) {
    let (lines, _) = flow(p.fonts, &news_blocks(items, page), FIRST, TEXT_WIDTH);
    draw_lines(p, &lines, LEFT);
}

/// Reviewed guidance as a plain-language text page (R08), with a small
/// period illustration (R14).
pub(super) fn tip(p: &mut Painter, heading: &str, text: &str, icon: Option<&Icon>) {
    period_icon(p, icon);
    let room = TEXT_WIDTH - ICON_ROOM;
    let heading = upper(heading);
    let (head, _) = p.fonts.wrap(&heading, SECONDARY_PX, &[room], 2);
    let mut y = FIRST + 6.0;
    for line in &head {
        p.text(line, LEFT, y, SECONDARY_PX, TITLE_YELLOW);
        y += 58.0;
    }
    let block = [Block {
        heading: String::new(),
        heading_color: CREAM,
        text: text.to_string(),
        text_color: WHITE,
    }];
    let (lines, _) = flow(p.fonts, &block, y + LEADING / 2.0, TEXT_WIDTH);
    draw_lines(p, &lines, LEFT);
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
        assert!(line.ends_with("TIME NOT STATED"), "{line}");
    }
}
