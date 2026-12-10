use super::cg::{BODY_BOTTOM, LEADING, row, upper};
use super::chrome::{BODY_PX, LEFT, META_PX, RIGHT, chrome_until, column_header, footer};
use crate::canvas::{CREAM, PALE_BLUE, Painter, Rgb, Shape, TITLE_YELLOW, WARNING_ORANGE, WHITE};
use crate::map;
use crate::map::{Mark, View, WorldMap};
use crate::text::Fonts;
use crate::{PageContext, TITLE_BOTTOM, TITLE_TOP};
use station_contracts::publication::{IncidentItem, IncidentPhase, IncidentSeverity, OutageItem};
use station_contracts::scene::Page;
use station_products::time;

fn incident_status(phase: IncidentPhase) -> (&'static str, Shape, Rgb) {
    match phase {
        IncidentPhase::Disruption => ("DISRUPTION", Shape::Diamond, WARNING_ORANGE),
        IncidentPhase::Recovering => ("RECOVERING", Shape::ArrowUp, CREAM),
        IncidentPhase::Resolved => ("RESOLVED", Shape::Ring, PALE_BLUE),
    }
}

/// Blank when the provider states no severity: unknown is not shown as a
/// rating.
fn severity_word(severity: Option<IncidentSeverity>) -> &'static str {
    match severity {
        Some(IncidentSeverity::Minor) => "MINOR",
        Some(IncidentSeverity::Major) => "MAJOR",
        Some(IncidentSeverity::Critical) => "CRITICAL",
        None => "",
    }
}

/// `09:20`, UTC; the column heading or label names the zone once.
fn short_time(unix: Option<i64>) -> String {
    unix.map_or_else(
        || "NOT STATED".to_string(),
        |t| time::clock_hms(t)[..5].to_string(),
    )
}

// Incident table columns (R04). Each incident is a row of facts, then its
// title in words on the line below.
const INCIDENT_STATUS_X: f32 = 860.0;
const INCIDENT_SEVERITY_X: f32 = 1240.0;
const INCIDENT_PITCH_GAP: f32 = 20.0;

fn incident_title_lines(fonts: &mut Fonts, item: &IncidentItem) -> Vec<String> {
    fonts
        .wrap(&upper(&item.title), BODY_PX, &[RIGHT - LEFT], 2)
        .0
}

/// Incidents that fit whole, with their titles.
#[expect(
    clippy::cast_precision_loss,
    reason = "title line counts are at most two"
)]
pub(super) fn incidents_fitted(fonts: &mut Fonts, items: &[IncidentItem]) -> usize {
    let mut y = row(0);
    let mut fitted = 0;
    for item in items {
        let lines = incident_title_lines(fonts, item).len().max(1);
        let last = y + lines as f32 * LEADING;
        if last > BODY_BOTTOM && fitted > 0 {
            break;
        }
        fitted += 1;
        y = last + LEADING + INCIDENT_PITCH_GAP;
    }
    fitted.max(1)
}

/// Provider incidents carry no geography: aligned rows (R04).
#[expect(
    clippy::cast_precision_loss,
    reason = "title line counts are at most two"
)]
pub(super) fn incidents(p: &mut Painter, items: &[IncidentItem]) {
    column_header(
        p,
        &[
            ("PROVIDER", LEFT),
            ("STATUS", INCIDENT_STATUS_X),
            ("PROVIDER SEVERITY", INCIDENT_SEVERITY_X),
            ("UPDATED UTC", -RIGHT),
        ],
    );
    let mut y = row(0);
    for item in items {
        // The provider is the source of the report: step down, do not cut.
        let room = INCIDENT_STATUS_X - LEFT - 24.0;
        let px = p
            .fit(&item.provider, &[BODY_PX, 36.0, META_PX], room)
            .unwrap_or(META_PX);
        p.text_whole(&item.provider, LEFT, y, px, room, TITLE_YELLOW);
        let (label, shape, color) = incident_status(item.phase);
        p.shape(shape, INCIDENT_STATUS_X + 14.0, y - 15.0, 15.0, color);
        p.text(label, INCIDENT_STATUS_X + 42.0, y, BODY_PX, WHITE);
        p.text(
            severity_word(item.provider_severity),
            INCIDENT_SEVERITY_X,
            y,
            BODY_PX,
            WHITE,
        );
        p.text_right(&short_time(item.updated_unix), RIGHT, y, BODY_PX, CREAM);
        let lines = incident_title_lines(p.fonts, item);
        for (index, line) in lines.iter().enumerate() {
            let baseline = y + LEADING * (index + 1) as f32;
            p.text(line, LEFT, baseline, BODY_PX, PALE_BLUE);
        }
        y += LEADING * (lines.len().max(1) + 1) as f32 + INCIDENT_PITCH_GAP;
    }
}

