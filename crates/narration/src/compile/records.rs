//! Single-source records: provider incidents, measured outages, official
//! advisories, news, media coverage, the catalog trend, bulletins,
//! corrections, and the local pages (up next, source status).

use station_contracts::publication::{
    AdvisoryItem, BulletinItem, CorrectionItem, IncidentItem, IncidentPhase, IncidentSeverity,
    KevTrend, MediaItem, NewsItem, OutageItem,
};
use station_contracts::scene::{
    ConsumerItem, Page, PageBody, Scene, SourceRow, SourceState, UpNextEntry,
};

use super::{Class, Ctx, Fill, HEADLINE_CHARS, NAME_CHARS, STATEMENT_CHARS, scope_list};
use crate::format::{self, Slot};
use crate::vocabulary::Claim;

fn severity_word(s: Option<IncidentSeverity>) -> Slot {
    let w = match s {
        Some(IncidentSeverity::Minor) => "minor",
        Some(IncidentSeverity::Major) => "major",
        Some(IncidentSeverity::Critical) => "critical",
        None => "",
    };
    Slot {
        display: w.into(),
        spoken: w.into(),
    }
}

pub(super) fn incidents_units(ctx: &mut Ctx<'_>, page: &Page, items: &[IncidentItem]) {
    for item in items {
        let (Some(src), Some(provider)) = (
            ctx.item_sources(page, &item.credit_ids),
            ctx.text(&item.provider, NAME_CHARS),
        ) else {
            continue;
        };
        let direct = src.is_only(&provider.display);
        let (id, mut slots): (&str, Vec<(&str, Slot)>) = match (item.phase, direct) {
            // A disruption the provider has not rated says so; no rating
            // is inferred.
            (IncidentPhase::Disruption, false) if item.provider_severity.is_none() => {
                ("radar.provider_incident_unrated", vec![])
            }
            (IncidentPhase::Disruption, true) if item.provider_severity.is_none() => {
                ("radar.provider_incident_unrated_direct", vec![])
            }
            (IncidentPhase::Disruption, false) => (
                "radar.provider_incident",
                vec![("severity", severity_word(item.provider_severity))],
            ),
            (IncidentPhase::Disruption, true) => (
                "radar.provider_incident_direct",
                vec![("severity", severity_word(item.provider_severity))],
            ),
            (IncidentPhase::Recovering, false) => ("radar.provider_recovering", vec![]),
            (IncidentPhase::Recovering, true) => ("radar.provider_recovering_direct", vec![]),
            (IncidentPhase::Resolved, false) => ("radar.provider_resolved", vec![]),
            (IncidentPhase::Resolved, true) => ("radar.provider_resolved_direct", vec![]),
        };
        slots.push(("source", src.slot()));
        if !direct {
            slots.push(("provider", provider));
        }
        ctx.say_one(Class::Lead, id, slots);
    }
    if items.is_empty() {
        ctx.say_one(Class::Lead, "fallback.no_items", vec![]);
    }
}

/// Country names said with "the" ("in the United States").
const THE_COUNTRIES: [&str; 9] = [
    "Bahamas",
    "Czech Republic",
    "Dominican Republic",
    "Gambia",
    "Maldives",
    "Netherlands",
    "Philippines",
    "Solomon Islands",
    "Central African Republic",
];

/// A country's name as it is said after "in".
fn place_name(name: &str) -> String {
    if name.starts_with("United ")
        || name.starts_with("Democratic Republic")
        || THE_COUNTRIES.contains(&name)
    {
        format!("the {name}")
    } else {
        name.to_string()
    }
}

