use super::cg::{PERIOD, big_row, body_bottom, upper};
use super::chrome::{
    BODY_PX, HEADING_INK, LEFT, META_PX, RIGHT, SMALL_PX, TOP, day_month, thousands,
};
use super::forecast::SKY_PX;
use crate::PageContext;
use crate::assets::Icon;
use crate::canvas::{
    ALERT_RED, BEVEL_DARK, BEVEL_LIGHT, CREAM, GOLD, GRAY, PALE_BLUE, PANEL_FRAME, Painter, Rgb,
    Shape, TITLE_YELLOW, WARNING_ORANGE, WHITE,
};
use station_contracts::publication::{
    ActionUrgency, CurrentCondition, ScopeAssessment, StrategicSignificance, ThreatOutlook,
    UnknownReason, Urgency,
};
use station_narration::forecast::ForecastLexicon;
use station_products::time;

/// Label, mark and colour of an observed condition. The label is the
/// literal condition; "no new reports" is never reworded as clear or safe.
pub fn current_status(condition: CurrentCondition) -> (&'static str, Shape, Rgb) {
    match condition {
        CurrentCondition::Unknown => ("Unknown", Shape::Question, GRAY),
        CurrentCondition::NoNewReports => ("No new reports", Shape::Ring, PALE_BLUE),
        CurrentCondition::NoWidespreadHarmEstablished => {
            ("No widespread harm established", Shape::RingDot, PALE_BLUE)
        }
        CurrentCondition::LocalizedIncident => {
            ("Localized incident", Shape::Diamond, WARNING_ORANGE)
        }
        CurrentCondition::SevereObserved => ("Severe observed", Shape::Octagon, ALERT_RED),
        // 04 "Semantic presentation": recovering is labelled as verified
        // recovery, never as a bare trend word.
        CurrentCondition::Recovering => ("Verified recovery", Shape::ArrowUp, CREAM),
    }
}

/// Label, mark and colour of an audience's observed condition: an
/// audience no registry source can monitor reads "Not monitored", which
/// enabling a source cannot change, rather than a bare "Unknown"
/// (docs/08 "Unmonitored audiences").
pub fn row_status(row: &ScopeAssessment) -> (&'static str, Shape, Rgb) {
    if row.current == CurrentCondition::Unknown
        && row.unknown_reason == Some(UnknownReason::NotMonitored)
    {
        ("Not monitored", Shape::Question, GRAY)
    } else {
        current_status(row.current)
    }
}

/// Label, mark and colour of a threat outlook (prospective, not observed).
pub fn outlook_status(outlook: ThreatOutlook) -> (&'static str, Shape, Rgb) {
    match outlook {
        ThreatOutlook::Unknown => ("Insufficient evidence", Shape::Question, GRAY),
        ThreatOutlook::ResearchAdvisory => ("Research advisory", Shape::Square, PALE_BLUE),
        ThreatOutlook::Watch => ("Watch", Shape::TriangleOutline, GOLD),
        ThreatOutlook::ScopedWarning => ("Scoped warning", Shape::Triangle, WARNING_ORANGE),
        ThreatOutlook::SevereThreatWarning => {
            ("Severe threat warning", Shape::TriangleBang, ALERT_RED)
        }
    }
}

/// The art of an observed condition: the conditions subject (the Mosaic
/// computer, `layouts.json` `semantic_styles`) under the sky of the class
/// the forecast lexicon gives that condition (`blend`), so unknown is fog
/// and never the calm sun. The lexicon's Mosaic stand-in only when that
/// asset is missing or failed its hash. Returns the asset id, the icon and
/// `true` for the blend.
fn condition_art<'a>(
    context: &PageContext<'a>,
    row: &ScopeAssessment,
) -> Option<(String, &'a Icon, bool)> {
    let lexicon = ForecastLexicon::builtin();
    let class = lexicon
        .current(row.current, row.current_event_count <= 1)
        .class;
    art(context, lexicon.style(class), SKY_PX)
}

