//! What a block looks and sounds like once products are compiled: a list of
//! scenes, each split into pages with typed content. The product compiler
//! builds a `BlockPlan`; the renderer draws it and the narration compiler
//! speaks it, so graphics and speech always share one publication revision.

use serde::{Deserialize, Serialize};

use crate::Fallback;

mod history;
use crate::publication::{
    AdvisoryItem, BulletinItem, CorrectionItem, IncidentItem, KevTrend, MediaItem, NewsItem,
    OutageItem, PatchItem, PublishedClaim, Scope, ScopeAssessment, VulnerabilityCard,
};
pub use history::{HistoryPage, HistorySubject};

/// Everything needed to render and narrate one block: one pass of the
/// running order, as long as its scenes need (docs/08 "Content sets the
/// pace").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlockPlan {
    pub block_index: u64,
    pub block_start_unix: u64,
    pub station_name: String,
    /// The publication the block was compiled from; `None` when the station
    /// is running on local fallbacks only.
    pub publication_id: Option<String>,
    pub publication_revision: Option<u64>,
    /// Scenes in air order; their frame ranges tile the block from frame 0.
    pub scenes: Vec<Scene>,
    /// Lower-display-line entries, already attributed and bounded.
    pub ticker: Vec<String>,
    /// An approved urgent notice for the alert strip (04 z80), shown over
    /// routine pages from `AlertNotice::from_frame` for the rest of the
    /// block. The full-screen bulletin (z90) is a page of its own.
    #[serde(default)]
    pub alert: Option<AlertNotice>,
    /// Pages the compiler refused because they could not be presented
    /// accurately (04 "Scene grammar"), so playout can log why.
    #[serde(default)]
    pub rejected: Vec<RejectedPage>,
}

impl BlockPlan {
    /// Frames in the block: where its last scene ends.
    #[must_use]
    pub fn frames(&self) -> u64 {
        self.scenes.last().map_or(0, |s| s.end_frame)
    }
}

/// A page that did not air because it could not be shown whole.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RejectedPage {
    pub product_id: String,
    pub title: String,
    pub evidence_ids: Vec<String>,
    /// What the presenter found: cut text, a missing glyph, hidden items...
    pub reasons: Vec<String>,
}

/// What the alert strip says: whom the notice concerns (always shown), the
/// statement and its issuer. Text is bounded plain text from the bulletin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertNotice {
    pub bulletin_id: String,
    pub scope: Scope,
    pub headline: String,
    pub issuer: String,
    pub expires_unix: i64,
    /// Block-relative frame from which the strip is on screen.
    pub from_frame: u64,
    pub credit_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub slot_index: usize,
    pub product_id: String,
    pub template: String,
    /// Half-open frame range relative to the block start.
    pub start_frame: u64,
    pub end_frame: u64,
    /// Set when the scene is showing its fallback rather than live data.
    pub fallback: Option<Fallback>,
    /// Pages in order; their frame ranges tile the scene exactly.
    pub pages: Vec<Page>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub start_frame: u64,
    pub end_frame: u64,
    pub title: String,
    pub body: PageBody,
    /// Display names of the sources credited on this page, in order.
    pub credits: Vec<String>,
    /// Spoken forms of the same credits, in the same order.
    pub spoken_credits: Vec<String>,
    /// Newest evidence time on the page, shown as "as of".
    pub as_of_unix: Option<i64>,
    /// Publication credit ids behind the facts on the page; empty for local
    /// pages.
    #[serde(default)]
    pub credit_ids: Vec<String>,
    /// Canonical ids of the records on the page (`news:<story id>`,
    /// `cve:<CVE id>`, ...). The as-aired log carries them, and rotation and
    /// de-duplication key on them.
    #[serde(default)]
    pub evidence_ids: Vec<String>,
    /// From this instant the page may not air: the earliest of the
    /// publication's validity and any item's own expiry. `None` for local
    /// pages.
    #[serde(default)]
    pub expires_unix: Option<i64>,
    /// The published claims the page's items name by id (a card's
    /// `action_claim_id`), so the page can show and speak their text.
    #[serde(default)]
    pub claims: Vec<PublishedClaim>,
}