/// An outage page says only what no earlier page of its scene said: a
/// radar zoom repeats the wide view's places on a closer map, and the
/// viewer has already heard them (owner: "it only needs to say it once
/// before zooming in"). A page whose places were all said is silent.
pub(super) fn outage_units(ctx: &mut Ctx<'_>, scene: &Scene, index: usize, items: &[OutageItem]) {
    let page = &scene.pages[index];
    let said = |item: &OutageItem| {
        scene.pages[..index]
            .iter()
            .any(|p| matches!(&p.body, PageBody::Outages { items } if items.contains(item)))
    };
    let fresh: Vec<OutageItem> = items.iter().filter(|i| !said(i)).cloned().collect();
    if fresh.is_empty() && !items.is_empty() {
        return;
    }
    let items = fresh.as_slice();
    let product_id = scene.product_id.as_str();
    // With no reported outage and monitors crediting the page, the radar
    // is calm; its measured signals stay on screen, since "scattered
    // trouble" would contradict the calm. A page credited to the
    // measurement alone (beside provider incidents) says what it measures.
    let measured: Vec<&str> = items
        .iter()
        .filter_map(|i| i.measured_by.as_deref())
        .collect();
    let monitored = page.credits.iter().any(|c| !measured.contains(&c.as_str()));
    let calm = measured.len() == items.len() && (monitored || items.is_empty());
    if calm && product_id == "radar" {
        ctx.say_one(Class::Lead, "radar.none", vec![]);
        return;
    }
    for item in items {
        let (Some(src), Some(region)) = (
            ctx.item_sources(page, &item.credit_ids),
            ctx.text(&place_name(&item.entity_name), NAME_CHARS),
        ) else {
            continue;
        };
        // A network placed in its one country is said with both
        // (docs/08 "Network outages placed by country").
        if let Some(country) = item.network_country().filter(|_| item.ongoing) {
            let (Some(network), Some(region)) = (
                ctx.text(item.network_handle(), NAME_CHARS),
                ctx.text(&place_name(&country.name), NAME_CHARS),
            ) else {
                continue;
            };
            ctx.say_one(
                Class::Lead,
                "radar.network_outage",
                vec![
                    ("source", src.slot()),
                    ("network", network),
                    ("region", region),
                ],
            );
            continue;
        }
        let id = match (item.ongoing, product_id) {
            (true, "regional") => "regional.observed",
            (true, _) => "radar.outage",
            (false, _) => "radar.recovery",
        };
        ctx.say_one(
            Class::Lead,
            id,
            vec![("source", src.slot()), ("region", region)],
        );
    }
    if items.is_empty() {
        ctx.say_one(Class::Lead, "radar.none", vec![]);
    }
}

/// Sentences about published records built from typed fields only: a record
/// naming a well-formed CVE id is said with it. A record with no typed claim
/// to speak ("a source published something") is not spoken; its title stays
/// on the page, attributed, and is never read out. `many`, when given, is
/// the wording for a record credited to more than one source, so the verb
/// agrees with them ("… are reporting").
fn record_units<'i>(
    ctx: &mut Ctx<'_>,
    page: &Page,
    records: impl Iterator<Item = (&'i [String], &'i [String])>,
    (one, many): (&str, Option<&str>),
) {
    for (credit_ids, cve_ids) in records {
        let (Some(src), Some(cve)) = (
            ctx.item_sources(page, credit_ids),
            cve_ids.iter().find_map(|c| format::cve(c)),
        ) else {
            continue;
        };
        let (id, slot) = match many {
            Some(many) if src.display.len() > 1 => (many, "sources"),
            _ => (one, "source"),
        };
        ctx.say_one(Class::Lead, id, vec![(slot, src.slot()), ("cve", cve)]);
    }
}

pub(super) fn advisories_units(ctx: &mut Ctx<'_>, page: &Page, items: &[AdvisoryItem]) {
    let records = items
        .iter()
        .map(|i| (i.credit_ids.as_slice(), i.cve_ids.as_slice()));
    record_units(ctx, page, records, ("consumer.advisory_cve", None));
    if items.is_empty() {
        ctx.say_one(Class::Lead, "fallback.no_items", vec![]);
    }
}