/// The blend for a lexicon style at `px`, else its Mosaic stand-in.
fn art<'a>(
    context: &PageContext<'a>,
    style: &station_narration::forecast::SkyStyle,
    px: u32,
) -> Option<(String, &'a Icon, bool)> {
    let sky = super::blend::conditions(&style.sky, px);
    match context.icons.get(&sky) {
        Some(icon) => Some((sky, icon, true)),
        None => context
            .icons
            .get(&style.fallback_icon)
            .map(|icon| (style.fallback_icon.clone(), icon, false)),
    }
}

/// Why an unknown audience is unknown, as the lexicon's short figure
/// ("NO COVERAGE", "INCIDENT UNCONFIRMED"); `None` for a known condition.
/// An unknown row without a reason says so, never a count of events: "0"
/// beside unknown reads as nothing happening (04 "Missing values are
/// explicit").
pub(super) fn unknown_figure(row: &ScopeAssessment) -> Option<String> {
    (row.current == CurrentCondition::Unknown).then(|| {
        ForecastLexicon::builtin()
            .unknown_reason(row.unknown_reason)
            .map_or_else(|| "NO REASON STATED".to_string(), |r| upper(&r.figure))
    })
}

/// The strategic row's value; none while no attributed strategic evidence
/// exists, which is every audience today (docs/08 "Feature router"), so
/// the row never airs a bare "UNKNOWN".
fn strategic_label(significance: StrategicSignificance) -> Option<&'static str> {
    match significance {
        StrategicSignificance::Unknown => None,
        StrategicSignificance::Potential => Some("Potential"),
        StrategicSignificance::Realized => Some("Realized"),
    }
}

fn as_of(row: &ScopeAssessment) -> String {
    match (row.evidence_unix, row.current) {
        (Some(unix), _) => format!("AS OF {} {}", time::clock_hm(unix), upper(&day_month(unix))),
        (None, CurrentCondition::Unknown) => "SOURCE STATUS: NO DATA".to_string(),
        (None, _) => "EVIDENCE TIME NOT STATED".to_string(),
    }
}

/// Audience panels per page (R03).
pub(super) const PANELS: usize = 3;

/// How many assessment rows a conditions page draws: one audience as the
/// dominant page (R02), otherwise up to three panels (R03).
pub(super) fn fitted(rows: usize) -> usize {
    if rows == 1 { 1 } else { PANELS }
}

pub(super) fn conditions(p: &mut Painter, context: &PageContext, rows: &[ScopeAssessment]) {
    match rows {
        [] => {
            p.text_center(
                "NO ASSESSMENTS",
                LEFT.midpoint(RIGHT),
                TOP + 200.0,
                BODY_PX,
                WHITE,
            );
        }
        [row] => dominant(p, context, row),
        _ => {
            for (index, row) in rows.iter().take(PANELS).enumerate() {
                panel(p, context, row, index);
            }
        }
    }
}

// R02: the illustration column and the measurement column, both in the
// period lettering (R02's rows are as large as R08's text).
const ILLUSTRATION_CENTER: f32 = 424.0;
const ILLUSTRATION_ROOM: f32 = 592.0;
const MEASURE_LEFT: f32 = 760.0;
/// The 96 px sky icon at up to four times (384 px) fills the column under
/// the condition word; the 20x22 Mosaic stand-in keeps its eight times.
const DOMINANT_SKY_SCALE: usize = 4;
const DOMINANT_FALLBACK_SCALE: usize = 8;

/// The urgency row's value after its "ACTION" label.
fn urgency_value(urgency: ActionUrgency) -> &'static str {
    match urgency {
        ActionUrgency::Unknown => "Unknown",
        ActionUrgency::Recommended => "Recommended",
        ActionUrgency::Required => "Required",
    }
}

/// Room for a value beside `label` in the R02 measurement column.
fn value_room(p: &mut Painter, label: &str) -> f32 {
    RIGHT - MEASURE_LEFT - p.measure(&upper(label), PERIOD.px) - super::item::PITCH
}

/// The providers reporting while no widespread harm is established
/// ("CLOUDFLARE", "CLOUDFLARE, GITHUB"), by name: when they do not share
/// the label's row they take the row below, never a count (docs/08 "Names,
/// not counts"); their statements are spoken.
fn reported_by(row: &ScopeAssessment) -> Option<String> {
    if row.current != CurrentCondition::NoWidespreadHarmEstablished
        || row.provider_reports.is_empty()
    {
        return None;
    }
    let mut names: Vec<String> = Vec::new();
    for report in &row.provider_reports {
        let name = upper(&crate::text::clean(&report.provider));
        if !names.contains(&name) {
            names.push(name);
        }
    }
    Some(names.join(", "))
}

