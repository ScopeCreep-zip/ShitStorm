//! The fixed HD regions, type roles, transition and composition layers of
//! `production/layouts.json` (04:41, 04:117-129, 04:137), and the draw
//! plan of the fixed nodes every page is built from.
//!
//! The constants are what the renderer draws with. `Renderer::new` checks
//! the adopted ones against the loaded `layouts.json` and refuses to start
//! on any difference, so the contract and the pixels cannot drift apart.
//! Where the station keeps its own value (WeatherSTAR 4000 frame, bug and
//! clock in the heading field, ticker speed) docs/08 "Renderer notes"
//! records why, and the value is not checked.

use station_contracts::layouts::{Layouts, Region};
use station_contracts::scene::PageBody;

use crate::canvas::{PANEL_LO, Rgb};

// Regions adopted from `layouts.json`, `[x, y, width, height]`.
pub const TITLE: Region = [96, 54, 1728, 100];
pub const BODY: Region = [96, 170, 1728, 598];
pub const CREDITS: Region = [96, 780, 1728, 82];
pub const CAPTIONS: Region = [96, 874, 1728, 86];
pub const TICKER: Region = [96, 972, 1728, 54];
pub const CONTENT: Region = [120, 192, 1680, 548];

const REGIONS: [(&str, Region); 6] = [
    ("title", TITLE),
    ("body", BODY),
    ("credits", CREDITS),
    ("captions", CAPTIONS),
    ("ticker", TICKER),
    ("content", CONTENT),
];

// Station regions (docs/08 "Renderer notes"): the bug and the two-line
// clock stay in the heading field as in R02-R09, not in the lower display
// line, so the title starts right of the bug and the crawl has the full
// ticker width.
pub const BUG: Region = [96, 54, 236, 100];
pub const TITLE_TEXT: Region = [360, 54, 1012, 100];
pub const CLOCK: Region = [1400, 54, 424, 100];
pub const TICKER_TEXT: Region = [96, 980, 1728, 40];
/// The alert/correction strip (z80) at the foot of the body, not over the
/// title band (`alert_strip`): a correction or alert stays up for the rest
/// of the block, and over the title it would hide the page title and the
/// bug on every routine page for up to ten minutes. Body content ends above
/// it while it is up (`pages::chrome::STRIP_RAISE`).
pub const STRIP: Region = [BODY[0] + 8, BODY[1] + BODY[3] - 48, BODY[2] - 16, 40];

/// One credit line of the credits region (`presentation_reference.py`:
/// `[112, 786 + 36 j, 1690, 34]`, at most two lines).
#[must_use]
pub const fn credit_line(index: i32) -> Region {
    [112, 786 + 36 * index, 1690, 34]
}
pub const CREDIT_LINES: usize = 2;

/// Square bevel width of the body chrome (`rules.bevel_px`).
pub const BEVEL_PX: i32 = 3;

/// Type roles, in pixels (`type_sizes`).
pub const HEADLINE_PX: f32 = 72.0;
pub const CONDITION_PX: f32 = 60.0;
pub const SECONDARY_PX: f32 = 48.0;
pub const BODY_PX: f32 = 42.0;
pub const TICKER_PX: f32 = 36.0;
pub const METADATA_PX: f32 = 30.0;

/// Scene transition: a 15-frame opaque wipe that closes over frames 0-7,
/// swaps at frame 7 and opens over 7-15 (`motion.wipe`).
pub const WIPE_FRAMES: u64 = 15;
pub const WIPE_SWAP: u64 = 7;
/// Gap between ticker entries (`motion.ticker.gap_px`).
pub const TICKER_GAP_PX: usize = 96;

/// The composition layers, bottom to top (04:117-129).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Background,
    Chrome,
    Content,
    Symbols,
    TitleAndProvenance,
    Sidebar,
    StationBugClock,
    LowerDisplayLine,
    Captions,
    AlertCorrection,
    Bulletin,
}

impl Layer {
    pub const ALL: [Layer; 11] = [
        Layer::Background,
        Layer::Chrome,
        Layer::Content,
        Layer::Symbols,
        Layer::TitleAndProvenance,
        Layer::Sidebar,
        Layer::StationBugClock,
        Layer::LowerDisplayLine,
        Layer::Captions,
        Layer::AlertCorrection,
        Layer::Bulletin,
    ];

