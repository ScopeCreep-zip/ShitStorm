use super::cg::upper;
use super::chrome::{
    BODY_PX, BODY_WIDTH, HEADING_INK, LEFT, META_PX, RIGHT, SECONDARY_PX, SMALL_PX, TOP,
    column_header, thousands,
};
use crate::canvas::{
    BEVEL_DARK, BEVEL_LIGHT, BLACK, CREAM, GRAY, HEADING_HI, PALE_BLUE, PANEL_FRAME, PANEL_LO,
    Painter, TITLE_YELLOW, WHITE,
};
use crate::text::Face::Display;
use station_contracts::publication::{KevDay, KevTrend, MediaItem};
use station_products::time;

/// Labelled horizontal bars (R04 rows adapted to bars, R03 repetition).
/// Returns the footer note naming the measurement window.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "five rows fit the 1920x1080 frame, bars round within their 1652px track, and u64 counts use the existing f64 share precision"
)]
pub(super) fn media(p: &mut Painter, items: &[MediaItem]) -> String {
    column_header(
        p,
        &[
            ("TOPIC", LEFT),
            (
                "SHARE OF INDEXED ARTICLES (%), BARS SCALED TO THE LARGEST",
                -RIGHT,
            ),
        ],
    );
    let share = |item: &MediaItem| {
        if item.total == 0 {
            0.0
        } else {
            (item.matched as f64 / item.total as f64).clamp(0.0, 1.0)
        }
    };
    let largest = items.iter().take(5).map(share).fold(0.0f64, f64::max);
    for (index, item) in items.iter().take(5).enumerate() {
        let top = TOP + 44.0 + index as f32 * 94.0;
        let figure = if item.total == 0 {
            "NO ARTICLES INDEXED".to_string()
        } else {
            format!(
                "{:.2}%  ({} OF {})",
                share(item) * 100.0,
                thousands(item.matched),
                thousands(item.total),
            )
        };
        let figure_left = p.text_right(Display, &figure, RIGHT, top + 36.0, SMALL_PX, CREAM);
        p.text_whole(
            Display,
            &upper(&item.label),
            LEFT,
            top + 36.0,
            BODY_PX,
            figure_left - LEFT - 32.0,
            WHITE,
        );
        // Recessed track; the bar is scaled to the largest share on the
        // page and stepped in whole blocks. The figure is exact.
        let (track_x, track_y, track_w, track_h) =
            (LEFT as i32, top as i32 + 50, BODY_WIDTH as i32, 28);
        p.rect(track_x, track_y, track_w, track_h, PANEL_LO);
        p.rect(track_x, track_y, track_w, 3, BEVEL_DARK);
        p.rect(track_x, track_y, 3, track_h, BEVEL_DARK);
        p.rect(track_x, track_y + track_h - 2, track_w, 2, BEVEL_LIGHT);
        if largest > 0.0 && item.total > 0 {
            let full = track_w - 12;
            let width = (f64::from(full) * share(item) / largest).round() as i32;
            stepped_bar(p, track_x + 6, track_y + 6, width, track_h - 12);
        }
    }
    let start = items.iter().take(5).map(|i| i.window_start_unix).min();
    let end = items.iter().take(5).map(|i| i.window_end_unix).max();
    match (start, end) {
        (Some(start), Some(end)) => {
            format!("Window {} to {}.", time::stamp(start), time::stamp(end))
        }
        _ => "No measurement window.".to_string(),
    }
}

/// A horizontal bar built from whole blocks with gaps, with a hard shadow.
fn stepped_bar(p: &mut Painter, x: i32, y: i32, width: i32, height: i32) {
    const BLOCK: i32 = 22;
    const GAP: i32 = 4;
    let mut at = 0;
    while at < width {
        let w = BLOCK.min(width - at);
        p.rect(x + at + 3, y + 3, w, height, BLACK);
        p.bands(
            x + at,
            y,
            w,
            height,
            TITLE_YELLOW,
            HEADING_HI,
            (height / 3).max(1),
        );
        at += BLOCK + GAP;
    }
}

/// The chart's calendar: every UTC day of the last 14 up to the newest
/// listed day, with its count when the publication has a complete one.
/// A day missing from the list, or listed incomplete, has no count. Month
/// and day label the slot; the year is in the footer's as-of line.
fn calendar(trend: &KevTrend) -> Vec<(String, Option<u32>)> {
    let dated: Vec<(i64, &KevDay)> = trend
        .days
        .iter()
        .filter_map(|d| time::iso_day(&d.date).map(|day| (day, d)))
        .collect();
    let Some(last) = dated.iter().map(|d| d.0).max() else {
        return Vec::new();
    };
    let first = dated
        .iter()
        .map(|d| d.0)
        .min()
        .unwrap_or(last)
        .max(last - 13);
    (first..=last)
        .map(|day| {
            let count = dated
                .iter()
                .find(|(d, k)| *d == day && k.complete)
                .map(|(_, k)| k.additions);
            (time::iso_date(day * 86_400), count)
        })
        .collect()
}

