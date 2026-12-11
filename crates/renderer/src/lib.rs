//! The compositor: draws a `BlockPlan` to opaque 1920x1080 RGBA frames on
//! the CPU.
//!
//! All files are read once in `Renderer::new`; `draw` touches no file and no
//! network. The static layers of a page (background, chrome, body text,
//! footer) are rendered once into an off-screen buffer and cached; each frame
//! copies the cached page and adds only what moves: the lower display
//! line, the clock, the alert or correction strip and the caption band.
//! Pages change by a cut, as the WeatherSTAR 4000's did from 20 February
//! 1991. With `reduced_motion` set in `config/station.json` the lower
//! display line holds still lines instead of crawling.
//!
//! Layout (design/PacketWeather-v0.21/04-production.md:41 and
//! `production/layouts.json`, see `geometry`): title band y54-154, body
//! y170-768, credits y780-862, captions y874-960, ticker y972-1026,
//! everything inside the 5% title-safe area x96-1824, in the eleven layers
//! of 04:117-129.
//!
//! Look (05-assets-audio.md, references R01-R13): a WeatherSTAR 4000 style
//! frame composed natively at 1920x1080. Orange-to-brown heading field with
//! the station bug at the left and the clock on a blue field at the right,
//! deep blue recessed content panel with a square bevel, orange-brown frame
//! sides, and a blue lower display line; Spleen bitmap lettering with a
//! black outline and hard drop shadow (`text`).

pub mod assets;
mod bdf;
mod builtin_face;
pub mod canvas;
mod caption;
pub mod geometry;
mod layout;
pub mod map;
mod pages;
mod strip;
pub mod text;
pub mod ticker;
pub mod validate;

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::fmt::{self, Write as _};
use std::fs;
use std::hash::Hasher;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use station_contracts::media::{FRAME_BYTES, FRAME_HEIGHT, FRAME_WIDTH};
use station_contracts::scene::{BlockPlan, Page, PageBody};
use station_products::time;

use assets::Icon;
use canvas::{CREAM, GOLD, LOWER_BLUE, Painter, Rgb, TITLE_YELLOW, WHITE};
use map::WorldMap;
use text::Fonts;
use ticker::TickerStrip;

pub use layout::Layout;
pub use pages::cg::upper;
pub use pages::{current_status, outlook_status, source_state};
pub use strip::{active_alert, active_correction};

pub const WIDTH: usize = FRAME_WIDTH as usize;
pub const HEIGHT: usize = FRAME_HEIGHT as usize;

/// Title-safe area: 5% inset.
pub const SAFE_LEFT: i32 = geometry::TITLE[0];
pub const SAFE_RIGHT: i32 = geometry::TITLE[0] + geometry::TITLE[2];
pub const TITLE_TOP: i32 = geometry::TITLE[1];
pub const TITLE_BOTTOM: i32 = geometry::TITLE[1] + geometry::TITLE[3];
/// The body panel.
pub const PANEL_TOP: i32 = geometry::BODY[1];
pub const PANEL_BOTTOM: i32 = geometry::BODY[1] + geometry::BODY[3];
pub const CREDITS_TOP: i32 = geometry::CREDITS[1];
pub const CREDITS_BOTTOM: i32 = geometry::CREDITS[1] + geometry::CREDITS[3];
pub const CAPTION_TOP: i32 = geometry::CAPTIONS[1];
pub const CAPTION_BOTTOM: i32 = geometry::CAPTIONS[1] + geometry::CAPTIONS[3];
pub const TICKER_TOP: i32 = geometry::TICKER[1];
pub const TICKER_BOTTOM: i32 = geometry::TICKER[1] + geometry::TICKER[3];
pub const STRIP_TOP: i32 = geometry::STRIP[1];
pub const STRIP_BOTTOM: i32 = geometry::STRIP[1] + geometry::STRIP[3];

/// Left edge of the clock box on the blue clock field.
pub const CLOCK_LEFT: i32 = geometry::CLOCK[0];

/// Lower display line crawl speed: five characters a second at the line's
/// 30 px pitch, the rate of `motion.ticker.pixels_per_second` (90 px/s)
/// at the 18 px pitch of the 36 px ticker role it replaces (docs/08 C12).
pub const TICKER_PIXELS_PER_SECOND: u64 = 150;

pub(crate) const TICKER_BAND: Rgb = LOWER_BLUE;
const PAGE_CACHE: usize = 4;

