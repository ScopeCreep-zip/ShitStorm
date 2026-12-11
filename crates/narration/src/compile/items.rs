//! Vulnerability cards, patch items and the briefing's defensive action.
//!
//! A card or patch item gathers fields from several sources. Each sentence
//! states one claim and names only the credits that support that claim
//! (`Ctx::claim_sources`): the catalog listing, date, deadline and
//! ransomware use to the KEV source, the probability to EPSS, the score to
//! the record that scored it, the affected product to the record that
//! named it, the action to the guidance claim's own credit. A claim whose
//! source is missing or ambiguous is not spoken.

use station_contracts::publication::{PatchItem, VulnerabilityCard};
use station_contracts::scene::{Page, PageBody, Scene};

use super::{Class, Ctx, Fill, NAME_CHARS, STATEMENT_CHARS, Sources};
use crate::format::{self, Slot};
use crate::vocabulary::Claim;

/// "Vendor Product", without repeating a vendor the product name already
/// starts with ("Microsoft Edge", not "Microsoft Microsoft Edge").
fn vendor_product(ctx: &Ctx<'_>, vendor: Option<&str>, product: Option<&str>) -> Option<Slot> {
    match (vendor, product) {
        (Some(v), Some(p)) if p.to_lowercase().starts_with(&v.trim().to_lowercase()) => {
            ctx.text(p, NAME_CHARS)
        }
        (Some(v), Some(p)) => ctx.text(&format!("{v} {p}"), NAME_CHARS * 2),
        (None, Some(p)) => ctx.text(p, NAME_CHARS),
        _ => None,
    }
}

#[derive(PartialEq, Eq)]
enum Lead {
    Catalog,
    Affected,
    Probability,
    Severity,
}

/// The lead sentence for one card, which names the CVE: the catalog listing
/// if the KEV source is credited, else the affected product, else the
/// probability, else the score.
/// In Security on the 8s, where the board's leads are shortened for time
/// before any is dropped, the short form keeps the product and lets the
/// CVE id (on screen) go: "An exploitation watch on CVE-…" named nothing
/// a viewer runs (owner review).
fn card_lead(
    ctx: &mut Ctx<'_>,
    card: &VulnerabilityCard,
    cve: &Slot,
    briefing: bool,
) -> Option<Lead> {
    let ids: [&[String]; 2] = [&card.credit_ids, &card.overflow_credit_ids];
    let kev = ctx.claim_sources(&ids, Claim::KnownExploitation, true);
    // A catalogued CVE's vendor and product come from the catalog entry;
    // otherwise from the one vulnerability record credited for them.
    let affected = if card.kev_date_added.is_some() {
        kev.clone()
    } else {
        ctx.claim_sources(&ids, Claim::Affected, true)
    };
    let product = vendor_product(ctx, card.vendor.as_deref(), card.product.as_deref());
    let added = card.kev_date_added.as_deref().and_then(|d| ctx.date(d));
    if let (Some(src), Some(date)) = (&kev, added) {
        let base = vec![
            ("source", src.slot()),
            ("cve", cve.clone()),
            ("date", date.clone()),
        ];
        let mut alts: Vec<Fill<'_>> = Vec::new();
        if let Some(p) = &product {
            let mut with = base.clone();
            with.push(("product", p.clone()));
            alts.push(("vulnerabilities.kev_product", with));
            if briefing {
                let short = vec![
                    ("source", src.slot()),
                    ("date", date.clone()),
                    ("product", p.clone()),
                ];
                alts.push(("vulnerabilities.kev_product_short", short));
            }
        }
        alts.push(("vulnerabilities.kev", base));
        return ctx.say(Class::Lead, &alts).then_some(Lead::Catalog);
    }
    if let (Some(src), Some(p)) = (&affected, product) {
        let slots = vec![("source", src.slot()), ("cve", cve.clone()), ("product", p)];
        if ctx.say_one(Class::Lead, "vulnerabilities.affected", slots) {
            return Some(Lead::Affected);
        }
    }
    // A catalogued CVE is known exploited: a probability of exploitation
    // is not said beside it (docs/08 "EPSS").
    let epss = ctx.claim_sources(&ids, Claim::Probability, true);
    let percent = card.epss_probability.and_then(format::percent);
    if card.kev_date_added.is_none()
        && let (Some(src), Some(p)) = (&epss, percent)
    {
        let slots = vec![("source", src.slot()), ("cve", cve.clone()), ("percent", p)];
        if ctx.say_one(Class::Lead, "vulnerabilities.epss_lead", slots) {
            return Some(Lead::Probability);
        }
    }
    let severity = ctx.claim_sources(&ids, Claim::Severity, true);
    if let (Some(src), Some(s)) = (&severity, card.cvss_score.and_then(format::score)) {
        let slots = vec![("source", src.slot()), ("cve", cve.clone()), ("score", s)];
        if ctx.say_one(Class::Lead, "vulnerabilities.severity_lead", slots) {
            return Some(Lead::Severity);
        }
    }
    None
}

