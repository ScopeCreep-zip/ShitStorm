use super::cg::{
    HEADER, PERIOD, TABLE_ROWS, big_row, cell, cell_rows, date, period_line, period_lines,
    period_pair, upper,
};
use super::chrome::{
    BODY_PX, DOT, HEADING_INK, LEFT, META_PX, RIGHT, SECONDARY_PX, TOP, column_header, stamp,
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
        [item] if detail_lines(p.fonts, item, p.today_unix) <= period_lines(p) => detail(p, item),
        _ => board(p, items),
    }
}

/// The product cell: the row less the date column ("10 DEC") and a blank
/// cell.
const PRODUCT_CELL: f32 = RIGHT - LEFT - 8.0 * super::item::PITCH;

/// Vendor and product, exactly as published.
fn what(item: &PatchItem) -> String {
    format!("{} {}", item.vendor, item.product)
}

/// What is known of the remedy, under the product: the fixed version when
/// stated, else the issuer's action; no row at all when neither is known
/// (an empty "FIXED NOT STATED" cell says nothing).
fn board_remedy(fonts: &mut Fonts, item: &PatchItem) -> Vec<String> {
    let text = match remedy(item) {
        Some(Remedy::Fixed(version)) => format!("FIXED IN {}", upper(version)),
        Some(Remedy::Action(_, action)) => upper(action),
        None => return Vec::new(),
    };
    action_rows(fonts, &text)
}

/// Rows an item takes on the board.
fn board_rows(fonts: &mut Fonts, item: &PatchItem) -> usize {
    cell_rows(fonts, &what(item), PRODUCT_CELL).min(PRODUCT_ROWS) + board_remedy(fonts, item).len()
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
        rows += board_rows(fonts, item);
        if rows > TABLE_ROWS {
            break;
        }
        fitted += 1;
    }
    fitted.max(1)
}

/// The board in the period lettering (R04 at R08's size): the product,
/// wrapping onto a second row, with its deadline at the right; under it
/// the fixed version or the issuer's action, whichever is known.
fn board(p: &mut Painter, items: &[PatchItem]) {
    let px = PERIOD.px;
    // Catalog due dates bind US federal agencies alone; the heading says so
    // when every dated row is one.
    let federal = items.iter().filter(|i| i.deadline.is_some()).all(exploited);
    let due = if federal { "US DUE" } else { "DEADLINE" };
    column_header(p, &[("VENDOR AND PRODUCT", LEFT), (due, -RIGHT)]);
    let mut index = 0;
    for item in items {
        let y = big_row(index);
        if let Some(iso) = &item.deadline {
            let deadline = date(iso, p.today_unix).unwrap_or_else(|| iso.clone());
            p.text_right(&deadline, RIGHT, y, px, WARNING_ORANGE);
        }
        for line in cell(p.fonts, &what(item), PRODUCT_CELL, PRODUCT_ROWS) {
            p.text(&line, LEFT, big_row(index), px, WHITE);
            index += 1;
        }
        for line in board_remedy(p.fonts, item) {
            p.text(&line, LEFT, big_row(index), px, CREAM);
            index += 1;
        }
    }
}

/// The fix's CVEs in rows of at most three whole identifiers that share
/// the period line (docs/08 C12 "Page budgets").
const CVES_PER_ROW: usize = 3;