#[derive(Debug)]
pub enum RenderError {
    Io(PathBuf, std::io::Error),
    Parse(PathBuf, serde_json::Error),
    Invalid(PathBuf, String),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RenderError::Io(path, err) => write!(f, "{}: {err}", path.display()),
            RenderError::Parse(path, err) => write!(f, "{}: {err}", path.display()),
            RenderError::Invalid(path, why) => write!(f, "{}: {why}", path.display()),
        }
    }
}

impl std::error::Error for RenderError {}

#[derive(Debug, Deserialize)]
struct StationFile {
    name: String,
    tagline: String,
    timezone: String,
    /// Still lower-display lines instead of the crawl.
    #[serde(default)]
    reduced_motion: bool,
}

/// On-air identity, read from `config/station.json`.
#[derive(Debug, Clone)]
pub struct Identity {
    pub name: String,
    pub tagline: String,
    /// The configured zone the clock shows, with its abbreviation.
    pub zone: time::Zone,
}

struct CachedPage {
    key: u64,
    last_used: u64,
    data: Vec<u8>,
    /// Icon loops on the page, played per frame unless motion is reduced.
    loops: Vec<canvas::Loop>,
}

pub struct Renderer {
    identity: Identity,
    fonts: Fonts,
    world_map: Option<WorldMap>,
    icons: HashMap<String, Icon>,
    product_icons: HashMap<String, String>,
    fps: u64,
    background: Vec<u8>,
    pages: Vec<CachedPage>,
    ticker: Option<TickerStrip>,
    strip: Option<strip::CorrectionStrip>,
    uses: u64,
    pages_rendered: u64,
    warnings: Vec<String>,
    reduced_motion: bool,
    caption_overflows: u64,
}

/// What page templates need besides the painter.
pub(crate) struct PageContext<'a> {
    pub identity: &'a Identity,
    pub icons: &'a HashMap<String, Icon>,
    pub product_icons: &'a HashMap<String, String>,
    /// Country outlines for map pages; `None` means text tables.
    pub map: Option<&'a WorldMap>,
    /// Frames per second, for turning page frames into clock times.
    pub fps: u64,
    /// The z80 strip is on screen during this page; body content ends
    /// above it.
    pub correction_strip: bool,
    /// The block's start: a date in another year carries its year
    /// (`cg::date`).
    pub today_unix: i64,
    /// A radar page past its zoom frame draws its local view
    /// (`pages::zoom_frame`).
    pub zoomed: bool,
}

/// Hashes a `Debug` rendering without building the string.
struct HashWriter(DefaultHasher);

impl fmt::Write for HashWriter {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.0.write(s.as_bytes());
        Ok(())
    }
}

fn find_span<T>(items: &[T], frame: u64, span: impl Fn(&T) -> (u64, u64)) -> Option<usize> {
    if items.is_empty() {
        return None;
    }
    let found = items.iter().position(|item| {
        let (start, end) = span(item);
        frame >= start && frame < end
    });
    // Outside every span: hold the nearest end rather than draw nothing.
    Some(found.unwrap_or(if frame < span(&items[0]).0 {
        0
    } else {
        items.len() - 1
    }))
}

impl Renderer {
    /// Load the station identity, fonts and icons from the configuration
    /// root. Only a missing or invalid `config/station.json` is an error;
    /// missing fonts or icons degrade to the text-only look and are reported
    /// by `warnings`.
    pub fn new(config_dir: impl AsRef<Path>) -> Result<Self, RenderError> {
        let root = config_dir.as_ref();
        let station_path = root.join(station_products::STATION_PATH);
        let text = fs::read_to_string(&station_path)
            .map_err(|e| RenderError::Io(station_path.clone(), e))?;
        let station: StationFile =
            serde_json::from_str(&text).map_err(|e| RenderError::Parse(station_path.clone(), e))?;
        if text::clean(&station.name).is_empty() {
            return Err(RenderError::Invalid(
                station_path,
                "station name is empty".into(),
            ));
        }

        let zone = time::Zone::named(&station.timezone)
            .map_err(|why| RenderError::Invalid(station_path.clone(), why))?;
        let loaded = assets::load(root);
        let warnings = loaded.warnings;
        let identity = Identity {
            name: text::clean(&station.name),
            tagline: text::clean(&station.tagline),
            zone,
        };
        let fps = frame_rate(root);
        let layouts_path = root.join(station_contracts::layouts::LAYOUTS_PATH);
        let layouts: station_contracts::layouts::Layouts = serde_json::from_str(
            &fs::read_to_string(&layouts_path)
                .map_err(|e| RenderError::Io(layouts_path.clone(), e))?,
        )
        .map_err(|e| RenderError::Parse(layouts_path.clone(), e))?;
        let differences = geometry::differences(&layouts);
        if !differences.is_empty() {
            return Err(RenderError::Invalid(layouts_path, differences.join("; ")));
        }
        Ok(Self {
            identity,
            fonts: Fonts::new(loaded.fonts),
            world_map: loaded.world_map,
            icons: loaded.icons,
            product_icons: loaded.product_icons,
            fps,
            reduced_motion: station.reduced_motion,
            caption_overflows: 0,
            background: pages::background(),
            pages: Vec::new(),
            ticker: None,
            strip: None,
            uses: 0,
            pages_rendered: 0,
            warnings,
        })
    }