    #[must_use]
    pub const fn z(self) -> u32 {
        match self {
            Layer::Background => 0,
            Layer::Chrome => 10,
            Layer::Content => 20,
            Layer::Symbols => 30,
            Layer::TitleAndProvenance => 40,
            Layer::Sidebar => 50,
            Layer::StationBugClock => 60,
            Layer::LowerDisplayLine => 70,
            Layer::Captions => 75,
            Layer::AlertCorrection => 80,
            Layer::Bulletin => 90,
        }
    }

    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Layer::Background => "background",
            Layer::Chrome => "chrome",
            Layer::Content => "content",
            Layer::Symbols => "symbols",
            Layer::TitleAndProvenance => "title_and_provenance",
            Layer::Sidebar => "sidebar",
            Layer::StationBugClock => "station_bug_clock",
            Layer::LowerDisplayLine => "lower_display_line",
            Layer::Captions => "captions",
            Layer::AlertCorrection => "alert_correction",
            Layer::Bulletin => "bulletin",
        }
    }
}

/// What a node draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// The station's WeatherSTAR 4000 frame (`pages::background`).
    Frame,
    /// The recessed body panel.
    Panel,
    /// The exceptional bulletin's banded red field (R06).
    BulletinField,
    Rect(Rgb),
    /// Text of a role (in pixels) inside the node's rectangle.
    Text(u32),
    /// The page's template content, clipped to the node's rectangle.
    Template,
    Clock,
    Crawl,
    /// Reserved for the per-frame caption band.
    Reserved,
}

impl Op {
    /// The `op` name of the matching `presentation_reference.py` node.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Op::Frame => "banded_gradient",
            Op::Panel => "bevel",
            Op::BulletinField | Op::Rect(_) => "rect",
            Op::Text(_) => "text",
            Op::Template => "template",
            Op::Clock => "clock",
            Op::Crawl => "crawl",
            Op::Reserved => "reserved",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Node {
    pub layer: Layer,
    pub op: Op,
    pub rect: Region,
}

const fn node(layer: Layer, op: Op, rect: Region) -> Node {
    Node { layer, op, rect }
}

/// Where page content may draw: the body inside its bevel.
pub const CONTENT_CLIP: Region = [
    BODY[0] + BEVEL_PX,
    BODY[1] + BEVEL_PX,
    BODY[2] - 2 * BEVEL_PX,
    BODY[3] - 2 * BEVEL_PX,
];

/// The bulletin's red field: the whole picture above the caption band, as
/// the R06 red screen, not only the body (`layers` z90 `body`). Title,
/// body and credits are all bulletin text; captions, clock and the lower
/// line stay on top.
pub const BULLETIN_FIELD: Region = [0, 0, 1920, CAPTIONS[1]];

/// Field behind the credits band, under the body panel.
pub const CREDITS_FIELD: Rgb = PANEL_LO;

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "type roles are whole pixel sizes below 100"
)]
const fn role(px: f32) -> u32 {
    px as u32
}

/// Which page family a draw plan is for: the exceptional pages draw their
/// content on the z90 bulletin layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Routine,
    Bulletin,
    Correction,
}

impl Kind {
    #[must_use]
    pub const fn of(body: &PageBody) -> Kind {
        match body {
            PageBody::Bulletin { .. } => Kind::Bulletin,
            PageBody::Correction { .. } => Kind::Correction,
            _ => Kind::Routine,
        }
    }
}

/// The fixed nodes of one page, sorted by z: the frame, the body panel and
/// credits band, the page content's clip, title and credit lines, bug and
/// clock, the lower display line, the caption band, and the bulletin field
/// when the page is a bulletin or correction. `credit_lines` is how many
/// lines of the credits region the page uses. The alert/correction strip
/// (z80) is drawn per frame and is not part of a page.
#[must_use]
pub fn page_nodes(kind: Kind, credit_lines: usize) -> Vec<Node> {
    let mut nodes = vec![
        node(Layer::Background, Op::Frame, [0, 0, 1920, 1080]),
        node(Layer::Chrome, Op::Panel, BODY),
        node(Layer::Chrome, Op::Rect(CREDITS_FIELD), CREDITS),
    ];
    let exception = match kind {
        Kind::Bulletin => Some((Op::BulletinField, BULLETIN_FIELD)),
        Kind::Correction => Some((Op::Panel, BODY)),
        Kind::Routine => None,
    };
    let content_layer = if exception.is_some() {
        Layer::Bulletin
    } else {
        Layer::Content
    };
    nodes.push(node(content_layer, Op::Template, CONTENT_CLIP));
    nodes.push(node(
        Layer::TitleAndProvenance,
        Op::Text(role(HEADLINE_PX)),
        TITLE_TEXT,
    ));
    for index in 0..credit_lines.min(CREDIT_LINES) {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_possible_wrap,
            reason = "at most two credit lines"
        )]
        let line = credit_line(index as i32);
        nodes.push(node(
            Layer::TitleAndProvenance,
            Op::Text(role(METADATA_PX)),
            line,
        ));
    }
    nodes.push(node(Layer::StationBugClock, Op::Text(role(TICKER_PX)), BUG));
    nodes.push(node(Layer::StationBugClock, Op::Clock, CLOCK));
    nodes.push(node(Layer::LowerDisplayLine, Op::Crawl, TICKER_TEXT));
    nodes.push(node(Layer::Captions, Op::Reserved, CAPTIONS));
    if let Some((op, rect)) = exception {
        nodes.push(node(Layer::Bulletin, op, rect));
    }
    nodes.sort_by_key(|n| n.layer.z());
    nodes
}

