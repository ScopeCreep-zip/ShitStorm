//! Deterministic attribution resolver (design/PacketWeather-v0.14/02-intelligence.md "Resolver
//! contract", at the level the observation contract allows).
//!
//! 1. Reject evidence from unknown registry ids, superseded revisions,
//!    withdrawn or rejected records, knowledge from after the cutoff, stale
//!    evidence, and evidence that does not mention the claim's subject.
//! 2. Rank what remains by claim priority, then `selection_order` in
//!    `provenance-policy.json`: claim-specific authority, firsthand
//!    proximity, evidence time (newest first), evidence id.
//! 3. Collapse each `publisher_group` to its best entry: syndicated copies
//!    are one origin.
//! 4. Choose at most `max_display_credits` credits for display; every other
//!    eligible origin becomes an overflow credit for the source page and
//!    ledger, so no qualifying evidence is dropped. Names come only from the
//!    registry.

use std::collections::BTreeSet;

use station_contracts::locator::public_locator;
use station_contracts::observation::{Payload, RecordState};
use station_contracts::publication::Credit;

use crate::config::Config;
use crate::rules::{self, SourceClass};
use crate::store::StoredObservation;
use crate::timeutil::{DAY, parse_date, parse_rfc3339};
use crate::util::{normalize_cves, sanitize, sha256_hex};

/// The claim a piece of evidence supports; selects the authority list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Domain {
    KnownExploitation,
    AffectedVersions,
    Severity,
    Probability,
    ServiceImpact,
    Connectivity,
    MediaAttention,
    /// Attributed reporting or an issuer's own advisory: no authority order.
    Attributed,
}