/// Typed page content. Text inside the items is bounded plain text; nothing
/// here is markup, a path or a URL to fetch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PageBody {
    /// Station identification.
    Ident {
        tagline: String,
    },
    /// Per-audience current conditions and threat outlook.
    Conditions {
        rows: Vec<ScopeAssessment>,
    },
    /// Provider-reported service incidents.
    Incidents {
        items: Vec<IncidentItem>,
    },
    /// Measured connectivity outages by geography or network.
    Outages {
        items: Vec<OutageItem>,
    },
    Vulnerabilities {
        cards: Vec<VulnerabilityCard>,
    },
    Patches {
        items: Vec<PatchItem>,
    },
    Advisories {
        items: Vec<AdvisoryItem>,
    },
    /// Consumer advisories (product-page schema `advisory`): station
    /// claims with the reviewed action, never the issuer's own title.
    ConsumerAdvisories {
        items: Vec<ConsumerItem>,
    },
    News {
        items: Vec<NewsItem>,
    },
    Media {
        items: Vec<MediaItem>,
    },
    Trend {
        trend: KevTrend,
    },
    /// One subject of one history period, after the trend chart.
    History {
        page: HistoryPage,
    },
    /// Reviewed local guidance (education, evergreen, continuity).
    Tip {
        heading: String,
        text: String,
        /// The reviewed screen form of the text: upper case, `\n` between
        /// lines of at most 32 characters, at most three; the text stays
        /// the spoken form. `None` for a tip with no reviewed short form.
        #[serde(default)]
        display: Option<String>,
    },
    /// What is coming up, in air order.
    UpNext {
        entries: Vec<UpNextEntry>,
    },
    /// Explicit "no current data" page: every registered source that feeds
    /// the product, with its state.
    SourceStatus {
        product_title: String,
        sources: Vec<SourceRow>,
    },
    Bulletin {
        item: BulletinItem,
    },
    Correction {
        item: CorrectionItem,
    },
    /// The Local Forecast (R08): period paragraphs of forecast lines.
    LocalForecast {
        forecast: LocalForecast,
    },
    /// The Extended Forecast (R03): three day panels.
    ExtendedForecast {
        forecast: ExtendedForecast,
    },
    /// Security on the 8s recap (04 "Programming clock": 15 s recap): the
    /// briefing's own items once more, one line each, so the last part
    /// summarises the briefing instead of repeating a page of it.
    Recap {
        /// The conditions part's audiences.
        conditions: Vec<ScopeAssessment>,
        /// The vulnerability part's lead record, or else the advisory's.
        vulnerability: Option<Box<VulnerabilityCard>>,
        advisory: Option<Box<AdvisoryItem>>,
        /// The defensive action: a published deadline, or else the heading
        /// of the reviewed guidance that aired in its place.
        action: Option<Box<PatchItem>>,
        guidance: Option<String>,
    },
}

/// The Local Forecast page (05 R08): plain-language period paragraphs
/// ("This evening", "Tonight", "Tomorrow"), each line one station sentence
/// in the forecast lexicon's words with its sources named in the text, so
/// the line is shown and spoken as is. Built only from typed evidence: a
/// period with nothing scheduled or observed is left out, never filled.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalForecast {
    pub periods: Vec<ForecastPeriod>,
    /// The strongest published outlook when it is a watch or a warning,
    /// for the R08 banner; `None` below a watch, unknown, or without the
    /// audiences and expiry a banner must state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alert: Option<ForecastAlert>,
}

/// The R08 banner of a Local Forecast: the event, who it covers and until
/// when (CAP `event`, `areaDesc`, `expires`). Its line leaves the body, so
/// the banner is said once and never repeated under itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForecastAlert {
    pub outlook: crate::publication::ThreatOutlook,
    /// The audiences under the outlook, in scope order.
    pub scopes: Vec<crate::publication::Scope>,
    /// The latest `outlook_valid_until_unix` of those audiences.
    pub valid_until_unix: i64,
    /// The sentence as said, without its sources.
    pub text: String,
    /// The banner's lines, upper case, `\n` between lines of at most 28
    /// characters, at most three ("CYBER WATCH FOR ENTERPRISE,").
    pub display: String,
    pub credit_ids: Vec<String>,
    pub evidence_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForecastPeriod {
    /// "This evening", "Tonight", "Tomorrow", or a weekday name.
    pub label: String,
    pub lines: Vec<ForecastLine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForecastLine {
    /// The sentence as shown and said, without its sources: the page's
    /// credits band names them, as on the WS4000 Local Forecast, and the
    /// narration closes the page with one sentence naming them.
    pub text: String,
    /// Publication credits behind the sentence; empty only for an unknown
    /// ("visibility poor") line, which rests on no evidence.
    pub credit_ids: Vec<String>,
    /// Canonical ids of the records the line counts or names.
    pub evidence_ids: Vec<String>,
    /// The R08 screen form, upper case, at most 32 characters per line
    /// ("ISOLATED DISRUPTION...ENTERPRISE"), built from the line's typed
    /// level and audiences; the sentence stays the spoken form. `None` for
    /// a line with no typed form.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
}

/// The Extended Forecast page (05 R03): three tall panels, today and the
/// next two days in the station zone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtendedForecast {
    pub panels: Vec<ForecastPanel>,
}

