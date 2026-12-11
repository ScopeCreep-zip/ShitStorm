//! Page templates: the static layers of one page. Everything here is drawn
//! once per page into the cache; nothing depends on the frame index.
//!
//! The look follows the v0.21 art direction (05-assets-audio.md) and the
//! per-product reference map (references/visual/README.md): a WeatherSTAR
//! 4000 style orange heading field with mixed-case yellow titles, a deep
//! blue recessed panel with a square bevel, and upper-case character-
//! generator rows and text with hard shadows (`cg`). Product by product:
//!
//! - conditions: one audience as a dominant illustration with a measurement
//!   column (R02), or three tall bordered audience panels (R03)
//! - vulnerabilities, patch: aligned rows (R04); a single item is a detail
//!   page with an aligned measurement column (R02)
//! - source status, incidents, outages without geography: aligned rows (R04)
//! - radar, regional: full-width map, legend in the heading field, labels
//!   on the geography (R05, R07)
//! - news, consumer, education: fixed-leading text pages (R08)
//! - Local Forecast (first page of conditions and of the briefing's
//!   conditions part): period paragraphs at fixed leading (R08); Extended
//!   Forecast (first page of patch): three tall day panels (R03)
//! - media, trends: stepped, labelled bars (R04, R03)
//! - strategic outlook: centred horizon label and restrained text (R09)
//! - up next, ident, continuity: station slate (R10, R11, R01)
//! - bulletin: full red text screen (R06, R12); correction text page, plus
//!   the persistent correction strip drawn per frame (`crate::strip`)
//!
//! Type never goes below the 04 minimums (body 42 px, metadata 30 px).
//! `capacity` says how many of a page's items its template draws at those
//! sizes; the rest are counted in a "continued" marker in the footer.

mod blend;
mod bulletin;
pub(crate) mod cg;
mod chrome;
mod conditions;
mod feature;
mod forecast;
mod history;
mod item;
mod news;
mod patches;
mod radar;
mod radar_headline;
mod radar_labels;
mod radar_map;
mod recap;
mod schedule;
mod trends;
mod vulnerabilities;

use self::bulletin::{bulletin, correction};
use self::chrome::footer;
use self::conditions::conditions;
use self::feature::strategic;
use self::news::{advisories, consumer, news, tip};
use self::patches::{patches, source_status};
use self::radar::{incidents, outages};
use self::schedule::{ident, up_next};
use self::trends::{media, trend_chart};
use self::vulnerabilities::vulnerabilities;
use crate::PageContext;
use crate::canvas::{BULLETIN_HI, BULLETIN_LO, Painter};
use crate::geometry::{self, CONTENT_CLIP, Layer, Op};
use crate::map::WorldMap;
use crate::text::Fonts;
use station_contracts::Fallback;
use station_contracts::scene::{BlockPlan, Page, PageBody};

pub(crate) use self::chrome::{BUG_RIGHT, background, chrome};
pub use self::conditions::{current_status, outlook_status};
pub use self::patches::source_state;
pub(crate) use self::radar_map::{world_view, world_view_above_band, zoom_frame};

/// The template that routes the conditions view to the strategic outlook.
const FEATURE_TEMPLATE: &str = "feature.router";
/// Rows of the R04 tables with a page heading above them.
const SOURCE_ROWS: usize = 5;
/// Up next's rows at R08's period lettering under its column headings:
/// the sixth baseline sits 70 px above the body's foot, a seventh would
/// cross it.
const UP_NEXT_ROWS: usize = 6;