/// FIRST's percentile, said right after the probability it ranks and never
/// alone (D12), on a card's detail page, which draws it. Cut to a whole
/// number as drawn: 0.9749 is "above 97 percent".
fn epss_percentile(ctx: &mut Ctx<'_>, card: &VulnerabilityCard, ids: &[&[String]; 2]) {
    let Some(pct) = card
        .epss_percentile
        .filter(|v| v.is_finite() && (0.01..=1.0).contains(v))
    else {
        return;
    };
    let Some(src) = ctx.claim_sources(ids, Claim::Probability, true) else {
        return;
    };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "pct is in 0.01..=1.0, so the floor is 1..=100 before the clamp"
    )]
    let whole = (pct * 100.0).floor().min(99.0) as u64;
    let slots = vec![("source", src.slot()), ("percentile", format::count(whole))];
    ctx.say_one(Class::Supporting, "vulnerabilities.epss_percentile", slots);
}

/// The action of a guidance claim, without the guidance edition the
/// newsroom's template appends ("... Guidance: OWASP <project> <version>.").
pub(super) fn action_sentence(text: &str) -> &str {
    text.split_once(" Guidance: ")
        .map_or(text, |(action, _)| action)
}

/// A card's own detail page (one card on the page) reads its lead and
/// details. A board page reads the lead of each card that has no detail
/// page in the scene, so no card is introduced twice.
pub(super) fn vulnerabilities_units(
    ctx: &mut Ctx<'_>,
    scene: &Scene,
    page: &Page,
    cards: &[VulnerabilityCard],
) {
    let details = cards.len() == 1;
    let alone = |cve: &str| {
        scene.pages.iter().any(|p| {
            matches!(&p.body, PageBody::Vulnerabilities { cards: one }
                if one.len() == 1 && one[0].cve_id == cve)
        })
    };
    for card in cards.iter().filter(|c| details || !alone(&c.cve_id)) {
        let Some(cve) = format::cve(&card.cve_id) else {
            continue;
        };
        let Some(lead) = card_lead(ctx, card, &cve, scene.product_id == "briefing") else {
            continue;
        };
        if !details {
            continue;
        }
        let ids: [&[String]; 2] = [&card.credit_ids, &card.overflow_credit_ids];
        if lead == Lead::Probability {
            epss_percentile(ctx, card, &ids);
        }
        if let Some(kev) = ctx.claim_sources(&ids, Claim::KnownExploitation, true) {
            let due = card.kev_due_date.as_deref();
            if let Some((d, id)) = due.and_then(|d| ctx.deadline(d, "vulnerabilities.deadline")) {
                let slots = vec![("source", kev.slot()), ("date", d)];
                ctx.say_one(Class::Supporting, &id, slots);
            }
            if card.known_ransomware_use == Some(true) {
                let slots = vec![("source", kev.slot())];
                ctx.say_one(Class::Supporting, "vulnerabilities.ransomware", slots);
            }
        }
        // What to do, from the reviewed guidance claim and credited to it
        // alone, ahead of the probability and score it outranks for a viewer.
        let claim = (card.action_claim_id.as_ref())
            .and_then(|id| page.claims.iter().find(|c| &c.claim_id == id));
        if let Some(claim) = claim
            && let Some(src) = ctx.claim_sources(&[&claim.credit_ids], Claim::Action, true)
            && let Some(action) = ctx.closing_text(action_sentence(&claim.text), STATEMENT_CHARS)
        {
            let slots = vec![("action", action), ("source", src.slot())];
            ctx.say_one(Class::Supporting, "vulnerabilities.action", slots);
        }
        if lead != Lead::Probability
            && card.kev_date_added.is_none()
            && let (Some(src), Some(p)) = (
                ctx.claim_sources(&ids, Claim::Probability, true),
                card.epss_probability.and_then(format::percent),
            )
        {
            let slots = vec![("source", src.slot()), ("percent", p)];
            if ctx.say_one(Class::Supporting, "vulnerabilities.epss", slots) {
                epss_percentile(ctx, card, &ids);
            }
        }
        if lead != Lead::Severity
            && let (Some(src), Some(s)) = (
                ctx.claim_sources(&ids, Claim::Severity, true),
                card.cvss_score.and_then(format::score),
            )
        {
            let slots = vec![("source", src.slot()), ("score", s)];
            ctx.say_one(Class::Supporting, "vulnerabilities.severity", slots);
        }
        if card.fix_available == Some(true)
            && let Some(src) = ctx.claim_sources(&ids, Claim::Fix, true)
        {
            let slots = vec![("source", src.slot())];
            ctx.say_one(Class::Supporting, "vulnerabilities.fix_available", slots);
        }
    }
    if cards.is_empty() {
        ctx.say_one(Class::Lead, "fallback.no_items", vec![]);
    }
}