fn outage_status(item: &OutageItem) -> (&'static str, Shape, Rgb) {
    match (&item.measured_by, item.ongoing) {
        (Some(_), _) => ("MEASURED", Shape::RingDot, map::ONGOING_FILL),
        (None, true) => ("ONGOING", Shape::Diamond, WARNING_ORANGE),
        (None, false) => ("ENDED", Shape::Ring, PALE_BLUE),
    }
}

fn outage_interval(item: &OutageItem) -> String {
    match (item.ongoing, item.started_unix, item.ended_unix) {
        (true, start, _) => format!("SINCE {}", short_time(start)),
        (false, start, end) => format!("{}-{}", short_time(start), short_time(end)),
    }
}

// Outage table columns.
const OUTAGE_CODE_X: f32 = 860.0;
const OUTAGE_STATUS_X: f32 = 1140.0;

fn joined(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// A page of outages none of which a provider or authority reported is
/// the calm radar: measured signals alone, or nothing at all.
pub(super) fn calm_page(items: &[OutageItem]) -> bool {
    items.iter().all(|i| i.measured_by.is_some())
}

/// Table rows the calm statement takes above any measured rows.
pub(super) const CALM_ROWS: usize = 2;

/// The calm radar's statement. With nothing measured the page's credits
/// are the monitors that report nothing; with measured signals it names
/// the measurement and how many places it marks.
fn calm_line(credits: &[String], measured: &[OutageItem]) -> String {
    if measured.is_empty() {
        return upper(&format!(
            "Calm: no outages reported by {}.",
            joined(credits)
        ));
    }
    let mut names: Vec<String> = Vec::new();
    for name in measured.iter().filter_map(|i| i.measured_by.clone()) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let verb = if names.len() == 1 {
        "measures"
    } else {
        "measure"
    };
    let n = measured.len();
    let countries = measured.iter().all(|i| i.entity_type == "country");
    let place = match (countries, n) {
        (true, 1) => "country",
        (true, _) => "countries",
        (false, 1) => "area",
        (false, _) => "areas",
    };
    upper(&format!(
        "Calm: no provider outages. {} {verb} connectivity drops in {n} {place}.",
        joined(&names)
    ))
}

/// Footer note of a calm radar page.
const CALM_NOTE: &str = "No report is not the same as no risk.";

/// The calm statement over the map or table, at most two lines; text that
/// does not fit is recorded and the page refused.
fn calm(
    p: &mut Painter,
    credits: &[String],
    measured: &[OutageItem],
    left: f32,
    first_baseline: f32,
    width: f32,
) {
    p.paragraph(
        &calm_line(credits, measured),
        left,
        first_baseline,
        BODY_PX,
        LEADING,
        width,
        2,
        TITLE_YELLOW,
    );
}

fn outage_row(p: &mut Painter, item: &OutageItem, y: f32) {
    p.text_whole(
        &upper(&item.entity_name),
        LEFT,
        y,
        BODY_PX,
        OUTAGE_CODE_X - LEFT - 24.0,
        WHITE,
    );
    // Codes (ISO 3166, AS numbers) exactly as published.
    p.text_whole(
        &item.entity_code,
        OUTAGE_CODE_X,
        y,
        BODY_PX,
        OUTAGE_STATUS_X - OUTAGE_CODE_X - 24.0,
        CREAM,
    );
    let (label, shape, color) = outage_status(item);
    p.shape(shape, OUTAGE_STATUS_X + 14.0, y - 15.0, 15.0, color);
    p.text(label, OUTAGE_STATUS_X + 42.0, y, BODY_PX, WHITE);
    if item.measured_by.is_none() {
        p.text_right(&outage_interval(item), RIGHT, y, BODY_PX, CREAM);
    }
}

/// Outages as aligned rows (R04): the page for items without geography,
/// and the fallback when no map is loaded. The calm radar's text form is
/// its statement, then any measured rows below it.
pub(super) fn outages(p: &mut Painter, items: &[OutageItem], credits: &[String]) -> &'static str {
    if calm_page(items) {
        calm(p, credits, items, LEFT, row(0), RIGHT - LEFT);
        for (index, item) in items.iter().enumerate() {
            outage_row(p, item, row(CALM_ROWS + index));
        }
        return CALM_NOTE;
    }
    column_header(
        p,
        &[
            ("REGION OR NETWORK", LEFT),
            ("CODE", OUTAGE_CODE_X),
            ("STATUS", OUTAGE_STATUS_X),
            ("UTC", -RIGHT),
        ],
    );
    for (index, item) in items.iter().enumerate() {
        outage_row(p, item, row(index));
    }
    "Measured connectivity outages by region or network."
}

