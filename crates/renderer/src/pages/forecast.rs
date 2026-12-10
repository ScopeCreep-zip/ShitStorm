//! The forecast pages: Local Forecast (R08), period labels over their
//! lines at fixed leading, and Extended Forecast (R03), three tall day
//! panels.

use super::cg::{BODY_BOTTOM, Lettering, PERIOD, body_bottom, upper};
use super::chrome::LEFT;
use super::conditions::{PANEL_TOP, PANELS, panel_box};
use super::item::{COLUMN, MAX_LINES};
use crate::PageContext;
use crate::canvas::{CREAM, GOLD, GRAY, Painter, Rgb, Shape, TITLE_YELLOW, WHITE};
use crate::geometry::LINE_PX;
use crate::text::Fonts;
use station_contracts::publication::ThreatOutlook;
use station_contracts::scene::{ExtendedForecast, ForecastPanel, LocalForecast};
use station_narration::forecast::{ForecastLexicon, SkyClass};

/// Ends a period label, as R08 ("THIS AFTERNOON...").
const LABEL_END: &str = "...";

/// One laid-out row: a gold period label and the text after it.
struct Laid {
    label: Option<String>,
    text: String,
    baseline: f32,
}

/// Lay the forecast out in the R08 form, in the period lettering on the
/// period column: each period's gold label ("THIS AFTERNOON...") with its
/// first line running on after it, each later line on a new row, a
/// quarter line between periods, a line placed whole or not at all.
/// Returns the laid rows and how many forecast lines they hold; lines
/// that do not fit are left for the next page. Under a raised body the
/// lowest rows meet the strip and the page fails validation, so the
/// compiler gives the forecast smaller pages (as `cg::flow`).
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "row counts are small numbers derived from the 1080px frame and checked positive"
)]
fn layout(fonts: &mut Fonts, forecast: &LocalForecast) -> (Vec<Laid>, usize) {
    let Lettering { px, leading, first } = PERIOD;
    let bottom = BODY_BOTTOM.min(first + leading * (MAX_LINES - 1) as f32);
    let mut laid = Vec::new();
    let mut fitted = 0;
    let mut y = first;
    let all = usize::MAX / 4;
    // R08's banner row over the periods for a watch or warning.
    if alert_word(forecast.alert).is_some() {
        y += leading + leading / 4.0;
    }
    'periods: for (index, period) in forecast.periods.iter().enumerate() {
        if index > 0 {
            y += leading / 4.0;
        }
        let mut label = Some(format!(
            "{}{LABEL_END}",
            upper(period.label.trim_end_matches('.'))
        ));
        for line in &period.lines {
            let indent = label.as_ref().map_or(0.0, |l| fonts.width(l, px));
            // The products display form keeps its own lines: the first runs
            // on after the label when it fits there, else the label stands
            // on its own row above them.
            let mut rows = Vec::new();
            match &line.display {
                Some(display) => {
                    let pieces: Vec<&str> = display.split('\n').collect();
                    if label.is_some()
                        && pieces
                            .first()
                            .is_some_and(|first| fonts.width(first, px) > COLUMN - indent)
                    {
                        rows.push(String::new());
                    }
                    for piece in pieces {
                        rows.extend(fonts.wrap(piece, px, &[COLUMN], all).0);
                    }
                }
                None => {
                    rows = fonts
                        .wrap(&upper(&line.text), px, &[COLUMN - indent, COLUMN], all)
                        .0;
                }
            }
            // Rows left from `y` down to the foot, the row at `y` included.
            let room = if y > bottom {
                0
            } else {
                ((bottom - y) / leading).floor() as usize + 1
            };
            if rows.len() > room {
                break 'periods;
            }
            for (n, row) in rows.into_iter().enumerate() {
                laid.push(Laid {
                    label: if n == 0 { label.take() } else { None },
                    text: row,
                    baseline: y,
                });
                y += leading;
            }
            fitted += 1;
        }
    }
    (laid, fitted)
}

/// The banner's words (R08 "* URBAN AND SMALL STREAM FLOOD WATCH *"): the
/// outlook's level, named as the conditions page names it.
/// `None` below a watch, which has no banner.
fn alert_word(alert: Option<ThreatOutlook>) -> Option<&'static str> {
    match alert? {
        ThreatOutlook::Watch => Some("CYBER WATCH"),
        ThreatOutlook::ScopedWarning => Some("CYBER WARNING"),
        ThreatOutlook::SevereThreatWarning => Some("SEVERE THREAT WARNING"),
        ThreatOutlook::Unknown | ThreatOutlook::ResearchAdvisory => None,
    }
}

/// Forecast lines in a Local Forecast.
pub(super) fn line_count(forecast: &LocalForecast) -> usize {
    forecast.periods.iter().map(|p| p.lines.len()).sum()
}

/// How many forecast lines the page draws whole.
pub(super) fn local_fitted(fonts: &mut Fonts, forecast: &LocalForecast) -> usize {
    layout(fonts, forecast).1
}

/// Local Forecast (R08): one blue text field; each period's gold label
/// leads its first line.
pub(super) fn local_forecast(p: &mut Painter, forecast: &LocalForecast) {
    let (laid, _) = layout(p.fonts, forecast);
    if let Some(word) = alert_word(forecast.alert) {
        let banner = format!("* {word} *");
        let center = LEFT + COLUMN / 2.0;
        p.text_center(&banner, center, PERIOD.first, PERIOD.px, WHITE);
    }
    for row in &laid {
        let x = match &row.label {
            Some(label) => p.text(label, LEFT, row.baseline, PERIOD.px, GOLD),
            None => LEFT,
        };
        p.text(&row.text, x, row.baseline, PERIOD.px, WHITE);
    }
}