/// The action row: the urgency, with the station's grade of the issuer's
/// timeline after it when both share the row.
fn action_value(p: &mut Painter, row: &ScopeAssessment) -> String {
    let value = upper(urgency_value(row.action_urgency));
    let grade = row.urgency_grade.map(|grade| match grade {
        Urgency::Routine => "ROUTINE",
        Urgency::Accelerated => "ACCELERATED",
        Urgency::Immediate => "IMMEDIATE",
    });
    match grade {
        Some(grade) => {
            let both = format!("{value} {grade}");
            if p.fonts.width(&both, PERIOD.px) <= value_room(p, "Action") {
                both
            } else {
                value
            }
        }
        None => value,
    }
}

/// The evidence row's value after its "AS OF" label.
fn evidence_value(row: &ScopeAssessment) -> String {
    match (row.evidence_unix, row.current) {
        (Some(unix), _) => format!("{} {}", time::clock_hm(unix), upper(&day_month(unix))),
        (None, CurrentCondition::Unknown) => "NO DATA".to_string(),
        (None, _) => "NOT STATED".to_string(),
    }
}

/// Room the outlook's 48 px blend takes left of its value.
const OUTLOOK_ART: f32 = 56.0;

/// One audience (R02): the observed condition word large over its
/// integer-scaled illustration, and six measurement rows of a short label
/// and value. The audience is named in the title's context line.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    reason = "sprites are at most 256px per side at scale eight, inside the 1920x1080 frame"
)]
fn dominant(p: &mut Painter, context: &PageContext, row: &ScopeAssessment) {
    let px = PERIOD.px;
    let (label, shape, color) = row_status(row);
    let (lines, _) = p.fonts.wrap(&upper(label), px, &[ILLUSTRATION_ROOM], 3);
    for (n, line) in lines.iter().enumerate() {
        p.text_center(line, ILLUSTRATION_CENTER, big_row(n) - 34.0, px, WHITE);
    }
    let icon_top = (big_row(lines.len().max(1)) - 74.0) as i32;
    let room = (body_bottom(p) - 8.0) as i32 - icon_top;
    match condition_art(context, row) {
        Some((id, icon, sky)) => {
            let scale = if sky {
                (room.max(0).unsigned_abs() as usize / icon.height).clamp(1, DOMINANT_SKY_SCALE)
            } else {
                DOMINANT_FALLBACK_SCALE
            };
            let left = ILLUSTRATION_CENTER as i32 - (icon.width * scale) as i32 / 2;
            p.looped_icon(context.icons, &id, icon, (left, icon_top), scale);
        }
        // No artwork: the status mark at the same size.
        None => p.shape(
            shape,
            ILLUSTRATION_CENTER,
            icon_top as f32 + 120.0,
            100.0,
            color,
        ),
    }
    p.rect(
        MEASURE_LEFT as i32 - 40,
        TOP as i32 + 4,
        2,
        (body_bottom(p) - TOP) as i32,
        PANEL_FRAME,
    );

    let (outlook, outlook_shape, outlook_color) = outlook_status(row.outlook);
    // An unknown audience gives its reason where the count would be.
    let events =
        unknown_figure(row).unwrap_or_else(|| thousands(u64::from(row.current_event_count)));
    let mut rows: Vec<(&str, String)> = Vec::new();
    if p.fonts.width(&events, px) <= value_room(p, "Events now") {
        rows.push(("Events now", events));
    } else {
        rows.push(("Events now", String::new()));
        rows.push(("", events));
    }
    // With no widespread harm established, who reports what is there; the
    // strategic row gives way to it, keeping R02's six rows.
    let reports = reported_by(row);
    if let Some(reports) = &reports {
        if p.fonts.width(reports, px) <= value_room(p, "Reports") {
            rows.push(("Reports", reports.clone()));
        } else {
            rows.push(("Reports", String::new()));
            rows.push(("", reports.clone()));
        }
    }
    // The outlook and its 48 px blend share the label's row when they fit
    // beside it (R02 sets label and value on one row); a long outlook
    // takes the row below, right-aligned, rather than being cut.
    let outlook = upper(outlook);
    let beside = value_room(p, "Outlook") - OUTLOOK_ART;
    let outlook_index = if p.fonts.width(&outlook, px) <= beside {
        rows.push(("Outlook", outlook));
        rows.len() - 1
    } else {
        rows.push(("Outlook", String::new()));
        rows.push(("", outlook));
        rows.len() - 1
    };
    rows.push(("Action", action_value(p, row)));
    if reports.is_none()
        && let Some(strategic) = strategic_label(row.strategic_significance)
    {
        rows.push(("Strategic", upper(strategic)));
    }
    rows.push(("As of", evidence_value(row)));
    for (index, (label, value)) in rows.iter().enumerate() {
        let baseline = big_row(index) - 34.0;
        let end = p.text(&upper(label), MEASURE_LEFT, baseline, px, CREAM);
        // One character cell between label and value (the table gutter);
        // the outlook row's label is its value, with no gutter to keep.
        let gutter = if label.is_empty() {
            0.0
        } else {
            super::item::PITCH
        };
        let room = RIGHT - end - gutter;
        let room = if index == outlook_index {
            room - OUTLOOK_ART
        } else {
            room
        };
        if !p.fits_whole(value, px, room) {
            continue;
        }
        let left = p.text_right(value, RIGHT, baseline, px, WHITE);
        if index == outlook_index {
            // The outlook's own blend at 48 px, its mark when the art is
            // missing.
            let style = ForecastLexicon::builtin()
                .style(ForecastLexicon::builtin().outlook(row.outlook).class);
            match art(context, style, 48) {
                Some((_, icon, true)) => {
                    p.icon(icon, left as i32 - 54, baseline as i32 - 50, 1);
                }
                _ => p.shape(
                    outlook_shape,
                    left - 30.0,
                    baseline - 22.0,
                    18.0,
                    outlook_color,
                ),
            }
        }
    }
}