/// One R03 panel: day label, sky icon, condition and at most two figures.
/// A future day's sky is an audience's outlook while the evidence behind
/// it still holds that day, else the unknown one, never calm; dated items
/// (published deadlines, the vendor patch calendar) are figures only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForecastPanel {
    /// Three-letter weekday, upper case ("WED").
    pub day_label: String,
    /// ISO date of the day in the station zone.
    pub date: String,
    /// Sky asset id from the forecast lexicon (`sky.watch`), and the
    /// acquired icon to draw until that asset exists (`mosaic.notice`).
    pub sky_icon: String,
    pub fallback_icon: String,
    /// Condition label from the lexicon ("WATCH", "VISIBILITY POOR").
    pub condition: String,
    /// The audience the sky belongs to, upper case ("OVER ENTERPRISE"):
    /// no sky is global. `None` when the sky is the unknown one.
    #[serde(default)]
    pub audience: Option<String>,
    /// "6 patch deadlines", "Patch Tuesday": at most two.
    pub figures: Vec<String>,
    pub credit_ids: Vec<String>,
}

/// One source on a source-status page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceRow {
    pub source_id: String,
    /// Registry display name.
    pub display_name: String,
    pub state: SourceState,
    pub last_success_unix: Option<i64>,
}

/// What a source-status page says about one source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceState {
    /// Registered but not enabled for live fetching.
    Disabled,
    /// Enabled, but the publication carries no report of it yet.
    NotYetReported,
    /// Reported, but its data is past freshness.
    Stale,
    /// Reported and current.
    Ok,
}

/// One consumer advisory as aired: the published texts of its title, body
/// and action claims (`Views::consumer_advisories`, resolved by claim id),
/// with the advisory's time and CVE ids.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsumerItem {
    pub advisory_id: String,
    pub title: String,
    pub body: Vec<String>,
    /// The action claims whole, so each is said with its own credits.
    pub actions: Vec<PublishedClaim>,
    pub cve_ids: Vec<String>,
    pub published_unix: Option<i64>,
    /// The credits of every claim shown, the issuer's first.
    pub credit_ids: Vec<String>,
    /// The title claim's credits: who published the advisory.
    pub issuer_credit_ids: Vec<String>,
    /// The screen form, from typed fields; the claim texts stay the spoken
    /// form. `None` when the typed form does not fit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<ConsumerDisplay>,
}

/// A consumer advisory on screen: upper case, `\n` between lines of at
/// most 32 characters. A page that cannot hold what is affected and the
/// whole action under a correction strip airs as two: the first without
/// the action, a continuation without the title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsumerDisplay {
    /// Who says so and when, one line ("CERT POLSKA · 8 DEC").
    pub kicker: String,
    /// What is affected, as the advisory's own title names it ("VULNERABILITIES
    /// IN SDMC NME5410_MESH ROUTER SOFTWARE"), at most four lines; `None`
    /// on a continuation page.
    pub title: Option<String>,
    /// The reviewed action whole; `None` when it continues on the next page.
    pub action: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpNextEntry {
    /// The programme's short title. Entries are in air order.
    pub title: String,
    /// The block and running-order slot whose scene the row names.
    pub block_index: u64,
    pub slot_index: usize,
    /// UTC second the row's scene starts airing, as the as-aired log
    /// records it. The compiler cannot know it (scenes last what their
    /// content needs); the station fills it from its timeline before the
    /// page is drawn and again whenever the timeline changes (docs/08 "Up
    /// next times"). `None` is drawn as no time.
    pub starts_unix: Option<i64>,
}

