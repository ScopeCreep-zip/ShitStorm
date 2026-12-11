//! Radar and regional map pages (R05, R07): the map fills the body in
//! every live case. Places are marked on it; reports without a location
//! (provider incidents, network outages) and the sources of an unknown
//! page are listed in a band below the map, never placed on a country and
//! never drawn over the map (docs/08 "Radar"). The map is fitted whole to
//! the room left above the band and the correction strip, so no land is
//! hidden under either.

use super::cg::upper;
use super::chrome::{
    BODY_PX, HEADING_INK, LEFT, META_PX, RIGHT, chrome_until, footer, heading_context,
};
use super::patches::source_state;
use super::radar::{
    CALM_NOTE, INCIDENT_SEVERITY_X, INCIDENT_STATUS_X, calm_line, calm_page, incident_status,
    outage_interval, outage_status, severity_word, short_time,
};
use super::radar_headline::{headline, headline_height, headline_rows};
use super::radar_labels::{labels, neighbours, zoomed};
use crate::canvas::{CREAM, PALE_BLUE, PANEL_LO, Painter, Rgb, Shape, TITLE_YELLOW, WHITE};
use crate::map;
use crate::map::{Mark, View, WorldMap};
use crate::{PageContext, TITLE_BOTTOM, TITLE_TOP};
use station_contracts::publication::OutageItem;
use station_contracts::scene::{Page, PageBody, Scene, SourceRow, SourceState};

/// The map fills the body region inside its bevel; credits are below it
/// in their own region.
pub(crate) const MAP_RECT: [i32; 4] = crate::geometry::CONTENT_CLIP;
const LEGEND_LEFT: f32 = 860.0;
/// The world view drops the high Arctic so land fills more of the frame.
const WORLD_NORTH: f32 = 75.0;
const WORLD_SOUTH: f32 = -57.0;

