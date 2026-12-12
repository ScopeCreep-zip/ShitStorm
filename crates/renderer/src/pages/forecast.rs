//! The forecast pages: Local Forecast (R08), period labels over their
//! lines at fixed leading, and Extended Forecast (R03), three tall day
//! panels.

use super::cg::{BODY_BOTTOM, Lettering, PERIOD, body_bottom, upper};
use super::chrome::{LEFT, RIGHT};
use super::conditions::{PANEL_TOP, PANELS, panel_box};
use super::item::{COLUMN, MAX_LINES};
use crate::PageContext;
use crate::canvas::{CREAM, GRAY, Painter, Rgb, Shape, TITLE_YELLOW, WHITE};
use crate::geometry::LINE_PX;
use crate::text::Fonts;
use station_contracts::scene::{ExtendedForecast, ForecastLine, ForecastPanel, LocalForecast};
use station_narration::forecast::{ForecastLexicon, SkyClass};

/// Ends a period label, as R08 ("THIS AFTERNOON...").
const LABEL_END: &str = "...";

/// One laid-out row of the forecast body.
struct Laid {
    text: String,
    baseline: f32,
}

/// The words of `text`, each with whether a space comes before it; a word
/// may also break after an ellipsis, as R08's rows do ("VISIBILITY
/// POOR... / EMERGING TECHNOLOGY").
fn tokens(text: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    for word in text.split_whitespace() {
        let mut rest = word;
        let mut spaced = true;
        while let Some(at) = rest.find(LABEL_END) {
            let mut end = at + LABEL_END.len();
            end += rest[end..].chars().take_while(|c| *c == '.').count();
            if end == rest.len() {
                break;
            }
            out.push((rest[..end].to_string(), spaced));
            rest = &rest[end..];
            spaced = false;
        }
        out.push((rest.to_string(), spaced));
    }
    out
}

/// Rows of a paragraph being set on the period column.
#[derive(Clone, Default)]
struct Flow {
    rows: Vec<String>,
    line: String,
}

impl Flow {
    fn push(&mut self, fonts: &mut Fonts, (word, spaced): &(String, bool)) {
        let mut next = self.line.clone();
        if *spaced && !next.is_empty() {
            next.push(' ');
        }
        next.push_str(word);
        if self.line.is_empty() || fonts.width(&next, PERIOD.px) <= COLUMN {
            self.line = next;
        } else {
            self.rows
                .push(std::mem::replace(&mut self.line, word.clone()));
        }
    }

    fn count(&self) -> usize {
        self.rows.len() + usize::from(!self.line.is_empty())
    }

    fn into_rows(mut self) -> Vec<String> {
        if !self.line.is_empty() {
            self.rows.push(self.line);
        }
        self.rows
    }
}

/// A forecast line as set in the paragraph: its screen form's words, or
/// its sentence's, closed by a full stop.
fn line_text(line: &ForecastLine) -> String {
    let text = match &line.display {
        Some(display) => display.split('\n').collect::<Vec<_>>().join(" "),
        None => upper(&line.text),
    };
    if text.ends_with(['.', '!', '?']) {
        text
    } else {
        format!("{text}.")
    }
}

