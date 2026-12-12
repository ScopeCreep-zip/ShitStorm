use super::cg::HEADER;

use crate::canvas::{
    BEVEL_LIGHT, BLACK, CLOCK_FIELD, CREAM, GOLD, GRAY, HEADING_FOOT, HEADING_HI, HEADING_LO,
    LOWER_BLUE, PALE_BLUE, PANEL_HI, PANEL_LO, Painter, Rgb, SIDE_HI, SIDE_LO, TITLE_YELLOW,
    TOP_INDIGO, mix,
};
use crate::geometry::{self, BUG, TITLE_TEXT};
use crate::{FRAME_BYTES, PageContext, SAFE_LEFT, TITLE_TOP, WIDTH};
use station_contracts::scene::{Page, PageBody};
use station_products::time;

// Type roles from `production/layouts.json` (04 "Graphics composition").
pub(super) const TITLE_PX: f32 = geometry::HEADLINE_PX;
/// The forecast area named over the weather products' titles, as R03
/// names its area ("SE Pennsylvania / Extended Forecast").
const AREA: &str = "Cyber";
pub(super) const PRIMARY_PX: f32 = geometry::CONDITION_PX;
pub(super) const SECONDARY_PX: f32 = geometry::SECONDARY_PX;
pub(super) const BODY_PX: f32 = geometry::BODY_PX;
pub(super) const SMALL_PX: f32 = geometry::TICKER_PX;
pub(super) const META_PX: f32 = geometry::METADATA_PX;
/// Page titles in the condensed strike at two times (36 px capitals), one
/// or two lines in the title band at the same size, as R02, R03, R04 and
/// R08 set them.
const HEADING_PX: f32 = geometry::LINE_PX;
/// Baselines below the band's top of a two-line heading (R02, R03) and of
/// a one-line heading centred in the band (R04, R08). The two cells
/// overlap only by blank accent rows.
const HEADING_BASELINES: [f32; 2] = [44.0, 94.0];
const HEADING_SINGLE: f32 = 68.0;

/// Body text area inside the content region.
pub(super) const LEFT: f32 = 128.0;
pub(super) const RIGHT: f32 = 1792.0;
pub(super) const TOP: f32 = 194.0;
pub(super) const BODY_WIDTH: f32 = RIGHT - LEFT;
/// Baselines of the two credit lines in the credits region.
// The credits band's two lines at the 36 px role (the 6x12 strike at three
// times, 27 px over the baseline and 9 under), each cell inside the band
// (y780-862) and clear of the other: readable at 360 lines (docs/08 C12).
const FOOTER_LINE_1: f32 = 809.0;
const FOOTER_LINE_2: f32 = 850.0;
const CREDIT_PX: f32 = SMALL_PX;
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

/// The context line over a page title (R03): the audience of a
/// one-audience conditions page, the forecast area on the other weather
/// products (forecasts, conditions, radar, incidents, trends), none on
/// desk, list and station pages, whose titles stand alone as in R04 and R08.
pub(super) fn heading_context(body: &PageBody) -> Option<&'static str> {
    match body {
        PageBody::Conditions { rows } if rows.len() == 1 => Some(rows[0].scope.label()),
        PageBody::Conditions { .. }
        | PageBody::LocalForecast { .. }
        | PageBody::ExtendedForecast { .. }
        | PageBody::Outages { .. }
        | PageBody::Incidents { .. }
        | PageBody::Trend { .. } => Some(AREA),
        PageBody::History { page } => Some(page.period.label()),
        _ => None,
    }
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
pub(crate) fn chrome(p: &mut Painter, context: &PageContext, area: Option<&str>, title: &str) {
    chrome_until(
        p,
        context,
        area,
        title,
        super::blend::HEADING_ICON_LEFT - 16.0,
    );
}

