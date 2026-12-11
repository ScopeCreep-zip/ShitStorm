//! Every tunable of the deterministic ruleset, in one place: bounds, windows,
//! staleness limits, the scope mapping tables and the bulletin allow-list.
//! Changing anything here changes what airs; bump `RULESET_VERSION` with it.

use station_contracts::observation::Payload;
use station_contracts::publication::{Scope, Urgency};

use crate::config::Source;
use crate::timeutil::{DAY, HOUR, MINUTE, parse_date};

pub const RULESET_VERSION: &str = "newsroom-rules-4";

// ---- list bounds -----------------------------------------------------------
pub const MAX_VULNERABILITY_CARDS: usize = 12;
pub const MAX_PATCHES: usize = 12;
pub const MAX_ADVISORIES: usize = 10;
pub const MAX_NEWS: usize = 10;
/// One issuer fills at most this many routine places in the advisory view;
/// consumer-tagged advisories are held apart from this cap.
pub const MAX_ADVISORIES_PER_SOURCE: usize = 3;
/// Consumer-tagged advisories: at most one per (issuer, category).
pub const MAX_CONSUMER_ADVISORIES: usize = 4;
pub const MAX_INCIDENTS: usize = 12;
pub const MAX_OUTAGES: usize = 12;
pub const MAX_MEDIA: usize = 8;
pub const MAX_BULLETINS: usize = 3;
pub const MAX_CORRECTIONS: usize = 8;
/// Longest feed-supplied string that passes through to a publication.
pub const MAX_TEXT_CHARS: usize = 200;

// ---- view lifetimes and windows -------------------------------------------
/// News leaves the current view this long after its latest report. The
/// security outlets publish a few stories a day each; six hours left the
/// view to whichever general publisher had posted last.
pub const NEWS_LIFETIME: i64 = 24 * HOUR;
/// Advisories leave the current view this long after publication (or, with
/// no publication time, after the feed's update time). An advisory with
/// neither is never current (02 "Freshness and completeness").
///
/// Reviewed per issuer. Feeds that republish revisions under a fresh date or
/// publish dozens a day (MSRC, Siemens, the package databases, Ubuntu, SANS)
/// keep a day. National CERTs that publish a few advisories a week keep
/// three days, so a Monday advisory still airs on Wednesday and a November
/// one never does.
pub fn advisory_lifetime(source_id: &str) -> i64 {
    match source_id {
        "cert_eu" | "ncsc" | "cert_cc" | "jpcert" | "cisa" | "cert_pl" => 3 * DAY,
        _ => DAY,
    }
}
/// A resolved incident stays listed this long after resolution.
pub const RESOLVED_INCIDENT_WINDOW: i64 = 2 * HOUR;
/// An ended outage stays listed this long after its end.
pub const ENDED_OUTAGE_WINDOW: i64 = 6 * HOUR;
/// Media attention is summed over bins ending inside this window.
pub const MEDIA_WINDOW: i64 = 24 * HOUR;
/// Completed UTC days in the KEV trend.
pub const KEV_TREND_DAYS: i64 = 14;
/// A KEV addition counts towards the threat outlook (as a watch: catalogued
/// exploitation, not current activity) for this many days, while the
/// catalog snapshot itself is valid (evidence-rules `kev` `fresh_hours`).
/// A station rule: a hazard listed yesterday is no less credible today
/// (docs/08 "KEV hazard window").
pub const OUTLOOK_KEV_WINDOW_DAYS: i64 = 7;
/// CVE-record (SSVC, new record) activity counts towards the outlook this long.
pub const OUTLOOK_RECORD_WINDOW: i64 = 7 * DAY;
/// Vendor fixes are listed as patch items this long after publication.
pub const PATCH_WINDOW: i64 = 14 * DAY;
pub const BULLETIN_LIFETIME: i64 = 24 * HOUR;
/// A correction is repeated in publications this long after it is issued.
pub const CORRECTION_LIFETIME: i64 = 24 * HOUR;
/// An open provider incident that stops being confirmed (gone from a newer
/// accepted document, or its evidence aged out) holds its scopes' current
/// conditions at unknown this long after it was last seen. Long enough to
/// cover a provider's ordinary update gaps; the provider's own resolution
/// ends it sooner.
pub const UNCONFIRMED_INCIDENT_HOLD: i64 = 24 * HOUR;
/// An unresolved incident whose provider has said nothing for longer than
/// this leaves current conditions and is recorded as a stale open
/// incident, even while the provider still lists it.
pub const STALE_OPEN_INCIDENT: i64 = 72 * HOUR;
/// Why a scope is held unknown by an open incident no current provider
/// document lists, and why one silent longer than `STALE_OPEN_INCIDENT`
/// left current conditions (publication ledger).
pub const OPEN_NO_RECENT_UPDATE: &str = "provider_incident_open_no_recent_update";
pub const STALE_OPEN: &str = "stale_open_incident_provider_never_resolved";
/// Short on purpose: playout falls back if the newsroom stops publishing.
pub const PUBLICATION_VALIDITY: i64 = 30 * MINUTE;
/// `run` republishes when the live publication has less than this left.
pub const REFRESH_MARGIN: i64 = 10 * MINUTE;
/// Tolerated clock disagreement before a timestamp counts as "in the future".
pub const CLOCK_SKEW: i64 = 5 * MINUTE;
/// A KEV batch smaller than this fraction (numerator/denominator) of the
/// entries still held is treated as incomplete and retracts nothing.
pub const KEV_COMPLETE_SNAPSHOT_FRACTION: (usize, usize) = (1, 2);