// R03: three tall bordered panels.
pub(super) const PANEL_TOP: f32 = TOP + 4.0;
const PANEL_GAP: f32 = 34.0;
const PANEL_FILL_HI: Rgb = [0x3a, 0x5c, 0xc4];
const PANEL_FILL_LO: Rgb = [0x1a, 0x32, 0x86];
const PANEL_LEADING: f32 = 48.0;

/// Draw the bordered box of R03 panel `index` (of three) in a banded
/// `fill`, with its drop shadow; returns its left edge and width.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "three panels inside the 1920px frame"
)]
pub(super) fn panel_box(p: &mut Painter, index: usize, fill: (Rgb, Rgb)) -> (f32, f32) {
    let width = (RIGHT - LEFT - 2.0 * PANEL_GAP) / PANELS as f32;
    let left = LEFT + index as f32 * (width + PANEL_GAP);
    let (box_x, box_y, box_w, box_h) = (
        left as i32,
        PANEL_TOP as i32,
        width as i32,
        (body_bottom(p) - PANEL_TOP) as i32,
    );
    p.rect(box_x + 6, box_y + 6, box_w, box_h, BEVEL_DARK);
    p.bands(box_x, box_y, box_w, box_h, fill.0, fill.1, 34);
    p.outline(box_x, box_y, box_w, box_h, 3, BEVEL_LIGHT);
    p.outline(box_x + 3, box_y + 3, box_w - 6, box_h - 6, 2, PANEL_FRAME);
    (left, width)
}

