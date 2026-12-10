//! The forecast pages: Local Forecast (R08), period paragraphs at fixed
//! leading, and Extended Forecast (R03), three tall day panels.

use super::cg::{BLOCK_GAP, BODY_BOTTOM, LEADING, TEXT_WIDTH, body_bottom, upper};
use super::chrome::{BODY_PX, LEFT, TOP};
use super::conditions::{PANEL_TOP, PANELS, panel_box};
use crate::PageContext;
use crate::canvas::{CREAM, GOLD, GRAY, Painter, Rgb, Shape, TITLE_YELLOW, WHITE};
use crate::text::Fonts;
use station_contracts::scene::{ExtendedForecast, ForecastPanel, LocalForecast};
use station_narration::forecast::{ForecastLexicon, SkyClass};

/// First baseline of the Local Forecast text.
const FIRST: f32 = TOP + 50.0;
/// Joins a period label to its paragraph, as R08 ("THIS AFTERNOON...").
const LABEL_JOIN: &str = "...";

/// One laid-out line; `label` is the gold prefix the first line of a
/// paragraph starts with.
struct Laid {
    label: Option<String>,
    text: String,
    baseline: f32,
}

/// The gold label of a period and its paragraph of `lines`.
fn paragraph(label: &str, lines: &[String]) -> (String, String) {
    let label = format!("{}{LABEL_JOIN}", upper(label.trim_end_matches('.')));
    (label.clone(), format!("{label} {}", lines.join(" ")))
}

/// Lay the forecast out from the top of the body to its foot: each
/// period one paragraph, a half line between periods, a line placed whole
/// or not at all. Returns the laid lines and how many forecast lines they
/// hold; lines that do not fit are left for the next page. Under a raised
/// body the lowest lines meet the strip and the page fails validation, so
/// the compiler gives the forecast smaller pages (as `cg::flow`).
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "line counts are small numbers derived from the 1080px frame and checked positive"
)]
fn layout(fonts: &mut Fonts, forecast: &LocalForecast) -> (Vec<Laid>, usize) {
    let bottom = BODY_BOTTOM;
    let mut laid = Vec::new();
    let mut fitted = 0;
    let mut y = FIRST;
    let all = usize::MAX / 4;
    for (index, period) in forecast.periods.iter().enumerate() {
        if index > 0 {
            y += BLOCK_GAP;
        }
        if y > bottom {
            break;
        }
        let room = ((bottom - y) / LEADING).floor() as usize + 1;
        let texts: Vec<String> = period.lines.iter().map(|l| upper(&l.text)).collect();
        // The most lines of this period whose paragraph fits the room.
        let mut best: Option<(usize, String, Vec<String>)> = None;
        for count in 1..=texts.len() {
            let (label, text) = paragraph(&period.label, &texts[..count]);
            let (wrapped, _) = fonts.wrap(&text, BODY_PX, &[TEXT_WIDTH], all);
            if wrapped.len() > room {
                break;
            }
            best = Some((count, label, wrapped));
        }
        let Some((count, label, wrapped)) = best else {
            break;
        };
        for (n, line) in wrapped.into_iter().enumerate() {
            let (label, text) = match line.strip_prefix(&label) {
                Some(rest) if n == 0 => (Some(label.clone()), rest.to_string()),
                _ => (None, line),
            };
            laid.push(Laid {
                label,
                text,
                baseline: y,
            });
            y += LEADING;
        }
        fitted += count;
        if count < texts.len() {
            break;
        }
    }
    (laid, fitted)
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
/// opens its paragraph, a half line separates periods.
pub(super) fn local_forecast(p: &mut Painter, forecast: &LocalForecast) {
    let (laid, _) = layout(p.fonts, forecast);
    for line in &laid {
        let mut x = LEFT;
        if let Some(label) = &line.label {
            x = p.text(label, x, line.baseline, BODY_PX, GOLD);
            x += p.measure(" ", BODY_PX);
        }
        p.text(&line.text, x, line.baseline, BODY_PX, WHITE);
    }
}

// R03 panel interior, from the panel top.
const DAY_BASELINE: f32 = 64.0;
const ICON_TOP: f32 = 84.0;
/// The sky icon fills the panel's upper third as in R03: the 96 px sky
/// asset at twice (192 px), or the 20x22 Mosaic stand-in at eight times
/// (160x176 px). Both end above the condition's cap line.
const SKY_PX: u32 = 96;
const SKY_SCALE: usize = 2;
const FALLBACK_SCALE: usize = 8;
const CONDITION_BASELINE: f32 = 324.0;
const FIGURES_BASELINE: f32 = 420.0;
const PANEL_LEADING: f32 = 48.0;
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

    p.text_center(
        &upper(&panel.day_label),
        center,
        PANEL_TOP + DAY_BASELINE,
        BODY_PX,
        TITLE_YELLOW,
    );
    // The station's 96 px sky icon; the lexicon's Mosaic stand-in only when
    // that asset is missing or failed its hash.
    let icon_top = (PANEL_TOP + ICON_TOP) as i32;
    let sky = context.icons.get(&format!("{}.{SKY_PX}", panel.sky_icon));
    match sky.map(|i| (i, SKY_SCALE)).or_else(|| {
        context
            .icons
            .get(&panel.fallback_icon)
            .map(|i| (i, FALLBACK_SCALE))
    }) {
        Some((icon, scale)) => {
            let x = center as i32 - (icon.width * scale) as i32 / 2;
            p.icon(icon, x, icon_top, scale);
        }
        None => p.shape(Shape::Question, center, icon_top as f32 + 96.0, 80.0, GRAY),
    }
    let (lines, _) = p.fonts.wrap(&upper(&panel.condition), BODY_PX, &[room], 2);
    for (n, line) in lines.iter().enumerate() {
        let baseline = PANEL_TOP + CONDITION_BASELINE + n as f32 * PANEL_LEADING;
        p.text_center(line, center, baseline, BODY_PX, WHITE);
    }
    let bottom = body_bottom(p);
    for (n, figure) in panel.figures.iter().take(2).enumerate() {
        let baseline = PANEL_TOP + FIGURES_BASELINE + n as f32 * PANEL_LEADING;
        if baseline > bottom - 16.0 {
            p.fonts.record.push(crate::validate::Issue::Cut {
                text: figure.clone(),
            });
            break;
        }
        let (lines, _) = p.fonts.wrap(&upper(figure), BODY_PX, &[room], 1);
        for line in &lines {
            p.text_center(line, center, baseline, BODY_PX, CREAM);
        }
    }
}