/// How many items of `page` its template draws at the minimum type sizes.
/// Items past this count are not drawn; the footer says how many.
pub(crate) fn capacity(
    fonts: &mut Fonts,
    map: Option<&WorldMap>,
    template: &str,
    page: &Page,
) -> usize {
    let total = item_count(&page.body);
    let fitted = match &page.body {
        PageBody::Conditions { rows } if template == FEATURE_TEMPLATE => {
            feature::fitted(fonts, rows)
        }
        PageBody::Conditions { rows } => conditions::fitted(rows.len()),
        _ if map.is_some_and(|world| radar_map::draws(world, template, &page.body)) => {
            map.map_or(0, |world| radar_map::fitted(world, &page.body))
        }
        PageBody::Incidents { items } => radar::incidents_fitted(fonts, items),
        PageBody::Outages { items } => match map {
            _ if radar::calm_page(items) => cg::TABLE_ROWS - radar::CALM_ROWS,
            _ => cg::TABLE_ROWS,
        },
        PageBody::Vulnerabilities { cards } => vulnerabilities::fitted(fonts, cards),
        PageBody::Patches { items } => patches::fitted(fonts, items),
        PageBody::Media { .. } => trends::MEDIA_ITEMS,
        PageBody::UpNext { .. } => UP_NEXT_ROWS,
        PageBody::SourceStatus { .. } => SOURCE_ROWS,
        PageBody::LocalForecast { forecast } => forecast::local_fitted(fonts, forecast),
        PageBody::ExtendedForecast { .. } => conditions::PANELS,
        // Text pages carry one item each (docs/08 C12 "Page budgets").
        PageBody::Advisories { .. }
        | PageBody::ConsumerAdvisories { .. }
        | PageBody::News { .. }
        | PageBody::Ident { .. }
        | PageBody::Trend { .. }
        | PageBody::History { .. }
        | PageBody::Tip { .. }
        | PageBody::Bulletin { .. }
        | PageBody::Correction { .. }
        | PageBody::Recap { .. } => 1,
    };
    fitted.min(total)
}

/// Number of items a page body carries.
pub(crate) fn item_count(body: &PageBody) -> usize {
    match body {
        PageBody::Conditions { rows } => rows.len(),
        PageBody::Incidents { items } => items.len(),
        PageBody::Outages { items } => items.len(),
        PageBody::Vulnerabilities { cards } => cards.len(),
        PageBody::Patches { items } => items.len(),
        PageBody::Advisories { items } => items.len(),
        PageBody::ConsumerAdvisories { items } => items.len(),
        PageBody::News { items } => items.len(),
        PageBody::Media { items } => items.len(),
        PageBody::UpNext { entries } => entries.len(),
        PageBody::SourceStatus { sources, .. } => sources.len(),
        PageBody::LocalForecast { forecast } => forecast::line_count(forecast),
        PageBody::ExtendedForecast { forecast } => forecast.panels.len(),
        PageBody::Ident { .. }
        | PageBody::Trend { .. }
        | PageBody::History { .. }
        | PageBody::Tip { .. }
        | PageBody::Bulletin { .. }
        | PageBody::Correction { .. }
        | PageBody::Recap { .. } => 1,
    }
}

/// The z10 chrome and z90 field of a page's draw plan (`geometry`): the
/// body panel, the credits band and, for a bulletin or correction, the
/// field over the body.
pub(crate) fn panels(p: &mut Painter, body: &PageBody) {
    for node in geometry::page_nodes(geometry::Kind::of(body), 0) {
        if !matches!(node.layer, Layer::Chrome | Layer::Bulletin) {
            continue;
        }
        let [left, top, width, height] = node.rect;
        match node.op {
            Op::Panel => p.panel(left, top, width, height),
            Op::Rect(color) => p.rect(left, top, width, height, color),
            Op::BulletinField => p.bands(left, top, width, height, BULLETIN_HI, BULLETIN_LO, 54),
            _ => {}
        }
    }
}

