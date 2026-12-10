use super::cg::{BODY_BOTTOM, LEADING, PERIOD, upper};
use super::chrome::{BODY_PX, BODY_WIDTH, DOT, HEADING_INK, LEFT, META_PX, TOP};
use crate::canvas::{CREAM, GOLD, GRAY, INK, Painter, Shape, TITLE_YELLOW, WHITE};
use crate::{CLOCK_LEFT, PANEL_BOTTOM, PageContext, SAFE_LEFT, SAFE_RIGHT, TITLE_TOP};
use station_contracts::publication::{BulletinItem, CorrectionItem};
use station_contracts::scene::Page;
use station_products::time;

/// Exceptional bulletin (R06, the 4000's red screen): the whole picture
/// above the lower line is a banded red field of a few lines in the period
/// lettering: the station's statement and its audience, the headline and
/// the action, then the expiry and "not an official emergency alert" while
/// lines remain; what does not fit there is the credits band's note, as are
/// the issuer (its credit) and the issue time (its as-of). A headline and
/// action longer than the screen continue on the next page (products
/// `bulletin_pages`), never set smaller; a page given more than it holds
/// records the cut and is refused. The lower line, clock and captions persist. Original
/// station identity and wording; never an official alert's look or name.
#[expect(
    clippy::cast_precision_loss,
    reason = "the clock field's left edge is a pixel column of the 1920 px frame"
)]
pub(super) fn bulletin(
    p: &mut Painter,
    context: &PageContext,
    page: &Page,
    item: &BulletinItem,
    numbering: (usize, usize),
) {
    super::panels(p, &page.body);
    p.set_clip(SAFE_LEFT, TITLE_TOP, SAFE_RIGHT, PANEL_BOTTOM);
    let px = PERIOD.px;
    // The first two lines share the heading band with the clock field.
    let top_room = CLOCK_LEFT as f32 - 8.0 - LEFT;
    let statement = format!("{} CYBER BULLETIN", context.identity.name.to_uppercase());
    let audience = item.scope.map_or_else(
        || "AUDIENCE NOT STATED".to_string(),
        |scope| format!("FOR {}", upper(scope.label())),
    );
    let mut line = 0;
    for (text, color) in [(&statement, WHITE), (&audience, TITLE_YELLOW)] {
        let room = if line < 2 { top_room } else { BODY_WIDTH };
        for row in p.fonts.wrap(text, px, &[room], 2).0 {
            p.text(&row, LEFT, bulletin_line(line), px, color);
            line += 1;
        }
    }
    let lines = LINES;
    // The audience line states the scope the products compiler prefixes to
    // the headline ("Scope: Enterprise."), so it is not drawn twice.
    let headline = item
        .scope
        .and_then(|scope| {
            item.headline
                .strip_prefix(&format!("Scope: {}. ", scope.label()))
        })
        .unwrap_or(&item.headline);
    let (rows, _) = p.fonts.wrap(
        &upper(headline),
        px,
        &[BODY_WIDTH],
        lines.saturating_sub(line).max(1),
    );
    for row in &rows {
        p.text(row, LEFT, bulletin_line(line), px, WHITE);
        line += 1;
    }
    if let Some(action) = &item.action {
        let label_end = p.text("ACTION:", LEFT, bulletin_line(line), px, TITLE_YELLOW);
        // The action continues the label's run after one space (an inline
        // label, not a column).
        let space = p.measure(" ", px);
        let first = BODY_WIDTH - (label_end - LEFT) - space;
        let (rows, _) = p.fonts.wrap(
            &upper(action),
            px,
            &[first, BODY_WIDTH],
            lines.saturating_sub(line).max(1),
        );
        for (index, row) in rows.iter().enumerate() {
            if index == 0 {
                p.text(
                    &format!(" {row}"),
                    label_end,
                    bulletin_line(line),
                    px,
                    CREAM,
                );
            } else {
                p.text(row, LEFT, bulletin_line(line), px, CREAM);
            }
            line += 1;
        }
    }
    let expires = format!("EXPIRES {}", upper(&time::stamp(item.expires_unix)));
    let mut note = Vec::new();
    for (text, color) in [(expires, CREAM), (NOT_OFFICIAL.to_string(), GOLD)] {
        if line < lines && p.fonts.width(&text, px) <= BODY_WIDTH {
            p.text(&text, LEFT, bulletin_line(line), px, color);
            line += 1;
        } else {
            note.push(text);
        }
    }
    let note = (!note.is_empty()).then(|| note.join(". "));
    super::chrome::footer(p, context, page, numbering, note.as_deref(), None);
    p.clear_clip();
}

const NOT_OFFICIAL: &str = "NOT AN OFFICIAL EMERGENCY ALERT.";

/// Period lines on the red field: from the heading band to the panel foot
/// at the period leading.
const LINES: usize = 9;

#[expect(
    clippy::cast_precision_loss,
    reason = "bulletin line indices are below LINES"
)]
fn bulletin_line(index: usize) -> f32 {
    TITLE_TOP as f32 + 60.0 + index as f32 * PERIOD.leading
}

/// Correction text page (R06 text, R11 strip): a cream strip names the
/// correction and its issue time; the withdrawn and corrected statements
/// are labelled in words, in upper-case lettering.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "strip edges stay inside the 1920x1080 frame and line counts are checked positive"
)]
pub(super) fn correction(p: &mut Painter, item: &CorrectionItem) {
    let strip_top = TOP as i32 - 4;
    p.rect(
        LEFT as i32 - 16,
        strip_top,
        BODY_WIDTH as i32 + 32,
        64,
        CREAM,
    );
    p.rect(
        LEFT as i32 - 16,
        strip_top + 60,
        BODY_WIDTH as i32 + 32,
        4,
        GOLD,
    );
    p.shape(
        Shape::Square,
        LEFT + 16.0,
        strip_top as f32 + 32.0,
        16.0,
        INK,
    );
    let issued = format!(
        "CORRECTION{DOT}ISSUED {}",
        upper(&time::stamp(item.issued_unix))
    );
    if p.measure(&issued, BODY_PX) <= BODY_WIDTH - 60.0 {
        p.text_flat(&issued, LEFT + 52.0, strip_top as f32 + 46.0, BODY_PX, INK);
    } else {
        p.fonts
            .record
            .push(crate::validate::Issue::Cut { text: issued });
    }

    let mut y = TOP + 112.0;
    p.text(
        "EARLIER STATEMENT, WITHDRAWN:",
        LEFT,
        y,
        META_PX,
        HEADING_INK,
    );
    let (lines, _) = p.paragraph(
        &upper(&item.withdrawn),
        LEFT,
        y + 50.0,
        BODY_PX,
        LEADING,
        BODY_WIDTH,
        3,
        GRAY,
    );
    y += 50.0 + lines.max(1) as f32 * LEADING + 10.0;
    p.text("CORRECTED STATEMENT:", LEFT, y, META_PX, TITLE_YELLOW);
    let replacement = item
        .replacement
        .as_deref()
        .unwrap_or("No replacement statement has been issued.");
    let room_lines = ((BODY_BOTTOM - (y + 50.0)) / LEADING).floor() as isize + 1;
    if room_lines >= 1 {
        p.paragraph(
            &upper(replacement),
            LEFT,
            y + 50.0,
            BODY_PX,
            LEADING,
            BODY_WIDTH,
            room_lines as usize,
            WHITE,
        );
    }
}
