//! One item to a text page, in the WeatherSTAR 4000's proportions (R08;
//! docs/08 C12 "Page budgets"): a gold kicker line, the item's title as
//! the big lines, then at most `DETAIL_LINES` short lines, all in the
//! period lettering on a column of `MAX_CHARS` characters. The rest of the
//! panel stays empty; the narration says the whole item.

use super::cg::{Line, PERIOD, body_bottom, upper};
use super::chrome::LEFT;
use crate::canvas::{CREAM, Painter, TITLE_YELLOW, WHITE};

/// Characters on a line of period lettering (R08 sets 28 on its 4:3 panel).
pub(crate) const MAX_CHARS: usize = 32;
/// Advance of the condensed strike at three times (15 px cells).
pub(super) const PITCH: f32 = 45.0;
/// The period column: `MAX_CHARS` cells.
#[expect(clippy::cast_precision_loss, reason = "MAX_CHARS is 32, exact in f32")]
pub(super) const COLUMN: f32 = MAX_CHARS as f32 * PITCH;
/// Lines of a page, kicker and title included, when no correction strip
/// raises the footer: as many as the body holds at the period leading.
pub(crate) const MAX_LINES: usize = 7;
/// Short lines under the title.
pub(super) const DETAIL_LINES: usize = 3;

/// A text item as the page shows it.
pub(super) struct Item {
    /// Identifier, source or date, in gold.
    pub kicker: Option<String>,
    /// The item's title: the big lines. A products display form keeps its
    /// own line breaks (`\n`).
    pub title: String,
    /// Sentences under the title. The display form is the leading whole
    /// sentences that fit `DETAIL_LINES` (the first may take every line
    /// the page has left); the rest are spoken only.
    pub detail: Vec<String>,
}

/// Sentences of `text`: split after `.`, `!` or `?` followed by a space,
/// so versions and hosts (`4.2.1`, `example.com`) stay whole, and not
/// after an abbreviation ("U.S.").
pub(super) fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
        if station_contracts::sentence::ends_sentence(word) {
            out.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// Lines the body holds from the period's first baseline down to its foot.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the body holds a handful of lines; checked positive"
)]
fn budget(bottom: f32) -> usize {
    let rows = ((bottom - PERIOD.first) / PERIOD.leading).floor().max(-1.0) as usize + 1;
    rows.min(MAX_LINES)
}

/// Lay the item out within `width` (at most `COLUMN`). A kicker and title
/// longer than the page are wrapped to what fits, which records the cut:
/// the page fails validation and does not air.
fn layout(p: &mut Painter, item: &Item, width: f32) -> Vec<Line> {
    let width = width.min(COLUMN);
    let px = PERIOD.px;
    let mut left = budget(body_bottom(p));
    let mut rows: Vec<(String, crate::canvas::Rgb)> = Vec::new();
    if let Some(kicker) = &item.kicker {
        let (lines, _) = p.fonts.wrap(&upper(kicker), px, &[width], left.min(2));
        left = left.saturating_sub(lines.len());
        rows.extend(lines.into_iter().map(|l| (l, TITLE_YELLOW)));
    }
    let mut title = Vec::new();
    // A continuation page has no title: its kicker and detail only.
    for piece in item.title.split('\n').filter(|p| !p.is_empty()) {
        let room = left.saturating_sub(title.len()).max(1);
        title.extend(p.fonts.wrap(&upper(piece), px, &[width], room).0);
    }
    left = left.saturating_sub(title.len());
    rows.extend(title.into_iter().map(|l| (l, WHITE)));
    let all = usize::MAX / 4;
    let mut detail: Vec<String> = Vec::new();
    for sentence in &item.detail {
        let (lines, _) = p.fonts.wrap(&upper(sentence), px, &[width], all);
        let room = if detail.is_empty() {
            left
        } else {
            DETAIL_LINES.min(left).saturating_sub(detail.len())
        };
        if lines.len() > room {
            break;
        }
        detail.extend(lines);
    }
    // A blank half line sets the detail off from the title.
    let mut lines = Vec::new();
    let mut y = PERIOD.first;
    let title_rows = rows.len();
    for (index, (text, color)) in rows
        .into_iter()
        .chain(detail.into_iter().map(|l| (l, CREAM)))
        .enumerate()
    {
        if index == title_rows && index > 0 {
            y += PERIOD.leading / 4.0;
        }
        lines.push(Line {
            text,
            baseline: y,
            color,
            px,
        });
        y += PERIOD.leading;
    }
    lines
}

/// Draw one item. A page carries one (`pages::capacity`); any more are
/// recorded hidden, so the compiler gives each its own page.
pub(super) fn item_page(p: &mut Painter, item: &Item, width: f32) {
    for line in layout(p, item, width) {
        p.text(&line.text, LEFT, line.baseline, line.px, line.color);
    }
}

#[cfg(test)]
mod tests {
    use super::sentences;

    #[test]
    fn sentences_split_after_stops_but_keep_versions_and_hosts_whole() {
        assert_eq!(
            sentences("Update to 4.2.1 from example.com. Then restart!  Done"),
            ["Update to 4.2.1 from example.com.", "Then restart!", "Done"]
        );
        assert_eq!(
            sentences("Fix it by 12 Dec at U.S. federal agencies. Then restart."),
            [
                "Fix it by 12 Dec at U.S. federal agencies.",
                "Then restart."
            ]
        );
        assert_eq!(sentences(""), Vec::<String>::new());
    }
}
