//! Character-generator lettering for rows and text pages (05 "Art
//! direction"; R01, R04, R06, R08, R09): upper-case narrow lettering with a
//! hard black drop shadow, fixed leading and fixed row pitch.
//!
//! Sizes are the minimums of 04 "Graphics composition": body 42 px, and no
//! text on air below 30 px. A page lays out only what fits at those sizes;
//! whatever does not fit is counted and reported, never squeezed.

use super::chrome::{BODY_PX, LEFT, RIGHT, TOP};
use crate::canvas::{Painter, Rgb};
use crate::text::{Face, Fonts};

/// Line pitch of 42 px body text.
pub(super) const LEADING: f32 = 54.0;
/// Extra space between two blocks of a text page: half a line.
pub(super) const BLOCK_GAP: f32 = LEADING / 2.0;
/// Lowest baseline any body line may use; the footer rule is below it.
pub(super) const BODY_BOTTOM: f32 = 700.0;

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
}

/// Lay whole blocks out from `first` at fixed leading, ending no lower than
/// `BODY_BOTTOM`. Returns the lines and how many blocks they hold. A block
/// is placed whole or not at all, except the first, which is always placed;
/// if it alone is longer than the page, what fits is laid out and the rest
/// is recorded as cut, so the page fails validation and does not air.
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
) -> (Vec<Line>, usize) {
    let mut lines = Vec::new();
    let mut y = first;
    let mut placed = 0;
    for block in blocks {
        if placed > 0 {
            y += BLOCK_GAP;
        }
        // Under a raised footer the lowest lines meet it and the page fails
        // validation, so the compiler gives the blocks smaller pages.
        let room = ((BODY_BOTTOM - y) / LEADING).floor() as isize + 1;
        if room < 1 {
            break;
        }
        let room = room as usize;
        let heading = upper(&block.heading);
        let (head, _) = fonts.wrap(Face::Display, &heading, BODY_PX, &[width], 2);
        let text = upper(&block.text);
        let all = usize::MAX / 4;
        let (body, _) = fonts.wrap(Face::Display, &text, BODY_PX, &[width], all);
        if head.len() + body.len() > room {
            if placed > 0 {
                break;
            }
            // The first block alone is too long: the wrap records the cut.
            let left = room.saturating_sub(head.len()).max(1);
            let (cut, _) = fonts.wrap(Face::Display, &text, BODY_PX, &[width], left);
            push(&mut lines, &head, &mut y, block.heading_color);
            push(&mut lines, &cut, &mut y, block.text_color);
            placed = 1;
            break;
        }
        push(&mut lines, &head, &mut y, block.heading_color);
        push(&mut lines, &body, &mut y, block.text_color);
        placed += 1;
    }
    (lines, placed)
}

fn push(lines: &mut Vec<Line>, texts: &[String], y: &mut f32, color: Rgb) {
    for text in texts {
        lines.push(Line {
            text: text.clone(),
            baseline: *y,
            color,
        });
        *y += LEADING;
    }
}

/// Draw laid-out lines from `x` in the character-generator face.
pub(super) fn draw_lines(p: &mut Painter, lines: &[Line], x: f32) {
    for line in lines {
        p.text(
            Face::Display,
            &line.text,
            x,
            line.baseline,
            BODY_PX,
            line.color,
        );
    }
}

/// A label and its value on one row, the value right-aligned at `right`
/// (the R02 measurement column). The value steps down to 36 px only if it
/// cannot fit at body size; one that fits neither is recorded as cut.
pub(super) fn measure_row(
    p: &mut Painter,
    label: &str,
    value: &str,
    (left, right): (f32, f32),
    baseline: f32,
    (label_color, value_color): (Rgb, Rgb),
) -> f32 {
    let label = upper(label);
    let end = p.text(Face::Display, &label, left, baseline, BODY_PX, label_color);
    let room = right - end - 24.0;
    let px = p
        .fit(Face::Display, value, &[BODY_PX, 36.0], room)
        .unwrap_or(36.0);
    if p.measure(Face::Display, value, px) > room {
        p.fonts.record.push(crate::validate::Issue::Cut {
            text: value.to_string(),
        });
        return right;
    }
    p.text_right(Face::Display, value, right, baseline, px, value_color)
}

/// The full text-page width.
pub(super) const TEXT_WIDTH: f32 = RIGHT - LEFT;

#[cfg(test)]
mod tests {
    use super::upper;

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
}
