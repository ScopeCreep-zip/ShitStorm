use super::cg::{BODY_BOTTOM, LEADING, upper};
use super::chrome::{BODY_PX, BODY_WIDTH, DOT, HEADING_INK, LEFT, META_PX, RIGHT, TOP};
use crate::canvas::{
    BULLETIN_HI, BULLETIN_LO, CREAM, GOLD, GRAY, INK, Painter, Shape, TITLE_YELLOW, WHITE,
};
use crate::text::Face::Display;
use crate::{BUG_LEFT, PANEL_BOTTOM, PageContext, SAFE_LEFT, SAFE_RIGHT, TICKER_TOP, TITLE_TOP};
use station_contracts::media::FRAME_WIDTH;
use station_contracts::publication::{BulletinItem, CorrectionItem};
use station_contracts::scene::Page;
use station_products::time;

/// Exceptional bulletin (R06, R12): the whole picture above the lower line
/// is a banded red field of upper-case text. At the top, in order: the
/// statement type, the issuer, the audience and the issue time; then the
/// headline, the action, the expiry and the "not an official alert" note.
/// The lower line, clock and captions persist. Original station identity
/// and wording; never an official alert's look or name.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "bulletin line counts are small, clamped non-negative, and stay inside the 1080px frame"
)]
pub(super) fn bulletin(
    p: &mut Painter,
    context: &PageContext,
    page: &Page,
    item: &BulletinItem,
    (page_index, page_count): (usize, usize),
) {
    p.bands(
        0,
        0,
        FRAME_WIDTH.cast_signed(),
        TICKER_TOP,
        BULLETIN_HI,
        BULLETIN_LO,
        54,
    );
    p.set_clip(SAFE_LEFT, TITLE_TOP, SAFE_RIGHT, PANEL_BOTTOM);
    let top_room = (BUG_LEFT - 40) as f32 - LEFT;

    let statement = format!(
        "{} CYBERSECURITY BULLETIN",
        context.identity.name.to_uppercase()
    );
    let issuer = item
        .issuer
        .as_deref()
        .map(crate::text::clean)
        .filter(|i| !i.is_empty())
        .or_else(|| {
            let names: Vec<String> = page
                .credits
                .iter()
                .map(|c| crate::text::clean(c))
                .filter(|c| !c.is_empty())
                .collect();
            (!names.is_empty()).then(|| names.join(", "))
        })
        .map_or_else(
            || "ISSUER NOT STATED".to_string(),
            |i| format!("FROM {}", upper(&i)),
        );
    let audience = item.scope.map_or_else(
        || "AUDIENCE NOT STATED".to_string(),
        |scope| format!("FOR {}", upper(scope.label())),
    );
    let issued = match item.issued_unix.or(page.as_of_unix) {
        Some(unix) => format!("ISSUED {}", upper(&time::stamp(unix))),
        None => "ISSUE TIME NOT STATED".to_string(),
    };
    // Header lines wrap at word boundaries; nothing in them is shortened.
    let mut y = TITLE_TOP as f32 + 52.0;
    for (index, line) in [statement, issuer, audience, issued].iter().enumerate() {
        let room = if index == 0 { top_room } else { BODY_WIDTH };
        let (lines, _) = p.fonts.wrap(Display, line, BODY_PX, &[room], 2);
        for line in &lines {
            p.text(Display, line, LEFT, y, BODY_PX, CREAM);
            y += BULLETIN_PITCH;
        }
    }
    y += BULLETIN_PITCH;

    let bottom = PANEL_BOTTOM as f32 - 10.0;
    // Lines kept after the headline and action for the expiry and the note.
    let tail = 2.0 * BULLETIN_PITCH;
    let room_lines = |y: f32| ((bottom - tail - y) / BULLETIN_PITCH).floor().max(0.0) as usize;
    // The headline takes every line it needs; one that does not fit the
    // screen is recorded as cut and the bulletin is not aired.
    let (headline, _) = p.fonts.wrap(
        Display,
        &upper(&item.headline),
        BODY_PX,
        &[BODY_WIDTH],
        room_lines(y).max(1),
    );
    for line in &headline {
        p.text(Display, line, LEFT, y, BODY_PX, WHITE);
        y += BULLETIN_PITCH;
    }
    if let Some(action) = &item.action {
        let label_end = p.text(Display, "ACTION:", LEFT, y, BODY_PX, TITLE_YELLOW);
        let first = BODY_WIDTH - (label_end - LEFT) - 16.0;
        let (lines, _) = p.fonts.wrap(
            Display,
            &upper(action),
            BODY_PX,
            &[first, BODY_WIDTH],
            room_lines(y).max(1),
        );
        for (index, line) in lines.iter().enumerate() {
            let x = if index == 0 { label_end + 16.0 } else { LEFT };
            p.text(Display, line, x, y, BODY_PX, CREAM);
            y += BULLETIN_PITCH;
        }
    }
    let expires = format!("EXPIRES {}", upper(&time::stamp(item.expires_unix)));
    p.text(Display, &expires, LEFT, y, BODY_PX, CREAM);
    y += BULLETIN_PITCH;
    p.text(
        Display,
        "NOT AN OFFICIAL EMERGENCY ALERT.",
        LEFT,
        y,
        BODY_PX,
        GOLD,
    );
    if page_count > 1 {
        let numbering = format!("PAGE {} OF {page_count}", page_index + 1);
        p.text_right(Display, &numbering, RIGHT, y, META_PX, CREAM);
    }
    p.clear_clip();
}

const BULLETIN_PITCH: f32 = 56.0;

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
    if p.measure(Display, &issued, BODY_PX) <= BODY_WIDTH - 60.0 {
        p.text_flat(
            Display,
            &issued,
            LEFT + 52.0,
            strip_top as f32 + 46.0,
            BODY_PX,
            INK,
        );
    } else {
        p.fonts
            .record
            .push(crate::validate::Issue::Cut { text: issued });
    }

    let mut y = TOP + 112.0;
    p.text(
        Display,
        "EARLIER STATEMENT, WITHDRAWN:",
        LEFT,
        y,
        META_PX,
        HEADING_INK,
    );
    let (lines, _) = p.paragraph(
        Display,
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
    p.text(
        Display,
        "CORRECTED STATEMENT:",
        LEFT,
        y,
        META_PX,
        TITLE_YELLOW,
    );
    let replacement = item
        .replacement
        .as_deref()
        .unwrap_or("No replacement statement has been issued.");
    let room_lines = ((BODY_BOTTOM - (y + 50.0)) / LEADING).floor() as isize + 1;
    if room_lines >= 1 {
        p.paragraph(
            Display,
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