/// One spoken sentence with its caption, scheduled on the block's sample
/// timeline. Captions are the approved display text, not a transcription.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeechCue {
    /// Half-open sample range relative to the block start.
    pub start_sample: u64,
    pub end_sample: u64,
    pub caption: String,
    /// Phonetic text handed to the speech engine.
    pub spoken: String,
    pub template_ids: Vec<String>,
    /// Publication revision the sentence was compiled from; `None` when the
    /// block runs on local fallbacks only.
    #[serde(default)]
    pub revision: Option<u64>,
    /// Continuation captions for a sentence longer than the caption band
    /// holds. Each replaces the caption from its sample until the next part
    /// or the end of the cue.
    #[serde(default)]
    pub caption_parts: Vec<CaptionPart>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptionPart {
    /// Block-relative sample at which this part replaces the previous one.
    pub start_sample: u64,
    pub text: String,
}

impl SpeechCue {
    /// The caption on screen at block-relative `sample`, which must lie in
    /// the cue.
    #[must_use]
    pub fn caption_at(&self, sample: u64) -> &str {
        self.caption_parts
            .iter()
            .rev()
            .find(|part| part.start_sample <= sample)
            .map_or(self.caption.as_str(), |part| part.text.as_str())
    }
}

/// Which compiled variant of a block a page aired from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiredVariant {
    /// The plan compiled from the publication.
    Live,
    /// The no-publication plan, because the operator forced fallback.
    ForcedFallback,
    /// The no-publication plan, because the publication or the page expired.
    ExpiredFallback,
}

/// One line of `playout/as-aired.jsonl`: a page as it actually aired, written
/// when it left the screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiredPage {
    pub block_index: u64,
    pub product_id: String,
    pub slot_index: usize,
    pub page_index: usize,
    pub title: String,
    /// Half-open block-relative frames the page was actually on air.
    pub start_frame: u64,
    pub end_frame: u64,
    pub start_unix: i64,
    pub end_unix: i64,
    pub variant: AiredVariant,
    /// Set when the scene itself showed its catalog fallback.
    pub scene_fallback: Option<Fallback>,
    pub publication_id: Option<String>,
    pub publication_revision: Option<u64>,
    /// Encoder epoch and programme-clock epoch at the end of the page.
    pub media_epoch: u64,
    pub programme_epoch: u64,
    /// Captions of the speech cues that overlapped the page.
    pub captions: Vec<String>,
    /// Speech cues on the page and how many of them had audio.
    pub speech_cues: usize,
    pub speech_clips: usize,
    pub credit_ids: Vec<String>,
    /// Canonical ids of the records actually drawn: items past the
    /// template's capacity ("+N MORE") are not listed.
    pub evidence_ids: Vec<String>,
    /// Items the page carried and how many of them its template drew.
    #[serde(default)]
    pub items: usize,
    #[serde(default)]
    pub items_drawn: usize,
    /// The scene's template id and the SHA-256 of the scene as compiled.
    #[serde(default)]
    pub template: String,
    #[serde(default)]
    pub scene_sha256: String,
    /// SHA-256 of each asset manifest (assets, fonts, maps) on air.
    #[serde(default)]
    pub manifest_sha256: std::collections::BTreeMap<String, String>,
    /// Engine text of the cues whose audio aired, and the narration
    /// templates of every cue on the page.
    #[serde(default)]
    pub spoken: Vec<String>,
    #[serde(default)]
    pub speech_template_ids: Vec<String>,
    /// Music that sounded during the page and where its credit was shown.
    #[serde(default)]
    pub music: Vec<AiredMusic>,
    /// Why what aired differs from the plan, in the order noticed.
    #[serde(default)]
    pub substitutions: Vec<Substitution>,
}

/// A music track heard during a page (05 "Sources and rights": periodic
/// on-air credits are logged with what aired).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiredMusic {
    pub track_id: String,
    pub credit: String,
    /// The credit was on the lower display line; the caption box carries
    /// speech only.
    pub credit_in_ticker: bool,
}

/// A difference between the planned and the aired page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Substitution {
    /// The scene showed its catalog fallback (reason in `scene_fallback`).
    SceneFallback,
    /// The operator forced the no-publication plan.
    ForcedFallback,
    /// The publication was past `valid_until`.
    PublicationExpired,
    /// The page was past its own `expires_unix` at its start.
    PageExpired,
    /// A new revision took over at a page boundary.
    RevisionTakeover,
    /// A correction or new bulletin took over before a shared boundary.
    UrgentTakeover,
    /// An urgent bulletin was inserted at this page boundary.
    BulletinInserted,
    /// A cue on the page had no audio: its caption aired over silence.
    SpeechMissing,
    /// Sounding speech was faded out because it was withdrawn.
    SpeechWithdrawn,
}