/// A consumer advisory is said by its title claim, which names what is
/// affected and its issuer ("On the radar for Windows PCs: a security
/// advisory from Microsoft MSRC."), else by its issuer and CVE, credited
/// to the issuer alone; then each action. An action claim with a source the
/// vocabulary names for an action (OWASP mobile guidance) is "What to do:
/// …, says <source>"; a local claim with none (the reviewed library text,
/// credited to the library, never to the issuer) is "Our advice: …", the
/// station's own words. Any other action, or one whose advisory went
/// unsaid, is not spoken.
pub(super) fn consumer_units(ctx: &mut Ctx<'_>, page: &Page, items: &[ConsumerItem]) {
    for item in items {
        // A screen page split in two says each part on its own page: the
        // advisory with its title, the action with its action.
        let (titled, acted) = item
            .display
            .as_ref()
            .map_or((true, true), |d| (d.title.is_some(), d.action.is_some()));
        if titled {
            let mut alts: Vec<Fill<'_>> = Vec::new();
            if let Some(title) = ctx.text(&item.title, HEADLINE_CHARS) {
                alts.push(("consumer.advisory_title", vec![("title", title)]));
            }
            if let (Some(src), Some(cve)) = (
                ctx.item_sources(page, &item.issuer_credit_ids),
                item.cve_ids.iter().find_map(|c| format::cve(c)),
            ) {
                alts.push((
                    "consumer.advisory_cve",
                    vec![("source", src.slot()), ("cve", cve)],
                ));
            }
            if !ctx.say(Class::Lead, &alts) {
                continue;
            }
        }
        if !acted {
            continue;
        }
        for claim in &item.actions {
            let text = super::items::action_sentence(&claim.text);
            let Some(action) = ctx.closing_text(text, STATEMENT_CHARS) else {
                continue;
            };
            if let Some(src) = ctx.claim_sources(&[&claim.credit_ids], Claim::Action, true) {
                let slots = vec![("action", action), ("source", src.slot())];
                ctx.say_one(Class::Supporting, "vulnerabilities.action", slots);
            } else if claim.kind == "local" {
                ctx.say_one(
                    Class::Supporting,
                    "consumer.advice",
                    vec![("action", action)],
                );
            }
        }
    }
    if items.is_empty() {
        ctx.say_one(Class::Lead, "fallback.no_items", vec![]);
    }
}

/// A story is said by its outlets and CVE, with the product its card
/// names, and that the catalog lists it as exploited when the page
/// credits the catalog (the page carries the card's credits only when it
/// shows the card); without a product, by outlets and CVE alone.
pub(super) fn news_units(ctx: &mut Ctx<'_>, page: &Page, items: &[NewsItem]) {
    let kev = ctx.claim_sources(&[&page.credit_ids], Claim::KnownExploitation, true);
    let (plain, products): (Vec<&NewsItem>, Vec<&NewsItem>) =
        items.iter().partition(|i| i.product.is_none());
    for item in products {
        let (Some(src), Some(cve), Some(product)) = (
            ctx.item_sources(page, &item.credit_ids),
            item.cve_ids.iter().find_map(|c| format::cve(c)),
            item.product
                .as_deref()
                .and_then(|p| ctx.text(p, NAME_CHARS)),
        ) else {
            continue;
        };
        let (slot, many) = if src.display.len() > 1 {
            ("sources", "_many")
        } else {
            ("source", "")
        };
        let base = vec![(slot, src.slot()), ("cve", cve), ("product", product)];
        let mut alts: Vec<Fill<'_>> = Vec::new();
        let exploited = format!("news.cve_exploited{many}");
        if let Some(k) = &kev {
            let mut with = base.clone();
            with.push(("kev", k.slot()));
            alts.push((&exploited, with));
        }
        let flaw = format!("news.cve_product{many}");
        alts.push((&flaw, base));
        ctx.say(Class::Lead, &alts);
    }
    let records = plain
        .into_iter()
        .map(|i| (i.credit_ids.as_slice(), i.cve_ids.as_slice()));
    record_units(ctx, page, records, ("news.cve", Some("news.cve_many")));
    if items.is_empty() {
        ctx.say_one(Class::Lead, "fallback.no_items", vec![]);
    }
}

pub(super) fn media_units(ctx: &mut Ctx<'_>, page: &Page, items: &[MediaItem]) {
    // Coverage volume is reported as a share and nothing else: this
    // path has no access to warning or urgency templates. The design's
    // caveat (`media.caveat`) is on the page itself, so it is not said
    // (docs/08 "Broadcast wording").
    for item in items {
        let Some(topic) = ctx.text(&item.label, NAME_CHARS) else {
            continue;
        };
        #[expect(
            clippy::cast_precision_loss,
            reason = "Narration divides GDELT counts in f64 before formatting the coverage percentage"
        )]
        let share = (item.total > 0 && item.matched <= item.total)
            .then(|| format::percent(item.matched as f64 / item.total as f64))
            .flatten();
        match (share, ctx.item_sources(page, &item.credit_ids)) {
            (Some(p), Some(src)) => {
                ctx.say_one(
                    Class::Lead,
                    "media.share",
                    vec![("source", src.slot()), ("topic", topic), ("percent", p)],
                );
            }
            (None, _) => {
                ctx.say_one(Class::Lead, "media.unavailable", vec![("topic", topic)]);
            }
            (Some(_), None) => {}
        }
    }
}