/// Every difference between the adopted constants above and `layouts`.
#[must_use]
pub fn differences(layouts: &Layouts) -> Vec<String> {
    let mut out = Vec::new();
    for (name, region) in REGIONS {
        match layouts.regions.get(name) {
            Some(spec) if *spec == region => {}
            Some(spec) => out.push(format!("region `{name}` is {spec:?}, drawn at {region:?}")),
            None => out.push(format!("region `{name}` is not in the layouts")),
        }
    }
    let layers: Vec<(u32, &str)> = layouts
        .layers
        .iter()
        .map(|l| (l.z, l.id.as_str()))
        .collect();
    let drawn: Vec<(u32, &str)> = Layer::ALL.iter().map(|l| (l.z(), l.id())).collect();
    if layers != drawn {
        out.push(format!("layers are {layers:?}, drawn as {drawn:?}"));
    }
    let sizes = layouts.type_sizes;
    let roles = [
        ("headline", sizes.headline, HEADLINE_PX),
        ("condition", sizes.condition, CONDITION_PX),
        ("secondary", sizes.secondary, SECONDARY_PX),
        ("body", sizes.body, BODY_PX),
        ("ticker", sizes.ticker, TICKER_PX),
        ("metadata", sizes.metadata, METADATA_PX),
    ];
    for (name, spec, px) in roles {
        if spec != role(px) {
            out.push(format!("type size `{name}` is {spec}, drawn at {px}"));
        }
    }
    let rules = &layouts.rules;
    let wipe = &layouts.motion.wipe;
    let numbers = [
        (
            "rules.bevel_px",
            u64::from(rules.bevel_px),
            u64::from(BEVEL_PX.unsigned_abs()),
        ),
        (
            "rules.transition_frames",
            u64::from(rules.transition_frames),
            WIPE_FRAMES,
        ),
        ("motion.wipe.frames", u64::from(wipe.frames), WIPE_FRAMES),
        ("motion.wipe.swap_at", u64::from(wipe.swap_at), WIPE_SWAP),
        (
            "motion.ticker.gap_px",
            u64::from(layouts.motion.ticker.gap_px),
            TICKER_GAP_PX as u64,
        ),
        (
            "rules.source_credits_lines",
            u64::from(rules.source_credits_lines),
            CREDIT_LINES as u64,
        ),
    ];
    for (name, spec, drawn) in numbers {
        if spec != drawn {
            out.push(format!("{name} is {spec}, drawn as {drawn}"));
        }
    }
    if wipe.close != [0, wipe.swap_at] || wipe.open != [wipe.swap_at, wipe.frames] {
        out.push(format!(
            "motion.wipe closes over {:?} and opens over {:?}; the renderer closes before and opens after the swap",
            wipe.close, wipe.open
        ));
    }
    if layouts.motion.ticker.direction != "left" {
        out.push(format!(
            "motion.ticker.direction is `{}`; the crawl moves left",
            layouts.motion.ticker.direction
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_nodes_are_in_layer_order_and_inside_the_frame() {
        let nodes = page_nodes(Kind::Routine, 2);
        assert!(nodes.windows(2).all(|w| w[0].layer.z() <= w[1].layer.z()));
        for n in &nodes {
            let [x, y, w, h] = n.rect;
            assert!(x >= 0 && y >= 0 && x + w <= 1920 && y + h <= 1080, "{n:?}");
        }
        assert_eq!(
            nodes
                .iter()
                .filter(|n| n.layer == Layer::TitleAndProvenance)
                .count(),
            3
        );
    }
}
