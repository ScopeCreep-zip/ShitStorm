//! The product compiler: turns one block's rundown and the current
//! publication into a `BlockPlan` of typed pages.
//!
//! `compile` is a pure function of its arguments. It never reads a clock, a
//! file or the network, so the same inputs always give the same plan and a
//! restarted station recompiles exactly what it would have aired.
//!
//! Rules that hold for every plan:
//! - one scene per rundown cue, pages tiling the cue's frame range exactly;
//! - a product without current, credited data shows its catalog fallback,
//!   and says so in `Scene::fallback`; missing data is never shown as "safe";
//! - an item whose credits do not resolve does not air;
//! - a page the presenter cannot show whole (cut, hidden, clipped or
//!   colliding text, a missing glyph) is split into smaller pages, and a
//!   single item that still cannot be shown does not air (04 "Scene
//!   grammar": reject a page that cannot be presented accurately);
//! - items that do not fit the slot at a readable and speakable pace do not
//!   air this block.

mod budget;
mod bulletin;
mod calm;
mod consumer;
mod display;
mod draft;
#[cfg(test)]
mod editorial_tests;
mod feature;
mod forecast;
mod headlines;
mod history;
mod limits;
mod pack;
mod present;
mod rotation;
mod scenes;
mod sourced;
mod sources;
mod station;
mod ticker;
mod tile;
pub mod time;
mod views;
pub use draft::needs_credit;
pub(crate) use draft::{Draft, body_words};
use views::{Horizon, lead};

use station_contracts::publication::{PUBLICATION_SCHEMA_VERSION, Publication};
use station_contracts::scene::{BlockPlan, Page, PageBody, RejectedPage, Scene, UpNextEntry};
use station_contracts::{Design, Fallback};
use station_playout::{Cue, FeatureMode, Rundown};

pub use bulletin::BULLETIN_COOLDOWN_SECONDS;
pub use forecast::{extended_forecast, local_forecast};
pub use limits::{LIMITS, PageLimits};
pub use present::{PageCheck, Presenter};
pub use rotation::{AiredHistory, COOLDOWN_SECONDS};
pub use sources::{RegisteredSource, SOURCE_PRODUCTS_PATH, SOURCE_REGISTRY_PATH, SourceDirectory};
pub use station::{Audience, LoadError, Station, Tip};
use tile::SceneInfo;

pub const STATION_PATH: &str = "config/station.json";
pub const EVERGREEN_PATH: &str = "production/evergreen.json";

/// Initial measured reading speed from the production design.
pub const READING_WORDS_PER_MINUTE: u64 = 150;
/// A full-screen bulletin is on air for at most this long.
pub const BULLETIN_MAX_SECONDS: u64 = 30;
/// Target dwell of one evergreen tip.
pub const TIP_PAGE_SECONDS: u64 = 20;
/// Reviewed tips must stay under this many characters.
pub const TIP_MAX_CHARS: usize = 240;

// ---------------------------------------------------------------------------
// The compiler
// ---------------------------------------------------------------------------

/// Compile the plan for one block.
///
/// `publication` is used only when it is current at `now_unix` and has the
/// schema version this build understands; otherwise every product that needs
/// data shows its fallback. `now_unix` is also the earliest instant a newly
/// approved bulletin can take the full screen. `presenter` decides whether
/// each page can be shown whole and how long its narration needs.
#[must_use]
pub fn compile(
    design: &Design,
    station: &Station,
    rundown: &Rundown,
    publication: Option<&Publication>,
    now_unix: i64,
    presenter: &mut dyn Presenter,
) -> BlockPlan {
    compile_with_history(
        design,
        station,
        rundown,
        publication,
        now_unix,
        &AiredHistory::default(),
        presenter,
    )
}

/// As `compile`, rotating records that aired recently (see `rotation`),
/// choosing the feature mode by what aired least recently, and keeping a
/// full-screen bulletin within its cooldown.
#[must_use]
pub fn compile_with_history(
    design: &Design,
    station: &Station,
    rundown: &Rundown,
    publication: Option<&Publication>,
    now_unix: i64,
    history: &AiredHistory,
    presenter: &mut dyn Presenter,
) -> BlockPlan {
    let live = publication
        .filter(|p| p.schema_version == PUBLICATION_SCHEMA_VERSION && p.is_current(now_unix));
    let fps = u64::from(rundown.timebase.fps.max(1));
    let elapsed = now_unix
        .saturating_sub(rundown.block_start_unix.cast_signed())
        .max(0)
        .cast_unsigned();
    let mut compiler = Compiler {
        design,
        station,
        rundown,
        live,
        now_unix,
        fps,
        tip_cursor: 0,
        history,
        air_unix: rundown.block_start_unix.cast_signed(),
        presenter,
        strip: false,
        feature: None,
        next_listing: None,
        air_from_frame: elapsed.saturating_mul(fps).min(rundown.frames),
        rejected: Vec::new(),
    };
    compiler.choose_features();
    let alert = compiler.alert_notice();
    compiler.strip = alert.is_some() || !compiler.corrections().is_empty();
    let mut scenes: Vec<Scene> = rundown.cues.iter().map(|cue| compiler.scene(cue)).collect();
    compiler.place_bulletin(&mut scenes);
    BlockPlan {
        block_index: rundown.block_index,
        block_start_unix: rundown.block_start_unix,
        station_name: station.name.clone(),
        publication_id: live.map(|p| p.publication_id.clone()),
        publication_revision: live.map(|p| p.revision),
        scenes,
        ticker: compiler.ticker(),
        alert,
        rejected: compiler.rejected,
    }
}