/// `chrome` with the page title kept left of `title_right`, so a map
/// legend can sit in the heading field (R05).
#[expect(
    clippy::cast_precision_loss,
    reason = "heading and station bug coordinates fit the 1920x1080 frame and headings wrap to two lines"
)]
pub(super) fn chrome_until(
    p: &mut Painter,
    context: &PageContext,
    area: Option<&str>,
    title: &str,
    title_right: f32,
) {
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
    // shadow: the context line over the title when both fit, else the
    // title alone on one line, or wrapped to two as R02's "Current /
    // Conditions". A title that fits neither is recorded as cut.
    let title_left = TITLE_TEXT[0] as f32;
    let room = title_right - title_left;
    let fits = |p: &mut Painter, line: &str| p.measure(line, HEADING_PX) <= room;
    let lines: Vec<String> = match area {
        Some(area) if fits(p, area) && fits(p, title) => vec![area.to_string(), title.to_string()],
        _ if fits(p, title) => vec![title.to_string()],
        _ => p.fonts.wrap(title, HEADING_PX, &[room], 2).0,
    };
    let baselines: &[f32] = if lines.len() == 1 {
        &[HEADING_SINGLE]
    } else {
        &HEADING_BASELINES
    };
    for (line, baseline) in lines.iter().zip(baselines) {
        let y = TITLE_TOP as f32 + baseline;
        p.text(line, title_left, y, HEADING_PX, TITLE_YELLOW);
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
    let note = note.map(crate::pages::cg::upper);
    let names: Vec<String> = page
        .credits
        .iter()
        .map(|c| crate::text::clean(c))
        .filter(|c| !c.is_empty())
        .collect();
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
    let text = FooterText {
        right: &right,
        more,
        note: note.as_deref(),
        prefix: &prefix,
        names: &names,
    };
    // The 36 px role when the whole footer fits it; a longer credit list
    // than the two short credits of 02:159 keeps the 30 px role.
    let px = if text.fits(p, CREDIT_PX) {
        CREDIT_PX
    } else {
        META_PX
    };
    let baselines = [FOOTER_LINE_1, FOOTER_LINE_2];
    let mut right_left = RIGHT;
    if !right.is_empty() {
        right_left = p.text_right(&right, RIGHT, FOOTER_LINE_2, px, PALE_BLUE);
    }
    if let Some(more) = more {
        let gap = if right.is_empty() { 0.0 } else { 36.0 };
        right_left = p.text_right(more, right_left - gap, FOOTER_LINE_2, px, GOLD);
    }
    let rooms = credit_rooms(RIGHT - right_left);
    let (lines, placed) = credit_lines(p, &prefix, &names, &rooms, px);
    if placed < names.len() {
        p.fonts.record.push(crate::validate::Issue::Hidden {
            what: "credits",
            count: names.len() - placed,
        });
    }
    for (index, line) in lines.iter().enumerate() {
        p.text(line, LEFT, baselines[index], px, CREAM);
    }
    if lines.len() < rooms.len()
        && let Some(note) = &note
    {
        let line = rooms.len() - 1;
        p.text_whole(note, LEFT, baselines[line], px, rooms[line], GRAY);
    }
}

/// What the credits band carries, to choose its size before drawing.
struct FooterText<'a> {
    right: &'a str,
    more: Option<&'a str>,
    note: Option<&'a str>,
    prefix: &'a str,
    names: &'a [String],
}

/// Room on each credits line once the right-hand run takes `right_width`.
fn credit_rooms(right_width: f32) -> [f32; 2] {
    let gap = if right_width > 0.0 { 48.0 } else { 0.0 };
    [BODY_WIDTH, BODY_WIDTH - right_width - gap]
}

impl FooterText<'_> {
    /// Whether every credit, the note and the right-hand run fit at `px`.
    fn fits(&self, p: &mut Painter, px: f32) -> bool {
        let mut right_width = if self.right.is_empty() {
            0.0
        } else {
            p.measure(self.right, px)
        };
        if let Some(more) = self.more {
            right_width += p.measure(more, px) + if self.right.is_empty() { 0.0 } else { 36.0 };
        }
        let rooms = credit_rooms(right_width);
        let (lines, placed) = credit_lines(p, self.prefix, self.names, &rooms, px);
        let note_fits = lines.len() == rooms.len()
            || self.note.is_none_or(|note| p.measure(note, px) <= rooms[1]);
        placed == self.names.len() && note_fits
    }
}

