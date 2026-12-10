use super::cg::{HEADER, LEADING, measure_row, row, upper};
use super::chrome::{
    BODY_PX, HEADING_INK, LEFT, META_PX, PRIMARY_PX, RIGHT, SECONDARY_PX, TOP, column_header, stamp,
};
use crate::canvas::{
    CREAM, GOLD, GRAY, PALE_BLUE, Painter, Rgb, Shape, TITLE_YELLOW, WARNING_ORANGE, WHITE,
};
use station_contracts::publication::{Obligation, PatchItem, Recommendation};
use station_contracts::scene::{SourceRow, SourceState};
use station_products::time;

// Patch board columns (R04, R03).
const PATCH_FIXED_X: f32 = 960.0;

/// Patch outlook: aligned rows of product, fixed version and dated action
/// (R04); a page with a single item is its detail page.
pub(super) fn patches(p: &mut Painter, items: &[PatchItem]) {
    match items {
        [item] => detail(p, item),
        _ => board(p, items),
    }
}

fn board(p: &mut Painter, items: &[PatchItem]) {
    column_header(
        p,
        &[
            ("VENDOR AND PRODUCT", LEFT),
            ("FIXED VERSION", PATCH_FIXED_X),
            ("DEADLINE", -RIGHT),
        ],
    );
    for (index, item) in items.iter().enumerate() {
        let y = row(index);
        let (deadline, color) = match &item.deadline {
            Some(date) => (date.as_str(), WARNING_ORANGE),
            None => ("NONE STATED", GRAY),
        };
        let deadline_left = p.text_right(deadline, RIGHT, y, BODY_PX, color);
        if item.deadline.is_some() {
            p.shape(
                Shape::Diamond,
                deadline_left - 26.0,
                y - 15.0,
                14.0,
                WARNING_ORANGE,
            );
        }
        // Vendor, product and version stay exactly as published.
        let what = format!("{} {}", item.vendor, item.product);
        p.text_whole(&what, LEFT, y, BODY_PX, PATCH_FIXED_X - LEFT - 32.0, WHITE);
        let (fix, color) = match &item.fixed_version {
            Some(version) => (version.as_str(), CREAM),
            None => ("NOT STATED", GRAY),
        };
        p.text_whole(
            fix,
            PATCH_FIXED_X,
            y,
            BODY_PX,
            deadline_left - PATCH_FIXED_X - 56.0,
            color,
        );
    }
}

fn obligation(recommendation: &Recommendation) -> &'static str {
    match recommendation.obligation {
        Obligation::Recommendation => "RECOMMENDATION",
        Obligation::Policy => "POLICY",
        Obligation::Requirement => "REQUIREMENT",
        Obligation::Unknown => "NOT STATED",
    }
}

/// One fix (R02 measurement column): advisory identifier, product as
/// published, then version, deadline, publication time and the CVEs, and
/// the issuer's recommendation in words when there is one.
#[expect(
    clippy::cast_precision_loss,
    reason = "the detail page has at most four measurement rows and two action lines"
)]
fn detail(p: &mut Painter, item: &PatchItem) {
    let room = RIGHT - LEFT;
    let px = p
        .fit(
            &item.advisory_id,
            &[PRIMARY_PX, SECONDARY_PX, BODY_PX],
            room,
        )
        .unwrap_or(BODY_PX);
    p.text_whole(&item.advisory_id, LEFT, TOP + 64.0, px, room, TITLE_YELLOW);
    let what = format!("{} {}", item.vendor, item.product);
    let px = p
        .fit(&what, &[SECONDARY_PX, BODY_PX], room)
        .unwrap_or(BODY_PX);
    p.text_whole(&what, LEFT, TOP + 124.0, px, room, WHITE);

    let published = item.published_unix.map_or_else(
        || "NOT STATED".to_string(),
        |t| time::stamp(t).to_uppercase(),
    );
    let cves = if item.cve_ids.is_empty() {
        "NONE LISTED".to_string()
    } else {
        // Every identifier, at body size, 36 px or 30 px; a list that fits
        // none fails validation in `measure_row`.
        upper(&item.cve_ids.join(", "))
    };
    let rows = [
        (
            "Fixed version",
            item.fixed_version
                .clone()
                .unwrap_or_else(|| "NOT STATED".into()),
        ),
        (
            "Deadline",
            item.deadline
                .clone()
                .unwrap_or_else(|| "NONE STATED".into()),
        ),
        ("Published", published),
        ("CVEs", cves),
    ];
    let span = (LEFT, RIGHT);
    for (index, (label, value)) in rows.iter().enumerate() {
        let baseline = TOP + 200.0 + index as f32 * 64.0;
        let left = measure_row(p, label, value, span, baseline, (HEADING_INK, WHITE));
        if index == 1 && item.deadline.is_some() {
            p.shape(
                Shape::Diamond,
                left - 26.0,
                baseline - 15.0,
                14.0,
                WARNING_ORANGE,
            );
        }
    }
    if let Some(recommendation) = &item.recommendation {
        let y = TOP + 200.0 + 4.0 * 64.0;
        let heading = format!(
            "{}: {}",
            obligation(recommendation),
            crate::text::clean(&recommendation.issuer)
        );
        p.text_whole(&heading, LEFT, y, BODY_PX, room, GOLD);
        // The station's short sentence; the issuer's whole action is in the
        // published claim.
        let action = recommendation
            .summary
            .as_ref()
            .or(recommendation.action.as_ref());
        if let Some(action) = action {
            let (lines, _) = p.fonts.wrap(&upper(action), BODY_PX, &[room], 1);
            for (index, line) in lines.iter().enumerate() {
                p.text(line, LEFT, y + LEADING * (index + 1) as f32, BODY_PX, CREAM);
            }
        }
    }
}

