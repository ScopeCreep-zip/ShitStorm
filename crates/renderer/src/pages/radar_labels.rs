//! Placing the radar's marks: the regional zoom onto the marked countries,
//! the names set on the geography (R07) and the keys to the marks (R05).

use super::cg::upper;
use super::chrome::META_PX;
use super::radar::outage_interval;
use super::radar_map::{LEGEND_LEFT, mark_shape};
use crate::canvas::{CREAM, Painter, WHITE};
use crate::map::{self, Mark, View, WorldMap};
use crate::{TITLE_BOTTOM, TITLE_TOP};
use station_contracts::publication::OutageItem;

/// The regional feature zooms to the marked countries (R07).
pub(super) fn zoomed(world: &WorldMap, rect: [i32; 4], marks: &[(usize, Mark)]) -> View {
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
    // A local radar view: the marked places fill about half its height,
    // with their neighbours around them for orientation. A wider minimum
    // left one small country (Tunisia) a speck in the zoomed view.
    let pad = 0.4 * (window[2] - window[0]).max(window[3] - window[1]);
    let (cx, cy) = (window[0].midpoint(window[2]), window[1].midpoint(window[3]));
    let half_w = ((window[2] - window[0]) / 2.0 + pad).max(12.0 * world.units_per_degree);
    let half_h = ((window[3] - window[1]) / 2.0 + pad).max(6.0 * world.units_per_degree);
    View::window(
        world,
        rect,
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
pub(super) fn labels(
    p: &mut Painter,
    world: &WorldMap,
    view: &View,
    area: [i32; 4],
    placed: &[(&OutageItem, usize, Mark)],
) {
    const NAME_PX: f32 = 36.0;
    let [mx, my, mw, mh] = area;
    let (left, top, right, bottom) = (
        mx as f32 + 8.0,
        my as f32 + 40.0,
        (mx + mw) as f32 - 8.0,
        (my + mh) as f32 - 44.0,
    );
    let mut taken: Vec<[f32; 4]> = Vec::new();
    for (item, index, mark) in placed {
        // A network placed in its country is named by its short network
        // name (docs/08 "Network outages placed by country").
        let network = item.network_country().is_some();
        let name = if network {
            super::radar::short_name(p, &item.entity_name.to_uppercase(), NAME_PX, 480.0)
        } else {
            upper(&item.entity_name)
        };
        if !p.fits_whole(&name, NAME_PX, 480.0) {
            continue;
        }
        let interval = match (item.measured_by.is_some(), network) {
            (true, true) => "NETWORK DROP".to_string(),
            (true, false) => "CONNECTIVITY DROP".to_string(),
            (false, _) => format!("{} UTC", outage_interval(item)),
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

/// Names of the unmarked countries around a zoomed view's places, for
/// orientation (R07 names the cities around the region): small gray-blue
/// lettering at the metadata size, kept clear of the marked countries and
/// of one another; a name that does not fit is left off, never shrunk.
#[expect(
    clippy::cast_precision_loss,
    reason = "labels are positioned within the map rectangle on the 1920x1080 frame"
)]
pub(super) fn neighbours(
    p: &mut Painter,
    world: &WorldMap,
    view: &View,
    area: [i32; 4],
    marks: &[(usize, Mark)],
) {
    let [mx, my, mw, mh] = area;
    let (left, top, right, bottom) = (
        mx as f32 + 16.0,
        // Below the calm statement's two lines.
        my as f32 + 140.0,
        (mx + mw) as f32 - 16.0,
        (my + mh) as f32 - 48.0,
    );
    // The marked countries' own labels take the space around their points.
    let mut taken: Vec<[f32; 4]> = marks
        .iter()
        .map(|(index, _)| {
            let (x, y) = view.frame(world.countries[*index].label);
            [x - 40.0, y - 60.0, x + 520.0, y + 70.0]
        })
        .collect();
    for (index, country) in world.countries.iter().enumerate() {
        if marks.iter().any(|(i, _)| *i == index) || country.name.is_empty() {
            continue;
        }
        let Some((x, y)) = name_point(world, view, index, [left, top, right, bottom]) else {
            continue;
        };
        let name = upper(&country.name);
        let width = p.measure(&name, META_PX);
        // Its point, else a line below or above it when a label is there.
        for y in [y, y + 48.0, y - 48.0] {
            // Outline and shadow included.
            let rect = [
                x - width / 2.0 - 12.0,
                y - 34.0,
                x + width / 2.0 + 12.0,
                y + 12.0,
            ];
            let inside = rect[0] >= left && rect[2] <= right && rect[1] >= top && rect[3] <= bottom;
            let clear = taken
                .iter()
                .all(|r| rect[2] < r[0] || rect[0] > r[2] || rect[3] < r[1] || rect[1] > r[3]);
            if inside && clear {
                p.text_center(&name, x, y, META_PX, NEIGHBOUR_INK);
                taken.push(rect);
                break;
            }
        }
    }
}

/// Where a neighbour's name goes: its label point, or, when a close view
/// leaves that point outside (Algeria's lies deep in the Sahara), the
/// middle of the country's visible part if that is on its land.
fn name_point(world: &WorldMap, view: &View, index: usize, room: [f32; 4]) -> Option<(f32, f32)> {
    let country = &world.countries[index];
    let (x, y) = view.frame(country.label);
    if x >= room[0] && x <= room[2] && y >= room[1] && y <= room[3] {
        return Some((x, y));
    }
    let (x0, y0) = view.frame((country.bounds[0], country.bounds[1]));
    let (x1, y1) = view.frame((country.bounds[2], country.bounds[3]));
    let (left, right) = (x0.min(x1).max(room[0]), x0.max(x1).min(room[2]));
    let (top, bottom) = (y0.min(y1).max(room[1]), y0.max(y1).min(room[3]));
    if left >= right || top >= bottom {
        return None;
    }
    let point = (left.midpoint(right), top.midpoint(bottom));
    country
        .rings
        .iter()
        .any(|ring| encloses(view, ring, point))
        .then_some(point)
}

/// Even-odd test of a frame point against a ring in map units.
fn encloses(view: &View, ring: &[(f32, f32)], (px, py): (f32, f32)) -> bool {
    let framed: Vec<(f32, f32)> = ring.iter().map(|&q| view.frame(q)).collect();
    let mut inside = false;
    for (i, &(ax, ay)) in framed.iter().enumerate() {
        let (bx, by) = framed[(i + 1) % framed.len()];
        if (ay > py) != (by > py) && px < ax + (py - ay) / (by - ay) * (bx - ax) {
            inside = !inside;
        }
    }
    inside
}

/// Neighbouring names: readable on land and water, quieter than a place.
const NEIGHBOUR_INK: crate::canvas::Rgb = crate::canvas::PALE_BLUE;

/// Compact legend in the heading field (R05): each fill pattern with its
/// words, and an explicit key for land with no measurement.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "legend swatches are placed at whole pixels inside the heading field"
)]
pub(super) fn legend(p: &mut Painter) {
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
pub(super) fn measured_key(p: &mut Painter, area: [i32; 4]) {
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
