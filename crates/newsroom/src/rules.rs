//! Every tunable of the deterministic ruleset, in one place: bounds, windows,
//! staleness limits, the scope mapping tables and the bulletin allow-list.
//! Changing anything here changes what airs; bump `RULESET_VERSION` with it.

use station_contracts::observation::Payload;
use station_contracts::publication::Scope;

use crate::config::Source;
use crate::timeutil::{DAY, HOUR, MINUTE};

pub const RULESET_VERSION: &str = "newsroom-rules-3";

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
/// exploitation, not current activity) for this many days.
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
/// A still-listed, unresolved incident whose provider has said nothing for
/// longer than this leaves current conditions and is recorded as a stale
/// open incident; until then its scopes stay unknown.
pub const STALE_OPEN_INCIDENT: i64 = 72 * HOUR;
/// Why a scope is held unknown by a quiet open incident, and why one older
/// than `STALE_OPEN_INCIDENT` left current conditions (publication ledger).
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

/// Every audience an outage source can speak to (used to decide which
/// sources must be fresh before a scope may say "no new reports").
pub const OUTAGE_SOURCE_SCOPES: &[Scope] = &[InternetInfrastructure, Consumer, Enterprise];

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

/// Advisory issuer (registry source id) -> audiences, for the
/// research-advisory level of the threat outlook only.
pub fn advisory_source_scopes(source_id: &str) -> &'static [Scope] {
    match source_id {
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

/// The station's on-screen sentence for a KEV required action. Every KEV
/// `requiredAction` asks for the vendor's updates or mitigations (or to stop
/// using the product); the issuer's whole text stays in the claim.
pub fn kev_action_summary(due_date: Option<&str>, issuer: &str) -> String {
    let by = due_date.and_then(|d| month_day(d, true));
    format!(
        "Apply the vendor fix or mitigations{}, per {issuer}.",
        by.map(|d| format!(" by {d}")).unwrap_or_default()
    )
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