impl Domain {
    pub fn policy_key(self) -> Option<&'static str> {
        match self {
            Domain::KnownExploitation => Some("known_exploitation"),
            Domain::AffectedVersions => Some("affected_versions"),
            Domain::Severity => Some("severity"),
            Domain::Probability => Some("probability"),
            Domain::ServiceImpact => Some("service_impact"),
            Domain::Connectivity => Some("connectivity"),
            Domain::MediaAttention => Some("media_attention"),
            Domain::Attributed => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejection {
    UnknownSource,
    Superseded,
    FutureKnowledge,
    Stale,
    /// The issuer withdrew the advisory or statement, or rejected the CVE
    /// record.
    Withdrawn,
    /// The evidence does not mention the claim's subject.
    OutOfScope,
}

impl Rejection {
    /// The reason as recorded in the publication ledger.
    pub fn code(self) -> &'static str {
        match self {
            Rejection::UnknownSource => "unknown_source",
            Rejection::Superseded => "superseded",
            Rejection::FutureKnowledge => "future_knowledge",
            Rejection::Stale => "outside_validity",
            Rejection::Withdrawn => "withdrawn",
            Rejection::OutOfScope => "outside_scope",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Candidate<'a> {
    /// Lower sorts first: which of the item's claims matters most.
    pub priority: u8,
    pub domain: Domain,
    pub obs: &'a StoredObservation,
}

#[derive(Debug, Clone, Default)]
pub struct Resolution {
    pub credits: Vec<Credit>,
    /// One credit per further eligible origin beyond the display limit.
    pub overflow: Vec<Credit>,
    /// Distinct publisher groups among eligible evidence: the independent
    /// corroboration count (02 "Resolver contract", step 4).
    pub origins: usize,
    /// The best-ranked evidence comes from a source the policy lists as an
    /// authority for its claim domain.
    pub authoritative: bool,
    /// Store ids of every eligible observation (the full lineage).
    pub eligible: Vec<i64>,
    pub rejected: Vec<(String, Rejection)>,
}

/// Publication or measurement time of an observation; never ingestion time.
/// Day-precision facts map to 00:00 UTC of that day.
pub fn evidence_time(o: &StoredObservation) -> Option<i64> {
    let p = |s: &Option<String>| s.as_deref().and_then(parse_rfc3339);
    let envelope = || {
        p(&o.obs.published_at)
            .or_else(|| p(&o.obs.observed_at))
            .or_else(|| p(&o.obs.event_at))
            .or_else(|| {
                o.obs
                    .effective_date
                    .as_deref()
                    .and_then(parse_date)
                    .map(|d| d * DAY)
            })
    };
    match &o.obs.payload {
        Payload::ServiceStatus(s) => p(&s.updated_at)
            .or_else(|| p(&s.resolved_at))
            .or_else(|| p(&s.started_at))
            .or_else(envelope),
        Payload::Outage(x) => p(&o.obs.observed_at)
            .or_else(|| p(&x.ended_at))
            .or_else(|| p(&x.started_at))
            .or_else(envelope),
        Payload::Media(m) => parse_rfc3339(&m.interval_end),
        // A feed entry with only an update time is dated by it.
        Payload::News(n) => envelope().or_else(|| p(&n.updated_at)),
        Payload::Advisory(a) => envelope().or_else(|| p(&a.updated_at)),
        // The catalog and score dates are the facts' own day-precision times.
        Payload::Kev(k) => envelope().or_else(|| parse_date(&k.date_added).map(|d| d * DAY)),
        Payload::Epss(e) => envelope().or_else(|| parse_date(&e.score_date).map(|d| d * DAY)),
        _ => envelope(),
    }
}

/// The issuer has withdrawn the record (or the CVE Program rejected it).
pub fn withdrawn(payload: &Payload) -> bool {
    match payload {
        Payload::Advisory(a) => a.withdrawn,
        Payload::Vendor(v) => v.withdrawn,
        Payload::Vulnerability(v) => v.state == RecordState::Rejected,
        _ => false,
    }
}

/// The CVE ids an observation speaks about.
pub fn subjects(payload: &Payload) -> Vec<String> {
    match payload {
        Payload::Kev(k) => normalize_cves(std::slice::from_ref(&k.cve_id)),
        Payload::Epss(e) => normalize_cves(std::slice::from_ref(&e.cve_id)),
        Payload::Vulnerability(v) => normalize_cves(std::slice::from_ref(&v.cve_id)),
        Payload::Vendor(v) => normalize_cves(&v.cve_ids),
        Payload::Advisory(a) => normalize_cves(&a.cve_ids),
        Payload::News(n) => normalize_cves(&n.cve_ids),
        _ => Vec::new(),
    }
}

/// Firsthand proximity, closest first: the party speaking about its own
/// catalog, model, service, product or measurement (0); an aggregator
/// restating others' advisories (1); reporting about them (2).
pub fn proximity_rank(cfg: &Config, source_id: &str) -> u8 {
    match cfg
        .source(source_id)
        .map(|s| rules::class_for_role(&s.role))
    {
        Some(SourceClass::Enrichment) => 1,
        Some(SourceClass::News) | None => 2,
        Some(_) => 0,
    }
}

/// Step 1 of the contract for a single observation.
pub fn check(cfg: &Config, o: &StoredObservation, as_of: i64) -> Result<(), Rejection> {
    let Some(source) = cfg.source(&o.obs.source_id) else {
        return Err(Rejection::UnknownSource);
    };
    if o.superseded {
        return Err(Rejection::Superseded);
    }
    if o.first_received > as_of {
        return Err(Rejection::FutureKnowledge);
    }
    if as_of - o.last_received > rules::evidence_max_age(source, &o.obs.payload) {
        return Err(Rejection::Stale);
    }
    if withdrawn(&o.obs.payload) {
        return Err(Rejection::Withdrawn);
    }
    Ok(())
}

/// `<source>@<time>`, plus a short digest of the advisory id or locator when
/// the credit carries one, so two advisories from one issuer at one instant
/// stay two credits.
pub fn credit_id(
    source_id: &str,
    evidence_unix: Option<i64>,
    advisory_id: Option<&str>,
    public_url: Option<&str>,
) -> String {
    let base = match evidence_unix {
        Some(t) => format!("{source_id}@{t}"),
        None => format!("{source_id}@undated"),
    };
    match (advisory_id, public_url) {
        (None, None) => base,
        (a, u) => {
            let key = format!("{}\u{1f}{}", a.unwrap_or(""), u.unwrap_or(""));
            format!("{base}~{}", &sha256_hex(key.as_bytes())[..8])
        }
    }
}

/// The issuer's identifier and public page for an observation, when it has
/// them: advisory and vendor ids, CVE record ids, feed links (https only).
fn locators(payload: &Payload) -> (Option<String>, Option<String>) {
    let id = |s: &str| Some(sanitize(s, rules::MAX_TEXT_CHARS)).filter(|s| !s.is_empty());
    match payload {
        Payload::Advisory(a) => (
            id(&a.advisory_id),
            a.url.as_deref().and_then(public_locator),
        ),
        Payload::Vendor(v) => (id(&v.advisory_id), None),
        Payload::Vulnerability(v) => (id(&v.cve_id.to_uppercase()), None),
        Payload::News(n) => (None, n.url.as_deref().and_then(public_locator)),
        _ => (None, None),
    }
}

/// The credit for one piece of evidence. Every current view is published at
/// `as_of` from evidence known by then, so no credit is retrospective
/// (docs/08 "Newsroom notes").
pub fn credit_for_observation(cfg: &Config, o: &StoredObservation) -> Option<Credit> {
    let (advisory_id, public_url) = locators(&o.obs.payload);
    let mut credit = credit_for_source(cfg, &o.obs.source_id, evidence_time(o))?;
    credit.id = credit_id(
        &credit.source_id,
        credit.evidence_unix,
        advisory_id.as_deref(),
        public_url.as_deref(),
    );
    credit.advisory_id = advisory_id;
    credit.public_url = public_url;
    Some(credit)
}

/// A credit for a registered source; `None` for an unknown id.
pub fn credit_for_source(
    cfg: &Config,
    source_id: &str,
    evidence_unix: Option<i64>,
) -> Option<Credit> {
    let s = cfg.source(source_id)?;
    Some(Credit {
        id: credit_id(source_id, evidence_unix, None, None),
        source_id: source_id.to_string(),
        display_name: s.attribution.display_name.clone(),
        spoken_name: s.attribution.spoken_name.clone(),
        evidence_unix,
        advisory_id: None,
        public_url: None,
        retrospective: false,
    })
}

/// Priority, authority rank, proximity, newest evidence first, evidence id.
type RankKey = (u8, usize, u8, std::cmp::Reverse<i64>, String);

pub fn resolve(cfg: &Config, candidates: &[Candidate<'_>], as_of: i64, max: usize) -> Resolution {
    resolve_for(cfg, candidates, None, as_of, max)
}

/// [`resolve`] for a claim about `subject` (a CVE id): evidence that does
/// not mention it is rejected as out of scope.
pub fn resolve_for(
    cfg: &Config,
    candidates: &[Candidate<'_>],
    subject: Option<&str>,
    as_of: i64,
    max: usize,
) -> Resolution {
    let mut res = Resolution::default();
    // (priority, authority rank, newest first, evidence id) -> candidate
    let mut ranked: Vec<(RankKey, &StoredObservation, usize)> = Vec::new();
    let mut seen = BTreeSet::new();
    for c in candidates {
        if !seen.insert((c.obs.id, c.domain)) {
            continue;
        }
        let scoped = |o: &StoredObservation| {
            subject.is_none_or(|s| subjects(&o.obs.payload).iter().any(|x| x == s))
        };
        if let Err(r) = check(cfg, c.obs, as_of).and_then(|()| {
            if scoped(c.obs) {
                Ok(())
            } else {
                Err(Rejection::OutOfScope)
            }
        }) {
            res.rejected.push((c.obs.evidence_id(), r));
            continue;
        }
        let rank = c
            .domain
            .policy_key()
            .map_or(usize::MAX, |k| cfg.authority_rank(k, &c.obs.obs.source_id));
        let time = evidence_time(c.obs).unwrap_or(i64::MIN);
        ranked.push((
            (
                c.priority,
                rank,
                proximity_rank(cfg, &c.obs.obs.source_id),
                std::cmp::Reverse(time),
                c.obs.evidence_id(),
            ),
            c.obs,
            rank,
        ));
    }
    ranked.sort_by(|a, b| a.0.cmp(&b.0));
    let mut groups = BTreeSet::new();
    let mut eligible = BTreeSet::new();
    let limit = max.min(cfg.provenance.max_display_credits);
    res.authoritative = ranked
        .first()
        .is_some_and(|(_, _, rank)| *rank != usize::MAX);
    for (_, o, _) in &ranked {
        eligible.insert(o.id);
        let Some(source) = cfg.source(&o.obs.source_id) else {
            continue;
        };
        // One credit per origin family: a syndicated copy adds no origin.
        if !groups.insert(source.attribution.publisher_group.clone()) {
            continue;
        }
        if let Some(credit) = credit_for_observation(cfg, o) {
            if res.credits.len() < limit {
                res.credits.push(credit);
            } else {
                res.overflow.push(credit);
            }
        }
    }
    res.origins = groups.len();
    res.eligible = eligible.into_iter().collect();
    res
}
