use super::cg::{PERIOD, upper};
use super::chrome::{
    BODY_PX, BODY_WIDTH, HEADING_INK, LEFT, META_PX, RIGHT, SECONDARY_PX, SMALL_PX, TOP, thousands,
};
use crate::canvas::{
    BLACK, CREAM, GOLD, GRAY, HEADING_HI, PALE_BLUE, PANEL_FRAME, Painter, TITLE_YELLOW, WHITE,
};
use station_contracts::publication::{KevDay, KevTrend, MediaItem, MediaPoint};
use station_products::time;

/// The design's required caveat (catalog `media.caveat`), the media
/// page's last lines.
pub(super) const MEDIA_CAVEAT: &str = "News coverage is not a measure of technical severity.";

/// The media outlook (layouts.json `media`: one fixed query a page) as R08
/// text rows: the topic, its share with the count it is made of, the
/// window in words, the change against the window's earlier half when the
/// published bins measure it, then the caveat. No bar: one topic scaled to
/// itself always fills its track (docs/08 "Media outlook"). Returns the
/// footer note: the share's base and window, or the caveat when the
/// correction strip leaves the body no room for it.
pub(super) fn media(p: &mut Painter, items: &[MediaItem]) -> String {
    let Some(item) = items.first() else {
        return "No media measurement.".to_string();
    };
    let px = PERIOD.px;
    let width = super::item::COLUMN;
    let rows = media_rows(item, p.today_unix);
    let mut lines: Vec<(String, crate::canvas::Rgb)> = Vec::new();
    for (text, color) in &rows {
        let (wrapped, _) = p.fonts.wrap(&upper(text), px, &[width], usize::MAX / 4);
        lines.extend(wrapped.into_iter().map(|l| (l, *color)));
    }
    let (caveat, _) = p
        .fonts
        .wrap(&upper(MEDIA_CAVEAT), px, &[width], usize::MAX / 4);
    let room = super::cg::period_lines(p);
    let caveat_drawn = lines.len() + caveat.len() <= room;
    if caveat_drawn {
        lines.extend(caveat.into_iter().map(|l| (l, GOLD)));
    }
    if lines.len() > room {
        p.fonts.record.push(crate::validate::Issue::Hidden {
            what: "media lines",
            count: lines.len() - room,
        });
    }
    for (index, (text, color)) in lines.iter().take(room).enumerate() {
        p.text(text, LEFT, super::cg::period_line(index), px, *color);
    }
    if !caveat_drawn {
        return MEDIA_CAVEAT.to_string();
    }
    format!(
        "Share of {} monitored articles, {} h to {}.",
        thousands(item.total),
        item.window_end_unix
            .saturating_sub(item.window_start_unix)
            .max(0)
            / 3600,
        time::stamp(item.window_end_unix)
    )
}

/// `15:15 10 DEC`, UTC: a time and the one date form.
fn clock_date(unix: i64, today_unix: i64) -> String {
    format!(
        "{} {}",
        &time::clock_hms(unix)[..5],
        super::cg::date_of(unix, today_unix)
    )
}

/// `share` of the monitored articles at one decimal ("0.6%").
#[expect(
    clippy::cast_precision_loss,
    reason = "article counts are far below 2^52, the f64 mantissa"
)]
fn percent(matched: u64, total: u64) -> String {
    format!("{:.1}%", matched as f64 / total as f64 * 100.0)
}

/// The page's statements before the caveat, each whole: never a share
/// without its denominator, never a change the bins do not measure.
fn media_rows(item: &MediaItem, today_unix: i64) -> Vec<(String, crate::canvas::Rgb)> {
    let mut rows = vec![(format!("{} in the news", item.label), TITLE_YELLOW)];
    if item.total == 0 {
        rows.push(("No articles monitored".to_string(), WHITE));
    } else {
        rows.push((
            format!(
                "{} of monitored articles",
                percent(item.matched, item.total)
            ),
            WHITE,
        ));
        rows.push((
            format!(
                "{} of {} articles",
                thousands(item.matched),
                thousands(item.total)
            ),
            CREAM,
        ));
    }
    rows.push((
        format!(
            "{} to {} UTC",
            clock_date(item.window_start_unix, today_unix),
            clock_date(item.window_end_unix, today_unix)
        ),
        CREAM,
    ));
    rows.push((
        earlier(item).map_or_else(
            || "Change: not measured".to_string(),
            |(matched, total, from, to)| {
                format!(
                    "Earlier: {} ({}-{})",
                    percent(matched, total),
                    &time::clock_hms(from)[..5],
                    &time::clock_hms(to)[..5]
                )
            },
        ),
        WHITE,
    ));
    rows
}

/// The window's earlier half as its bins measure it: matched and
/// monitored articles in the bins ending by the window's midpoint, and
/// their span. `None` unless both halves hold a reported bin and the
/// earlier half monitored some articles: a missing bin is unreported,
/// never zero (02 "Evidence").
fn earlier(item: &MediaItem) -> Option<(u64, u64, i64, i64)> {
    let middle = item.window_start_unix / 2 + item.window_end_unix / 2;
    let (early, late): (Vec<&MediaPoint>, Vec<&MediaPoint>) =
        item.points.iter().partition(|b| b.end_unix <= middle);
    if late.is_empty() {
        return None;
    }
    let matched = early.iter().fold(0u64, |n, b| n.saturating_add(b.matched));
    let total = early.iter().fold(0u64, |n, b| n.saturating_add(b.total));
    let from = early.iter().map(|b| b.start_unix).min()?;
    let to = early.iter().map(|b| b.end_unix).max()?;
    (total > 0).then_some((matched, total, from, to))
}

