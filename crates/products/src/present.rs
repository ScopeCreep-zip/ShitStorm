//! What the compiler asks of the presentation side before a page may air
//! (04 "Scene grammar and composition"): can the page be presented whole,
//! and how long does its narration need.
//!
//! The renderer answers both from its real layout and font measurement
//! (`station_renderer::Layout`); the products crate cannot depend on it, so
//! the questions are a trait here.

use station_contracts::Fallback;
use station_contracts::publication::Credit;
use station_contracts::scene::Page;

/// A page in its scene as it will air.
#[derive(Debug, Clone, Copy)]
pub struct PageCheck<'a> {
    pub block_start_unix: u64,
    pub product_id: &'a str,
    pub template: &'a str,
    pub fallback: Option<Fallback>,
    /// Every page of the scene, in order; frame ranges may still be
    /// provisional (zero-length) while the compiler sizes the scene.
    pub pages: &'a [Page],
    pub page_index: usize,
    /// A correction strip (z80) is over the page's footer.
    pub correction_strip: bool,
    /// The publication's credit table; empty for local pages.
    pub credits: &'a [Credit],
}

impl PageCheck<'_> {
    #[must_use]
    pub fn page(&self) -> &Page {
        &self.pages[self.page_index]
    }
}

pub trait Presenter {
    /// `Ok` when the page can be presented accurately: every glyph covered,
    /// nothing cut, hidden, clipped or colliding. Otherwise the reasons.
    fn check(&mut self, page: &PageCheck<'_>) -> Result<(), Vec<String>>;

    /// Frames the page's narration needs at its natural pace, guards
    /// included; zero when nothing on the page is spoken.
    fn narration_frames(&mut self, page: &PageCheck<'_>) -> u64;

    /// Whether the radar's map can mark the country `alpha2`: the 1:110m
    /// map leaves out small countries (Singapore), so a network IODA
    /// relates to one of them is listed rather than placed (docs/08
    /// "Network outages placed by country").
    fn on_map(&self, alpha2: &str) -> bool;
}