// ---- source classes and staleness ------------------------------------------

/// What a registry source feeds, decided from its registry `role` so that a
/// source with no observations yet still has a class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SourceClass {
    Kev,
    Epss,
    CveRecords,
    Enrichment,
    Advisory,
    ServiceStatus,
    Outage,
    Traffic,
    News,
    Media,
    Other,
}

pub fn class_for_role(role: &str) -> SourceClass {
    match role {
        "exploitation evidence" => SourceClass::Kev,
        "probability" => SourceClass::Epss,
        "vulnerability identity" | "severity enrichment" => SourceClass::CveRecords,
        "affected packages" | "dependency enrichment" => SourceClass::Enrichment,
        "advisory discovery" => SourceClass::Advisory,
        "service impact" => SourceClass::ServiceStatus,
        "connectivity impact" | "routing context" => SourceClass::Outage,
        "aggregate telemetry" => SourceClass::Traffic,
        "media discovery" => SourceClass::News,
        "media attention" => SourceClass::Media,
        _ => SourceClass::Other,
    }
}

/// Freshness targets from design/PacketWeather-v0.14/02-intelligence.md "Freshness and
/// completeness". Rows marked (derived) are not in that list and were chosen
/// here by analogy; they need review before activation.
pub fn class_staleness_limit(class: SourceClass) -> i64 {
    match class {
        SourceClass::Kev | SourceClass::Media | SourceClass::News => 2 * HOUR,
        SourceClass::CveRecords | SourceClass::Advisory | SourceClass::Other => 4 * HOUR,
        SourceClass::Epss | SourceClass::Enrichment => 48 * HOUR,
        SourceClass::Outage | SourceClass::ServiceStatus => 30 * MINUTE,
        SourceClass::Traffic => 60 * MINUTE,
    }
}

/// A source is stale when its newest `received_at` is older than this. Never
/// shorter than two registry poll intervals, so a slow-polled source is not
/// permanently stale.
pub fn staleness_limit(source: &Source) -> i64 {
    let class = class_staleness_limit(class_for_role(&source.role));
    class.max(2 * source.poll_minutes.cast_signed() * MINUTE)
}