/// The product an advisory covers: for a package advisory the package and
/// its ecosystem's plain name, never the ecosystem as a vendor.
fn advisory_lead(ctx: &mut Ctx<'_>, item: &PatchItem, issuer: &Sources) -> bool {
    let version = item.fixed_version.as_deref().and_then(format::version);
    let source = || ("source", issuer.slot());
    let mut alts: Vec<Fill<'_>> = Vec::new();
    let (base, fixed, advisory) =
        if let Some(ecosystem) = ctx.catalog.vocabulary.ecosystem(&item.vendor) {
            let (Some(package), Some(eco)) = (
                ctx.text(&item.product, NAME_CHARS),
                ctx.text(ecosystem, NAME_CHARS),
            ) else {
                return false;
            };
            (
                vec![source(), ("product", package), ("ecosystem", eco)],
                "patch.package_fixed",
                "patch.package_advisory",
            )
        } else {
            let Some(product) = vendor_product(ctx, Some(&item.vendor), Some(&item.product)) else {
                return false;
            };
            (
                vec![source(), ("product", product)],
                "patch.fixed",
                "patch.advisory",
            )
        };
    if let Some(v) = version {
        let mut with = base.clone();
        with.push(("version", v));
        alts.push((fixed, with));
    }
    alts.push((advisory, base));
    ctx.say(Class::Lead, &alts)
}

/// As for cards: details (the deadline behind an advisory) only on the
/// item's own page, and a board reads only items without one.
pub(super) fn patches_units(ctx: &mut Ctx<'_>, scene: &Scene, items: &[PatchItem]) {
    let details = items.len() == 1;
    let alone = |item: &PatchItem| {
        scene.pages.iter().any(|p| {
            matches!(&p.body, PageBody::Patches { items: one } if one.len() == 1 && one[0] == *item)
        })
    };
    for item in items.iter().filter(|i| details || !alone(i)) {
        let kev = ctx.claim_sources(&[&item.credit_ids], Claim::KnownExploitation, true);
        let deadline = |ctx: &Ctx<'_>, id: &str| ctx.deadline(item.deadline.as_deref()?, id);
        if let Some(issuer) = ctx.other_sources(&item.credit_ids, &[Claim::KnownExploitation]) {
            if advisory_lead(ctx, item, &issuer)
                && details
                && let (Some(k), Some((d, id))) = (kev, deadline(ctx, "patch.deadline"))
            {
                let slots = vec![("source", k.slot()), ("date", d)];
                ctx.say_one(Class::Supporting, &id, slots);
            }
        } else {
            // A catalog entry with no vendor advisory: its deadline is the item.
            let cve = item.cve_ids.iter().find_map(|c| format::cve(c));
            let product = vendor_product(ctx, Some(&item.vendor), Some(&item.product));
            let due = deadline(ctx, "patch.kev");
            if let (Some(k), Some((d, id)), Some(c), Some(p)) = (kev, due, cve, product) {
                let slots = vec![
                    ("source", k.slot()),
                    ("date", d),
                    ("cve", c),
                    ("product", p),
                ];
                let short = slots[..3].to_vec();
                let short_id = id.replacen("patch.kev", "patch.kev_short", 1);
                ctx.say(Class::Lead, &[(&id, slots), (&short_id, short)]);
            }
        }
    }
    if items.is_empty() {
        ctx.say_one(Class::Lead, "fallback.no_items", vec![]);
    }
}

/// Security on the 8s, defensive action: the published deadline, credited
/// to the authority that set it, naming the product and its CVE, else
/// whichever of the two the item has.
pub(super) fn action_units(ctx: &mut Ctx<'_>, items: &[PatchItem]) {
    for item in items {
        let (Some(src), Some((date, cve_id))) = (
            ctx.claim_sources(&[&item.credit_ids], Claim::KnownExploitation, true),
            (item.deadline.as_deref()).and_then(|d| ctx.deadline(d, "briefing.action_cve")),
        ) else {
            continue;
        };
        let product_id = cve_id.replacen("action_cve", "action_product", 1);
        let both_id = cve_id.replacen("action_cve", "action_cve_product", 1);
        let base = vec![("source", src.slot()), ("date", date)];
        let cve = item.cve_ids.iter().find_map(|c| format::cve(c));
        let product = match ctx.catalog.vocabulary.ecosystem(&item.vendor) {
            Some(_) => ctx.text(&item.product, NAME_CHARS),
            None => vendor_product(ctx, Some(&item.vendor), Some(&item.product)),
        };
        let with = |extra: &[(&'static str, &Option<Slot>)]| {
            let mut slots = base.clone();
            for (name, value) in extra {
                slots.push((*name, (*value).clone()?));
            }
            Some(slots)
        };
        let alts: Vec<Fill<'_>> = [
            (
                both_id.as_str(),
                with(&[("cve", &cve), ("product", &product)]),
            ),
            (product_id.as_str(), with(&[("product", &product)])),
            (cve_id.as_str(), with(&[("cve", &cve)])),
        ]
        .into_iter()
        .filter_map(|(id, slots)| Some((id, slots?)))
        .collect();
        ctx.say(Class::Lead, &alts);
    }
}
