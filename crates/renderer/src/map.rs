//! Offline world map for the radar and regional pages (references R05,
//! R07): gray land, blue water, thin outlines, and countries with measured
//! outages marked by fill pattern, a mark and a written label.
//!
//! Geometry is Natural Earth 1:110m Admin 0 (public domain), pre-processed
//! offline by `assets/maps/build-world-admin0-110m.py` into equirectangular
//! units, and loaded once through `assets/maps/manifest.json` with a hash
//! check. Nothing here fetches or parses anything at draw time. The map
//! never shows simulated data: a country is marked only when an outage on
//! the page names it by ISO 3166-1 alpha-2 code.

use serde::Deserialize;
use tiny_skia::{
    FillRule, FilterQuality, Paint, PathBuilder, Pattern, Pixmap, SpreadMode, Stroke, Transform,
};

use crate::canvas::{MAP_BORDER, MAP_LAND, MAP_SELECTED, MAP_WATER, PALE_BLUE, Painter, Rgb};

/// Bounds on what a map file may contain.
const MAX_COUNTRIES: usize = 400;
const MAX_POINTS: usize = 100_000;
const MAX_NAME: usize = 80;

#[derive(Deserialize)]
struct MapFile {
    format: String,
    projection: String,
    lon_min: f32,
    lon_max: f32,
    lat_min: f32,
    lat_max: f32,
    units_per_degree: f32,
    width: f32,
    height: f32,
    countries: Vec<CountryFile>,
}

#[derive(Deserialize)]
struct CountryFile {
    iso_a2: String,
    name: String,
    label: [f32; 2],
    rings: Vec<Vec<f32>>,
}

pub struct Country {
    /// ISO 3166-1 alpha-2, upper case; empty when the source has none.
    pub iso_a2: String,
    pub name: String,
    /// Label point, in map units.
    pub label: (f32, f32),
    pub rings: Vec<Vec<(f32, f32)>>,
    /// Bounding box in map units: left, top, right, bottom.
    pub bounds: [f32; 4],
}

pub struct WorldMap {
    pub lon_min: f32,
    pub lat_max: f32,
    pub units_per_degree: f32,
    /// Extent in map units.
    pub width: f32,
    pub height: f32,
    pub countries: Vec<Country>,
}

/// How a country is marked. Each has its own fill pattern, mark and
/// legend label, so nothing depends on colour alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mark {
    /// A measured outage that is still ongoing: solid fill.
    Ongoing,
    /// An outage inside part of the country (ISO 3166-2 region): stripes.
    Regional,
    /// A measured outage that has ended: pale hatching.
    Ended,
    /// A connectivity drop a measurement (IODA) saw, not a reported
    /// outage: yellow dots on the land.
    Measured,
}

/// On-air map credit (`geography.json` `credit`, naming the pinned build
/// rather than the package's unverified fixture; docs/08 C8).
pub const CREDIT: &str = "MADE WITH NATURAL EARTH 1:110M";

/// A marked country is the geographic scope of a measurement, drawn in the
/// geography contract's selection yellow: never a severity colour, and no
/// value becomes a colour (`selected_region_semantics`). The fill pattern
/// and the legend's words give the outage state.
pub const ONGOING_FILL: Rgb = MAP_SELECTED;
pub const ENDED_HATCH: Rgb = PALE_BLUE;