/// How long after its last sighting an observation may still support a
/// published item. Current-state claims (incidents, outages) expire with the
/// source's staleness limit; dated facts live longer.
pub fn evidence_max_age(source: &Source, payload: &Payload) -> i64 {
    match payload {
        Payload::Outage(_) | Payload::Traffic(_) => staleness_limit(source),
        Payload::Kev(_) | Payload::Epss(_) | Payload::Advisory(_) | Payload::News(_) => 7 * DAY,
        Payload::Vulnerability(_) | Payload::Vendor(_) | Payload::Dependency(_) => 30 * DAY,
        Payload::Media(_) => 2 * DAY,
    }
}

// ---- scope mapping ---------------------------------------------------------

use Scope::{
    Consumer, CriticalInfrastructure, Developer, EmergingTechnology, Enterprise,
    InternetInfrastructure,
};

/// Status provider (registry source id) -> audiences its incidents concern.
/// A provider appears under `Consumer` only if the public uses it directly.
const STATUS_PROVIDER_SCOPES: &[(&str, &[Scope])] = &[
    // CDN / edge networks: carry other organisations' traffic.
    ("cloudflare_status", &[InternetInfrastructure, Enterprise]),
    ("fastly", &[InternetInfrastructure, Enterprise]),
    // Hyperscale clouds: hosting for businesses and for developer workloads.
    ("gcp", &[InternetInfrastructure, Enterprise, Developer]),
    ("aws", &[InternetInfrastructure, Enterprise, Developer]),
    ("azure", &[InternetInfrastructure, Enterprise, Developer]),
    // Source hosting and CI used by engineering teams.
    ("github_status", &[Developer, Enterprise]),
    // Package registry: build and install pipelines.
    ("npm", &[Developer]),
    // Work-tracking and collaboration suite.
    ("atlassian_status", &[Enterprise, Developer]),
    // Workforce identity provider.
    ("okta", &[Enterprise]),
    // Payments: businesses integrate it, shoppers meet it at checkout, so it
    // is the one consumer-facing provider in the current registry.
    ("stripe", &[Enterprise, Consumer]),
    // AI model provider (Claude apps and API), a station addition: the one
    // emerging-technology status page whose incidents state component
    // status (docs/08 "Unmonitored audiences"). Emerging technology only:
    // to enterprises and developers it is one vendor among many.
    ("anthropic_status", &[EmergingTechnology]),
];

/// Any other status provider: the baseline mapping.
const STATUS_DEFAULT_SCOPES: &[Scope] = &[InternetInfrastructure, Enterprise];

pub fn status_provider_scopes(source_id: &str) -> &'static [Scope] {
    STATUS_PROVIDER_SCOPES
        .iter()
        .find(|(id, _)| *id == source_id)
        .map_or(STATUS_DEFAULT_SCOPES, |(_, s)| *s)
}

/// Measured connectivity outage (entity type) -> audiences.
pub fn outage_scopes(entity_type: &str) -> &'static [Scope] {
    match entity_type {
        // Loss of connectivity for a whole geography reaches the public and
        // the businesses there as well as the network itself.
        "country" | "region" => &[InternetInfrastructure, Consumer, Enterprise],
        // One network (ASN): who depends on it is not known, so only the
        // network layer is asserted.
        _ => &[InternetInfrastructure],
    }
}

/// Whether a status provider's adapter states a phase and each affected
/// component's status, so its incidents can establish observed harm: only
/// such a provider belongs to an audience's required-source set (docs/08
/// "No new reports"). The status feeds (RSS, Atom) and Google Cloud state
/// no component status.
pub fn reports_component_status(adapter: &str) -> bool {
    adapter == "statuspage"
}

