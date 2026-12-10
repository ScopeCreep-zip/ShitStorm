use super::cg::{
    CELL, HEADER, PERIOD, TABLE_ROWS, big_row, cell, cell_rows, period_line, period_lines,
    period_pair, upper,
};
use super::chrome::{
    BODY_PX, HEADING_INK, LEFT, META_PX, RIGHT, SECONDARY_PX, TOP, column_header, stamp,
};
use crate::canvas::{
    CREAM, GOLD, GRAY, PALE_BLUE, Painter, Rgb, Shape, TITLE_YELLOW, WARNING_ORANGE, WHITE,
};
use crate::text::Fonts;
use station_contracts::publication::{Obligation, PatchItem, Recommendation};
use station_contracts::scene::{SourceRow, SourceState};

/// Rows a product may take on the patch board.
const PRODUCT_ROWS: usize = 2;

/// Patch outlook: aligned rows of product, fixed version and dated action
/// (R04); a page with a single item is its detail page.
pub(super) fn patches(p: &mut Painter, items: &[PatchItem]) {
    match items {
        // A fix whose detail does not fit the page is a one-row board.
        [item] if detail_lines(p.fonts, item) <= period_lines(p) => detail(p, item),
        _ => board(p, items),
    }
}

/// The product cell: one character narrower than a full cell, so a
/// "NOT STATED" version and a "NONE STATED" deadline share its row.
const PRODUCT_CELL: f32 = CELL - super::item::PITCH;

/// Vendor and product, exactly as published.
fn what(item: &PatchItem) -> String {
    format!("{} {}", item.vendor, item.product)
}

/// Items of a board page whose rows fit the table; one item is its detail
/// page.
pub(super) fn fitted(fonts: &mut Fonts, items: &[PatchItem]) -> usize {
    if items.len() < 2 {
        return items.len();
    }
    let mut rows = 0;
    let mut fitted = 0;
    for item in items {
        rows += cell_rows(fonts, &what(item), PRODUCT_CELL).min(PRODUCT_ROWS);
        if rows > TABLE_ROWS {
            break;
        }
        fitted += 1;
    }
    fitted.max(1)
}

/// The board in the period lettering (R04 at R08's size): product, fixed
/// version and deadline, the product wrapping onto a second row.
fn board(p: &mut Painter, items: &[PatchItem]) {
    let px = PERIOD.px;
    // One blank cell between the product and the version.
    let fixed_x = LEFT + PRODUCT_CELL + super::item::PITCH;
    column_header(
        p,
        &[
            ("VENDOR AND PRODUCT", LEFT),
            ("FIXED", fixed_x),
            ("DEADLINE", -RIGHT),
        ],
    );
    let mut index = 0;
    for item in items {
        let y = big_row(index);
        let (deadline, color) = match &item.deadline {
            Some(date) => (date.as_str(), WARNING_ORANGE),
            None => ("NONE STATED", GRAY),
        };
        let deadline_left = p.text_right(deadline, RIGHT, y, px, color);
        let (fix, color) = match &item.fixed_version {
            Some(version) => (version.as_str(), CREAM),
            None => ("NOT STATED", GRAY),
        };
        p.text_whole(fix, fixed_x, y, px, deadline_left - fixed_x - 16.0, color);
        for line in cell(p.fonts, &what(item), PRODUCT_CELL, PRODUCT_ROWS) {
            p.text(&line, LEFT, big_row(index), px, WHITE);
            index += 1;
        }
    }
}

/// The fix's CVEs in rows of at most three whole identifiers that share
/// the period line (docs/08 C12 "Page budgets").
const CVES_PER_ROW: usize = 3;

fn cve_rows(fonts: &mut Fonts, ids: &[String]) -> Vec<String> {
    if ids.is_empty() {
        return vec!["NO CVES LISTED".to_string()];
    }
    let mut rows: Vec<Vec<&str>> = Vec::new();
    for id in ids {
        let fits = rows.last().is_some_and(|row| {
            row.len() < CVES_PER_ROW
                && fonts.width(&format!("{} {id}", row.join(" ")), PERIOD.px) <= RIGHT - LEFT
        });
        match rows.last_mut() {
            Some(row) if fits => row.push(id),
            _ => rows.push(vec![id]),
        }
    }
    rows.iter().map(|row| row.join(" ")).collect()
}

/// Lines of a detail page: identifier and deadline, the product (at most
/// two lines), the fixed version and the CVE rows.
const PRODUCT_LINES: usize = 2;

fn detail_lines(fonts: &mut Fonts, item: &PatchItem) -> usize {
    1 + cell_rows(fonts, &what(item), RIGHT - LEFT).min(PRODUCT_LINES)
        + 1
        + guidance(item).len()
        + cve_rows(fonts, &item.cve_ids).len()
}

/// Who the issuer's recommendation binds ("REQUIRED: US FEDERAL
/// AGENCIES"), then what it recommends to every other organization
/// ("RECOMMENDED: ALL ORGANIZATIONS"), each its own line.
fn guidance(item: &PatchItem) -> Vec<String> {
    let line = |r: &Recommendation, everyone: Option<&str>| {
        let word = match r.obligation {
            Obligation::Requirement => "REQUIRED",
            Obligation::Policy => "POLICY",
            Obligation::Recommendation => "RECOMMENDED",
            Obligation::Unknown => "GUIDANCE",
        };
        let who = r
            .affected_population
            .as_deref()
            .map(upper)
            .or(everyone.map(str::to_string));
        // A population unstated, or too long for one line, is named by its
        // issuer; the narration says it whole.
        match who.map(|who| format!("{word}: {who}")) {
            Some(line) if line.chars().count() <= super::item::MAX_CHARS => line,
            _ => format!("{word} BY {}", upper(&crate::text::clean(&r.issuer))),
        }
    };
    item.recommendation
        .iter()
        .map(|r| line(r, None))
        .chain(
            item.organization_recommendation
                .iter()
                .map(|r| line(r, Some("ALL ORGANIZATIONS"))),
        )
        .collect()
}

/// One fix in the period lettering (R02 at R08's size): the advisory
/// identifier with its deadline, the product as published, the fixed
/// version, who the recommendations bind, and the CVEs. Publication time
/// and the recommendations' actions are spoken, not drawn (docs/08 C12
/// "Page budgets").
fn detail(p: &mut Painter, item: &PatchItem) {
    let px = PERIOD.px;
    let room = RIGHT - LEFT;
    let (deadline, color) = match &item.deadline {
        Some(date) => (format!("DUE {date}"), WARNING_ORANGE),
        None => ("NO DEADLINE".to_string(), GRAY),
    };
    if p.fits_whole(&format!("{} {deadline}", item.advisory_id), px, room) {
        p.text(&item.advisory_id, LEFT, period_line(0), px, TITLE_YELLOW);
        p.text_right(&deadline, RIGHT, period_line(0), px, color);
    }
    let mut line = 1;
    for text in cell(p.fonts, &what(item), room, PRODUCT_LINES) {
        p.text(&text, LEFT, period_line(line), px, WHITE);
        line += 1;
    }
    let fixed = item.fixed_version.as_deref().unwrap_or("NOT STATED");
    period_pair(p, "Fixed", fixed, period_line(line));
    line += 1;
    for text in guidance(item) {
        p.text_whole(&text, LEFT, period_line(line), px, room, GOLD);
        line += 1;
    }
    for (index, row) in cve_rows(p.fonts, &item.cve_ids).iter().enumerate() {
        p.text(row, LEFT, period_line(line + index), px, CREAM);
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