pub(super) fn mark_shape(mark: Mark) -> (Shape, Rgb) {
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

/// Whether `body` airs as a map page on `template`: outages with a place
/// or the calm radar on any page; provider incidents, network outages and
/// source status on the radar and regional templates.
pub(super) fn draws(world: &WorldMap, template: &str, body: &PageBody) -> bool {
    let map_template = matches!(template, "map.timeline" | "map.regional");
    match body {
        PageBody::Outages { items } => calm_page(items) || on_map(world, items) > 0 || map_template,
        PageBody::Incidents { .. } | PageBody::SourceStatus { .. } => map_template,
        _ => false,
    }
}

/// The frame from which a radar outage page shows its local view: the
/// page opens on the wide view and zooms in on its places halfway through,
/// as The Weather Channel went from the national radar to the local one,
/// so its statement and band air once (docs/08 "Radar zoom"). `None` for
/// any other page; every regional page is framed on its places throughout.
pub(crate) fn zoom_frame(world: &WorldMap, scene: &Scene, page_index: usize) -> Option<u64> {
    let page = &scene.pages[page_index];
    match &page.body {
        PageBody::Outages { items } if scene.template == "map.timeline" => (on_map(world, items)
            > 0)
        .then(|| page.start_frame + (page.end_frame - page.start_frame) / 2),
        _ => None,
    }
}

/// Rows of the band of reports without a location.
pub(super) const BAND_ROWS: usize = 3;
const BAND_PITCH: f32 = 56.0;

/// How many items of a map page are drawn: the placed outages, or the
/// band's rows.
pub(super) fn fitted(world: &WorldMap, body: &PageBody) -> usize {
    match body {
        PageBody::Outages { items } if items.is_empty() || on_map(world, items) > 0 => {
            let listed = items.iter().filter(|i| i.measured_by.is_some()).count();
            if listed > 0 {
                on_map(world, items).min(BAND_ROWS)
            } else {
                on_map(world, items)
            }
        }
        _ => BAND_ROWS,
    }
}

/// A map page (R05 radar, R07 regional): the map fills the body with
/// places marked and named on it; the credits region below keeps source
/// and time. With no places it is the calm radar, the band of reports
/// without a location, or the unknown statement over the bare map.
pub(super) fn map_page(
    p: &mut Painter,
    context: &PageContext,
    world: &WorldMap,
    page: &Page,
    numbering: (usize, usize),
    regional: bool,
) {
    chrome_until(
        p,
        context,
        heading_context(&page.body),
        &page.title,
        LEGEND_LEFT - 32.0,
    );
    legend(p);
    super::panels(p, &page.body);
    if context.correction_strip {
        p.raise = super::chrome::STRIP_RAISE;
    }
    let (note, more, area) = match &page.body {
        PageBody::Outages { items } if items.is_empty() || on_map(world, items) > 0 => {
            // Measured drops are listed under the map as well as marked on
            // it: a country too small to see still reads by name.
            let measured: Vec<BandRow> = items
                .iter()
                .filter(|i| i.measured_by.is_some())
                .map(outage_row)
                .collect();
            let statement = calm_page(items).then(|| calm_line(&page.credits, items));
            let rows = statement.as_ref().map_or(0, |t| headline_rows(p, t));
            let area = map_area(p.raise, measured.len(), rows);
            if let Some(text) = &statement {
                headline(p, text);
            }
            let (note, more) = outages_on_map(p, world, area, items, regional);
            if !measured.is_empty() {
                band(p, ["MEASURED", "", "WINDOW UTC"], &measured);
            }
            (note, more, area)
        }
        // Networks have no place on the map: they are listed in the band,
        // measured drops under the measured rows' own headings.
        PageBody::Outages { items } => {
            let rows: Vec<BandRow> = items.iter().map(outage_row).collect();
            let area = map_area(p.raise, rows.len(), 0);
            map::draw(p, world, &world_view_in(world, area), &[]);
            let headings = if calm_page(items) {
                ["MEASURED NETWORKS (NO LOCATION)", "", "WINDOW UTC"]
            } else {
                ["NETWORK OUTAGES (NO LOCATION)", "CODE", "UTC"]
            };
            band(p, headings, &rows);
            ("Network outages: no place to mark on the map.", None, area)
        }
        PageBody::Incidents { items } => {
            let rows: Vec<BandRow> = items
                .iter()
                .map(|item| {
                    let (label, shape, color) = incident_status(item.phase);
                    BandRow {
                        name: incident_name(p, item, items),
                        middle: label,
                        shape,
                        color,
                        third: severity_word(item.provider_severity).to_string(),
                        right: short_time(item.updated_unix),
                    }
                })
                .collect();
            let area = map_area(p.raise, rows.len(), 0);
            map::draw(p, world, &world_view_in(world, area), &[]);
            band(
                p,
                [
                    "PROVIDER INCIDENTS (NO LOCATION)",
                    "PROVIDER SEVERITY",
                    "UPDATED UTC",
                ],
                &rows,
            );
            ("Provider reports: no place to mark on the map.", None, area)
        }
        PageBody::SourceStatus {
            product_title,
            sources,
        } => {
            // With no source registered the band is one line of text.
            let statement = unknown_statement(product_title, sources);
            let rows = headline_rows(p, &statement);
            let area = map_area(p.raise, sources.len().max(1), rows);
            map::draw(p, world, &world_view_in(world, area), &[]);
            headline(p, &statement);
            unknown(p, sources);
            ("Unknown is not the same as safe.", None, area)
        }
        _ => return,
    };
    let [mx, my, _, mh] = area;
    #[expect(
        clippy::cast_precision_loss,
        reason = "frame coordinates below 1920 are exact in f32"
    )]
    p.text(
        map::CREDIT,
        (mx + 16) as f32,
        (my + mh - 16) as f32,
        META_PX,
        WHITE,
    );
    footer(p, context, page, numbering, Some(note), more.as_deref());
}

/// Places marked on the map; the calm statement over it when nothing a
/// provider or authority reported is on the page.
fn outages_on_map(
    p: &mut Painter,
    world: &WorldMap,
    area: [i32; 4],
    items: &[OutageItem],
    regional: bool,
) -> (&'static str, Option<String>) {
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
    // A regional page with nothing to zoom to is the calm world.
    let view = if regional && !marks.is_empty() {
        zoomed(world, area, &marks)
    } else {
        world_view_in(world, area)
    };
    map::draw(p, world, &view, &marks);
    if regional && !marks.is_empty() {
        neighbours(p, world, &view, area, &marks);
    }
    labels(p, world, &view, area, &placed);
    let calm_map = calm_page(items);
    if marks.iter().any(|(_, m)| *m == Mark::Measured) {
        measured_key(p, area);
    }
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
    (note, more)
}

