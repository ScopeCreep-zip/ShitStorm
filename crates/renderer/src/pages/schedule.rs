use super::cg::{ROW_FIRST, body_bottom, upper};
use super::chrome::{
    BODY_PX, BODY_WIDTH, LEFT, PRIMARY_PX, RIGHT, SECONDARY_PX, SMALL_PX, TITLE_PX, TOP,
    column_header,
};
use crate::canvas::{
    BEVEL_DARK, CREAM, HEADING_HI, HEADING_LO, PALE_BLUE, Painter, TITLE_YELLOW, WHITE,
};
use crate::text::Face::Display;
use crate::{PageContext, SAFE_LEFT, SAFE_RIGHT, WIDTH};
use station_contracts::scene::{Scene, UpNextEntry};
use station_products::time;

/// Station ident (R10 short branded introduction, R02 title field): the
/// original wordmark on a heading-field band.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    reason = "the ident fits the 1920x1080 frame, with sprites at most 256px per side at scale seven and a two-line tagline"
)]
pub(super) fn ident(
    p: &mut Painter,
    context: &PageContext,
    scene: &Scene,
    title: &str,
    tagline: &str,
) {
    let center = WIDTH as f32 / 2.0;
    let (band_top, band_h) = (TOP as i32 + 160, 200);
    p.bands(
        SAFE_LEFT + 8,
        band_top,
        SAFE_RIGHT - SAFE_LEFT - 16,
        band_h,
        HEADING_HI,
        HEADING_LO,
        25,
    );
    p.rect(
        SAFE_LEFT + 8,
        band_top,
        SAFE_RIGHT - SAFE_LEFT - 16,
        3,
        TITLE_YELLOW,
    );
    p.rect(
        SAFE_LEFT + 8,
        band_top + band_h - 3,
        SAFE_RIGHT - SAFE_LEFT - 16,
        3,
        BEVEL_DARK,
    );
    let icon = context
        .product_icons
        .get(&scene.product_id)
        .and_then(|id| context.icons.get(id));
    let mut room = BODY_WIDTH;
    let mut name_center = center;
    if let Some(icon) = icon {
        let scale = 7;
        let height = (icon.height * scale) as i32;
        p.icon(
            icon,
            LEFT as i32 + 20,
            band_top + (band_h - height) / 2,
            scale,
        );
        let used = (icon.width * scale) as f32 + 60.0;
        room -= used;
        name_center = center + used / 2.0;
    }
    let px = p
        .fit(
            Display,
            title,
            &[128.0, 112.0, 96.0, 84.0, TITLE_PX, PRIMARY_PX],
            room,
        )
        .unwrap_or(SECONDARY_PX);
    p.fits_whole(Display, title, px, room);
    p.text_center(
        Display,
        title,
        name_center,
        band_top as f32 + band_h as f32 / 2.0 + px * 0.36,
        px,
        TITLE_YELLOW,
    );
    let (lines, _) = p
        .fonts
        .wrap(Display, tagline, SECONDARY_PX, &[BODY_WIDTH - 120.0], 2);
    for (index, line) in lines.iter().enumerate() {
        p.text_center(
            Display,
            line,
            center,
            band_top as f32 + band_h as f32 + 84.0 + index as f32 * 56.0,
            SECONDARY_PX,
            CREAM,
        );
    }
    if title != context.identity.name {
        let name = context.identity.name.clone();
        if p.fits_whole(Display, &name, SMALL_PX, BODY_WIDTH) {
            let y = body_bottom(p);
            p.text_center(Display, &name, center, y, SMALL_PX, PALE_BLUE);
        }
    }
}

/// Programme schedule (R11 up-next line, R10 station slate): short
/// programme titles with their scheduled times, in upper-case lettering.
pub(super) fn up_next(p: &mut Painter, entries: &[UpNextEntry], page_start_unix: i64) {
    const TITLE_X: f32 = 400.0;
    column_header(
        p,
        &[
            ("STARTS (UTC)", LEFT),
            ("PROGRAMME", TITLE_X),
            ("STARTS IN", -RIGHT),
        ],
    );
    for (index, entry) in (0u8..).zip(entries) {
        let base = ROW_FIRST + 10.0 + f32::from(index) * 84.0;
        let starts = page_start_unix.saturating_add(i64::from(entry.starts_in_seconds));
        p.text(
            Display,
            &time::clock_hms(starts),
            LEFT,
            base,
            SECONDARY_PX,
            TITLE_YELLOW,
        );
        let wait = format!(
            "{}:{:02}",
            entry.starts_in_seconds / 60,
            entry.starts_in_seconds % 60
        );
        let wait_left = p.text_right(Display, &wait, RIGHT, base, BODY_PX, PALE_BLUE);
        p.text_whole(
            Display,
            &upper(&entry.title),
            TITLE_X,
            base,
            SECONDARY_PX,
            wait_left - TITLE_X - 40.0,
            WHITE,
        );
    }
}