fn cve_rows(fonts: &mut Fonts, item: &PatchItem) -> Vec<String> {
    // The advisory identifier heads the page; a CVE that is the same
    // identifier is not said twice.
    let ids = item.cve_ids.iter().filter(|id| **id != item.advisory_id);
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
/// two lines), the fix or action, the recommendations and the CVE rows.
const PRODUCT_LINES: usize = 2;

fn detail_lines(fonts: &mut Fonts, item: &PatchItem, today_unix: i64) -> usize {
    1 + cell_rows(fonts, &what(item), RIGHT - LEFT).min(PRODUCT_LINES)
        + remedy_rows(fonts, item).len()
        + guidance(item, today_unix).len()
        + cve_rows(fonts, item).len()
}

/// Lines the issuer's action may take ("CISA: APPLY VENDOR MITIGATIONS /
/// OR STOP USING THE PRODUCT").
const ACTION_LINES: usize = 2;

/// The fix line, or the action led by its issuer on up to two lines; an
/// action longer than that is not drawn and the page is a one-row board.
fn remedy_rows(fonts: &mut Fonts, item: &PatchItem) -> Vec<String> {
    match remedy(item) {
        Some(Remedy::Fixed(version)) => vec![version.to_string()],
        Some(Remedy::Action(issuer, action)) => action_rows(
            fonts,
            &upper(&format!("{}: {action}", crate::text::clean(issuer))),
        ),
        None => Vec::new(),
    }
}

/// An action on up to two lines, the catalog's alternative ("OR STOP
/// USING THE PRODUCT") on its own line when both fit; none when it needs
/// more.
fn action_rows(fonts: &mut Fonts, text: &str) -> Vec<String> {
    let width = RIGHT - LEFT;
    if let Some((first, alternative)) = text.split_once(" OR ") {
        let alternative = format!("OR {alternative}");
        if fonts.width(first, PERIOD.px) <= width && fonts.width(&alternative, PERIOD.px) <= width {
            return vec![first.to_string(), alternative];
        }
    }
    let (rows, cut) = fonts.wrap(text, PERIOD.px, &[width], ACTION_LINES);
    if cut { Vec::new() } else { rows }
}

/// Whether CISA's catalog lists the fix's flaw: its due date binds US
/// federal agencies (BOD 26-04), which only a catalog listing, observed
/// exploitation, sets.
fn exploited(item: &PatchItem) -> bool {
    item.recommendation.as_ref().is_some_and(|r| {
        r.obligation == Obligation::Requirement
            && r.affected_population
                .as_deref()
                .is_some_and(|p| p.to_ascii_lowercase().starts_with("u.s. federal"))
    })
}

/// The fix line: the fixed version when one is published, otherwise what
/// the issuer asks ("APPLY VENDOR MITIGATIONS"), otherwise nothing; never
/// a "NOT STATED" version.
enum Remedy<'a> {
    Fixed(&'a str),
    /// The issuer and its action's screen form.
    Action(&'a str, &'a str),
}

fn remedy(item: &PatchItem) -> Option<Remedy<'_>> {
    if let Some(version) = item.fixed_version.as_deref() {
        return Some(Remedy::Fixed(version));
    }
    item.recommendation
        .iter()
        .chain(&item.organization_recommendation)
        .find_map(|r| Some(Remedy::Action(&r.issuer, r.display_action.as_deref()?)))
}

/// Who a recommendation addresses, short enough to share its line: the
/// KEV population (U.S. federal civilian agencies, BOD 26-04) as "US
/// AGENCIES", the issuer's recommendation to every other organization as
/// "ALL ORGANIZATIONS", any other population as published.
fn addressee(r: &Recommendation, everyone: bool) -> Option<String> {
    let population = r.affected_population.as_deref();
    if population.is_some_and(|p| p.to_ascii_lowercase().starts_with("u.s. federal")) {
        Some("US AGENCIES".to_string())
    } else if everyone {
        Some("ALL ORGANIZATIONS".to_string())
    } else {
        population.map(|p| upper(&crate::text::clean(p)))
    }
}