/// Vendor name (exact match after lower-casing and trimming) -> additional
/// audiences for a vulnerability. Every vulnerability is relevant to
/// `Enterprise`; this table only adds scopes. Unknown vendors add nothing.
const VENDOR_SCOPES: &[(Scope, &[&str])] = &[
    // Devices and software the public runs directly.
    (
        Consumer,
        &[
            "apple", "google", "mozilla", "samsung", "whatsapp", "android", "d-link", "tp-link",
            "netgear",
        ],
    ),
    // Build, source-control and delivery tooling.
    (
        Developer,
        &[
            "gitlab",
            "github",
            "jetbrains",
            "jenkins",
            "atlassian",
            "docker",
            "kubernetes",
            "npm",
            "sonatype",
            "jfrog",
        ],
    ),
    // Industrial control and operational technology vendors.
    (
        CriticalInfrastructure,
        &[
            "siemens",
            "schneider electric",
            "rockwell automation",
            "mitsubishi electric",
            "abb",
            "honeywell",
            "moxa",
            "advantech",
            "delta electronics",
            "omron",
        ],
    ),
    // Network edge, routing, VPN and DNS equipment.
    (
        InternetInfrastructure,
        &[
            "cisco",
            "juniper",
            "juniper networks",
            "fortinet",
            "palo alto networks",
            "f5",
            "citrix",
            "ivanti",
            "sonicwall",
            "mikrotik",
            "arista",
            "isc",
            "zyxel",
            "check point",
            "barracuda networks",
        ],
    ),
    // AI platforms and accelerators.
    (
        EmergingTechnology,
        &["openai", "anthropic", "nvidia", "hugging face", "langchain"],
    ),
];

pub fn vendor_scopes(vendor: &str) -> Vec<Scope> {
    let v = vendor.trim().to_lowercase();
    let mut out = vec![Enterprise];
    for (scope, vendors) in VENDOR_SCOPES {
        if vendors.contains(&v.as_str()) && !out.contains(scope) {
            out.push(*scope);
        }
    }
    out
}

/// Where CISA files its industrial control system advisories (ICSA) and
/// its medical device ones (ICSMA) on its site: CISA's own classification
/// of the advisory, published in the feed item's link.
const CISA_ICS_PATHS: [&str; 2] = [
    "https://www.cisa.gov/news-events/ics-advisories/",
    "https://www.cisa.gov/news-events/ics-medical-advisories/",
];

/// Advisory issuer (registry source id) and the advisory's link ->
/// audiences, for the research-advisory level of the threat outlook only.
pub fn advisory_scopes(source_id: &str, url: Option<&str>) -> &'static [Scope] {
    match source_id {
        // CISA's industrial control system advisories address the
        // operators of those systems (docs/08 "Unmonitored audiences").
        "cisa" if url.is_some_and(|u| CISA_ICS_PATHS.iter().any(|p| u.starts_with(p))) => {
            &[CriticalInfrastructure, Enterprise]
        }
        // Industrial product CERT.
        "siemens" => &[CriticalInfrastructure, Enterprise],
        // Desktop and server platform vendor.
        "msrc" => &[Enterprise, Consumer],
        // Server and developer distribution.
        "ubuntu" => &[Enterprise, Developer],
        // Package ecosystems.
        "github_advisories" | "osv" => &[Developer],
        // National CERTs and everything else: organisational defenders.
        _ => &[Enterprise],
    }
}

// ---- bulletins -------------------------------------------------------------

/// Official issuers whose advisories may become urgent bulletins, each with
/// the phrase the advisory title must contain (ASCII case-insensitive) and
/// the audience the issuer addresses. CISA Emergency Directives bind federal
/// civilian agencies' networks: organisational defenders.
pub const BULLETIN_ALLOW_LIST: &[(&str, &str, Scope)] =
    &[("cisa", "Emergency Directive", Enterprise)];

// ---- recommendations -------------------------------------------------------

/// Who a KEV due date binds: since 2026-06-10, CISA Binding Operational
/// Directive 26-04 makes the catalog's due dates (3 or 14 days after
/// `dateAdded`) mandatory for these agencies. The deadline aired is always
/// the catalog's own `dueDate`, never computed from that rule.
pub const KEV_DEADLINE_POPULATION: &str =
    "U.S. federal civilian executive branch agencies (CISA BOD 26-04)";

