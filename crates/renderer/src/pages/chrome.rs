use super::cg::HEADER;
use crate::assets::Icon;

use crate::canvas::{
    BEVEL_DARK, BEVEL_LIGHT, BLACK, CLOCK_FIELD, CREAM, DEEP_BLUE, GOLD, GRAY, HEADING_HI,
    HEADING_LO, LOWER_BLUE, PALE_BLUE, PANEL_HI, PANEL_LO, Painter, Rgb, SIDE_HI, SIDE_LO,
    TITLE_YELLOW, mix,
};
use crate::geometry::{self, BUG, TITLE_TEXT};
use crate::{FRAME_BYTES, PageContext, SAFE_LEFT, TICKER_BOTTOM, TICKER_TOP, TITLE_TOP, WIDTH};
use station_contracts::scene::{Page, PageBody, Scene};
use station_products::time;

// Type roles from `production/layouts.json` (04 "Graphics composition").
pub(super) const TITLE_PX: f32 = geometry::HEADLINE_PX;
pub(super) const PRIMARY_PX: f32 = geometry::CONDITION_PX;
pub(super) const SECONDARY_PX: f32 = geometry::SECONDARY_PX;
pub(super) const BODY_PX: f32 = geometry::BODY_PX;
pub(super) const SMALL_PX: f32 = geometry::TICKER_PX;
pub(super) const META_PX: f32 = geometry::METADATA_PX;
/// Page titles use the 16x32 strike at three times (96 px), the largest
/// lettering on the page as the WeatherSTAR 4000 heading; a title too
/// long for that falls back to the 72 px headline role.
const TITLE_SIZES: [f32; 2] = [96.0, TITLE_PX];

/// Body text area inside the content region.
pub(super) const LEFT: f32 = 128.0;
pub(super) const RIGHT: f32 = 1792.0;
pub(super) const TOP: f32 = 194.0;
pub(super) const BODY_WIDTH: f32 = RIGHT - LEFT;
/// Baselines of the two credit lines in the credits region.
const FOOTER_LINE_1: f32 = 813.0;
const FOOTER_LINE_2: f32 = 849.0;
/// How far body content ends higher while the z80 strip is on screen.
pub(super) const STRIP_RAISE: f32 = 44.0;

pub(super) const HEADING_INK: Rgb = [0xb8, 0xcc, 0xf2];

/// Station bug at the left of the heading field, inside the title band.
pub(crate) const BUG_RIGHT: i32 = BUG[0] + BUG[2];
const BUG_TOP: i32 = BUG[1];
const BUG_BOTTOM: i32 = BUG[1] + BUG[3];

pub(super) const DOT: &str = "  \u{b7}  ";

pub(super) fn thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub(super) fn stamp(unix: Option<i64>) -> String {
    unix.map_or_else(|| "time not stated".to_string(), time::stamp)
}

/// `2 Jan` from a Unix time.
pub(super) fn day_month(unix: i64) -> String {
    let date = time::day_month_year(unix);
    date.rsplit_once(' ')
        .map_or(date.clone(), |(head, _)| head.to_string())
}

pub(super) fn icon_for<'a>(
    context: &PageContext<'a>,
    scene: &Scene,
    page: &Page,
) -> Option<&'a Icon> {
    let id = match &page.body {
        PageBody::SourceStatus { .. } => "mosaic.unknown",
        PageBody::Bulletin { .. } => context.product_icons.get("bulletin")?,
        PageBody::Correction { .. } => context.product_icons.get("correction")?,
        _ => context.product_icons.get(&scene.product_id)?,
    };
    context.icons.get(id)
}

/// Station name split for the two-line bug: at spaces, or at a lower-to-
/// upper case change in a single word ("PacketWeather" -> PACKET / WEATHER).
fn bug_lines(name: &str) -> Vec<String> {
    let name = crate::text::clean(name);
    if let Some((a, b)) = name.split_once(' ') {
        return vec![a.to_uppercase(), b.to_uppercase()];
    }
    let chars: Vec<char> = name.chars().collect();
    for i in 1..chars.len() {
        if chars[i - 1].is_lowercase() && chars[i].is_uppercase() {
            let (a, b) = chars.split_at(i);
            return vec![
                a.iter().collect::<String>().to_uppercase(),
                b.iter().collect::<String>().to_uppercase(),
            ];
        }
    }
    vec![name.to_uppercase()]
}