/// Each recommendation as one readable line: who, what is asked of them
/// and by when ("US AGENCIES: REQUIRED BY 10 DEC", "ALL ORGANIZATIONS:
/// RECOMMENDED"), dropping the date, then naming the issuer instead of
/// the population, when a longer form exceeds the period line.
fn guidance(item: &PatchItem, today_unix: i64) -> Vec<String> {
    let line = |r: &Recommendation, everyone: bool| {
        let word = match r.obligation {
            Obligation::Requirement => "REQUIRED",
            Obligation::Policy => "POLICY",
            Obligation::Recommendation => "RECOMMENDED",
            Obligation::Unknown => "GUIDANCE",
        };
        let by = r.deadline.as_deref().and_then(|d| date(d, today_unix));
        let who = addressee(r, everyone);
        let candidates = [
            who.as_ref()
                .zip(by.as_ref())
                .map(|(who, by)| format!("{who}: {word} BY {by}")),
            who.as_ref().map(|who| format!("{who}: {word}")),
        ];
        candidates
            .into_iter()
            .flatten()
            .find(|line| line.chars().count() <= super::item::MAX_CHARS)
            .unwrap_or_else(|| format!("{word} BY {}", upper(&crate::text::clean(&r.issuer))))
    };
    item.recommendation
        .iter()
        .map(|r| line(r, false))
        .chain(
            item.organization_recommendation
                .iter()
                .map(|r| line(r, true)),
        )
        .collect()
}

/// One fix in the period lettering, in the agency order (product, status,
/// action): the product as published, the advisory identifier with
/// "EXPLOITED" for a catalog listing, the fixed version or the issuer's
/// action led by its name, who the recommendations bind and by when, and
/// any further CVEs. No bare due date: every deadline names whom it binds.
fn detail(p: &mut Painter, item: &PatchItem) {
    let px = PERIOD.px;
    let room = RIGHT - LEFT;
    let mut line = 0;
    for text in cell(p.fonts, &what(item), room, PRODUCT_LINES) {
        p.text(&text, LEFT, period_line(line), px, WHITE);
        line += 1;
    }
    let id = if exploited(item) {
        format!("{}{DOT}EXPLOITED", item.advisory_id)
    } else {
        item.advisory_id.clone()
    };
    p.text_whole(&id, LEFT, period_line(line), px, room, TITLE_YELLOW);
    line += 1;
    let fixed = matches!(remedy(item), Some(Remedy::Fixed(_)));
    for text in remedy_rows(p.fonts, item) {
        if fixed {
            period_pair(p, "Fixed", &text, period_line(line));
        } else {
            p.text_whole(&text, LEFT, period_line(line), px, room, CREAM);
        }
        line += 1;
    }
    for text in guidance(item, p.today_unix) {
        p.text_whole(&text, LEFT, period_line(line), px, room, GOLD);
        line += 1;
    }
    for (index, row) in cve_rows(p.fonts, item).iter().enumerate() {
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
/// A coverage page measures news volume, not risk, so its heading speaks
/// of figures and never of an all-clear (docs/08 "Broadcast wording").
/// Returns the page's footer note.
pub(super) fn source_status(
    p: &mut Painter,
    product_title: &str,
    sources: &[SourceRow],
    coverage: bool,
) -> &'static str {
    let footer = if coverage {
        super::trends::MEDIA_CAVEAT
    } else {
        "Unknown is not the same as safe."
    };
    p.shape(Shape::Question, LEFT + 26.0, TOP + 34.0, 26.0, GOLD);
    let x = LEFT + 74.0;
    let all_current = !sources.is_empty() && sources.iter().all(|s| s.state == SourceState::Ok);
    let (heading, note) = match (coverage, all_current) {
        (true, true) => ("No new figures", "EVERY MONITORED SOURCE IS UP TO DATE."),
        (true, false) => (
            "Figures unavailable",
            "COVERAGE FIGURES RETURN WHEN SOURCES REPORT.",
        ),
        (false, true) => (
            "No new reports",
            "NOT AN ALL-CLEAR. NO REPORT IS NOT THE SAME AS NO RISK.",
        ),
        (false, false) => (
            "No current data",
            "NOT AN ALL-CLEAR. CONDITIONS ARE UNKNOWN UNTIL SOURCES REPORT.",
        ),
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
        return footer;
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
    footer
}
