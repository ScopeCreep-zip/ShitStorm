//! The renderer as the product compiler's presenter (04 "Scene grammar":
//! "Reject a page that cannot be presented accurately"): a page is drawn
//! off screen with the issue log recording, and any cut text, missing
//! glyph, hidden item, clipped or colliding run is a reason it may not air.
//! Narration time comes from the narration compiler with the same caption
//! measurement the band uses on air.

use std::path::Path;

use station_contracts::media::FRAME_BYTES;
use station_contracts::scene::{BlockPlan, Scene};
use station_narration::{Catalog, Lexicon, Timebase};
use station_products::{PageCheck, Presenter};

use crate::canvas::Painter;
use crate::caption::Band;
use crate::{HEIGHT, PageContext, RenderError, Renderer, WIDTH, pages};

/// What narration timing needs.
struct Narration {
    station: station_narration::Station,
    catalog: Catalog,
    lexicon: Lexicon,
    timebase: Timebase,
}

impl Narration {
    fn load(root: &Path, fps: u64) -> Result<Self, RenderError> {
        let invalid = |path: &str, why: String| RenderError::Invalid(root.join(path), why);
        let station = station_narration::Station::load(&root.join(station_narration::STATION_PATH))
            .map_err(|e| invalid(station_narration::STATION_PATH, e))?;
        let catalog = Catalog::load(&root.join(station_narration::CATALOG_PATH))
            .map_err(|e| invalid(station_narration::CATALOG_PATH, e.join("; ")))?;
        let lexicon = Lexicon::load(&root.join(station_narration::LEXICON_PATH))
            .map_err(|e| invalid(station_narration::LEXICON_PATH, e))?;
        let design = station_contracts::Design::load(root)
            .map_err(|e| invalid("production", e.to_string()))?;
        let rates = station_playout::Timebase::of(&design);
        let fps_num = u32::try_from(fps).map_err(|e| invalid("production", e.to_string()))?;
        Ok(Self {
            station,
            catalog,
            lexicon,
            timebase: Timebase {
                sample_rate: rates.sample_rate,
                fps_num,
                fps_den: 1,
            },
        })
    }
}

/// The page's scene as a one-scene plan, framed as the compiler has it.
fn plan_of(page: &PageCheck<'_>) -> BlockPlan {
    let start = page.pages.first().map_or(0, |p| p.start_frame);
    let end = page.pages.last().map_or(0, |p| p.end_frame);
    BlockPlan {
        block_index: 0,
        block_start_unix: page.block_start_unix,
        station_name: String::new(),
        publication_id: None,
        publication_revision: None,
        scenes: vec![Scene {
            slot_index: 0,
            product_id: page.product_id.to_string(),
            template: page.template.to_string(),
            start_frame: start,
            end_frame: end,
            fallback: page.fallback,
            pages: page.pages.to_vec(),
        }],
        ticker: Vec::new(),
        alert: None,
        rejected: Vec::new(),
    }
}

impl Renderer {
    /// Draw `page` off screen and return what could not be shown whole.
    pub fn validate(&mut self, page: &PageCheck<'_>) -> Vec<String> {
        let plan = plan_of(page);
        let mut data = vec![0u8; FRAME_BYTES];
        data.copy_from_slice(&self.background);
        let context = PageContext {
            identity: &self.identity,
            icons: &self.icons,
            product_icons: &self.product_icons,
            map: self.world_map.as_ref(),
            correction_strip: page.correction_strip,
            today_unix: page.block_start_unix.cast_signed(),
            zoomed: false,
        };
        self.fonts.record.start();
        {
            let mut painter = Painter::new(&mut data, WIDTH, HEIGHT, &mut self.fonts);
            pages::render(&mut painter, &context, &plan, 0, page.page_index);
        }
        let mut reasons: Vec<String> = self
            .fonts
            .record
            .finish()
            .iter()
            .map(ToString::to_string)
            .collect();
        reasons.dedup();
        reasons
    }
}

/// A renderer used to measure, with the narration inputs to time pages:
/// the product compiler's presenter and narration's caption measure.
pub struct Layout {
    renderer: Renderer,
    narration: Narration,
}

impl Layout {
    /// Unlike `Renderer::new`, every input is required: a layout that
    /// cannot time narration would size pages wrongly.
    pub fn new(config_dir: impl AsRef<Path>) -> Result<Self, RenderError> {
        let root = config_dir.as_ref();
        let renderer = Renderer::new(root)?;
        let narration = Narration::load(root, renderer.fps)?;
        Ok(Self {
            renderer,
            narration,
        })
    }

    pub fn renderer(&mut self) -> &mut Renderer {
        &mut self.renderer
    }
}

impl station_narration::CaptionFit for Layout {
    fn fits(&mut self, text: &str) -> bool {
        self.renderer.caption_fits(text)
    }
}

impl Presenter for Layout {
    fn check(&mut self, page: &PageCheck<'_>) -> Result<(), Vec<String>> {
        let reasons = self.renderer.validate(page);
        if reasons.is_empty() {
            Ok(())
        } else {
            Err(reasons)
        }
    }

    fn narration_frames(&mut self, page: &PageCheck<'_>) -> u64 {
        let plan = plan_of(page);
        let n = &self.narration;
        let credits = (!page.credits.is_empty()).then_some(page.credits);
        let samples = station_narration::page_speech_samples(
            &plan,
            (0, page.page_index),
            credits,
            &n.station,
            &n.catalog,
            &n.lexicon,
            &n.timebase,
            &mut Band(&mut self.renderer.fonts),
        );
        let per_second = u64::from(n.timebase.sample_rate) * u64::from(n.timebase.fps_den);
        (samples * u64::from(n.timebase.fps_num)).div_ceil(per_second.max(1))
    }

    fn on_map(&self, alpha2: &str) -> bool {
        self.renderer
            .world_map
            .as_ref()
            .is_some_and(|world| world.find(alpha2).is_some())
    }
}