// Map pages: the map fills the content width from the heading field to the
// footer strip (R05); the legend sits in the heading field.
/// The map fills the body region inside its bevel; credits are below it
/// in their own region.
pub(crate) const MAP_RECT: [i32; 4] = crate::geometry::CONTENT_CLIP;
const LEGEND_LEFT: f32 = 900.0;
/// The world view drops the high Arctic so land fills more of the frame.
const WORLD_NORTH: f32 = 75.0;
const WORLD_SOUTH: f32 = -57.0;

fn mark_shape(mark: Mark) -> (Shape, Rgb) {
    match mark {
        Mark::Ongoing => (Shape::Diamond, map::ONGOING_FILL),
        Mark::Regional => (Shape::TriangleOutline, map::ONGOING_FILL),
        Mark::Ended => (Shape::Ring, PALE_BLUE),
        Mark::Measured => (Shape::RingDot, map::ONGOING_FILL),
    }
}

/// Which country an outage marks, if any. Countries are matched by ISO
/// 3166-1 alpha-2 code; an ISO 3166-2 region code ("DE-BY") marks part of
/// its country. Networks and unknown codes are not placed on the map.
fn outage_mark(world: &WorldMap, item: &OutageItem) -> Option<(usize, Mark)> {
    let kind = item.entity_type.trim().to_ascii_lowercase();
    let code = item.entity_code.trim();
    let (index, part) = match kind.as_str() {
        "country" => (world.find(code)?, false),
        "region" | "subdivision" | "state" | "province" => {
            let (country, rest) = code.split_once('-')?;
            if rest.is_empty() {
                return None;
            }
            (world.find(country)?, true)
        }
        _ => return None,
    };
    let mark = match (item.measured_by.is_some(), item.ongoing, part) {
        (true, _, _) => Mark::Measured,
        (false, false, _) => Mark::Ended,
        (false, true, false) => Mark::Ongoing,
        (false, true, true) => Mark::Regional,
    };
    Some((index, mark))
}

/// How many of the items can be placed on the map.
pub(super) fn on_map(world: &WorldMap, items: &[OutageItem]) -> usize {
    items
        .iter()
        .filter(|i| outage_mark(world, i).is_some())
        .count()
}

/// Compact legend in the heading field (R05): each fill pattern with its
/// words, and an explicit key for land with no measurement.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "legend swatches are placed at whole pixels inside the heading field"
)]
fn legend(p: &mut Painter) {
    let lines: [&[(Option<Mark>, &str)]; 2] = [
        &[
            (Some(Mark::Ongoing), "OUTAGE"),
            (Some(Mark::Regional), "PART"),
            (Some(Mark::Ended), "ENDED"),
        ],
        &[(None, "= INCOMPLETE / NO DATA")],
    ];
    let baselines = [TITLE_TOP as f32 + 38.0, TITLE_BOTTOM as f32 - 12.0];
    for (keys, baseline) in lines.iter().zip(baselines) {
        let mut x = LEGEND_LEFT;
        for (mark, label) in *keys {
            map::swatch(p, *mark, x as i32, (baseline - 24.0) as i32, 26);
            x = p.text(label, x + 36.0, baseline, META_PX, WHITE) + 22.0;
        }
    }
}