/// Check the structural promises of a plan against its rundown: one scene per
/// cue on the cue's frames, pages tiling each scene. Returns every violation.
pub fn check_plan(plan: &BlockPlan, rundown: &Rundown) -> Result<(), Vec<String>> {
    let mut problems = Vec::new();
    if plan.scenes.len() != rundown.cues.len() {
        problems.push(format!(
            "{} scenes for {} cues",
            plan.scenes.len(),
            rundown.cues.len()
        ));
    }
    let mut cursor = 0;
    for (scene, cue) in plan.scenes.iter().zip(&rundown.cues) {
        let name = &scene.product_id;
        if scene.start_frame != cue.start_frame || scene.end_frame != cue.end_frame {
            problems.push(format!("scene `{name}` is not on its cue's frames"));
        }
        if scene.start_frame != cursor {
            problems.push(format!(
                "scene `{name}` starts at {} not {cursor}",
                scene.start_frame
            ));
        }
        cursor = scene.end_frame;
        if scene.pages.is_empty() {
            problems.push(format!("scene `{name}` has no pages"));
        }
        let mut page_cursor = scene.start_frame;
        for page in &scene.pages {
            if page.start_frame != page_cursor || page.end_frame <= page.start_frame {
                problems.push(format!("scene `{name}` has a gap, overlap or empty page"));
            }
            page_cursor = page.end_frame;
            if needs_credit(&page.body) && page.credits.is_empty() {
                problems.push(format!(
                    "scene `{name}` has a sourced page without a credit"
                ));
            }
            if page.credits.len() != page.spoken_credits.len() {
                problems.push(format!("scene `{name}` has mismatched spoken credits"));
            }
        }
        if page_cursor != scene.end_frame {
            problems.push(format!(
                "pages of `{name}` end at {page_cursor} not {}",
                scene.end_frame
            ));
        }
    }
    if cursor != rundown.frames {
        problems.push(format!(
            "scenes end at {cursor} of {} frames",
            rundown.frames
        ));
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

/// On-air titles the station gives catalog products, by product id
/// (docs/08 "Hints and tips"); `products.json` keeps the design's.
const ON_AIR_TITLES: [(&str, &str); 1] = [("continuity", "Hints and tips")];

/// The title of the evergreen guidance the strategic outlook's turn airs
/// when there is no strategic assessment; neither `products.json` nor the
/// narration catalog names one (docs/08 "Strategic fallback title").
const STRATEGIC_FALLBACK_TITLE: &str = "Security basics";

struct Compiler<'a> {
    design: &'a Design,
    station: &'a Station,
    rundown: &'a Rundown,
    /// The publication, only when it may air.
    live: Option<&'a Publication>,
    now_unix: i64,
    fps: u64,
    /// Advances with every tip used so a block does not repeat one.
    tip_cursor: u64,
    history: &'a AiredHistory,
    /// When the scene being compiled goes on air.
    air_unix: i64,
    presenter: &'a mut dyn Presenter,
    /// A correction or alert strip (z80) is over routine pages this block.
    strip: bool,
    /// This block's feature mode, and what the next block's feature slot
    /// will air as Up next lists it.
    feature: Option<FeatureMode>,
    next_listing: Option<String>,
    /// First block frame at or after `now_unix`.
    air_from_frame: u64,
    /// Pages the presenter refused, for the playout log.
    rejected: Vec<RejectedPage>,
}

/// Result of building a product's own content.
enum Built {
    /// Local content that needs no data.
    Local(Vec<Draft>),
    /// Sourced content, or `None` when nothing eligible exists.
    Data(Option<Vec<Draft>>),
}

impl Compiler<'_> {
    fn title(&self, product_id: &str) -> String {
        if let Some((_, title)) = ON_AIR_TITLES.iter().find(|(id, _)| *id == product_id) {
            return (*title).to_string();
        }
        self.design
            .product(product_id)
            .map_or_else(|| product_id.to_string(), |p| p.title.clone())
    }

    // -- local content ------------------------------------------------------

    fn ident(&self) -> Draft {
        Draft::local(
            self.station.name.clone(),
            PageBody::Ident {
                tagline: self.station.tagline.clone(),
            },
        )
    }

    /// The next `count` tips for an audience, rotating with the block index.
    fn tips(&mut self, title: &str, audience: Audience, frames: u64) -> Vec<Draft> {
        let station = self.station;
        let mut pool: Vec<&Tip> = station
            .tips
            .iter()
            .filter(|tip| tip.audiences.contains(&audience))
            .collect();
        if pool.is_empty() {
            pool = station.tips.iter().collect();
        }
        if pool.is_empty() {
            // No reviewed library at all: fall back to the station's own line.
            return vec![Draft::local(
                title,
                PageBody::Tip {
                    heading: self.station.name.clone(),
                    text: self.station.tagline.clone(),
                    display: None,
                },
            )];
        }
        let wanted =
            (frames / (TIP_PAGE_SECONDS * self.fps)).clamp(1, LIMITS.tips_per_scene as u64);
        let count = wanted.min(pool.len() as u64);
        let mut drafts = Vec::new();
        for _ in 0..count {
            let index = (self
                .rundown
                .block_index
                .wrapping_mul(5)
                .wrapping_add(self.tip_cursor))
                % pool.len() as u64;
            self.tip_cursor += 1;
            #[expect(
                clippy::cast_possible_truncation,
                reason = "The remainder is smaller than the tip pool length, which is a usize"
            )]
            let tip = pool[index as usize];
            drafts.push(Draft::local(
                title,
                PageBody::Tip {
                    heading: tip.heading.clone(),
                    text: tip.text.clone(),
                    display: Some(tip.display.clone()),
                },
            ));
        }
        drafts
    }

    /// What Up next calls a cue: the feature slot by the mode it airs, for
    /// this block or the next; the station ID by the station's name, as
    /// its page is titled.
    fn cue_title(&self, cue: &Cue, next_block: bool) -> String {
        match (cue.product_id.as_str(), next_block) {
            ("feature", true) => self
                .next_listing
                .clone()
                .unwrap_or_else(|| self.title(&cue.product_id)),
            ("feature", false) => self.feature.as_ref().map_or_else(
                || self.title(&cue.product_id),
                |mode| self.feature_title(mode),
            ),
            ("station-id", _) => self.station.name.clone(),
            _ => self.title(&cue.product_id),
        }
    }

    /// The title of `product_id`'s catalog fallback as it airs: in the
    /// feature slot (the strategic outlook's turn) the slot's evergreen
    /// guidance airs under a title of its own, so it never reads as the
    /// education turn (docs/08 "Strategic fallback title").
    fn fallback_title(&self, product_id: &str) -> String {
        if product_id == "feature" {
            STRATEGIC_FALLBACK_TITLE.to_string()
        } else {
            self.title(product_id)
        }
    }

    /// Every slot after `cue` to the end of the block, then every slot of
    /// the next block but its own Up next, read from the rundown the
    /// station airs; tiling continues the rows onto a second page when
    /// one does not hold them (docs/08 "Up next lists everything").
    #[expect(
        clippy::cast_possible_truncation,
        reason = "Up-next offsets cover at most two validated 600-second broadcast blocks"
    )]
    fn up_next(&self, cue: &Cue) -> Draft {
        let later = self
            .rundown
            .cues
            .iter()
            .filter(|c| c.start_frame > cue.start_frame)
            .map(|c| (self.cue_title(c, false), c.start_frame - cue.start_frame));
        let next_block = self
            .rundown
            .cues
            .iter()
            .filter(|c| c.product_id != cue.product_id)
            .map(|c| {
                (
                    self.cue_title(c, true),
                    self.rundown.frames - cue.start_frame + c.start_frame,
                )
            });
        let entries = later
            .chain(next_block)
            .map(|(title, frames)| UpNextEntry {
                title,
                starts_in_seconds: (frames / self.fps) as u32,
            })
            .collect();
        Draft::local(self.title(&cue.product_id), PageBody::UpNext { entries })
    }

    // -- scenes -------------------------------------------------------------

    /// The catalog fallback of the product actually on air: in the feature
    /// slot that is the chosen product's own (media, trends and regional
    /// fall back to source status, not the slot's evergreen guidance).
    fn fallback_of(&self, cue: &Cue, product_id: &str) -> Fallback {
        if cue.product_id == "feature"
            && let Some(product) = self.design.product(product_id)
        {
            return product.fallback;
        }
        cue.fallback
    }

    fn fallback_drafts(&mut self, cue: &Cue, product_id: &str) -> Vec<Draft> {
        let title = self.fallback_title(product_id);
        let frames = cue.end_frame - cue.start_frame;
        match self.fallback_of(cue, product_id) {
            Fallback::Continuity if cue.product_id == "station-id" => vec![self.ident()],
            Fallback::Continuity => self.tips(&title, Audience::Continuity, frames),
            Fallback::SourceStatus => self.source_status(product_id, &title),
            Fallback::Evergreen => {
                let audience = if product_id == "consumer" {
                    Audience::Consumer
                } else {
                    Audience::Education
                };
                self.tips(&title, audience, frames)
            }
        }
    }

    /// Build a product's content as checked pages, or its fallback when it
    /// has nothing eligible or nothing that can be presented.
    fn content(
        &mut self,
        cue: &Cue,
        info: SceneInfo<'_>,
        built: Built,
    ) -> (Vec<Page>, Option<Fallback>) {
        let (start, end) = (cue.start_frame, cue.end_frame);
        let drafts = match built {
            Built::Local(drafts) => {
                let pages = self.tile(info, start, end, drafts);
                if !pages.is_empty() {
                    return (pages, None);
                }
                None
            }
            // A sourced page that lost its credits must not air.
            Built::Data(Some(drafts))
                if !drafts.is_empty()
                    && drafts
                        .iter()
                        .all(|d| !needs_credit(&d.body) || !d.credits.display.is_empty()) =>
            {
                Some(drafts)
            }
            Built::Data(_) => None,
        };
        let observed = drafts.is_some();
        if let Some(drafts) = drafts {
            let pages = self.tile(info, start, end, drafts);
            if !pages.is_empty() {
                return (pages, None);
            }
        }
        let (fallback, drafts) = match self.fallback_of(cue, info.product_id) {
            // Source status says nothing is observed, which is untrue of a
            // product whose records exist but cannot be shown: local
            // continuity takes the slot instead.
            Fallback::SourceStatus if observed => {
                let title = self.title(info.product_id);
                let frames = end - start;
                let tips = self.tips(&title, Audience::Continuity, frames);
                (Fallback::Continuity, tips)
            }
            fallback => (fallback, self.fallback_drafts(cue, info.product_id)),
        };
        let info = SceneInfo {
            fallback: Some(fallback),
            ..info
        };
        let mut pages = self.tile(info, start, end, drafts);
        if pages.is_empty() {
            // Even the fallback cannot be shown: the station ident always can.
            pages = vec![self.ident().into_page(start, end)];
        }
        (pages, Some(fallback))
    }

    fn scene(&mut self, cue: &Cue) -> Scene {
        self.air_unix = (self.rundown.block_start_unix + cue.start_frame / self.fps).cast_signed();
        let mut product_id = cue.product_id.clone();
        let mut template = cue.template.clone();
        let title = self.title(&cue.product_id);

        let built = match cue.product_id.as_str() {
            "station-id" => Built::Local(vec![self.ident()]),
            "conditions" => Built::Data(lead(
                self.local_forecast(Horizon::Now),
                self.conditions(&title),
            )),
            "radar" => Built::Data(self.radar(&title, false)),
            "vulnerabilities" => Built::Data(self.vulnerabilities(&title)),
            "patch" => {
                let mut forecast = self.local_forecast(Horizon::Ahead);
                forecast.extend(self.extended_forecast());
                Built::Data(lead(forecast, self.patches(&title)))
            }
            "consumer" => Built::Data(self.consumer_advisories(&title)),
            "news" => Built::Data(self.headlines(&title)),
            "up-next" => Built::Local(vec![self.up_next(cue)]),
            "briefing" => return self.briefing(cue),
            "continuity" => return self.continuity(cue),
            "feature" => {
                let mode = self.feature.clone();
                // The feature slot airs a concrete catalog product; the
                // history pages are pages of `trends`.
                let aired = mode
                    .as_ref()
                    .map(feature::aired_product)
                    .filter(|id| *id != "feature");
                if let Some(id) = aired {
                    product_id = id.to_string();
                    if let Some(product) = self.design.product(id) {
                        template.clone_from(&product.template);
                    }
                }
                let frames = cue.end_frame - cue.start_frame;
                mode.map_or(Built::Data(None), |m| self.feature_built(&m, frames))
            }
            // A product this build does not know cannot be presented.
            _ => Built::Data(None),
        };

        let info = SceneInfo {
            product_id: &product_id,
            template: &template,
            fallback: None,
        };
        let (pages, fallback) = self.content(cue, info, built);
        Self::finish(cue, product_id, template, fallback, pages)
    }

    fn finish(
        cue: &Cue,
        product_id: String,
        template: String,
        fallback: Option<Fallback>,
        pages: Vec<Page>,
    ) -> Scene {
        Scene {
            slot_index: cue.slot_index,
            product_id,
            template,
            start_frame: cue.start_frame,
            end_frame: cue.end_frame,
            fallback,
            pages,
        }
    }
}