    /// The full-bleed background every frame is drawn on: top strip,
    /// heading field, frame sides and the lower display line. Nothing else
    /// is drawn outside the title-safe area, except the bulletin's red field.
    pub fn background(&self) -> &[u8] {
        &self.background
    }

    /// Problems found while loading assets (hash mismatch, missing file...).
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    pub fn identity(&self) -> &Identity {
        &self.identity
    }

    pub fn icon_count(&self) -> usize {
        self.icons.len()
    }

    /// Whether the hash-checked bitmap face loaded (otherwise the built-in
    /// 5x7 face draws everything).
    pub fn has_font(&self) -> bool {
        self.fonts.has_font()
    }

    /// Whether the hash-checked world map loaded. Without it, radar and
    /// regional pages are text tables.
    pub fn has_map(&self) -> bool {
        self.world_map.is_some()
    }

    /// Frame pixel of a longitude and latitude on the world radar map, for
    /// structural tests. `None` without a map.
    pub fn world_map_pixel(&self, lon: f32, lat: f32) -> Option<(f32, f32)> {
        let map = self.world_map.as_ref()?;
        let view = pages::world_view(map);
        Some(view.frame(map.units(lon, lat)))
    }

    /// Where a radar page that lists `band_rows` reports below its map
    /// (a measured drop, an incident) and a headline of `headline_rows`
    /// above it (the calm and unknown statements) draws a point, without a
    /// strip.
    pub fn banded_map_pixel(
        &self,
        lon: f32,
        lat: f32,
        band_rows: usize,
        headline_rows: usize,
    ) -> Option<(f32, f32)> {
        let map = self.world_map.as_ref()?;
        let view = pages::world_view_above_band(map, band_rows, headline_rows);
        Some(view.frame(map.units(lon, lat)))
    }

    /// How many of `page`'s items its template draws at the minimum type
    /// sizes of 04 "Graphics composition" (body 42 px, nothing below
    /// 30 px). Items beyond this are not drawn; the page footer shows a
    /// "continued" count instead. The product compiler can use this to size
    /// its pages so that nothing is left over.
    pub fn page_capacity(&mut self, template: &str, page: &Page) -> usize {
        pages::capacity(&mut self.fonts, self.world_map.as_ref(), template, page)
    }

    /// The smallest type size, in pixels, drawn since the renderer was
    /// created (`None` before any text). For the minimum-size test.
    pub fn smallest_text_px(&self) -> Option<f32> {
        self.fonts.smallest_drawn()
    }

    /// How many static pages have been rendered (cache misses) so far.
    pub fn pages_rendered(&self) -> u64 {
        self.pages_rendered
    }