/// A measured-outage page with geography (R05 radar, R07 regional): the
/// map fills the body with names placed on it; the credits region below
/// keeps source and time. Items without geography are counted in the
/// footer for a text page of their own. With no items it is the calm
/// radar: the world with no marks and the calm statement over it.
pub(super) fn map_page(
    p: &mut Painter,
    context: &PageContext,
    world: &WorldMap,
    page: &Page,
    numbering: (usize, usize),
    regional: bool,
) {
    let station_contracts::scene::PageBody::Outages { items } = &page.body else {
        return;
    };
    chrome_until(p, context, &page.title, LEGEND_LEFT - 32.0);
    legend(p);
    super::panels(p, &page.body);
    let placed: Vec<(&OutageItem, usize, Mark)> = items
        .iter()
        .filter_map(|item| outage_mark(world, item).map(|(i, m)| (item, i, m)))
        .collect();
    let mut marks: Vec<(usize, Mark)> = Vec::new();
    for (_, index, mark) in &placed {
        match marks.iter_mut().find(|(i, _)| i == index) {
            Some(existing) => existing.1 = existing.1.min(*mark),
            None => marks.push((*index, *mark)),
        }
    }
    let view = if regional {
        zoomed(world, &marks)
    } else {
        world_view(world)
    };
    map::draw(p, world, &view, &marks);
    labels(p, world, &view, &placed);
    let [mx, my, mw, mh] = MAP_RECT;
    let calm_map = calm_page(items);
    #[expect(
        clippy::cast_precision_loss,
        reason = "frame coordinates below 1920 are exact in f32"
    )]
    if calm_map {
        calm(
            p,
            &page.credits,
            items,
            (mx + 24) as f32,
            (my + 56) as f32,
            (mw - 48) as f32,
        );
    }
    if marks.iter().any(|(_, m)| *m == Mark::Measured) {
        measured_key(p);
    }
    let (credit_x, credit_y) = (f64::from(mx + 16), f64::from(my + mh - 16));
    #[expect(
        clippy::cast_possible_truncation,
        reason = "frame coordinates below 1920 are exact in f32"
    )]
    p.text(
        map::CREDIT,
        credit_x as f32,
        credit_y as f32,
        META_PX,
        WHITE,
    );

    let hidden = items.len() - placed.len();
    if hidden > 0 {
        p.fonts.record.push(crate::validate::Issue::Hidden {
            what: "outages off the map",
            count: hidden,
        });
    }
    let more = (hidden > 0).then(|| format!("+{hidden} NOT ON MAP"));
    let note = if calm_map {
        CALM_NOTE
    } else {
        "Yellow marks scope, not severity. Other areas are unassessed."
    };
    footer(p, context, page, numbering, Some(note), more.as_deref());
}

/// The measured mark's key, in the map's lower right corner: the heading
/// field's legend has no room for a fourth pattern.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "the key is placed at whole pixels inside the map rectangle"
)]
fn measured_key(p: &mut Painter) {
    const LABEL: &str = "MEASURED DROP";
    let [mx, my, mw, mh] = MAP_RECT;
    let baseline = (my + mh - 16) as f32;
    let right = (mx + mw - 16) as f32;
    let x = right - p.measure(LABEL, META_PX) - 36.0;
    map::swatch(
        p,
        Some(Mark::Measured),
        x as i32,
        (baseline - 24.0) as i32,
        26,
    );
    p.text_right(LABEL, right, baseline, META_PX, WHITE);
}

/// The radar's whole-world view (R05), without the high Arctic.
pub(crate) fn world_view(world: &WorldMap) -> View {
    let top = (world.lat_max - WORLD_NORTH).max(0.0) * world.units_per_degree;
    let bottom = top + (WORLD_NORTH - WORLD_SOUTH) * world.units_per_degree;
    View::window(
        world,
        MAP_RECT,
        [0.0, top, world.width, bottom.min(world.height)],
    )
}