/// The station's on-screen sentence for a KEV due date: the requirement
/// for [`KEV_DEADLINE_POPULATION`], never an instruction to every viewer.
/// A date before `today` (UTC day number) is said as passed, never as a
/// deadline to meet or as "overdue".
pub fn kev_requirement_summary(due_date: Option<&str>, today: i64, issuer: &str) -> String {
    let Some((due, day)) = due_date.and_then(|d| Some((month_day(d, true)?, parse_date(d)?)))
    else {
        return format!("{issuer} requires U.S. federal agencies to apply the vendor fix.");
    };
    if day < today {
        format!("{issuer}'s federal deadline passed {due}.")
    } else {
        format!("{issuer} set {due} as the deadline for U.S. federal agencies.")
    }
}

/// Every other organization's record for a KEV entry: CISA "strongly
/// recommends all organizations" prioritise catalogued vulnerabilities
/// (KEV catalog page), so for them the due date is a recommendation, and
/// the record names the product it applies to.
pub fn kev_recommendation_population(product: &str) -> String {
    format!("Organizations using {product}")
}

pub fn kev_recommendation_summary(issuer: &str, product: &str) -> String {
    format!("{issuer} strongly recommends every organization using {product} apply the fix.")
}

/// CISA's catalog phrasings of a required action, by their opening words,
/// and the screen line each is shown as. The line restates the opening
/// verb and object; the conditions after it ("or discontinue use of the
/// product if mitigations are unavailable") are the issuer's whole action,
/// kept in `Recommendation::action`.
const KEV_ACTION_SCREEN: [(&str, &str); 7] = [
    (
        "apply mitigations per vendor instructions",
        "APPLY VENDOR MITIGATIONS",
    ),
    (
        "apply mitigations in accordance with vendor instructions",
        "APPLY VENDOR MITIGATIONS",
    ),
    (
        "apply updates per vendor instructions",
        "APPLY VENDOR UPDATES",
    ),
    (
        "apply updates in accordance with vendor instructions",
        "APPLY VENDOR UPDATES",
    ),
    (
        "apply patches per vendor instructions",
        "APPLY VENDOR PATCHES",
    ),
    (
        "apply remediations or mitigations per vendor instructions",
        "APPLY VENDOR REMEDIATIONS",
    ),
    (
        "the impacted product is end-of-life",
        "DISCONTINUE USE OF THE PRODUCT",
    ),
];

fn normalized(action: &str) -> String {
    action
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// The screen line of the opening of `words` (normalized).
fn opening(words: &str) -> Option<&'static str> {
    KEV_ACTION_SCREEN.iter().find_map(|(opening, screen)| {
        let rest = words.strip_prefix(opening)?;
        rest.chars()
            .next()
            .is_none_or(|c| !c.is_alphanumeric())
            .then_some(*screen)
    })
}

/// The one-line screen form of a KEV required action's opening alone
/// ("APPLY VENDOR MITIGATIONS"), for a page with one line to spare.
pub fn kev_action_opening(action: &str) -> Option<String> {
    opening(&normalized(action)).map(str::to_string)
}

/// The catalog's alternative to its action, wherever the action states it
/// ("... or discontinue use of the product if mitigations are
/// unavailable"), and its screen form, which follows the opening's.
const KEV_ACTION_ALTERNATIVE: (&str, &str) = (
    "or discontinue use of the product",
    "OR STOP USING THE PRODUCT",
);

/// The screen form of a KEV required action (`KEV_ACTION_SCREEN`), with
/// the catalog's "or discontinue use" alternative when the action states
/// it: at most two screen lines. `None` for a phrasing the table does not
/// hold, which is then not shown in short.
pub fn kev_action_screen(action: &str) -> Option<String> {
    let words = normalized(action);
    let screen = opening(&words)?;
    let (alternative, shown) = KEV_ACTION_ALTERNATIVE;
    Some(
        if words.contains(alternative) && !screen.starts_with("DISCONTINUE") {
            format!("{screen} {shown}")
        } else {
            screen.to_string()
        },
    )
}