/// One audience panel (R03): audience at the top, a small shaded icon, the
/// observed condition, then the threat outlook and the evidence time.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    reason = "three panels and sprites at most 256px per side at scale three fit the 1920x1080 frame"
)]
fn panel(p: &mut Painter, context: &PageContext, row: &ScopeAssessment, index: usize) {
    let (left, width) = panel_box(p, index, (PANEL_FILL_HI, PANEL_FILL_LO));
    let center = left + width / 2.0;
    let room = width - 40.0;

    // The audience on one row: "CRITICAL INFRASTRUCTURE" steps down to the
    // credits' 36 px role rather than wrapping, since two rows of 42 px
    // lettering between the panel top and the icon collide.
    let scope = upper(row.scope.label());
    let px = p
        .fit(&scope, &[BODY_PX, SMALL_PX], room)
        .unwrap_or(SMALL_PX);
    if p.fits_whole(&scope, px, room) {
        p.text_center(&scope, center, PANEL_TOP + 64.0, px, TITLE_YELLOW);
    }
    let (label, shape, color) = row_status(row);
    // The 96 px sky icon at its own size fills the room between the
    // audience and "NOW"; the Mosaic stand-in at three times (60x66 px).
    match condition_art(context, row) {
        Some((id, icon, true)) => {
            let x = center as i32 - icon.width as i32 / 2;
            p.looped_icon(context.icons, &id, icon, (x, PANEL_TOP as i32 + 98), 1);
        }
        Some((_, icon, false)) => {
            let x = center as i32 - (icon.width * 3) as i32 / 2;
            p.icon(icon, x, PANEL_TOP as i32 + 104, 3);
        }
        None => p.shape(shape, center, PANEL_TOP + 137.0, 30.0, color),
    }

    let mut y = PANEL_TOP + 218.0;
    p.text_center("NOW", center, y, META_PX, HEADING_INK);
    let (lines, _) = p.fonts.wrap(&upper(label), BODY_PX, &[room], 2);
    y += 44.0;
    for (n, line) in lines.iter().enumerate() {
        p.text_center(line, center, y + n as f32 * PANEL_LEADING, BODY_PX, WHITE);
    }
    // Under "UNKNOWN", its reason, as the forecast's unknown sky says it.
    if let Some(figure) = unknown_figure(row)
        && p.fits_whole(&figure, SMALL_PX, room)
    {
        let baseline = y + lines.len() as f32 * PANEL_LEADING - 4.0;
        p.text_center(&figure, center, baseline, SMALL_PX, CREAM);
    }

    let mut y = PANEL_TOP + 350.0;
    p.text_center("OUTLOOK", center, y, META_PX, HEADING_INK);
    let (label, shape, color) = outlook_status(row.outlook);
    let mark = 44.0;
    let (lines, _) = p.fonts.wrap(&upper(label), BODY_PX, &[room - mark], 2);
    y += 44.0;
    for (n, line) in lines.iter().enumerate() {
        let line_width = p.measure(line, BODY_PX);
        let baseline = y + n as f32 * PANEL_LEADING;
        if n == 0 {
            let x = center - f32::midpoint(line_width, mark);
            p.shape(shape, x + 16.0, baseline - 15.0, 16.0, color);
            p.text(line, x + mark, baseline, BODY_PX, WHITE);
        } else {
            p.text_center(line, center, baseline, BODY_PX, WHITE);
        }
    }
    let evidence = as_of(row);
    if !p.fits_whole(&evidence, META_PX, room) {
        return;
    }
    p.text_center(&evidence, center, body_bottom(p) - 22.0, META_PX, PALE_BLUE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_audience_gives_its_reason_and_a_known_one_none() {
        let mut row = ScopeAssessment::unknown(station_contracts::publication::Scope::Enterprise);
        assert_eq!(row.unknown_reason, Some(UnknownReason::NoCoverage));
        assert_eq!(unknown_figure(&row).as_deref(), Some("NO COVERAGE"));
        row.unknown_reason = None;
        assert_eq!(unknown_figure(&row).as_deref(), Some("NO REASON STATED"));
        row.current = CurrentCondition::NoNewReports;
        assert_eq!(unknown_figure(&row), None);
    }

    #[test]
    fn an_unmonitored_audience_reads_not_monitored_with_its_reason() {
        let mut row = ScopeAssessment::unknown(station_contracts::publication::Scope::Enterprise);
        assert_eq!(row_status(&row).0, "Unknown");
        row.unknown_reason = Some(UnknownReason::NotMonitored);
        assert_eq!(row_status(&row).0, "Not monitored");
        assert_eq!(
            unknown_figure(&row).as_deref(),
            Some("NO PUBLIC STATUS FEED")
        );
    }

    #[test]
    fn the_strategic_row_has_a_value_only_when_evidence_states_one() {
        assert_eq!(strategic_label(StrategicSignificance::Unknown), None);
        assert_eq!(
            strategic_label(StrategicSignificance::Potential),
            Some("Potential")
        );
    }
}