/// The regional feature zooms to the marked countries (R07).
fn zoomed(world: &WorldMap, marks: &[(usize, Mark)]) -> View {
    // Each country counts only near its label point, so overseas
    // territories (French Guiana for France) do not pull the view away.
    let reach = (25.0 * world.units_per_degree, 15.0 * world.units_per_degree);
    let mut window = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for (index, _) in marks {
        let country = &world.countries[*index];
        let (lx, ly) = country.label;
        let b = country.bounds;
        window = [
            window[0].min(b[0].max(lx - reach.0)),
            window[1].min(b[1].max(ly - reach.1)),
            window[2].max(b[2].min(lx + reach.0)),
            window[3].max(b[3].min(ly + reach.1)),
        ];
    }
    let pad = 0.2 * (window[2] - window[0]).max(window[3] - window[1]);
    let (cx, cy) = (window[0].midpoint(window[2]), window[1].midpoint(window[3]));
    let half_w = ((window[2] - window[0]) / 2.0 + pad).max(20.0 * world.units_per_degree);
    let half_h = ((window[3] - window[1]) / 2.0 + pad).max(10.0 * world.units_per_degree);
    View::window(
        world,
        MAP_RECT,
        [cx - half_w, cy - half_h, cx + half_w, cy + half_h],
    )
}

/// Names placed directly on the geography (R07): mark, name and observed
/// interval with hard shadows, moved around their label point when they
/// would overlap.
#[expect(
    clippy::cast_precision_loss,
    reason = "labels are positioned within the map rectangle on the 1920x1080 frame"
)]
fn labels(p: &mut Painter, world: &WorldMap, view: &View, placed: &[(&OutageItem, usize, Mark)]) {
    const NAME_PX: f32 = 36.0;
    let [mx, my, mw, mh] = MAP_RECT;
    let (left, top, right, bottom) = (
        mx as f32 + 8.0,
        my as f32 + 40.0,
        (mx + mw) as f32 - 8.0,
        (my + mh) as f32 - 44.0,
    );
    let mut taken: Vec<[f32; 4]> = Vec::new();
    for (item, index, mark) in placed {
        let name = upper(&item.entity_name);
        if !p.fits_whole(&name, NAME_PX, 480.0) {
            continue;
        }
        let interval = if item.measured_by.is_some() {
            "MEASURED DROP".to_string()
        } else {
            format!("{} UTC", outage_interval(item))
        };
        let width = p.measure(&name, NAME_PX).max(p.measure(&interval, META_PX)) + 40.0;
        let (lx, ly) = view.frame(world.countries[*index].label);
        // Beside the label point first, then above or below it, then to
        // its left: the first place that overlaps no other label.
        let candidates = [
            (lx - 16.0, ly),
            (lx - 16.0, ly - 80.0),
            (lx - 16.0, ly + 80.0),
            (lx - width + 16.0, ly),
            (lx - width + 16.0, ly - 80.0),
            (lx - width + 16.0, ly + 80.0),
        ];
        let fit = |(x, y): (f32, f32)| (x.clamp(left, right - width), y.clamp(top, bottom));
        let free = |(x, y): (f32, f32)| {
            let rect = [x, y - 32.0, x + width, y + 44.0];
            taken
                .iter()
                .all(|r| rect[2] < r[0] || rect[0] > r[2] || rect[3] < r[1] || rect[1] > r[3])
        };
        let (x, y) = candidates
            .into_iter()
            .map(fit)
            .find(|at| free(*at))
            .unwrap_or_else(|| fit(candidates[0]));
        taken.push([x, y - 32.0, x + width, y + 44.0]);
        let (shape, color) = mark_shape(*mark);
        p.shape(shape, x + 14.0, y - 13.0, 17.0, crate::canvas::BLACK);
        p.shape(shape, x + 12.0, y - 15.0, 14.0, color);
        p.text(&name, x + 36.0, y, NAME_PX, WHITE);
        p.text(&interval, x + 36.0, y + 38.0, META_PX, CREAM);
    }
}