/// The station's grade of a KEV due date from CISA's own timeline (docs/08
/// "Action urgency"): due within 3 days of listing is immediate, within 14
/// accelerated, later routine. `None` when either date is unreadable or the
/// due date precedes the listing.
pub fn kev_urgency(date_added: &str, due_date: Option<&str>) -> Option<Urgency> {
    let offset = parse_date(due_date?)? - parse_date(date_added)?;
    match offset {
        ..0 => None,
        0..=3 => Some(Urgency::Immediate),
        4..=14 => Some(Urgency::Accelerated),
        _ => Some(Urgency::Routine),
    }
}

/// "December 9" (or "Dec 9" when `short`) for a catalog `YYYY-MM-DD` date;
/// `None` for anything else.
pub fn month_day(date: &str, short: bool) -> Option<String> {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let (_, rest) = date.split_once('-')?;
    let (month, day) = rest.split_once('-')?;
    let month = MONTHS.get(month.parse::<usize>().ok()?.checked_sub(1)?)?;
    let month = if short { &month[..3] } else { month };
    Some(format!("{month} {}", day.parse::<u8>().ok()?))
}

#[cfg(test)]
mod tests {
    use super::{CriticalInfrastructure, advisory_scopes, kev_action_screen};

    #[test]
    fn a_cisa_ics_advisory_reaches_critical_infrastructure_and_an_alert_does_not() {
        // Live links of 10 December 2026.
        let ics = "https://www.cisa.gov/news-events/ics-advisories/icsa-26-344-04";
        let medical = "https://www.cisa.gov/news-events/ics-medical-advisories/icsma-26-344-01";
        let alert = "https://www.cisa.gov/news-events/alerts/2026/12/10/cisa-adds-four-known-exploited-vulnerabilities-catalog";
        for url in [ics, medical] {
            assert!(advisory_scopes("cisa", Some(url)).contains(&CriticalInfrastructure));
        }
        assert!(!advisory_scopes("cisa", Some(alert)).contains(&CriticalInfrastructure));
        assert!(!advisory_scopes("cisa", None).contains(&CriticalInfrastructure));
        // The path is CISA's, not another issuer's copy of it.
        assert!(!advisory_scopes("cert_eu", Some(ics)).contains(&CriticalInfrastructure));
    }

    #[test]
    fn a_catalog_action_is_shown_by_its_opening_words_or_not_at_all() {
        // The live Exchange Server entry of 10 December 2026.
        let live = "Apply mitigations in accordance with vendor instructions, ensuring \
                    compliance with CISA's BOD 26-04 guidance. Follow applicable BOD 26-04 \
                    guidance for cloud services or discontinue use of the product.";
        assert_eq!(
            kev_action_screen(live).as_deref(),
            Some("APPLY VENDOR MITIGATIONS OR STOP USING THE PRODUCT")
        );
        assert_eq!(
            kev_action_screen("Apply mitigations per vendor instructions.").as_deref(),
            Some("APPLY VENDOR MITIGATIONS"),
            "no alternative stated, none shown"
        );
        assert_eq!(
            kev_action_screen(
                "The impacted product is end-of-life and should be disconnected or discontinue use of the product."
            )
            .as_deref(),
            Some("DISCONTINUE USE OF THE PRODUCT")
        );
        assert_eq!(
            kev_action_screen("Apply  updates per vendor\ninstructions.").as_deref(),
            Some("APPLY VENDOR UPDATES")
        );
        assert_eq!(
            kev_action_screen("Apply updates per vendor instructionsets"),
            None
        );
        assert_eq!(
            kev_action_screen("Restrict network access to the service."),
            None
        );
    }
}
