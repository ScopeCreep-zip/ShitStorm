use super::cg::{body_bottom, upper};
use super::chrome::{
    BODY_WIDTH, LEFT, PRIMARY_PX, RIGHT, SECONDARY_PX, SMALL_PX, TITLE_PX, TOP, column_header,
};
use crate::canvas::{
    BEVEL_DARK, CREAM, HEADING_HI, HEADING_LO, PALE_BLUE, Painter, TITLE_YELLOW, WHITE,
};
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
    // The title is centred on the band, as R10's wordmark; with the art at
    // the band's left it keeps the art's width clear on both sides.
    let mut room = BODY_WIDTH;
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
        room -= 2.0 * used;
    }
    let px = p
        .fit(
            title,
            &[128.0, 112.0, 96.0, 84.0, TITLE_PX, PRIMARY_PX],
            room,
        )
        .unwrap_or(SECONDARY_PX);
    p.fits_whole(title, px, room);
    p.text_center(
        title,
        center,
        band_top as f32 + band_h as f32 / 2.0 + px * 0.36,
        px,
        TITLE_YELLOW,
    );
    let (lines, _) = p
        .fonts
        .wrap(tagline, SECONDARY_PX, &[BODY_WIDTH - 120.0], 2);
    for (index, line) in lines.iter().enumerate() {
        p.text_center(
            line,
            center,
            band_top as f32 + band_h as f32 + 84.0 + index as f32 * 56.0,
            SECONDARY_PX,
            CREAM,
        );
    }
    if title != context.identity.name {
        let name = context.identity.name.clone();
        if p.fits_whole(&name, SMALL_PX, BODY_WIDTH) {
            let y = body_bottom(p);
            p.text_center(&name, center, y, SMALL_PX, PALE_BLUE);
        }
    }
}

/// Programme schedule (R11 up-next line, R10 station slate): each row's
/// start time on the on-air clock, then the short programme title in
/// upper-case lettering (05: "short programme title and scheduled time").
/// The station fills each start from its timeline and redraws the page
/// when the timeline changes (docs/08 "Up next times"); a row without one
/// shows no time. Every row is written at the offset in force at the
/// first timed row, so the header's zone is true for the whole list.
pub(super) fn up_next(p: &mut Painter, entries: &[UpNextEntry], zone: &time::Zone) {
    // R04 at R08's size: an eight-character time column, then the title.
    let px = super::cg::PERIOD.px;
    let title_x = LEFT + 8.0 * super::item::PITCH + 48.0;
    let first = entries.iter().find_map(|e| e.starts_unix);
    let (offset, header) = first.map_or((0, "STARTS".to_string()), |unix| {
        let (local, abbreviation) = zone.local(unix);
        (local - unix, format!("STARTS ({abbreviation})"))
    });
    column_header(p, &[(header.as_str(), LEFT), ("PROGRAMME", title_x)]);
    for (index, entry) in entries.iter().enumerate() {
        let base = super::cg::big_row(index);
        if let Some(unix) = entry.starts_unix {
            p.text(
                &time::clock_hms(unix + offset),
                LEFT,
                base,
                px,
                TITLE_YELLOW,
            );
        }
        p.text_whole(
            &upper(&entry.title),
            title_x,
            base,
            px,
            RIGHT - title_x,
            WHITE,
        );
    }
}
