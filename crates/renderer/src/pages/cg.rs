//! Character-generator lettering for rows and text pages (05 "Art
//! direction"; R01, R04, R06, R08, R09): upper-case narrow lettering with a
//! hard black drop shadow, fixed leading and fixed row pitch.
//!
//! Sizes are the minimums of 04 "Graphics composition": body 42 px, and no
//! text on air below 30 px. A page lays out only what fits at those sizes;
//! whatever does not fit is counted and reported, never squeezed.

use super::chrome::{BODY_PX, LEFT, RIGHT, TOP};
use crate::canvas::{CREAM, Painter, Rgb, WHITE};
use crate::text::Fonts;

/// Line pitch of 42 px body text.
pub(super) const LEADING: f32 = 54.0;

/// The lettering of a text page: size, fixed leading and first baseline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Lettering {
    pub px: f32,
    pub leading: f32,
    pub first: f32,
}

/// R08 proportions: the condensed strike at three times (54 px capitals,
/// 45 px pitch), its 78 px cell less the 2 px collision tolerance as the
/// leading, so seven rows fill the body (`item::MAX_LINES`).
pub(super) const PERIOD: Lettering = Lettering {
    px: crate::geometry::TEXT_PX,
    leading: 76.0,
    first: TOP + 62.0,
};
/// The 04 body role, for the strategic outlook and recap blocks.
pub(super) const BODY: Lettering = Lettering {
    px: BODY_PX,
    leading: LEADING,
    first: TOP + 50.0,
};
/// Lowest baseline any body line may use: the body region ends at y768 and
/// the credits have their own region below it.
pub(super) const BODY_BOTTOM: f32 = 748.0;

/// The lowest body baseline on this page, above a raised footer.
pub(super) fn body_bottom(p: &Painter) -> f32 {
    BODY_BOTTOM - p.raise
}
/// Column headings of aligned tables (R04).
pub(super) const HEADER: f32 = TOP + 34.0;
/// First row baseline and row pitch of an aligned table.
pub(super) const ROW_FIRST: f32 = TOP + 100.0;
pub(super) const ROW_PITCH: f32 = 68.0;
/// Rows of an aligned table that fit between the heading and the footer at
/// body size.
pub(super) const TABLE_ROWS: usize = 6;

/// The baseline of table row `index`.
#[expect(
    clippy::cast_precision_loss,
    reason = "row indices are below TABLE_ROWS"
)]
pub(super) fn row(index: usize) -> f32 {
    ROW_FIRST + index as f32 * ROW_PITCH
}

/// The baseline of period-lettering line `index` on a page with no column
/// headings (R08).
#[expect(
    clippy::cast_precision_loss,
    reason = "line indices are below item::MAX_LINES"
)]
pub(super) fn period_line(index: usize) -> f32 {
    PERIOD.first + index as f32 * PERIOD.leading
}

/// Period-lettering lines this page holds above its foot, raised or not.
pub(super) fn period_lines(p: &Painter) -> usize {
    (0..=super::item::MAX_LINES)
        .take_while(|&i| period_line(i) <= body_bottom(p))
        .count()
}

/// A label in cream and its value right-aligned in white on one period
/// line. A pair that cannot share the line is cut and the page refused.
/// Returns the label's right end and the value's left edge.
pub(super) fn period_pair(
    p: &mut Painter,
    label: &str,
    value: &str,
    baseline: f32,
) -> Option<(f32, f32)> {
    let px = PERIOD.px;
    let label = upper(label);
    if !p.fits_whole(&format!("{label} {value}"), px, RIGHT - LEFT) {
        return None;
    }
    let end = p.text(&label, LEFT, baseline, px, CREAM);
    Some((end, p.text_right(value, RIGHT, baseline, px, WHITE)))
}

/// Large tables (R04 "Latest Observations": table text as large as R08's
/// text): rows in the period lettering at its leading, at most
/// `TABLE_ROWS` rows, cells of at most `CELL_CHARS` characters a line.
/// A long value wraps onto the next row; one longer than its rows is cut
/// and the page refused, never set smaller (docs/08 C12 "Page budgets").
pub(super) const CELL_CHARS: usize = 16;
/// A cell's width: `CELL_CHARS` cells of the period strike.
#[expect(clippy::cast_precision_loss, reason = "CELL_CHARS is 16, exact in f32")]
pub(super) const CELL: f32 = CELL_CHARS as f32 * super::item::PITCH;
/// First baseline of a large table, under its column headings.
pub(super) const BIG_FIRST: f32 = TOP + 104.0;

