use super::cg::{body_bottom, measure_row, upper};
use super::chrome::{
    BODY_PX, HEADING_INK, LEFT, META_PX, PRIMARY_PX, RIGHT, SECONDARY_PX, TOP, day_month, thousands,
};
use crate::PageContext;
use crate::canvas::{
    ALERT_RED, BEVEL_DARK, BEVEL_LIGHT, CREAM, GOLD, GRAY, PALE_BLUE, PANEL_FRAME, Painter, Rgb,
    Shape, TITLE_YELLOW, WARNING_ORANGE, WHITE,
};
use crate::text::Face::Display;
use station_contracts::publication::{
    ActionUrgency, CurrentCondition, ScopeAssessment, StrategicSignificance, ThreatOutlook,
};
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

/// Development glyph shown as the dominant condition illustration.
fn condition_icon(condition: CurrentCondition) -> &'static str {
    match condition {
        CurrentCondition::Unknown => "mosaic.unknown",
        CurrentCondition::NoNewReports | CurrentCondition::NoWidespreadHarmEstablished => {
            "mosaic.computer"
        }
        CurrentCondition::Recovering => "mosaic.update",
        CurrentCondition::LocalizedIncident => "mosaic.notice",
        CurrentCondition::SevereObserved => "mosaic.advisory",
    }
}

/// Label of the recommended response. Urgency has its own words, never a
/// condition mark (04 "Semantic presentation").
fn urgency_label(urgency: ActionUrgency) -> &'static str {
    match urgency {
        ActionUrgency::Unknown => "Unknown",
        ActionUrgency::Recommended => "Action recommended",
        ActionUrgency::Required => "Action required",
    }
}