/// Stepped vertical bars with an axis, units, dates and source (R03
/// columns adapted, R04 labels).
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "at most 14 slots fit the chart, and u32 counts are scaled into a 286px plot with rounded bar heights"
)]
pub(super) fn trend_chart(p: &mut Painter, trend: &KevTrend) {
    p.text(
        Display,
        "KNOWN EXPLOITED CATALOG: ADDITIONS PER UTC DAY",
        LEFT,
        TOP + 34.0,
        SMALL_PX,
        CREAM,
    );
    let days = calendar(trend);
    let axis_left = LEFT + 90.0;
    let width = RIGHT - axis_left;
    // Under a raised footer the chart and summary move up together.
    let lift = p.raise;
    let (chart_top, chart_bottom) = (TOP + 90.0, TOP + 356.0 - lift);
    let peak = days.iter().filter_map(|d| d.1).max().unwrap_or(0).max(1);
    // Value axis: zero, half and peak, with faint rules.
    for (tick, value) in [(0u8, 0u64), (1, u64::from(peak) / 2), (2, u64::from(peak))] {
        let fraction = f32::from(tick) / 2.0;
        let y = chart_bottom - (chart_bottom - chart_top) * fraction;
        if tick > 0 && (tick < 2 || peak > 1) {
            p.rect(axis_left as i32, y as i32, width as i32, 1, PANEL_FRAME);
        }
        if tick == 0 || (tick == 1 && peak >= 4) || tick == 2 {
            p.text_right(
                Display,
                &thousands(value),
                axis_left - 16.0,
                y + 10.0,
                META_PX,
                GRAY,
            );
        }
    }
    p.rect(
        axis_left as i32,
        chart_bottom as i32,
        width as i32,
        3,
        PALE_BLUE,
    );
    p.rect(
        axis_left as i32 - 3,
        chart_top as i32 - 8,
        3,
        (chart_bottom - chart_top) as i32 + 11,
        PALE_BLUE,
    );
    if days.is_empty() {
        p.text(
            Display,
            "NO COMPLETED DAYS IN THIS WINDOW.",
            axis_left + 40.0,
            TOP + 250.0,
            BODY_PX,
            WHITE,
        );
    } else {
        let slot = width / days.len() as f32;
        let bar_width = (slot - 10.0).clamp(4.0, 110.0);
        for (index, (date, additions)) in days.iter().enumerate() {
            let center = axis_left + slot * (index as f32 + 0.5);
            let label = if date.len() == 10 && date.is_ascii() {
                date[5..].to_string()
            } else {
                date.clone()
            };
            p.fits_whole(Display, &label, META_PX, slot - 4.0);
            p.text_center(Display, &label, center, chart_bottom + 38.0, META_PX, GRAY);
            let Some(additions) = *additions else {
                // A day without a complete count is a gap, never a zero:
                // an outlined empty slot marked as no data.
                let left = (center - bar_width / 2.0) as i32;
                let top = (chart_top + 40.0) as i32;
                p.outline(
                    left,
                    top,
                    bar_width as i32,
                    (chart_bottom as i32) - top,
                    2,
                    GRAY,
                );
                p.fits_whole(Display, "N/A", META_PX, slot - 4.0);
                p.text_center(Display, "N/A", center, chart_bottom - 12.0, META_PX, GRAY);
                continue;
            };
            let height = ((chart_bottom - chart_top) * additions as f32 / peak as f32).round();
            let left = (center - bar_width / 2.0) as i32;
            if additions > 0 {
                p.rect(
                    left + 5,
                    (chart_bottom - height) as i32 + 5,
                    bar_width as i32,
                    height as i32 - 5,
                    BLACK,
                );
                p.bands(
                    left,
                    (chart_bottom - height) as i32,
                    bar_width as i32,
                    height as i32,
                    TITLE_YELLOW,
                    HEADING_HI,
                    24,
                );
            }
            let value = additions.to_string();
            p.text_center(
                Display,
                &value,
                center,
                chart_bottom - height - 12.0,
                META_PX,
                WHITE,
            );
        }
    }
    let summary = [
        ("LAST 7 DAYS", trend.last_7_days),
        ("PREVIOUS 7 DAYS", trend.previous_7_days),
        ("CATALOG TOTAL", trend.catalog_total),
    ];
    for (index, (label, value)) in summary.iter().enumerate() {
        let x = LEFT + index as f32 * (BODY_WIDTH / 3.0);
        p.text(Display, label, x, TOP + 440.0 - lift, META_PX, HEADING_INK);
        p.text(
            Display,
            &format!("{} ADDITIONS", thousands(u64::from(*value))),
            x,
            TOP + 490.0 - lift,
            SECONDARY_PX,
            WHITE,
        );
    }
}