impl WorldMap {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let file: MapFile = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if file.format != "packetweather-map-1" || file.projection != "equirectangular" {
            return Err("unsupported map format".into());
        }
        let finite = [
            file.lon_min,
            file.lon_max,
            file.lat_min,
            file.lat_max,
            file.units_per_degree,
            file.width,
            file.height,
        ]
        .iter()
        .all(|v| v.is_finite());
        if !finite
            || file.units_per_degree <= 0.0
            || file.width <= 0.0
            || file.height <= 0.0
            || file.width > 100_000.0
            || file.height > 100_000.0
        {
            return Err("invalid map extent".into());
        }
        if file.countries.len() > MAX_COUNTRIES {
            return Err("too many countries".into());
        }
        let mut points = 0usize;
        let mut countries = Vec::with_capacity(file.countries.len());
        for country in file.countries {
            let code = country.iso_a2;
            if !(code.is_empty()
                || (code.len() == 2 && code.bytes().all(|b| b.is_ascii_uppercase())))
            {
                return Err(format!("invalid country code `{code}`"));
            }
            let name = crate::text::clean(&country.name);
            if name.is_empty() || name.chars().count() > MAX_NAME {
                return Err("invalid country name".into());
            }
            let inside = |x: f32, y: f32| {
                x.is_finite()
                    && y.is_finite()
                    && (0.0..=file.width).contains(&x)
                    && (0.0..=file.height).contains(&y)
            };
            let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            let mut rings = Vec::with_capacity(country.rings.len());
            for ring in country.rings {
                if ring.len() % 2 != 0 || ring.len() < 6 {
                    return Err(format!("{name}: malformed ring"));
                }
                points += ring.len() / 2;
                if points > MAX_POINTS {
                    return Err("too many points".into());
                }
                let mut out = Vec::with_capacity(ring.len() / 2);
                for pair in ring.as_chunks::<2>().0 {
                    let (x, y) = (pair[0], pair[1]);
                    if !inside(x, y) {
                        return Err(format!("{name}: point outside the map"));
                    }
                    bounds = [
                        bounds[0].min(x),
                        bounds[1].min(y),
                        bounds[2].max(x),
                        bounds[3].max(y),
                    ];
                    out.push((x, y));
                }
                rings.push(out);
            }
            if rings.is_empty() || !inside(country.label[0], country.label[1]) {
                return Err(format!("{name}: no geometry"));
            }
            countries.push(Country {
                iso_a2: code,
                name,
                label: (country.label[0], country.label[1]),
                rings,
                bounds,
            });
        }
        if countries.is_empty() {
            return Err("no countries".into());
        }
        Ok(Self {
            lon_min: file.lon_min,
            lat_max: file.lat_max,
            units_per_degree: file.units_per_degree,
            width: file.width,
            height: file.height,
            countries,
        })
    }

    /// Index of the country with this ISO 3166-1 alpha-2 code.
    pub fn find(&self, code: &str) -> Option<usize> {
        let code = code.trim();
        if code.len() != 2 {
            return None;
        }
        self.countries
            .iter()
            .position(|c| !c.iso_a2.is_empty() && c.iso_a2.eq_ignore_ascii_case(code))
    }

    /// Longitude and latitude to map units.
    pub fn units(&self, lon: f32, lat: f32) -> (f32, f32) {
        (
            (lon - self.lon_min) * self.units_per_degree,
            (self.lat_max - lat) * self.units_per_degree,
        )
    }
}

/// Where map units land in the frame: `frame = origin + (unit - from) * scale`.
#[derive(Debug, Clone, Copy)]
pub struct View {
    /// Frame rectangle the map fills: left, top, width, height.
    pub rect: [i32; 4],
    pub from: (f32, f32),
    pub scale: f32,
}

impl View {
    /// The whole map fitted into `rect`, centred, aspect kept.
    pub fn world(map: &WorldMap, rect: [i32; 4]) -> Self {
        Self::window(map, rect, [0.0, 0.0, map.width, map.height])
    }

    /// The window (left, top, right, bottom in map units) fitted to `rect`,
    /// grown to the rectangle's aspect and kept inside the map.
    #[expect(
        clippy::cast_precision_loss,
        reason = "the renderer fits maps inside a rectangle measuring 1722x592 pixels"
    )]
    pub fn window(map: &WorldMap, rect: [i32; 4], window: [f32; 4]) -> Self {
        let (w, h) = (rect[2].max(1) as f32, rect[3].max(1) as f32);
        let (mut ww, mut wh) = (
            (window[2] - window[0]).max(1.0),
            (window[3] - window[1]).max(1.0),
        );
        let (cx, cy) = (window[0].midpoint(window[2]), window[1].midpoint(window[3]));
        if ww / wh < w / h {
            ww = wh * w / h;
        } else {
            wh = ww * h / w;
        }
        let _ = wh;
        // Never zoom out past the whole map; centre what is left over.
        let scale = (w / ww).max((w / map.width).min(h / map.height));
        let (vw, vh) = (w / scale, h / scale);
        let left = if vw >= map.width {
            (map.width - vw) / 2.0
        } else {
            (cx - vw / 2.0).clamp(0.0, map.width - vw)
        };
        let top = if vh >= map.height {
            (map.height - vh) / 2.0
        } else {
            (cy - vh / 2.0).clamp(0.0, map.height - vh)
        };
        Self {
            rect,
            from: (left, top),
            scale,
        }
    }

    /// Map units to frame pixels.
    #[expect(
        clippy::cast_precision_loss,
        reason = "the renderer uses frame origins within the 1920x1080 canvas"
    )]
    pub fn frame(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (
            self.rect[0] as f32 + (x - self.from.0) * self.scale,
            self.rect[1] as f32 + (y - self.from.1) * self.scale,
        )
    }
}