// R03 panel interior, from the panel top: the day in the period
// lettering, the icon, the condition word in the period lettering on up
// to two rows, and the audience and figures large at the foot.
const DAY_BASELINE: f32 = 66.0;
const ICON_TOP: f32 = 84.0;
/// The sky icon fills the panel's upper third as in R03: the 96 px sky
/// asset at twice (192 px), or the 20x22 Mosaic stand-in at eight times
/// (160x176 px). Larger, the period-size condition word and the figures
/// no longer fit the body's 550 px panels.
pub(super) const SKY_PX: u32 = 96;
const SKY_SCALE: usize = 2;
const FALLBACK_SCALE: usize = 8;
const CONDITION_BASELINE: f32 = 338.0;
/// Pitch of the foot lines in the 52 px lettering.
const FOOT_LEADING: f32 = 56.0;
/// Fill of a day with nothing known: gray, so it never reads as a calm
/// blue day (05 "Unknown is not the same as safe").
const UNKNOWN_FILL: (Rgb, Rgb) = ([0x5a, 0x62, 0x74], [0x34, 0x3a, 0x48]);
const KNOWN_FILL: (Rgb, Rgb) = ([0x3a, 0x5c, 0xc4], [0x1a, 0x32, 0x86]);

fn unknown(panel: &ForecastPanel) -> bool {
    panel.sky_icon == ForecastLexicon::builtin().style(SkyClass::Unknown).sky
}

/// Extended Forecast (R03): three tall bordered day panels, each with its
/// day, a shaded sky icon, the condition and at most two figures lines.
pub(super) fn extended_forecast(
    p: &mut Painter,
    context: &PageContext,
    forecast: &ExtendedForecast,
) {
    for (index, panel) in forecast.panels.iter().take(PANELS).enumerate() {
        day_panel(p, context, panel, index);
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    reason = "three panels and sprites at most 256px per side at scale eight fit the 1920x1080 frame"
)]
fn day_panel(p: &mut Painter, context: &PageContext, panel: &ForecastPanel, index: usize) {
    let unknown = unknown(panel);
    let fill = if unknown { UNKNOWN_FILL } else { KNOWN_FILL };
    let (left, width) = panel_box(p, index, fill);
    let center = left + width / 2.0;
    let room = width - 40.0;

    let px = PERIOD.px;
    p.text_center(
        &upper(&panel.day_label),
        center,
        PANEL_TOP + DAY_BASELINE,
        px,
        TITLE_YELLOW,
    );
    // Foot rows (the audience, then at most two figures, each wrapped to
    // at most two rows: "1 US FEDERAL / DEADLINE"), last at the panel foot.
    let mut foot: Vec<String> = Vec::new();
    for item in panel.audience.iter().chain(panel.figures.iter().take(2)) {
        foot.extend(p.fonts.wrap(&upper(item), LINE_PX, &[room], 2).0);
    }
    let (lines, _) = p.fonts.wrap(&upper(&panel.condition), px, &[room], 2);
    let last = body_bottom(p) - 22.0;
    let foot_top = last - foot.len().saturating_sub(1) as f32 * FOOT_LEADING;
    let condition_foot = |shift: f32| {
        PANEL_TOP + CONDITION_BASELINE - shift
            + (lines.len().max(1) - 1) as f32 * PERIOD.leading
            + 20.0
    };
    // The illustration steps down to its own size when the foot needs the
    // room; the lettering never does.
    let (scale, shift) = if foot.is_empty() || foot_top - 40.0 >= condition_foot(0.0) {
        (SKY_SCALE, 0.0)
    } else {
        (1, SKY_PX as f32 * (SKY_SCALE - 1) as f32)
    };
    // The station's 96 px blend; the lexicon's Mosaic stand-in only when
    // that asset is missing or failed its hash.
    let icon_top = (PANEL_TOP + ICON_TOP) as i32;
    // The conditions subject under the day's sky: the forecast stays cyber.
    let sky = super::blend::conditions(&panel.sky_icon, SKY_PX);
    let left =
        |icon: &crate::assets::Icon, scale: usize| center as i32 - (icon.width * scale) as i32 / 2;
    if let Some(icon) = context.icons.get(&sky) {
        let x = left(icon, scale);
        p.looped_icon(context.icons, &sky, icon, (x, icon_top), scale);
    } else if let Some(icon) = context.icons.get(&panel.fallback_icon) {
        p.icon(icon, left(icon, FALLBACK_SCALE), icon_top, FALLBACK_SCALE);
    } else {
        p.shape(Shape::Question, center, icon_top as f32 + 96.0, 80.0, GRAY);
    }
    for (n, line) in lines.iter().enumerate() {
        let baseline = PANEL_TOP + CONDITION_BASELINE - shift + n as f32 * PERIOD.leading;
        p.text_center(line, center, baseline, px, WHITE);
    }
    // Foot rows that would reach the condition word are cut, and the page
    // fails validation.
    for (n, row) in foot.iter().enumerate() {
        let baseline = last - (foot.len() - 1 - n) as f32 * FOOT_LEADING;
        if baseline - 40.0 < condition_foot(shift) {
            p.fonts
                .record
                .push(crate::validate::Issue::Cut { text: row.clone() });
            continue;
        }
        p.text_center(row, center, baseline, LINE_PX, CREAM);
    }
}
