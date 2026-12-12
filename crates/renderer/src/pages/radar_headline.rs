//! The radar's headline row above the map (docs/08 "Radar headline row"):
//! the calm, measured or unknown statement in rows of its own, never over
//! land.

use super::chrome::BODY_PX;
use super::radar_map::MAP_RECT;
use crate::canvas::{Painter, TITLE_YELLOW};

/// The headline's row above the map: the statement is never drawn over
/// land (04 "Graphics composition": no text over graphics), as the band
/// of reports has its own rows below.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "at most two rows of whole-pixel leading"
)]
pub(super) fn headline_height(rows: usize) -> i32 {
    if rows == 0 {
        0
    } else {
        HEADLINE_TOP + (rows as f32 * super::cg::LEADING) as i32
    }
}

/// Space above the headline's first row.
const HEADLINE_TOP: i32 = 14;
/// Baseline of the headline's first row below the panel top.
const HEADLINE_BASELINE: i32 = 52;
/// Rows a headline may take.
const HEADLINE_ROWS: usize = 2;

/// The smaller size a headline may take to stay on one row: a second
/// row would take a fifth of the map's height; 36 px is above the 30 px
/// floor of 04 "Graphics composition".
const HEADLINE_SMALL_PX: f32 = 36.0;

/// The headline's size and rows across the panel: one row at body size,
/// else one row at the smaller size, else two rows at body size.
#[expect(
    clippy::cast_precision_loss,
    reason = "frame coordinates below 1920 are exact in f32"
)]
fn headline_form(p: &mut Painter, text: &str) -> (f32, usize) {
    let [_, _, mw, _] = MAP_RECT;
    let width = (mw - 48) as f32;
    for px in [BODY_PX, HEADLINE_SMALL_PX] {
        if p.measure(text, px) <= width {
            return (px, 1);
        }
    }
    let rows = p.fonts.wrap(text, BODY_PX, &[width], HEADLINE_ROWS).0.len();
    (BODY_PX, rows.clamp(1, HEADLINE_ROWS))
}

/// Rows `text` takes as a headline.
pub(super) fn headline_rows(p: &mut Painter, text: &str) -> usize {
    headline_form(p, text).1
}

/// The headline in its row above the map.
#[expect(
    clippy::cast_precision_loss,
    reason = "frame coordinates below 1920 are exact in f32"
)]
pub(super) fn headline(p: &mut Painter, text: &str) {
    let [mx, my, mw, _] = MAP_RECT;
    let (px, rows) = headline_form(p, text);
    p.paragraph(
        text,
        (mx + 24) as f32,
        (my + HEADLINE_BASELINE) as f32,
        px,
        super::cg::LEADING,
        (mw - 48) as f32,
        rows,
        TITLE_YELLOW,
    );
}