/// Whole source names over at most `rooms.len()` lines, and how many were
/// placed. Names are never shortened or summarised as "+N more": the
/// caller records any that do not fit as hidden, so the page fails
/// validation and the compiler gives the items smaller pages with fewer
/// credits each.
fn credit_lines(
    p: &mut Painter,
    prefix: &str,
    names: &[String],
    rooms: &[f32],
    px: f32,
) -> (Vec<String>, usize) {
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
        if p.measure(&format!("{},", compose(&candidate, last)), px) <= rooms[last] {
            rows[last] = candidate;
        } else if rows.len() < rooms.len()
            && !rows[last].is_empty()
            && p.measure(&format!("{name},"), px) <= rooms[rows.len()]
        {
            rows.push(vec![name.clone()]);
        } else {
            break;
        }
        placed += 1;
    }
    let count = rows.len();
    let lines = rows
        .iter()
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
        .collect();
    (lines, placed)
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
pub(super) const SLANT_BOTTOM: f32 = 1392.0;

/// The frame behind every page, drawn once: the indigo top strip, the
/// heading field in hard bands from orange through brown to purple at its
/// foot, with a slant into the indigo clock field, frame sides from purple
/// at the top to orange at the foot, and the lower display line (R03, R08).
/// Every row of the left margin is one flat colour.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "frame row offsets are below 1080 and the slant truncates to a column from 1392 through 1460"
)]
pub(crate) fn background() -> Vec<u8> {
    let mut data = vec![0u8; FRAME_BYTES];
    let band = |top: usize, bottom: usize, row: usize, bands: usize, stops: &[Rgb]| {
        let height = (bottom - top).div_ceil(bands);
        let index = ((row - top) / height).min(bands - 1);
        let t = index as f32 / (bands - 1).max(1) as f32 * (stops.len() - 1) as f32;
        let from = (t.floor() as usize).min(stops.len() - 2);
        mix(stops[from], stops[from + 1], t - from as f32)
    };
    let ldl_top = geometry::LDL_BAND_TOP as usize;
    for (row, line) in data
        .as_chunks_mut::<{ WIDTH * 4 }>()
        .0
        .iter_mut()
        .enumerate()
    {
        let (left, right, split): (Rgb, Rgb, usize) = if row < HEADING_TOP {
            (TOP_INDIGO, TOP_INDIGO, WIDTH)
        } else if row < HEADING_BOTTOM {
            let t = (row - HEADING_TOP) as f32 / (HEADING_BOTTOM - HEADING_TOP) as f32;
            let slant = SLANT_TOP + (SLANT_BOTTOM - SLANT_TOP) * t;
            let heading = [HEADING_HI, HEADING_LO, HEADING_FOOT];
            (
                band(HEADING_TOP, HEADING_BOTTOM, row, 8, &heading),
                CLOCK_FIELD,
                slant as usize,
            )
        } else if row < ldl_top {
            let side = band(HEADING_BOTTOM, ldl_top, row, 14, &[SIDE_HI, SIDE_LO]);
            (side, side, WIDTH)
        } else if row < ldl_top + 3 {
            // The lower display line is full bleed to the foot of the
            // picture, as in R03 and R08, under a light rule; its lines are
            // drawn per frame.
            (BEVEL_LIGHT, BEVEL_LIGHT, WIDTH)
        } else {
            (LOWER_BLUE, LOWER_BLUE, WIDTH)
        };
        for (x, px) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let c = if x < split { left } else { right };
            px.copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
        // A dark rule along the foot of the heading field.
        if row == HEADING_BOTTOM - 2 || row == HEADING_BOTTOM - 1 {
            for px in line.as_chunks_mut::<4>().0 {
                px.copy_from_slice(&[
                    HEADING_FOOT[0] / 2,
                    HEADING_FOOT[1] / 2,
                    HEADING_FOOT[2] / 2,
                    255,
                ]);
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