/// Label, mark and colour of a source's state; each has its own mark so
/// nothing is told apart by colour alone.
pub fn source_state(state: SourceState) -> (&'static str, Shape, Rgb) {
    match state {
        SourceState::Ok => ("OK", Shape::Ring, PALE_BLUE),
        SourceState::Stale => ("STALE", Shape::TriangleOutline, GOLD),
        SourceState::NotYetReported => ("NOT YET REPORTED", Shape::Question, GRAY),
        SourceState::Disabled => ("DISABLED", Shape::Square, GRAY),
    }
}

/// Source availability as aligned rows (R04), under an explicit "not an
/// all-clear" heading. When every listed source reports current data the
/// heading says they have nothing new, never that there is no current data.
pub(super) fn source_status(p: &mut Painter, product_title: &str, sources: &[SourceRow]) {
    p.shape(Shape::Question, LEFT + 26.0, TOP + 34.0, 26.0, GOLD);
    let x = LEFT + 74.0;
    let all_current = !sources.is_empty() && sources.iter().all(|s| s.state == SourceState::Ok);
    let (heading, note) = if all_current {
        (
            "No new reports",
            "NOT AN ALL-CLEAR. NO REPORT IS NOT THE SAME AS NO RISK.",
        )
    } else {
        (
            "No current data",
            "NOT AN ALL-CLEAR. CONDITIONS ARE UNKNOWN UNTIL SOURCES REPORT.",
        )
    };
    let heading = upper(&format!("{heading}: {product_title}"));
    p.text_whole(
        &heading,
        x,
        TOP + 52.0,
        SECONDARY_PX,
        RIGHT - x,
        TITLE_YELLOW,
    );
    p.text(note, x, TOP + 100.0, META_PX, CREAM);

    const STATUS_X: f32 = 960.0;
    const LAST_X: f32 = 1400.0;
    let header = HEADER + 128.0;
    for (label, at) in [
        ("SOURCE", LEFT),
        ("STATUS", STATUS_X),
        ("LAST SUCCESS", LAST_X),
    ] {
        p.text(label, at, header, META_PX, HEADING_INK);
    }
    if sources.is_empty() {
        p.text(
            "NO SOURCE IS REGISTERED FOR THIS SEGMENT.",
            LEFT,
            header + 70.0,
            BODY_PX,
            WHITE,
        );
        return;
    }
    // Five rows end above the footer, raised or not.
    let pitch = if p.raise > 0.0 { 56.0 } else { 62.0 };
    for (index, source) in (0u8..).zip(sources) {
        let y = header + 64.0 + f32::from(index) * pitch;
        // Source names step down to the metadata size rather than being cut.
        let room = STATUS_X - LEFT - 24.0;
        let px = p
            .fit(&source.display_name, &[BODY_PX, 36.0, META_PX], room)
            .unwrap_or(META_PX);
        p.text_whole(&source.display_name, LEFT, y, px, room, WHITE);
        let (label, shape, color) = source_state(source.state);
        p.shape(shape, STATUS_X + 16.0, y - 15.0, 16.0, color);
        p.text(label, STATUS_X + 46.0, y, 36.0, WHITE);
        let last = source
            .last_success_unix
            .map_or_else(|| "NEVER".to_string(), |t| upper(&stamp(Some(t))));
        p.text(&last, LAST_X, y, 36.0, PALE_BLUE);
    }
}