/// Persistent chrome: station bug, page title in the heading field, the
/// clock field and the lower display line. The background (heading field,
/// sides) is drawn once in `crate::background`.
#[expect(
    clippy::cast_precision_loss,
    reason = "heading and station bug coordinates fit the 1920x1080 frame and headings wrap to two lines"
)]
pub(crate) fn chrome(p: &mut Painter, context: &PageContext, title: &str) {
    chrome_until(p, context, title, (TITLE_TEXT[0] + TITLE_TEXT[2]) as f32);
}

/// `chrome` with the page title kept left of `title_right`, so a map
/// legend can sit in the heading field (R05).
#[expect(
    clippy::cast_precision_loss,
    reason = "heading and station bug coordinates fit the 1920x1080 frame and headings wrap to two lines"
)]
pub(super) fn chrome_until(p: &mut Painter, context: &PageContext, title: &str, title_right: f32) {
    // Station bug: original identity from config/station.json, square
    // corners, raised bevel. Never a broadcaster's logo.
    let (bx, by, bw, bh) = (
        SAFE_LEFT,
        BUG_TOP,
        BUG_RIGHT - SAFE_LEFT,
        BUG_BOTTOM - BUG_TOP,
    );
    p.rect(bx + 6, by + 6, bw - 6, bh - 6, BLACK);
    p.bands(bx, by, bw - 6, bh - 6, PANEL_HI, PANEL_LO, 19);
    p.bevel_raised(bx, by, bw - 6, bh - 6, 4);
    p.rect(bx + 4, by + bh - 18, bw - 14, 6, GOLD);
    let lines = bug_lines(&context.identity.name);
    let room = (bw - 34) as f32;
    let center = (bx + (bw - 6) / 2) as f32;
    // Never below the 30 px metadata minimum; a longer name is recorded as
    // cut rather than shortened.
    let sizes: &[f32] = if lines.len() > 1 {
        &[SMALL_PX, META_PX]
    } else {
        &[SECONDARY_PX, SMALL_PX, META_PX]
    };
    let px = sizes
        .iter()
        .copied()
        .find(|px| lines.iter().all(|l| p.measure(l, *px) <= room))
        .unwrap_or(META_PX);
    let first = if lines.len() > 1 {
        by as f32 + 40.0
    } else {
        by as f32 + 58.0
    };
    for (index, line) in lines.iter().enumerate() {
        if p.measure(line, px) > room {
            p.fonts
                .record
                .push(crate::validate::Issue::Cut { text: line.clone() });
            continue;
        }
        p.text_center(line, center, first + index as f32 * (px + 2.0), px, CREAM);
    }

    // Page title, mixed-case yellow lettering with outline and hard
    // shadow, its cell inside the title band; two lines if long.
    let title_left = TITLE_TEXT[0] as f32;
    let room = title_right - title_left;
    if let Some(px) = p.fit(title, &TITLE_SIZES, room) {
        let (ascent, descent) = p.fonts.vertical(px);
        let slack = (TITLE_TEXT[3] as f32 - ascent - descent).max(0.0) / 2.0;
        let top = TITLE_TEXT[1] as f32 + slack;
        p.text(title, title_left, top + ascent, px, TITLE_YELLOW);
    } else {
        let (lines, _) = p.fonts.wrap(title, SMALL_PX, &[room], 2);
        for (index, line) in lines.iter().enumerate() {
            p.text(
                line,
                title_left,
                TITLE_TOP as f32 + 40.0 + index as f32 * 44.0,
                SMALL_PX,
                TITLE_YELLOW,
            );
        }
    }
}