/// The baseline of large-table row `index`.
#[expect(
    clippy::cast_precision_loss,
    reason = "row indices are below TABLE_ROWS"
)]
pub(super) fn big_row(index: usize) -> f32 {
    BIG_FIRST + index as f32 * PERIOD.leading
}

/// `text` upper-cased and wrapped to a cell of `width` in at most
/// `max_lines` rows; text left over is recorded as cut.
pub(super) fn cell(fonts: &mut Fonts, text: &str, width: f32, max_lines: usize) -> Vec<String> {
    fonts.wrap(&upper(text), PERIOD.px, &[width], max_lines).0
}

/// Rows `text` needs in a cell of `width`, uncut.
pub(super) fn cell_rows(fonts: &mut Fonts, text: &str, width: f32) -> usize {
    fonts
        .wrap(&upper(text), PERIOD.px, &[width], usize::MAX / 4)
        .0
        .len()
        .max(1)
}

/// Upper-case a display label or prose for the character generator.
/// Tokens that may be case-sensitive identifiers are kept exactly as
/// published: anything with a digit or with `.`, `_`, `/`, `@`, `:`, `+`,
/// `#`, `~`, `=`, `\` or a backtick inside (versions, package paths, CVE and
/// GHSA ids, hosts), and mixed-case words with an inner capital (`macOS`,
/// `OpenSSL`). Ordinary words, and names written with one leading capital,
/// change case only.
pub fn upper(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (index, token) in text.split(' ').enumerate() {
        if index > 0 {
            out.push(' ');
        }
        if keeps_case(token) {
            out.push_str(token);
        } else {
            out.extend(token.chars().flat_map(char::to_uppercase));
        }
    }
    out
}

/// The one date form of every page (docs/08 "One date form"): "10 DEC",
/// with the year ("10 MAR 2025") only for a date more than half a year
/// from `today_unix`, which day and month alone leave ambiguous. A month of
/// chart days across New Year, or a deadline early next year, reads
/// without one.
pub(super) fn date_of(unix: i64, today_unix: i64) -> String {
    const HALF_YEAR: i64 = 183 * 86_400;
    let full = station_products::time::day_month_year(unix).to_uppercase();
    if unix.abs_diff(today_unix) <= HALF_YEAR.unsigned_abs() {
        full.rsplit_once(' ')
            .map_or(full.clone(), |(head, _)| head.to_string())
    } else {
        full
    }
}

/// An ISO date (`2026-12-10`) in the one date form; `None` for anything
/// else, which callers show as published.
pub(super) fn date(iso: &str, today_unix: i64) -> Option<String> {
    station_products::time::iso_day(iso).map(|day| date_of(day * 86_400, today_unix))
}

fn keeps_case(token: &str) -> bool {
    if token.contains('`') {
        return true;
    }
    let core = token.trim_matches(|c: char| !c.is_alphanumeric());
    let marked = core.chars().any(|c| {
        c.is_ascii_digit()
            || matches!(
                c,
                '.' | '_' | '/' | '@' | ':' | '+' | '#' | '~' | '=' | '\\'
            )
    });
    let inner_capital = core.chars().skip(1).any(char::is_uppercase);
    let lower = core.chars().any(char::is_lowercase);
    marked || (inner_capital && lower)
}

/// One block of a text page: a heading line, then a paragraph.
pub(super) struct Block {
    pub heading: String,
    pub heading_color: Rgb,
    pub text: String,
    pub text_color: Rgb,
}

pub(super) struct Line {
    pub text: String,
    pub baseline: f32,
    pub color: Rgb,
    pub px: f32,
}