/// Media items on a page: the design's single fixed query.
pub(super) const MEDIA_ITEMS: usize = 1;

/// The chart's calendar: every UTC day of the last 14 up to the newest
/// listed day, with its count when the publication has a complete one.
/// A day missing from the list, or listed incomplete, has no count. Day
/// and month label the slot ("26 NOV"); the year is in the footer's as-of
/// line.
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
/// columns adapted, R04 labels). Returns the footer note: the design's
/// required caveat (catalog `trends.caveat`) in the note's 43 characters.
pub(super) fn trend_chart(p: &mut Painter, trend: &KevTrend) -> String {
    p.text(
        "KNOWN EXPLOITED CATALOG: ADDITIONS PER UTC DAY",
        LEFT,
        TOP + 34.0,
        SMALL_PX,
        CREAM,
    );
    let days: Vec<(Option<String>, Option<u32>)> = calendar(trend)
        .into_iter()
        .map(|(date, n)| {
            let label = super::cg::date(&date, p.today_unix).unwrap_or(date);
            (Some(label), n)
        })
        .collect();
    bars(p, &days);
    summary(
        p,
        &[
            ("LAST 7 DAYS", trend.last_7_days),
            ("PREVIOUS 7 DAYS", trend.previous_7_days),
            ("CATALOG TOTAL", trend.catalog_total),
        ],
        "ADDITIONS",
    );
    "Catalog additions are not attacks.".into()
}

/// The chart's bars over labelled slots, oldest first: a slot without a
/// label draws none, one without a count is a gap marked as no data. A
/// slot too narrow for its figure (the 52 weeks of a year) leaves the
/// figure to the axis.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "at most 52 slots fit the chart, and u32 counts are scaled into a 286px plot with rounded bar heights"
)]
pub(super) fn bars(p: &mut Painter, days: &[(Option<String>, Option<u32>)]) {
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
            p.text_right(&thousands(value), axis_left - 16.0, y + 10.0, META_PX, GRAY);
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
            "NO COMPLETED DAYS IN THIS WINDOW.",
            axis_left + 40.0,
            TOP + 250.0,
            BODY_PX,
            WHITE,
        );
    } else {
        let slot = width / days.len() as f32;
        let bar_width = (slot - 10.0).clamp(4.0, 110.0);
        let figures = slot >= 60.0;
        for (index, (label, additions)) in days.iter().enumerate() {
            let center = axis_left + slot * (index as f32 + 0.5);
            if let Some(label) = label {
                p.fits_whole(label, META_PX, slot.max(48.0) - 4.0);
                p.text_center(label, center, chart_bottom + 38.0, META_PX, GRAY);
            }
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
                if figures {
                    p.fits_whole("N/A", META_PX, slot - 4.0);
                    p.text_center("N/A", center, chart_bottom - 12.0, META_PX, GRAY);
                }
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
            if figures {
                let value = additions.to_string();
                p.text_center(&value, center, chart_bottom - height - 12.0, META_PX, WHITE);
            }
        }
    }
}

/// The three labelled figures under a chart, each in `unit`.
#[expect(
    clippy::cast_precision_loss,
    reason = "three summary columns, an index below 3"
)]
pub(super) fn summary(p: &mut Painter, figures: &[(&str, u32)], unit: &str) {
    let lift = p.raise;
    for (index, (label, value)) in figures.iter().enumerate() {
        let x = LEFT + index as f32 * (BODY_WIDTH / 3.0);
        p.text(label, x, TOP + 440.0 - lift, META_PX, HEADING_INK);
        p.text(
            &format!("{} {unit}", thousands(u64::from(*value))),
            x,
            TOP + 490.0 - lift,
            SECONDARY_PX,
            WHITE,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The live query of revision 2034: 48 of 8,031 articles, 23:45 UTC
    /// 9 December to 15:15 UTC 10 December 2026.
    fn live() -> MediaItem {
        MediaItem {
            query_id: "gdelt".into(),
            label: "cybersecurity".into(),
            matched: 48,
            total: 8_031,
            window_start_unix: 1_796_859_900,
            window_end_unix: 1_796_915_700,
            credit_ids: vec!["gdelt@1796915700".into()],
            points: Vec::new(),
        }
    }

    fn texts(item: &MediaItem) -> Vec<String> {
        media_rows(item, 1_796_931_600)
            .into_iter()
            .map(|(text, _)| upper(&text))
            .collect()
    }

    #[test]
    fn the_share_carries_its_count_and_window_and_an_unmeasured_change_says_so() {
        assert_eq!(
            texts(&live()),
            [
                "CYBERSECURITY IN THE NEWS",
                "0.6% OF MONITORED ARTICLES",
                "48 OF 8,031 ARTICLES",
                "23:45 9 DEC TO 15:15 10 DEC UTC",
                "CHANGE: NOT MEASURED",
            ]
        );
    }

    #[test]
    fn the_earlier_half_is_compared_only_when_both_halves_have_a_bin() {
        let bin = |start: i64, matched, total| MediaPoint {
            start_unix: start,
            end_unix: start + 900,
            matched,
            total,
        };
        let mut item = live();
        // Two early bins and one late one.
        item.points = vec![
            bin(1_796_859_900, 10, 2_000),
            bin(1_796_860_800, 6, 2_000),
            bin(1_796_914_800, 32, 4_031),
        ];
        assert_eq!(texts(&item)[4], "EARLIER: 0.4% (23:45-00:15)");
        // Only late bins: nothing earlier to compare, never a zero.
        item.points.drain(..2);
        assert_eq!(texts(&item)[4], "CHANGE: NOT MEASURED");
    }
}