/// One row of the band: a name, a status with its shape, an optional
/// third column and a right-aligned time or interval.
struct BandRow {
    name: String,
    middle: &'static str,
    shape: Shape,
    color: Rgb,
    third: String,
    right: String,
}

/// A measured drop names its country, "DROP", whether it continues and
/// the window the measurement covers; never the measurer's figures.
fn outage_row(item: &OutageItem) -> BandRow {
    let (label, shape, color) = outage_status(item);
    if item.measured_by.is_some() {
        return BandRow {
            name: upper(&item.entity_name),
            middle: "DROP",
            shape,
            color,
            third: if item.ongoing { "ONGOING" } else { "ENDED" }.to_string(),
            right: match (item.window_start_unix, item.window_end_unix) {
                (Some(from), Some(until)) => {
                    format!("{}-{}", short_time(Some(from)), short_time(Some(until)))
                }
                _ => "NOT STATED".to_string(),
            },
        };
    }
    BandRow {
        name: upper(&item.entity_name),
        middle: label,
        shape,
        color,
        third: item.entity_code.clone(),
        right: outage_interval(item),
    }
}

/// The provider, with the components it names when another incident on
/// the page has the same provider ("GitHub Copilot"), so two rows can be
/// told apart: every component when they fit the name column, else the
/// first, which the incident's title and the narration complete.
fn incident_name(
    p: &mut Painter,
    item: &station_contracts::publication::IncidentItem,
    items: &[station_contracts::publication::IncidentItem],
) -> String {
    let shared = items
        .iter()
        .filter(|other| other.provider == item.provider)
        .count()
        > 1;
    if !shared || item.components.is_empty() {
        return item.provider.clone();
    }
    let room = INCIDENT_STATUS_X - LEFT - 24.0;
    let all = format!("{} {}", item.provider, item.components.join(", "));
    if p.measure(&all, BODY_PX) <= room {
        return all;
    }
    format!("{} {}", item.provider, item.components[0])
}

/// Space between the map and the band, and under the band.
const BAND_MARGIN: i32 = 8;

/// Top of the band: a heading line and `rows` rows at the foot of the
/// panel, above a correction strip when one is up.
fn band_top(p: &Painter, rows: usize) -> f32 {
    band_top_raised(p.raise, rows)
}

/// `band_top` with the strip's raise given.
#[expect(
    clippy::cast_precision_loss,
    reason = "coordinates below 1080 are exact in f32"
)]
fn band_top_raised(raise: f32, rows: usize) -> f32 {
    let [_, my, _, mh] = MAP_RECT;
    (my + mh - BAND_MARGIN) as f32 - raise - band_height(rows.min(BAND_ROWS))
}

#[expect(
    clippy::cast_precision_loss,
    reason = "row counts are at most BAND_ROWS"
)]
fn band_height(rows: usize) -> f32 {
    44.0 + rows as f32 * BAND_PITCH + 12.0
}

/// Where the map is drawn: the content clip above the correction strip,
/// and above the band when the page lists `band_rows` reports without a
/// location.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "the raise and band top are whole pixels inside the panel"
)]
fn map_area(raise: f32, band_rows: usize, headline_rows: usize) -> [i32; 4] {
    let [mx, my, mw, mh] = MAP_RECT;
    let bottom = if band_rows == 0 {
        (my + mh) as f32 - raise
    } else {
        band_top_raised(raise, band_rows) - BAND_MARGIN as f32
    };
    let top = my + headline_height(headline_rows);
    [mx, top, mw, bottom as i32 - top]
}