pub(super) fn trend_units(ctx: &mut Ctx<'_>, page: &Page, trend: &KevTrend) {
    if let Some(src) = ctx.item_sources(page, &trend.credit_ids) {
        let said = ctx.say_one(
            Class::Lead,
            "trends.kev",
            vec![
                ("source", src.slot()),
                ("count", format::count(u64::from(trend.last_7_days))),
                (
                    "span",
                    super::history::span(station_contracts::publication::Period::Week),
                ),
            ],
        );
        if said {
            ctx.say_one(
                Class::Supporting,
                "trends.previous",
                vec![
                    ("source", src.slot()),
                    ("count", format::count(u64::from(trend.previous_7_days))),
                    ("days", format::count(7)),
                ],
            );
        }
    }
}

/// The first two rows of an up-next page; a continuation page's rows
/// follow on from the first page's, so neither is said as "first".
pub(super) fn up_next_units(ctx: &mut Ctx<'_>, index: usize, entries: &[UpNextEntry]) {
    let ids = if index == 0 {
        ["up-next.first", "up-next.then"]
    } else {
        ["up-next.then", "up-next.then"]
    };
    for (e, id) in entries.iter().zip(ids) {
        if let Some(title) = ctx.closing_text(&e.title, NAME_CHARS) {
            ctx.say_one(Class::Lead, id, vec![("title", title)]);
        }
    }
}

pub(super) fn source_status_units(
    ctx: &mut Ctx<'_>,
    product_id: &str,
    product_title: &str,
    sources: &[SourceRow],
) {
    let current = sources
        .iter()
        .filter(|s| s.state == SourceState::Ok)
        .count();
    let counts = || {
        vec![
            ("count", format::count(current as u64)),
            ("total", format::count(sources.len() as u64)),
        ]
    };
    // The media page measures coverage, not conditions: no weather words
    // ("calm", "visibility poor"), only whether there are figures.
    if product_id == "media" && !sources.is_empty() {
        if current == sources.len() {
            ctx.say_one(Class::Lead, "media.none_new", vec![]);
        } else {
            ctx.say_one(Class::Lead, "media.figures_unavailable", counts());
        }
        return;
    }
    let mut alts: Vec<Fill<'_>> = Vec::new();
    if !sources.is_empty() && current == sources.len() {
        // Every listed source reports current data, so "unavailable" would
        // contradict the count said next: the sources have nothing new.
        alts.push(("fallback.no_items", vec![]));
    } else {
        if let Some(p) = ctx.text(product_title, NAME_CHARS) {
            alts.push(("fallback.product_unavailable", vec![("product", p)]));
        }
        alts.push(("fallback.unavailable", vec![]));
    }
    if ctx.say(Class::Lead, &alts) && !sources.is_empty() {
        ctx.say_one(Class::Supporting, "fallback.sources", counts());
    }
}

pub(super) fn bulletin_units(ctx: &mut Ctx<'_>, page: &Page, item: &BulletinItem) {
    // The issuer and the stated scope are spoken; the headline is shown.
    if let (Some(src), Some(scope)) = (ctx.item_sources(page, &item.credit_ids), item.scope) {
        let said = ctx.say_one(
            Class::Lead,
            "bulletin.issued",
            vec![
                ("source", src.slot()),
                ("scope", scope_list(&[scope], "and")),
            ],
        );
        if said
            && let Some(action) = item
                .action
                .as_deref()
                .and_then(|a| ctx.closing_text(a, HEADLINE_CHARS))
        {
            ctx.say_one(
                Class::Supporting,
                "bulletin.action",
                vec![("source", src.slot()), ("action", action)],
            );
        }
    }
}

pub(super) fn correction_units(ctx: &mut Ctx<'_>, page: &Page, item: &CorrectionItem) {
    if let Some(w) = ctx.closing_text(&item.withdrawn, STATEMENT_CHARS) {
        let said = ctx.say_one(
            Class::Lead,
            "correction.withdrawn_statement",
            vec![("withdrawn", w)],
        );
        if said
            && let Some(r) = item
                .replacement
                .as_deref()
                .and_then(|r| ctx.closing_text(r, STATEMENT_CHARS))
        {
            ctx.say_one(
                Class::Supporting,
                "correction.replacement",
                vec![("replacement", r)],
            );
        }
        if said && let Some(src) = ctx.item_sources(page, &item.credit_ids) {
            ctx.say_one(
                Class::Supporting,
                "correction.revised",
                vec![("source", src.slot())],
            );
        }
    }
}