/// Credits, as-of time, page number and the continued marker, in the two
/// lines of the credits region (z40, `geometry::credit_line`). Source names
/// are never shortened: they wrap to the second line, and any that still do
/// not fit fail validation (`credit_lines`).
pub(super) fn footer(
    p: &mut Painter,
    context: &PageContext,
    page: &Page,
    (page_index, page_count): (usize, usize),
    note: Option<&str>,
    more: Option<&str>,
) {
    if page.credits.is_empty()
        && page.as_of_unix.is_none()
        && page_count < 2
        && note.is_none()
        && more.is_none()
    {
        return;
    }
    let [cx, cy, cw, ch] = geometry::CREDITS;
    p.set_clip(cx, cy, cx + cw, cy + ch);

    let mut right = Vec::new();
    if let Some(as_of) = page.as_of_unix {
        let date = time::day_month_year(as_of);
        right.push(format!(
            "AS OF {} {}",
            time::clock_hm(as_of),
            date.to_uppercase()
        ));
    }
    if page_count > 1 {
        right.push(format!("PAGE {} OF {page_count}", page_index + 1));
    }
    let right = right.join(DOT);
    let right_line = FOOTER_LINE_2;
    let mut right_left = RIGHT;
    if !right.is_empty() {
        right_left = p.text_right(&right, RIGHT, right_line, META_PX, PALE_BLUE);
    }
    if let Some(more) = more {
        let gap = if right.is_empty() { 0.0 } else { 36.0 };
        right_left = p.text_right(more, right_left - gap, right_line, META_PX, GOLD);
    }
    let right_width = if right_left < RIGHT {
        RIGHT - right_left + 48.0
    } else {
        0.0
    };
    let rooms: &[f32] = &[BODY_WIDTH, BODY_WIDTH - right_width];
    let baselines = [FOOTER_LINE_1, FOOTER_LINE_2];
    let note = note.map(crate::pages::cg::upper);

    let names: Vec<String> = page
        .credits
        .iter()
        .map(|c| crate::text::clean(c))
        .filter(|c| !c.is_empty())
        .collect();
    if names.is_empty() {
        if let Some(note) = note {
            let line = rooms.len() - 1;
            p.text_whole(&note, LEFT, baselines[line], META_PX, rooms[line], GRAY);
        }
        return;
    }
    let prefix = match (&page.body, names.len()) {
        (PageBody::Conditions { .. }, _) => {
            format!(
                "{} ASSESSMENT BASED ON: ",
                context.identity.name.to_uppercase()
            )
        }
        (_, 1) => "SOURCE: ".to_string(),
        _ => "SOURCES: ".to_string(),
    };
    let lines = credit_lines(p, &prefix, &names, rooms);
    for (index, line) in lines.iter().enumerate() {
        p.text(line, LEFT, baselines[index], META_PX, CREAM);
    }
    if lines.len() < rooms.len()
        && let Some(note) = note
    {
        let line = rooms.len() - 1;
        p.text_whole(&note, LEFT, baselines[line], META_PX, rooms[line], GRAY);
    }
}

/// Whole source names over at most `rooms.len()` lines. Names are never
/// shortened or summarised as "+N more": any that do not fit are recorded
/// as hidden, so the page fails validation and the compiler gives the items
/// smaller pages with fewer credits each.
fn credit_lines(p: &mut Painter, prefix: &str, names: &[String], rooms: &[f32]) -> Vec<String> {
    let compose = |row: &[String], index: usize| {
        let joined = row.join(", ");
        if index == 0 {
            format!("{prefix}{joined}")
        } else {
            joined
        }
    };
    let mut rows: Vec<Vec<String>> = vec![Vec::new()];
    let mut placed = 0;
    for name in names {
        let last = rows.len() - 1;
        let mut candidate = rows[last].clone();
        candidate.push(name.clone());
        // Room for the comma that follows when more names come.
        if p.measure(&format!("{},", compose(&candidate, last)), META_PX) <= rooms[last] {
            rows[last] = candidate;
        } else if rows.len() < rooms.len()
            && !rows[last].is_empty()
            && p.measure(&format!("{name},"), META_PX) <= rooms[rows.len()]
        {
            rows.push(vec![name.clone()]);
        } else {
            break;
        }
        placed += 1;
    }
    if placed < names.len() {
        p.fonts.record.push(crate::validate::Issue::Hidden {
            what: "credits",
            count: names.len() - placed,
        });
    }
    let count = rows.len();
    rows.iter()
        .enumerate()
        .filter(|(_, r)| !r.is_empty())
        .map(|(i, r)| {
            let text = compose(r, i);
            if i + 1 < count {
                format!("{text},")
            } else {
                text
            }
        })
        .collect()
}