/// Lay the forecast out in the R08 form, in the period lettering on the
/// period column: the banner rows and a blank row, then each period as a
/// paragraph, its label ("THIS AFTERNOON...") in the body colour with its
/// lines flowing on after it word by word, a quarter line between
/// periods, a line placed whole or not at all. Returns the laid rows and
/// how many forecast lines they hold; lines that do not fit are left for
/// the next page. Under a raised body the lowest rows meet the strip and
/// the page fails validation, so the compiler gives the forecast smaller
/// pages (as `cg::flow`).
#[expect(
    clippy::cast_precision_loss,
    reason = "row counts are small numbers derived from the 1080px frame"
)]
fn layout(fonts: &mut Fonts, forecast: &LocalForecast) -> (Vec<Laid>, usize) {
    let Lettering { leading, first, .. } = PERIOD;
    let bottom = BODY_BOTTOM.min(first + leading * (MAX_LINES - 1) as f32);
    let mut laid = Vec::new();
    let mut fitted = 0;
    let mut y = first;
    if let Some(alert) = &forecast.alert {
        // The banner's rows, then R08's blank row.
        y += (alert.display.lines().count() + 1) as f32 * leading;
    }
    'periods: for (index, period) in forecast.periods.iter().enumerate() {
        if index > 0 {
            y += leading / 4.0;
        }
        let label = format!("{}{LABEL_END}", upper(period.label.trim_end_matches('.')));
        let mut flow = Flow::default();
        flow.push(fonts, &(label, false));
        for (n, line) in period.lines.iter().enumerate() {
            let mut next = flow.clone();
            for (k, token) in tokens(&line_text(line)).into_iter().enumerate() {
                // The first line runs straight on from its label.
                let token = (token.0, token.1 && !(n == 0 && k == 0));
                next.push(fonts, &token);
            }
            if y + (next.count() - 1) as f32 * leading > bottom {
                if n > 0 {
                    for (row, text) in flow.into_rows().into_iter().enumerate() {
                        laid.push(Laid {
                            text,
                            baseline: y + row as f32 * leading,
                        });
                    }
                }
                break 'periods;
            }
            flow = next;
            fitted += 1;
        }
        let rows = flow.into_rows();
        let count = rows.len();
        for (row, text) in rows.into_iter().enumerate() {
            laid.push(Laid {
                text,
                baseline: y + row as f32 * leading,
            });
        }
        y += count as f32 * leading;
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

/// Local Forecast (R08): one blue text field; the banner framed in
/// asterisks over the periods, each period's label leading its lines.
#[expect(
    clippy::cast_precision_loss,
    reason = "banner rows and columns are small counts within the 32x7 grid"
)]
pub(super) fn local_forecast(p: &mut Painter, forecast: &LocalForecast) {
    let (laid, _) = layout(p.fonts, forecast);
    if let Some(alert) = &forecast.alert {
        // The asterisks are pinned to the panel's text edges (R08's columns
        // 1 and 32 of the full-width grid); each row is centred between.
        let inner_left = LEFT + p.measure("* ", PERIOD.px);
        let inner_right = RIGHT - p.measure(" *", PERIOD.px);
        for (row, text) in alert.display.lines().enumerate() {
            let baseline = PERIOD.first + row as f32 * PERIOD.leading;
            p.text("*", LEFT, baseline, PERIOD.px, WHITE);
            p.text_right("*", RIGHT, baseline, PERIOD.px, WHITE);
            let width = p.measure(text, PERIOD.px);
            let x = (inner_left + inner_right - width) / 2.0;
            p.text(text, x.max(inner_left), baseline, PERIOD.px, WHITE);
        }
    }
    for row in &laid {
        p.text(&row.text, LEFT, row.baseline, PERIOD.px, WHITE);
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
/// Foot rows a panel holds under its condition word, its sky stepped
/// down (the products crate's `extended::FOOT_ROWS`).
const FOOT_ROWS: usize = 5;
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
    // Foot rows (the audience by name, wrapped at spaces onto as many of
    // the panel's foot rows as it needs, since every audience airs; then
    // at most two figures, each wrapped to at most three rows), last at
    // the panel foot (docs/08 "Text that does not fit").
    let mut foot: Vec<String> = Vec::new();
    if let Some(audience) = &panel.audience {
        foot.extend(
            p.fonts
                .wrap(&upper(audience), LINE_PX, &[room], FOOT_ROWS)
                .0,
        );
    }
    for item in panel.figures.iter().take(2) {
        foot.extend(p.fonts.wrap(&upper(item), LINE_PX, &[room], 3).0);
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