/// A small repeating stripe tile for the patterned fills.
fn stripes(color: Rgb, ground: Option<Rgb>, size: u32, width: u32, rising: bool) -> Option<Pixmap> {
    let mut tile = Pixmap::new(size, size)?;
    let data = tile.data_mut();
    for y in 0..size {
        for x in 0..size {
            let d = if rising {
                (x + y) % size
            } else {
                (x + size - y) % size
            };
            let at = ((y * size + x) * 4) as usize;
            let px = if d < width { Some(color) } else { ground };
            if let Some(c) = px {
                data[at..at + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
    }
    Some(tile)
}

/// A small repeating tile of square dots for the measured fill.
fn dots(color: Rgb, ground: Rgb, size: u32, dot: u32) -> Option<Pixmap> {
    let mut tile = Pixmap::new(size, size)?;
    let data = tile.data_mut();
    for y in 0..size {
        for x in 0..size {
            let at = ((y * size + x) * 4) as usize;
            let c = if x < dot && y < dot { color } else { ground };
            data[at..at + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    Some(tile)
}

/// The fill tile of each patterned mark; `None` for the solid fill.
fn tile(mark: Mark) -> Option<Pixmap> {
    match mark {
        Mark::Ongoing => None,
        Mark::Regional => stripes(ONGOING_FILL, Some(MAP_LAND), 14, 6, true),
        Mark::Ended => stripes(ENDED_HATCH, Some(MAP_LAND), 12, 3, false),
        Mark::Measured => dots(ONGOING_FILL, MAP_LAND, 10, 5),
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "the renderer projects paths relative to a map origin within the 1920x1080 canvas"
)]
fn country_path(country: &Country, view: &View) -> Option<tiny_skia::Path> {
    let mut builder = PathBuilder::new();
    let (ox, oy) = (view.rect[0] as f32, view.rect[1] as f32);
    for ring in &country.rings {
        for (index, point) in ring.iter().enumerate() {
            let (x, y) = view.frame(*point);
            let (x, y) = (x - ox, y - oy);
            if index == 0 {
                builder.move_to(x, y);
            } else {
                builder.line_to(x, y);
            }
        }
        builder.close();
    }
    builder.finish()
}

/// Draw the map into `view.rect`: water, land, marked countries, outlines.
/// Rendered off-screen at the rectangle's size, so it is naturally clipped,
/// then copied into the page.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "the renderer supplies a positive 1722x592 map rectangle on the 1920x1080 canvas"
)]
pub fn draw(painter: &mut Painter, map: &WorldMap, view: &View, marks: &[(usize, Mark)]) {
    let [x, y, width, height] = view.rect;
    let Some(mut pixmap) = Pixmap::new(width.max(1) as u32, height.max(1) as u32) else {
        return;
    };
    pixmap.fill(tiny_skia::Color::from_rgba8(
        MAP_WATER[0],
        MAP_WATER[1],
        MAP_WATER[2],
        255,
    ));
    let solid = |country: Rgb| {
        let mut paint = Paint::default();
        paint.set_color_rgba8(country[0], country[1], country[2], 255);
        paint.anti_alias = true;
        paint
    };
    let visible = |country: &Country| {
        let (left, top) = view.frame((country.bounds[0], country.bounds[1]));
        let (right, bottom) = view.frame((country.bounds[2], country.bounds[3]));
        right >= x as f32
            && left <= (x + width) as f32
            && bottom >= y as f32
            && top <= (y + height) as f32
    };
    let paths: Vec<Option<tiny_skia::Path>> = map
        .countries
        .iter()
        .map(|country| {
            if visible(country) {
                country_path(country, view)
            } else {
                None
            }
        })
        .collect();

    let land = solid(MAP_LAND);
    for path in paths.iter().flatten() {
        pixmap.fill_path(path, &land, FillRule::EvenOdd, Transform::identity(), None);
    }

    let tiles: Vec<(Mark, Option<Pixmap>)> = [Mark::Regional, Mark::Ended, Mark::Measured]
        .into_iter()
        .map(|m| (m, tile(m)))
        .collect();
    for (index, mark) in marks {
        let Some(Some(path)) = paths.get(*index) else {
            continue;
        };
        let tile = tiles
            .iter()
            .find(|(m, _)| m == mark)
            .and_then(|(_, t)| t.as_ref());
        let paint = match tile {
            None => solid(ONGOING_FILL),
            Some(tile) => Paint {
                shader: Pattern::new(
                    tile.as_ref(),
                    SpreadMode::Repeat,
                    FilterQuality::Nearest,
                    1.0,
                    Transform::identity(),
                ),
                anti_alias: true,
                ..Paint::default()
            },
        };
        pixmap.fill_path(path, &paint, FillRule::EvenOdd, Transform::identity(), None);
    }

    let border = solid(MAP_BORDER);
    let stroke = Stroke {
        width: (view.scale * 4.0).clamp(1.0, 2.0),
        ..Stroke::default()
    };
    for path in paths.iter().flatten() {
        pixmap.stroke_path(path, &border, &stroke, Transform::identity(), None);
    }
    // Marked countries get a heavier black edge so they stand out from
    // their neighbours even in grayscale.
    let edge = Stroke {
        width: 3.0,
        ..Stroke::default()
    };
    for (index, _) in marks {
        if let Some(Some(path)) = paths.get(*index) {
            pixmap.stroke_path(path, &solid([0, 0, 0]), &edge, Transform::identity(), None);
        }
    }
    painter.blit(pixmap.data(), width as usize, height as usize, x, y);
}

/// The legend swatch for a mark, or plain land for `None`.
#[expect(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "fill tiles are 10 to 14 pixels wide and legend swatches use 26 positive pixels per side"
)]
pub fn swatch(p: &mut Painter, mark: Option<Mark>, x: i32, y: i32, size: i32) {
    match (mark, mark.and_then(tile)) {
        (Some(Mark::Ongoing), _) => p.rect(x, y, size, size, ONGOING_FILL),
        (_, Some(tile)) => {
            let n = tile.width() as i32;
            let mut rgba = Vec::with_capacity((size * size * 4) as usize);
            for row in 0..size {
                for col in 0..size {
                    let at = (((row % n) * n + (col % n)) * 4) as usize;
                    rgba.extend_from_slice(&tile.data()[at..at + 4]);
                }
            }
            p.blit(&rgba, size as usize, size as usize, x, y);
        }
        _ => p.rect(x, y, size, size, MAP_LAND),
    }
    p.outline(x, y, size, size, 2, [0, 0, 0]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny() -> WorldMap {
        let json = r#"{"format":"packetweather-map-1","projection":"equirectangular",
            "lon_min":-180,"lon_max":180,"lat_min":-57,"lat_max":85,"units_per_degree":10,
            "width":3600,"height":1420,"countries":[
            {"iso_a2":"AA","name":"Square","label":[150,150],"rings":[[100,100,200,100,200,200,100,200]]}]}"#;
        WorldMap::parse(json.as_bytes()).unwrap()
    }

    #[test]
    fn parses_finds_and_projects() {
        let map = tiny();
        assert_eq!(map.find("aa"), Some(0));
        assert_eq!(map.find("ZZ"), None);
        assert_eq!(map.find(""), None);
        assert_eq!(map.units(-180.0, 85.0), (0.0, 0.0));
        assert_eq!(map.units(0.0, 0.0), (1800.0, 850.0));
        let view = View::world(&map, [0, 0, 1800, 710]);
        assert_eq!(view.frame((3600.0, 1420.0)), (1800.0, 710.0));
    }

    #[test]
    fn a_window_keeps_aspect_and_stays_inside_the_map() {
        let map = tiny();
        let view = View::window(&map, [10, 20, 1000, 500], [1700.0, 300.0, 1900.0, 400.0]);
        let (l, t) = view.frame((view.from.0, view.from.1));
        assert_eq!((l, t), (10.0, 20.0));
        assert!(view.from.0 >= 0.0 && view.from.1 >= 0.0);
        assert!(view.from.0 + 1000.0 / view.scale <= 3600.0 + 0.01);
        assert!(view.from.1 + 500.0 / view.scale <= 1420.0 + 0.01);
    }

    #[test]
    fn malformed_maps_are_refused() {
        for bad in [
            "{}",
            r#"{"format":"other","projection":"equirectangular","lon_min":0,"lon_max":1,"lat_min":0,"lat_max":1,"units_per_degree":1,"width":1,"height":1,"countries":[]}"#,
            r#"{"format":"packetweather-map-1","projection":"equirectangular","lon_min":0,"lon_max":1,"lat_min":0,"lat_max":1,"units_per_degree":1,"width":10,"height":10,"countries":[{"iso_a2":"aa","name":"x","label":[1,1],"rings":[[1,1,2,2,3,1]]}]}"#,
            r#"{"format":"packetweather-map-1","projection":"equirectangular","lon_min":0,"lon_max":1,"lat_min":0,"lat_max":1,"units_per_degree":1,"width":10,"height":10,"countries":[{"iso_a2":"AA","name":"x","label":[1,1],"rings":[[1,1,2,2,30,1]]}]}"#,
        ] {
            assert!(WorldMap::parse(bad.as_bytes()).is_err(), "{bad}");
        }
    }
}