/// Stable column headings above aligned rows, as in R04. A label given a
/// negative x is right-aligned at `-x`.
pub(super) fn column_header(p: &mut Painter, columns: &[(&str, f32)]) {
    for (label, x) in columns {
        if *x < 0.0 {
            p.text_right(label, -*x, HEADER, META_PX, HEADING_INK);
        } else {
            p.text(label, *x, HEADER, META_PX, HEADING_INK);
        }
    }
}

/// Heading field rows of the background, and the slant where it meets the
/// clock field: x at the top and bottom rows.
const HEADING_TOP: usize = 38;
const HEADING_BOTTOM: usize = 166;
const SLANT_TOP: f32 = 1460.0;
const SLANT_BOTTOM: f32 = 1392.0;

/// The frame behind every page, drawn once: deep blue top strip, the
/// orange-to-brown heading field in hard bands with a slant into the blue
/// clock field, orange-brown frame sides, the lower display line and a deep
/// blue foot. Every row of the left margin is one flat colour.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "frame row offsets are below 1080 and the slant truncates to a column from 1392 through 1460"
)]
pub(crate) fn background() -> Vec<u8> {
    let mut data = vec![0u8; FRAME_BYTES];
    let band = |top: usize, bottom: usize, row: usize, bands: usize, a: Rgb, b: Rgb| {
        let height = (bottom - top).div_ceil(bands);
        let index = ((row - top) / height).min(bands - 1);
        mix(a, b, index as f32 / (bands - 1).max(1) as f32)
    };
    for (row, line) in data.chunks_exact_mut(WIDTH * 4).enumerate() {
        let (left, right, split): (Rgb, Rgb, usize) = if row < HEADING_TOP {
            (DEEP_BLUE, DEEP_BLUE, WIDTH)
        } else if row < HEADING_BOTTOM {
            let t = (row - HEADING_TOP) as f32 / (HEADING_BOTTOM - HEADING_TOP) as f32;
            let slant = SLANT_TOP + (SLANT_BOTTOM - SLANT_TOP) * t;
            (
                band(HEADING_TOP, HEADING_BOTTOM, row, 6, HEADING_HI, HEADING_LO),
                band(HEADING_TOP, HEADING_BOTTOM, row, 6, CLOCK_FIELD, DEEP_BLUE),
                slant as usize,
            )
        } else if row < TICKER_TOP as usize {
            let side = band(
                HEADING_BOTTOM,
                TICKER_TOP as usize,
                row,
                14,
                SIDE_HI,
                SIDE_LO,
            );
            (side, side, WIDTH)
        } else if row < TICKER_TOP as usize + 3 {
            // The lower display line is full bleed, with a square bevel;
            // the crawl is drawn per frame.
            (BEVEL_LIGHT, BEVEL_LIGHT, WIDTH)
        } else if row >= TICKER_BOTTOM as usize - 3 && row < TICKER_BOTTOM as usize {
            (BEVEL_DARK, BEVEL_DARK, WIDTH)
        } else if row < TICKER_BOTTOM as usize {
            (LOWER_BLUE, LOWER_BLUE, WIDTH)
        } else {
            (DEEP_BLUE, DEEP_BLUE, WIDTH)
        };
        for (x, px) in line.chunks_exact_mut(4).enumerate() {
            let c = if x < split { left } else { right };
            px.copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
        // A light rule along the foot of the heading field.
        if row == HEADING_BOTTOM - 2 || row == HEADING_BOTTOM - 1 {
            for px in line.chunks_exact_mut(4) {
                px.copy_from_slice(&[HEADING_LO[0] / 2, HEADING_LO[1] / 2, HEADING_LO[2] / 2, 255]);
            }
        }
    }
    data
}

#[cfg(test)]
mod tests {
    use super::{bug_lines, thousands};

    #[test]
    fn numbers_group_by_thousands() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_483), "1,483");
        assert_eq!(thousands(58_210), "58,210");
        assert_eq!(thousands(1_000_000), "1,000,000");
    }

    #[test]
    fn station_name_splits_for_the_bug() {
        assert_eq!(bug_lines("PacketWeather"), ["PACKET", "WEATHER"]);
        assert_eq!(bug_lines("Test Station Nine"), ["TEST", "STATION NINE"]);
        assert_eq!(bug_lines("NET"), ["NET"]);
    }
}
