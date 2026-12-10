use super::cg::{BODY_BOTTOM, LEADING, row, upper};
use super::chrome::{BODY_PX, LEFT, META_PX, RIGHT, chrome_until, column_header, footer};
use crate::canvas::{CREAM, PALE_BLUE, Painter, Rgb, Shape, TITLE_YELLOW, WARNING_ORANGE, WHITE};
use crate::map;
use crate::map::{Mark, View, WorldMap};
use crate::text::Face::Display;
use crate::text::Fonts;
use crate::{PANEL_BOTTOM, PageContext, SAFE_LEFT, SAFE_RIGHT, TITLE_BOTTOM, TITLE_TOP};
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
        .wrap(Display, &upper(&item.title), BODY_PX, &[RIGHT - LEFT], 2)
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
            .fit(Display, &item.provider, &[BODY_PX, 36.0, META_PX], room)
            .unwrap_or(META_PX);
        p.text_whole(Display, &item.provider, LEFT, y, px, room, TITLE_YELLOW);
        let (label, shape, color) = incident_status(item.phase);
        p.shape(shape, INCIDENT_STATUS_X + 14.0, y - 15.0, 15.0, color);
        p.text(Display, label, INCIDENT_STATUS_X + 42.0, y, BODY_PX, WHITE);
        p.text(
            Display,
            severity_word(item.provider_severity),
            INCIDENT_SEVERITY_X,
            y,
            BODY_PX,
            WHITE,
        );
        p.text_right(
            Display,
            &short_time(item.updated_unix),
            RIGHT,
            y,
            BODY_PX,
            CREAM,
        );
        let lines = incident_title_lines(p.fonts, item);
        for (index, line) in lines.iter().enumerate() {
            let baseline = y + LEADING * (index + 1) as f32;
            p.text(Display, line, LEFT, baseline, BODY_PX, PALE_BLUE);
        }
        y += LEADING * (lines.len().max(1) + 1) as f32 + INCIDENT_PITCH_GAP;
    }
}

fn outage_status(ongoing: bool) -> (&'static str, Shape, Rgb) {
    if ongoing {
        ("ONGOING", Shape::Diamond, WARNING_ORANGE)
    } else {
        ("ENDED", Shape::Ring, PALE_BLUE)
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

/// Measured outages as aligned rows (R04): the page for items without
/// geography, and the fallback when no map is loaded.
pub(super) fn outages(p: &mut Painter, items: &[OutageItem]) {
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
        let y = row(index);
        p.text_whole(
            Display,
            &upper(&item.entity_name),
            LEFT,
            y,
            BODY_PX,
            OUTAGE_CODE_X - LEFT - 24.0,
            WHITE,
        );
        // Codes (ISO 3166, AS numbers) exactly as published.
        p.text_whole(
            Display,
            &item.entity_code,
            OUTAGE_CODE_X,
            y,
            BODY_PX,
            OUTAGE_STATUS_X - OUTAGE_CODE_X - 24.0,
            CREAM,
        );
        let (label, shape, color) = outage_status(item.ongoing);
        p.shape(shape, OUTAGE_STATUS_X + 14.0, y - 15.0, 15.0, color);
        p.text(Display, label, OUTAGE_STATUS_X + 42.0, y, BODY_PX, WHITE);
        p.text_right(Display, &outage_interval(item), RIGHT, y, BODY_PX, CREAM);
    }
}

// Map pages: the map fills the content width from the heading field to the
// footer strip (R05); the legend sits in the heading field.
pub(crate) const MAP_RECT: [i32; 4] = [SAFE_LEFT, 174, SAFE_RIGHT - SAFE_LEFT, 538];
const FOOTER_TOP: i32 = 712;
const LEGEND_LEFT: f32 = 900.0;
/// The world view drops the high Arctic so land fills more of the frame.
const WORLD_NORTH: f32 = 75.0;
const WORLD_SOUTH: f32 = -57.0;

fn mark_shape(mark: Mark) -> (Shape, Rgb) {
    match mark {
        Mark::Ongoing => (Shape::Diamond, WARNING_ORANGE),
        Mark::Regional => (Shape::TriangleOutline, WARNING_ORANGE),
        Mark::Ended => (Shape::Ring, PALE_BLUE),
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
    let mark = match (item.ongoing, part) {
        (false, _) => Mark::Ended,
        (true, false) => Mark::Ongoing,
        (true, true) => Mark::Regional,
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
            x = p.text(Display, label, x + 36.0, baseline, META_PX, WHITE) + 22.0;
        }
    }
}

/// A measured-outage page with geography (R05 radar, R07 regional): the
/// map at full content width with names placed on it; the footer strip
/// below keeps source and time. Items without geography are counted in the
/// footer for a text page of their own.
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

    p.panel(
        SAFE_LEFT,
        FOOTER_TOP,
        SAFE_RIGHT - SAFE_LEFT,
        PANEL_BOTTOM - FOOTER_TOP,
    );
    let hidden = items.len() - placed.len();
    if hidden > 0 {
        p.fonts.record.push(crate::validate::Issue::Hidden {
            what: "outages off the map",
            count: hidden,
        });
    }
    let more = (hidden > 0).then(|| format!("+{hidden} NOT ON MAP"));
    footer(
        p,
        context,
        page,
        numbering,
        Some("Measured connectivity outages by region or network."),
        more.as_deref(),
    );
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
        if !p.fits_whole(Display, &name, NAME_PX, 480.0) {
            continue;
        }
        let interval = format!("{} UTC", outage_interval(item));
        let width = p
            .measure(Display, &name, NAME_PX)
            .max(p.measure(Display, &interval, META_PX))
            + 40.0;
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
        p.text(Display, &name, x + 36.0, y, NAME_PX, WHITE);
        p.text(Display, &interval, x + 36.0, y + 38.0, META_PX, CREAM);
    }
}