/// The band of reports without a location along the bottom of the map:
/// a heading, then aligned rows with the status shapes of the text table
/// (R04). Rows past `BAND_ROWS` are recorded hidden, so the page is split.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "the band is placed at whole pixels inside the map rectangle"
)]
fn band(p: &mut Painter, [heading, third, right]: [&str; 3], rows: &[BandRow]) {
    let shown = rows.len().min(BAND_ROWS);
    let [mx, _, mw, _] = MAP_RECT;
    let top = band_top(p, shown);
    let bottom = top + band_height(shown);
    p.rect(mx + 8, top as i32, mw - 16, (bottom - top) as i32, PANEL_LO);
    let header = top + 34.0;
    for (label, x) in [
        (heading, LEFT),
        ("STATUS", INCIDENT_STATUS_X),
        (third, INCIDENT_SEVERITY_X),
    ] {
        p.text(label, x, header, META_PX, HEADING_INK);
    }
    p.text_right(right, RIGHT, header, META_PX, HEADING_INK);
    for (index, row) in rows.iter().take(shown).enumerate() {
        let y = header + BAND_PITCH * (index + 1) as f32;
        let room = INCIDENT_STATUS_X - LEFT - 24.0;
        let name = super::radar::short_name(p, &row.name, room);
        p.text_whole(&name, LEFT, y, BODY_PX, room, TITLE_YELLOW);
        p.shape(
            row.shape,
            INCIDENT_STATUS_X + 14.0,
            y - 15.0,
            15.0,
            row.color,
        );
        p.text(row.middle, INCIDENT_STATUS_X + 42.0, y, BODY_PX, WHITE);
        let third_room = RIGHT - INCIDENT_SEVERITY_X - p.measure(&row.right, BODY_PX) - 24.0;
        p.text_whole(
            &row.third,
            INCIDENT_SEVERITY_X,
            y,
            BODY_PX,
            third_room,
            WHITE,
        );
        p.text_right(&row.right, RIGHT, y, BODY_PX, CREAM);
    }
    if rows.len() > shown {
        p.fonts.record.push(crate::validate::Issue::Hidden {
            what: "reports in the band",
            count: rows.len() - shown,
        });
    }
}

/// An unknown radar: the bare map under the visibility-poor statement, and
/// the sources' state in the band. It never says all clear.
fn unknown_statement(product_title: &str, sources: &[SourceRow]) -> String {
    let all_current = !sources.is_empty() && sources.iter().all(|s| s.state == SourceState::Ok);
    let statement = if all_current {
        format!("No new reports: {product_title}. Not an all-clear.")
    } else {
        "Visibility poor: no current data. Conditions are unknown until sources report.".to_string()
    };
    upper(&statement)
}

/// The sources' state in the band of the unknown map.
fn unknown(p: &mut Painter, sources: &[SourceRow]) {
    let rows: Vec<BandRow> = sources
        .iter()
        .map(|source| {
            let (label, shape, color) = source_state(source.state);
            BandRow {
                name: source.display_name.clone(),
                middle: label,
                shape,
                color,
                third: String::new(),
                right: source
                    .last_success_unix
                    .map_or_else(|| "NEVER".to_string(), |t| short_time(Some(t))),
            }
        })
        .collect();
    if rows.is_empty() {
        let top = band_top(p, 1);
        let [mx, _, mw, _] = MAP_RECT;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the band is placed at whole pixels inside the map rectangle"
        )]
        p.rect(mx + 8, top as i32, mw - 16, band_height(1) as i32, PANEL_LO);
        let y = top + 34.0;
        p.text(
            "NO SOURCE IS REGISTERED FOR THIS SEGMENT.",
            LEFT,
            y,
            META_PX,
            PALE_BLUE,
        );
    } else {
        band(p, ["SOURCE", "", "LAST SUCCESS UTC"], &rows);
    }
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

/// The measured mark's key, in the map's lower right corner: the heading
/// field's legend has no room for a fourth pattern.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "the key is placed at whole pixels inside the map rectangle"
)]
fn measured_key(p: &mut Painter, area: [i32; 4]) {
    const LABEL: &str = "MEASURED DROP";
    let [mx, my, mw, mh] = area;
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

/// The radar's whole-world view (R05) across the whole content clip.
pub(crate) fn world_view(world: &WorldMap) -> View {
    world_view_in(world, MAP_RECT)
}

/// The world view of a map page with `band_rows` rows listed below it
/// and no correction strip.
pub(crate) fn world_view_above_band(
    world: &WorldMap,
    band_rows: usize,
    headline_rows: usize,
) -> View {
    world_view_in(world, map_area(0.0, band_rows, headline_rows))
}

/// The whole world without the high Arctic, fitted whole into `rect`:
/// the window keeps the map's aspect, so the world is scaled to the
/// rectangle's height when it is the tighter side and centred in water.
fn world_view_in(world: &WorldMap, rect: [i32; 4]) -> View {
    let top = (world.lat_max - WORLD_NORTH).max(0.0) * world.units_per_degree;
    let bottom = top + (WORLD_NORTH - WORLD_SOUTH) * world.units_per_degree;
    View::window(
        world,
        rect,
        [0.0, top, world.width, bottom.min(world.height)],
    )
}