/// Lay whole blocks out from `first` at fixed leading, ending no lower than
/// `BODY_BOTTOM`. Returns the lines, how many blocks they hold, and whether
/// the first block was placed whole. A block is placed whole or not at all,
/// except the first, which is always placed; if it alone is longer than the
/// page, what fits is laid out and the rest is recorded as cut, so the page
/// fails validation and does not air.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "line counts are small numbers derived from the 1080px frame and checked positive"
)]
pub(super) fn flow(
    fonts: &mut Fonts,
    blocks: &[Block],
    first: f32,
    width: f32,
    lettering: Lettering,
) -> (Vec<Line>, usize, bool) {
    let Lettering { px, leading, .. } = lettering;
    let mut lines = Vec::new();
    let mut y = first;
    let mut placed = 0;
    for block in blocks {
        if placed > 0 {
            y += leading / 2.0;
        }
        // Under a raised footer the lowest lines meet it and the page fails
        // validation, so the compiler gives the blocks smaller pages.
        let room = ((BODY_BOTTOM - y) / leading).floor() as isize + 1;
        if room < 1 {
            break;
        }
        let room = room as usize;
        let heading = upper(&block.heading);
        let (head, head_cut) = fonts.wrap(&heading, px, &[width], 2);
        let text = upper(&block.text);
        let all = usize::MAX / 4;
        let (body, _) = fonts.wrap(&text, px, &[width], all);
        if head.len() + body.len() > room {
            if placed > 0 {
                break;
            }
            // The first block alone is too long: the wrap records the cut.
            let left = room.saturating_sub(head.len()).max(1);
            let (cut, _) = fonts.wrap(&text, px, &[width], left);
            push(&mut lines, &head, &mut y, block.heading_color, lettering);
            push(&mut lines, &cut, &mut y, block.text_color, lettering);
            return (lines, 1, false);
        }
        push(&mut lines, &head, &mut y, block.heading_color, lettering);
        push(&mut lines, &body, &mut y, block.text_color, lettering);
        if placed == 0 && head_cut {
            return (lines, 1, false);
        }
        placed += 1;
    }
    (lines, placed, true)
}

fn push(lines: &mut Vec<Line>, texts: &[String], y: &mut f32, color: Rgb, lettering: Lettering) {
    for text in texts {
        lines.push(Line {
            text: text.clone(),
            baseline: *y,
            color,
            px: lettering.px,
        });
        *y += lettering.leading;
    }
}

/// Draw laid-out lines from `x` in the character-generator face.
pub(super) fn draw_lines(p: &mut Painter, lines: &[Line], x: f32) {
    for line in lines {
        p.text(&line.text, x, line.baseline, line.px, line.color);
    }
}

#[cfg(test)]
mod tests {
    use super::{date, date_of, upper};

    #[test]
    fn upper_case_leaves_identifiers_versions_and_packages_unchanged() {
        assert_eq!(
            upper("Update lodash@4.17.21 and golang.org/x/net to v0.33.0 now"),
            "UPDATE lodash@4.17.21 AND golang.org/x/net TO v0.33.0 NOW"
        );
        assert_eq!(
            upper("Fix for CVE-2099-1234 and GHSA-abcd-12ef-xy34 in macOS 14.2.1"),
            "FIX FOR CVE-2099-1234 AND GHSA-abcd-12ef-xy34 IN macOS 14.2.1"
        );
        assert_eq!(
            upper("Example Corp OpenSSL build `libfoo` (x86_64), version 4.2.1."),
            "EXAMPLE CORP OpenSSL BUILD `libfoo` (x86_64), VERSION 4.2.1."
        );
        assert_eq!(upper("No new reports"), "NO NEW REPORTS");
        assert_eq!(upper(""), "");
    }

    #[test]
    fn a_date_reads_day_and_month_with_the_year_only_when_it_is_far() {
        // 10 December 2026, 19:40 UTC.
        let today = 1_796_931_600;
        assert_eq!(date("2026-12-13", today).as_deref(), Some("13 DEC"));
        assert_eq!(date("2027-01-02", today).as_deref(), Some("2 JAN"));
        assert_eq!(date("2026-07-01", today).as_deref(), Some("1 JUL"));
        assert_eq!(date("2025-03-01", today).as_deref(), Some("1 MAR 2025"));
        assert_eq!(date("2027-07-02", today).as_deref(), Some("2 JUL 2027"));
        assert_eq!(date("13/12/2026", today), None);
        assert_eq!(date_of(today, today), "10 DEC");
    }
}