    /// Draw the frame at `frame_in_block` of `plan` into `out`, which must
    /// hold `FRAME_BYTES`. `now_unix` is the wall clock shown on screen.
    /// The whole buffer is always written and fully opaque.
    pub fn draw(
        &mut self,
        plan: &BlockPlan,
        frame_in_block: u64,
        caption: Option<&str>,
        now_unix: i64,
        out: &mut [u8],
    ) {
        if out.len() < FRAME_BYTES {
            // Not a frame buffer; leave it opaque black rather than panic.
            for px in out.as_chunks_mut::<4>().0 {
                px.copy_from_slice(&[0, 0, 0, 255]);
            }
            return;
        }
        let out = &mut out[..FRAME_BYTES];
        self.uses += 1;

        let located = find_span(&plan.scenes, frame_in_block, |s| {
            (s.start_frame, s.end_frame)
        })
        .and_then(|scene_index| {
            let pages = &plan.scenes[scene_index].pages;
            find_span(pages, frame_in_block, |p| (p.start_frame, p.end_frame))
                .map(|p| (scene_index, p))
        });

        let block_frames = plan.scenes.last().map_or(0, |s| s.end_frame);
        let absolute = plan
            .block_index
            .wrapping_mul(block_frames)
            .wrapping_add(frame_in_block);
        let routine = located
            .is_some_and(|(scene, page)| strip_allowed(&plan.scenes[scene].pages[page].body));
        let correction = strip::correction_with_sources(plan).filter(|_| routine);
        let alert = active_alert(plan, frame_in_block, now_unix).filter(|_| routine);
        match located {
            None => self.slate(out, now_unix),
            Some((scene_index, page_index)) => {
                // A cut: the page's first frame is the whole new page, so
                // old and new facts are never on screen together.
                let zoomed = self.world_map.as_ref().is_some_and(|world| {
                    pages::zoom_frame(world, &plan.scenes[scene_index], page_index)
                        .is_some_and(|at| frame_in_block >= at)
                });
                let current = self.page(plan, (scene_index, page_index), zoomed);
                out.copy_from_slice(&self.pages[current].data);
                if !self.reduced_motion {
                    let mut painter = Painter::new(out, WIDTH, HEIGHT, &mut self.fonts);
                    for icon_loop in &self.pages[current].loops {
                        icon_loop.play(&mut painter, &self.icons, absolute);
                    }
                }
            }
        }

        self.draw_ticker(plan, absolute, out);
        self.draw_clock(now_unix, out);
        if correction.is_some() || alert.is_some() {
            self.draw_strip(correction, alert, absolute, out);
        }
        if let Some(caption) = caption {
            self.draw_caption(caption, out);
        }
    }

    /// Index of the cached static page, rendering it on a miss.
    fn page(&mut self, plan: &BlockPlan, at: (usize, usize), zoomed: bool) -> usize {
        let (scene_index, page_index) = at;
        let scene = &plan.scenes[scene_index];
        let page = &scene.pages[page_index];
        // The footer makes room for a strip that is on screen during any
        // part of the page.
        let correction_strip = strip_allowed(&page.body)
            && (active_correction(plan).is_some()
                || plan
                    .alert
                    .as_ref()
                    .is_some_and(|a| a.from_frame < page.end_frame));
        let mut hasher = HashWriter(DefaultHasher::new());
        // Everything the static layers depend on.
        let _ = write!(
            hasher,
            "{}|{}|{}|{}|{}|{:?}|{}|{}|{}|{:?}",
            correction_strip,
            zoomed,
            plan.block_start_unix,
            scene.product_id,
            scene.template,
            scene.fallback,
            page_index,
            scene.pages.len(),
            self.identity.name,
            scene.pages[page_index],
        );
        let key = hasher.0.finish();
        if let Some(index) = self.pages.iter().position(|p| p.key == key) {
            self.pages[index].last_used = self.uses;
            return index;
        }

        let index = if self.pages.len() < PAGE_CACHE {
            self.pages.push(CachedPage {
                key,
                last_used: self.uses,
                data: vec![0; FRAME_BYTES],
                loops: Vec::new(),
            });
            self.pages.len() - 1
        } else {
            let oldest = (0..self.pages.len())
                .min_by_key(|i| self.pages[*i].last_used)
                .unwrap_or(0);
            self.pages[oldest].key = key;
            self.pages[oldest].last_used = self.uses;
            oldest
        };
        let mut data = std::mem::take(&mut self.pages[index].data);
        data.copy_from_slice(&self.background);
        {
            let context = PageContext {
                identity: &self.identity,
                icons: &self.icons,
                product_icons: &self.product_icons,
                map: self.world_map.as_ref(),
                fps: self.fps,
                correction_strip,
                today_unix: plan.block_start_unix.cast_signed(),
                zoomed,
            };
            let mut painter = Painter::new(&mut data, WIDTH, HEIGHT, &mut self.fonts);
            pages::render(&mut painter, &context, plan, scene_index, page_index);
            self.pages[index].loops = std::mem::take(&mut painter.loops);
        }
        self.pages[index].data = data;
        self.pages_rendered += 1;
        index
    }

    /// A plan with nothing to show: station name on the standard chrome.
    fn slate(&mut self, out: &mut [u8], now_unix: i64) {
        out.copy_from_slice(&self.background);
        let context = PageContext {
            identity: &self.identity,
            icons: &self.icons,
            product_icons: &self.product_icons,
            map: self.world_map.as_ref(),
            fps: self.fps,
            correction_strip: false,
            today_unix: now_unix,
            zoomed: false,
        };
        let mut painter = Painter::new(out, WIDTH, HEIGHT, &mut self.fonts);
        pages::chrome(&mut painter, &context, None, &self.identity.name);
    }