pub(crate) fn render(
    p: &mut Painter,
    context: &PageContext,
    plan: &BlockPlan,
    scene_index: usize,
    page_index: usize,
) {
    let scene = &plan.scenes[scene_index];
    let page = &scene.pages[page_index];
    let numbering = (page_index, scene.pages.len());
    p.today_unix = context.today_unix;
    if let PageBody::Bulletin { item } = &page.body {
        bulletin(p, context, page, item, numbering);
        return;
    }
    // The radar and regional pages are maps in every live case.
    if let Some(world) = context.map
        && radar_map::draws(world, &scene.template, &page.body)
    {
        let regional = scene.template == "map.regional" || context.zoomed;
        // Before the page, whose footer leaves the clip on the credits band.
        blend::heading_icon(p, context, scene, page);
        radar_map::map_page(p, context, world, page, numbering, regional);
        return;
    }
    chrome(p, context, chrome::heading_context(&page.body), &page.title);
    // A title card carries its own art.
    if !matches!(page.body, PageBody::Ident { .. }) {
        blend::heading_icon(p, context, scene, page);
    }
    panels(p, &page.body);
    // Whatever the content, nothing below is drawn outside the body.
    let [left, top, width, height] = CONTENT_CLIP;
    p.set_clip(left, top, left + width, top + height);

    // An ident has no footer to raise.
    if context.correction_strip && !matches!(page.body, PageBody::Ident { .. }) {
        p.raise = chrome::STRIP_RAISE;
    }
    let shown = capacity(p.fonts, context.map, &scene.template, page);
    let note: Option<String> = match &page.body {
        PageBody::Ident { tagline } => {
            ident(p, context, scene, &page.title, tagline);
            None
        }
        PageBody::Conditions { rows } if scene.template == FEATURE_TEMPLATE => {
            strategic(p, &rows[..shown]);
            Some("Outlook only, not observed harm.".into())
        }
        PageBody::Conditions { rows } => {
            conditions(p, context, &rows[..shown]);
            Some("Conditions observed; outlook prospective.".into())
        }
        PageBody::Incidents { items } => {
            incidents(p, &items[..shown]);
            Some("Severity is the provider's own label.".into())
        }
        PageBody::Outages { items } => Some(outages(p, &items[..shown], &page.credits).into()),
        PageBody::Vulnerabilities { cards } => {
            vulnerabilities(p, &cards[..shown]);
            Some("A catalog listing is not a new attack.".into())
        }
        PageBody::Patches { items } => {
            patches(p, &items[..shown]);
            Some("Fixes and deadlines as published.".into())
        }
        PageBody::Advisories { items } => {
            advisories(p, &items[..shown]);
            Some("Official advisories, as published.".into())
        }
        PageBody::ConsumerAdvisories { items } => {
            consumer(p, &items[..shown]);
            Some("Reviewed advice for home users.".into())
        }
        PageBody::News { items } => {
            news(p, &items[..shown], page);
            // The hedge rule's clause, once for the page (docs/08 "News desk").
            let unconfirmed = items[..shown].iter().find_map(|i| i.unconfirmed.clone());
            Some(
                unconfirmed.unwrap_or_else(|| "Attributed reporting, not station findings.".into()),
            )
        }
        PageBody::Media { items } => Some(media(p, &items[..shown])),
        PageBody::Trend { trend } => Some(trend_chart(p, trend)),
        PageBody::History { page: h } => Some(history::history(p, h, page.credits.first())),
        PageBody::Tip {
            heading,
            text,
            display,
        } => {
            tip(p, heading, text, display.as_deref());
            Some(match scene.fallback {
                Some(Fallback::Evergreen) if page.credits.is_empty() => {
                    "General guidance. No current items for this segment.".into()
                }
                _ if page.credits.is_empty() => "Reviewed general guidance.".into(),
                _ => "Deadline as published by the source.".into(),
            })
        }
        PageBody::UpNext { entries } => {
            // Entries count from the scene's start, which is the cue's.
            let start = plan.block_start_unix.cast_signed()
                + (scene.start_frame / context.fps.max(1)).cast_signed();
            up_next(p, &entries[..shown], start);
            Some("Scheduled start times.".into())
        }
        PageBody::SourceStatus {
            product_title,
            sources,
        } => {
            let coverage = scene.product_id == "media";
            Some(source_status(p, product_title, &sources[..shown], coverage).into())
        }
        PageBody::LocalForecast { forecast } => {
            forecast::local_forecast(p, forecast);
            Some("Forecast lines restate attributed reports.".into())
        }
        PageBody::ExtendedForecast { forecast } => {
            forecast::extended_forecast(p, context, forecast);
            Some("Gray days: not enough evidence.".into())
        }
        PageBody::Bulletin { .. } => None,
        PageBody::Correction { item } => {
            correction(p, item);
            Some("This replaces the earlier statement.".into())
        }
        PageBody::Recap {
            conditions,
            vulnerability,
            advisory,
            action,
            guidance,
        } => {
            let summary = recap::Recap {
                conditions,
                vulnerability: vulnerability.as_deref(),
                advisory: advisory.as_deref(),
                action: action.as_deref(),
                guidance: guidance.as_deref(),
            };
            recap::recap(p, &summary);
            Some("Recap of this briefing, as attributed.".into())
        }
    };
    // An ident is a title card: no footer, no page number.
    if !matches!(page.body, PageBody::Ident { .. }) {
        let hidden = item_count(&page.body) - shown;
        if hidden > 0 {
            p.fonts.record.push(crate::validate::Issue::Hidden {
                what: "items",
                count: hidden,
            });
        }
        let more = (hidden > 0).then(|| format!("CONTINUED: +{hidden} MORE"));
        footer(
            p,
            context,
            page,
            numbering,
            note.as_deref(),
            more.as_deref(),
        );
    }
    p.clear_clip();
}
