//! Blended icons (docs/08 C12 "Blended icons"): the two illustration
//! families of `assets/selection.json`, weather and computer, joined in one
//! drawing. A conditions blend is the Mosaic computer under the sky of a
//! condition's class; a page's heading icon is its product's development
//! subject under the page's class, plain where the page carries none.

use super::chrome::SLANT_BOTTOM;
use crate::canvas::Painter;
use crate::{PageContext, TITLE_TOP};
use station_contracts::publication::{CurrentCondition, IncidentPhase, ThreatOutlook};
use station_contracts::scene::{Page, PageBody, Scene};
use station_narration::forecast::{Evidence, ForecastLexicon, SkyClass};

/// The conditions subject (`layouts.json` `semantic_styles`) under sky
/// `sky` (a lexicon sky id, `sky.watch`), at `px`.
pub(super) fn conditions(sky: &str, px: u32) -> String {
    let class = sky.strip_prefix("sky.").unwrap_or(sky);
    format!("blend.computer.{class}.{px}")
}

/// The Mosaic development subject of a page: its product's
/// (`products.json` `development_icon`), `mosaic.unknown` on source status.
pub(super) fn subject<'a>(
    context: &PageContext<'a>,
    scene: &Scene,
    page: &Page,
) -> Option<&'a str> {
    match &page.body {
        PageBody::SourceStatus { .. } => Some("mosaic.unknown"),
        PageBody::Bulletin { .. } => context.product_icons.get("bulletin").map(String::as_str),
        PageBody::Correction { .. } => context.product_icons.get("correction").map(String::as_str),
        _ => context
            .product_icons
            .get(&scene.product_id)
            .map(String::as_str),
    }
}

/// The weather class a page's own evidence carries, by the forecast
/// lexicon's rules, or `None` for a page with no condition (news,
/// education, schedule, station pages), which takes the plain subject.
fn page_class(body: &PageBody) -> Option<SkyClass> {
    let lexicon = ForecastLexicon::builtin();
    let class = match body {
        PageBody::Conditions { rows } => rows
            .iter()
            .map(|r| lexicon.current(r.current, r.current_event_count <= 1).class)
            .max_by_key(|c| c.rank())?,
        PageBody::Outages { items } if super::radar::calm_page(items) => {
            lexicon.current(CurrentCondition::NoNewReports, true).class
        }
        PageBody::Outages { items } => {
            let ongoing = items
                .iter()
                .filter(|i| i.ongoing && i.measured_by.is_none())
                .count();
            match ongoing {
                0 => lexicon.current(CurrentCondition::Recovering, true).class,
                n => {
                    lexicon
                        .current(CurrentCondition::LocalizedIncident, n == 1)
                        .class
                }
            }
        }
        // Decision D1: a disruption is the showers class only while one of
        // its components is in partial or major outage; a disruption with
        // no component out is a provider report.
        PageBody::Incidents { items } => {
            let disrupted = items
                .iter()
                .filter(|i| i.phase == IncidentPhase::Disruption);
            let mut out = disrupted.clone().flat_map(|i| &i.component_states);
            if out.any(|c| c.status.is_outage()) {
                lexicon.evidence(Evidence::ProviderDisruption).class
            } else if disrupted.count() > 0 {
                lexicon.evidence(Evidence::ProviderReported).class
            } else {
                lexicon.evidence(Evidence::ProviderRecovering).class
            }
        }
        // A KEV listing is a watch; a catalogued flaw without one is
        // published research.
        PageBody::Vulnerabilities { cards } if cards.iter().any(|c| c.kev_date_added.is_some()) => {
            lexicon.evidence(Evidence::KevAdded).class
        }
        PageBody::Patches { items } if items.iter().any(|i| i.deadline.is_some()) => {
            lexicon.evidence(Evidence::DeadlineDue).class
        }
        PageBody::Vulnerabilities { .. }
        | PageBody::Patches { .. }
        | PageBody::Advisories { .. }
        | PageBody::ConsumerAdvisories { .. } => {
            lexicon.outlook(ThreatOutlook::ResearchAdvisory).class
        }
        PageBody::Bulletin { .. } => lexicon.outlook(ThreatOutlook::ScopedWarning).class,
        _ => return None,
    };
    Some(class)
}

/// Size of the heading icon, and its left edge: at the end of the heading
/// field, its foot meeting the slant into the clock field.
const HEADING_ICON: i32 = 96;
pub(super) const HEADING_ICON_LEFT: f32 = SLANT_BOTTOM - 98.0;

/// The page's blend in the heading field, looping when it carries weather.
/// Its box is noted with the text runs, so a title or legend that reaches
/// it fails validation.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "the heading icon sits at whole pixels in the 1920 px frame"
)]
pub(super) fn heading_icon(p: &mut Painter, context: &PageContext, scene: &Scene, page: &Page) {
    let Some(subject) = subject(context, scene, page) else {
        return;
    };
    let class = match page_class(&page.body) {
        Some(class) => {
            let sky = &ForecastLexicon::builtin().style(class).sky;
            sky.strip_prefix("sky.").unwrap_or(sky).to_string()
        }
        None => "plain".to_string(),
    };
    let id = format!(
        "blend.{}.{class}.{HEADING_ICON}",
        subject.strip_prefix("mosaic.").unwrap_or(subject)
    );
    let Some(icon) = context.icons.get(&id) else {
        return;
    };
    let (x, y) = (HEADING_ICON_LEFT as i32, TITLE_TOP + 2);
    p.looped_icon(context.icons, &id, icon, (x, y), 1);
    let rect = [
        HEADING_ICON_LEFT,
        y as f32,
        HEADING_ICON_LEFT + HEADING_ICON as f32,
        (y + HEADING_ICON) as f32,
    ];
    p.fonts.record.text(&format!("[{id}]"), rect, rect);
}