    /// Two right-aligned lines on the clock field in the heading's lettering,
    /// as in R02-R09: time with its zone, then weekday, month and day.
    #[expect(
        clippy::cast_precision_loss,
        reason = "clock field coordinates fit the 1920x1080 frame"
    )]
    fn draw_clock(&mut self, now_unix: i64, out: &mut [u8]) {
        let (local, zone) = self.identity.zone.local(now_unix);
        let time_line = format!("{} {zone}", time::clock_hms(local));
        let date_line = clock_date(local);
        let mut painter = Painter::new(out, WIDTH, HEIGHT, &mut self.fonts);
        painter.set_clip(CLOCK_LEFT, TITLE_TOP, SAFE_RIGHT, TITLE_BOTTOM);
        let right = (SAFE_RIGHT - 12) as f32;
        for (line, baseline) in [(&time_line, 44), (&date_line, 94)] {
            painter.text_right(
                line,
                right,
                (TITLE_TOP + baseline) as f32,
                geometry::LINE_PX,
                WHITE,
            );
        }
    }
}

/// Routine pages carry the correction strip; the correction page itself
/// and the full-screen bulletin (z90) do not.
fn strip_allowed(body: &PageBody) -> bool {
    !matches!(
        body,
        PageBody::Correction { .. } | PageBody::Bulletin { .. }
    )
}

/// The clock's frame rate from `production/flavors.json`; 30 if unreadable.
fn frame_rate(root: &Path) -> u64 {
    #[derive(Deserialize)]
    struct Clock {
        fps: u64,
    }
    fs::read_to_string(root.join(station_contracts::FLAVORS_PATH))
        .ok()
        .and_then(|text| serde_json::from_str::<Clock>(&text).ok())
        .map_or(30, |clock| clock.fps.clamp(1, 240))
}

/// `WED JAN 2` for the clock's second line: weekday, month, day, the
/// order of the WeatherSTAR 4000's date (R02 "TUE JAN 14", R03 "TUE NOV 5",
/// R08 "FRI JUN 5").
#[expect(
    clippy::cast_possible_truncation,
    reason = "the Euclidean weekday remainder is in 0..7 and the month is in 1..=12"
)]
fn clock_date(unix: i64) -> String {
    const DAYS: [&str; 7] = ["THU", "FRI", "SAT", "SUN", "MON", "TUE", "WED"];
    const MONTHS: [&str; 12] = [
        "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
    ];
    let weekday = DAYS[unix.div_euclid(86_400).rem_euclid(7) as usize];
    let (_, month, day) = time::ymd(unix);
    format!("{weekday} {} {day}", MONTHS[month as usize - 1])
}

/// Colours used by the persistent chrome, exposed for structural tests.
pub mod look {
    use super::{CREAM, GOLD, Rgb, TICKER_BAND, TITLE_YELLOW};
    pub const TICKER_BACKGROUND: Rgb = TICKER_BAND;
    pub const TITLE_TEXT: Rgb = TITLE_YELLOW;
    pub const BUG_TEXT: Rgb = CREAM;
    pub const ACCENT: Rgb = GOLD;
    /// Raised bevel at the top-left corner of the station bug.
    pub const BUG_EDGE: Rgb = crate::canvas::BEVEL_LIGHT;
    /// Station bug box: left, top, right, bottom.
    pub const BUG_BOX: [i32; 4] = [
        super::SAFE_LEFT,
        super::TITLE_TOP,
        crate::pages::BUG_RIGHT,
        162,
    ];
}

/// Encode an opaque RGBA frame as PNG.
pub fn encode_png(frame: &[u8]) -> Option<Vec<u8>> {
    let mut pixmap = tiny_skia::Pixmap::new(FRAME_WIDTH, FRAME_HEIGHT)?;
    if frame.len() != pixmap.data().len() {
        return None;
    }
    pixmap.data_mut().copy_from_slice(frame);
    pixmap.encode_png().ok()
}

#[cfg(test)]
mod tests {
    use super::clock_date;

    #[test]
    fn the_clock_date_reads_weekday_month_day() {
        // R03 airs "TUE NOV 5" for 5 November 1991.
        assert_eq!(clock_date(689_370_577), "TUE NOV 5");
        assert_eq!(clock_date(1_796_907_667), "THU DEC 10");
    }
}