fn strategic_label(significance: StrategicSignificance) -> &'static str {
    match significance {
        StrategicSignificance::Unknown => "Unknown",
        StrategicSignificance::Potential => "Potential",
        StrategicSignificance::Realized => "Realized",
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
const PANELS: usize = 3;

/// How many assessment rows a conditions page draws: one audience as the
/// dominant page (R02), otherwise up to three panels (R03).
pub(super) fn fitted(rows: usize) -> usize {
    if rows == 1 { 1 } else { PANELS }
}

pub(super) fn conditions(p: &mut Painter, context: &PageContext, rows: &[ScopeAssessment]) {
    match rows {
        [] => {
            p.text_center(
                Display,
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

// R02: the illustration column and the measurement column.
const ILLUSTRATION_CENTER: f32 = 444.0;
const ILLUSTRATION_ROOM: f32 = 600.0;
const MEASURE_LEFT: f32 = 820.0;

/// One audience (R02): the observed condition as a dominant integer-scaled
/// illustration with its words, and a compact measurement column.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    reason = "sprites are at most 256px per side at scale eight, inside the 1920x1080 frame"
)]
fn dominant(p: &mut Painter, context: &PageContext, row: &ScopeAssessment) {
    let (label, shape, color) = current_status(row.current);
    let label = upper(label);
    let (lines, _) = p
        .fonts
        .wrap(Display, &label, PRIMARY_PX, &[ILLUSTRATION_ROOM], 2);
    let mut y = TOP + 70.0;
    for line in &lines {
        p.text_center(Display, line, ILLUSTRATION_CENTER, y, PRIMARY_PX, WHITE);
        y += 64.0;
    }
    let scale = 8;
    let icon_top = (TOP + 120.0 + 64.0 * (lines.len().max(1) - 1) as f32) as i32;
    match context.icons.get(condition_icon(row.current)) {
        Some(icon) => {
            let left = ILLUSTRATION_CENTER as i32 - (icon.width * scale) as i32 / 2;
            p.icon(icon, left, icon_top, scale);
        }
        // No artwork: the status mark at the same size.
        None => p.shape(
            shape,
            ILLUSTRATION_CENTER,
            icon_top as f32 + 88.0,
            80.0,
            color,
        ),
    }
    p.text_center(
        Display,
        "OBSERVED NOW",
        ILLUSTRATION_CENTER,
        body_bottom(p) - 30.0,
        META_PX,
        HEADING_INK,
    );
    p.rect(
        MEASURE_LEFT as i32 - 40,
        TOP as i32 + 4,
        2,
        (body_bottom(p) - TOP) as i32,
        PANEL_FRAME,
    );

    let scope = upper(row.scope.label());
    p.text(
        Display,
        &scope,
        MEASURE_LEFT,
        TOP + 60.0,
        SECONDARY_PX,
        TITLE_YELLOW,
    );
    let span = (MEASURE_LEFT, RIGHT);
    let ink = (CREAM, WHITE);
    let count = |n: u32| thousands(u64::from(n));
    let (outlook, outlook_shape, outlook_color) = outlook_status(row.outlook);
    let rows: [(&str, String); 6] = [
        ("Events observed", count(row.current_event_count)),
        ("Threat outlook", upper(outlook)),
        ("Outlook events", count(row.outlook_event_count)),
        ("Action urgency", upper(urgency_label(row.action_urgency))),
        (
            "Strategic",
            upper(strategic_label(row.strategic_significance)),
        ),
        ("Evidence", as_of(row).replace("AS OF ", "")),
    ];
    for (index, (label, value)) in rows.iter().enumerate() {
        let baseline = TOP + 140.0 + index as f32 * 64.0;
        let left = measure_row(p, label, value, span, baseline, ink);
        if index == 1 {
            p.shape(
                outlook_shape,
                left - 30.0,
                baseline - 15.0,
                16.0,
                outlook_color,
            );
        }
    }
}

// R03: three tall bordered panels.
const PANEL_TOP: f32 = TOP + 4.0;
const PANEL_GAP: f32 = 34.0;
const PANEL_FILL_HI: Rgb = [0x3a, 0x5c, 0xc4];
const PANEL_FILL_LO: Rgb = [0x1a, 0x32, 0x86];
const PANEL_LEADING: f32 = 48.0;

/// One audience panel (R03): audience at the top, a small shaded icon, the
/// observed condition, then the threat outlook and the evidence time.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    reason = "three panels and sprites at most 256px per side at scale three fit the 1920x1080 frame"
)]
fn panel(p: &mut Painter, context: &PageContext, row: &ScopeAssessment, index: usize) {
    let width = (RIGHT - LEFT - 2.0 * PANEL_GAP) / PANELS as f32;
    let left = LEFT + index as f32 * (width + PANEL_GAP);
    let (box_x, box_y, box_w, box_h) = (
        left as i32,
        PANEL_TOP as i32,
        width as i32,
        (body_bottom(p) - PANEL_TOP) as i32,
    );
    p.rect(box_x + 6, box_y + 6, box_w, box_h, BEVEL_DARK);
    p.bands(box_x, box_y, box_w, box_h, PANEL_FILL_HI, PANEL_FILL_LO, 34);
    p.outline(box_x, box_y, box_w, box_h, 3, BEVEL_LIGHT);
    p.outline(box_x + 3, box_y + 3, box_w - 6, box_h - 6, 2, PANEL_FRAME);
    let center = left + width / 2.0;
    let room = width - 40.0;

    let scope = upper(row.scope.label());
    let (lines, _) = p.fonts.wrap(Display, &scope, BODY_PX, &[room], 2);
    let first = if lines.len() > 1 {
        PANEL_TOP + 46.0
    } else {
        PANEL_TOP + 64.0
    };
    for (n, line) in lines.iter().enumerate() {
        p.text_center(
            Display,
            line,
            center,
            first + n as f32 * 44.0,
            BODY_PX,
            TITLE_YELLOW,
        );
    }
    let scale = 3;
    let (label, shape, color) = current_status(row.current);
    let icon_top = PANEL_TOP as i32 + 104;
    match context.icons.get(condition_icon(row.current)) {
        Some(icon) => {
            let x = center as i32 - (icon.width * scale) as i32 / 2;
            p.icon(icon, x, icon_top, scale);
        }
        None => p.shape(shape, center, icon_top as f32 + 33.0, 30.0, color),
    }

    let mut y = PANEL_TOP + 210.0;
    p.text_center(Display, "NOW", center, y, META_PX, HEADING_INK);
    let (lines, _) = p.fonts.wrap(Display, &upper(label), BODY_PX, &[room], 2);
    y += 44.0;
    for (n, line) in lines.iter().enumerate() {
        p.text_center(
            Display,
            line,
            center,
            y + n as f32 * PANEL_LEADING,
            BODY_PX,
            WHITE,
        );
    }

    let mut y = PANEL_TOP + 350.0;
    p.text_center(Display, "OUTLOOK", center, y, META_PX, HEADING_INK);
    let (label, shape, color) = outlook_status(row.outlook);
    let mark = 44.0;
    let (lines, _) = p
        .fonts
        .wrap(Display, &upper(label), BODY_PX, &[room - mark], 2);
    y += 44.0;
    for (n, line) in lines.iter().enumerate() {
        let line_width = p.measure(Display, line, BODY_PX);
        let baseline = y + n as f32 * PANEL_LEADING;
        if n == 0 {
            let x = center - f32::midpoint(line_width, mark);
            p.shape(shape, x + 16.0, baseline - 15.0, 16.0, color);
            p.text(Display, line, x + mark, baseline, BODY_PX, WHITE);
        } else {
            p.text_center(Display, line, center, baseline, BODY_PX, WHITE);
        }
    }
    let evidence = as_of(row);
    if !p.fits_whole(Display, &evidence, META_PX, room) {
        return;
    }
    p.text_center(
        Display,
        &evidence,
        center,
        body_bottom(p) - 22.0,
        META_PX,
        PALE_BLUE,
    );
}
