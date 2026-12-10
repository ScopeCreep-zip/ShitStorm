//! Derivation: a pure function from stored observations, the record of what
//! earlier publications said, and an explicit `as_of` to the publication
//! views. No clock, no I/O, no randomness; iteration is over sorted data.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use station_contracts::observation::{IncidentState, Payload};
use station_contracts::publication::{
    BulletinItem, ConsumerAdvisory, Credit, Freshness, KevDay, KevTrend, MediaItem, OutageItem,
    Scope, SourceHealth, Views,
};

pub use crate::assess::{gate_current, gate_outlook};
use crate::claims::{ClaimDraft, ClaimRecord, claims};
use crate::config::Config;
use crate::lineage::{Lineage, LineageBook};
use crate::relevance;
use crate::resolver::{self, Candidate, Domain, Rejection, credit_for_source};
use crate::rules::{self, SourceClass};
use crate::store::{LedgerItem, Prior, SourceChecks, StoredCorrection, StoredObservation};
use crate::timeutil::{DAY, day_of, format_day, parse_date, parse_rfc3339};
use crate::util::{normalize_title, sanitize};

/// The observations known at `as_of`, in a canonical order, with superseded
/// revisions marked.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub as_of: i64,
    pub observations: Vec<StoredObservation>,
    /// Per source, the latest provider contact from receipt records.
    pub checks: BTreeMap<String, SourceChecks>,
}

impl Snapshot {
    /// Rows received after `as_of` are dropped. Within one (source, record)
    /// the revision sighted most recently is current (ties: greater digest);
    /// every other revision is superseded.
    pub fn new(mut rows: Vec<StoredObservation>, as_of: i64) -> Self {
        rows.retain(|o| o.first_received <= as_of);
        for o in &mut rows {
            o.last_received = o.last_received.min(as_of);
            o.superseded = false;
        }
        rows.sort_by(|a, b| {
            (&a.obs.source_id, &a.obs.record_id, &a.obs.digest).cmp(&(
                &b.obs.source_id,
                &b.obs.record_id,
                &b.obs.digest,
            ))
        });
        let mut i = 0;
        while i < rows.len() {
            let mut j = i + 1;
            while j < rows.len()
                && rows[j].obs.source_id == rows[i].obs.source_id
                && rows[j].obs.record_id == rows[i].obs.record_id
            {
                j += 1;
            }
            // Sorted by digest, so the last maximum wins ties on time.
            let mut winner = i;
            for k in i..j {
                if rows[k].last_received >= rows[winner].last_received {
                    winner = k;
                }
            }
            for (k, row) in rows.iter_mut().enumerate().take(j).skip(i) {
                row.superseded = k != winner;
            }
            i = j;
        }
        Snapshot {
            as_of,
            observations: rows,
            checks: BTreeMap::new(),
        }
    }

    /// Attach receipt-record checks; anything after `as_of` is dropped.
    #[must_use]
    pub fn with_checks(mut self, checks: BTreeMap<String, SourceChecks>) -> Self {
        let as_of = self.as_of;
        let known = |t: Option<i64>| t.filter(|t| *t <= as_of);
        self.checks = checks
            .into_iter()
            .map(|(id, c)| {
                let c = SourceChecks {
                    last_checked: known(c.last_checked),
                    last_fetched: known(c.last_fetched),
                };
                (id, c)
            })
            .filter(|(_, c)| c.last_checked.is_some())
            .collect();
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Derived {
    pub views: Views,
    pub credits: Vec<Credit>,
    /// Store ids of every observation the views rest on.
    pub evidence: BTreeSet<i64>,
    /// Ledger rows to upsert when this derivation is published.
    pub ledger: Vec<LedgerItem>,
    /// Corrections first issued by this derivation.
    pub new_corrections: Vec<StoredCorrection>,
    /// Evidence the resolver rejected, with the reason code.
    pub rejected: BTreeSet<(String, String)>,
    /// One claim per published item and per contested field, for the claim
    /// store and the public ledger.
    pub claims: Vec<ClaimRecord>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct SourceState {
    pub class: SourceClass,
    pub freshness: Freshness,
    /// Newest evidence received or body accepted from the source. A 304 or
    /// unchanged body does not move it.
    pub last_fetched: Option<i64>,
    /// The source's last answer, a 304 or unchanged body included.
    pub last_contact: Option<i64>,
}

pub(crate) struct KevState<'a> {
    pub source_id: Option<String>,
    /// CVE -> catalog entry, for entries in the latest complete snapshot.
    pub members: BTreeMap<String, &'a StoredObservation>,
    pub complete: bool,
    pub fresh: bool,
    /// The catalog was fetched, or confirmed unchanged, within its
    /// evidence-rules window (`kev` `fresh_hours`): what KEV hazards and
    /// KEV guidance stand on (docs/08 "KEV hazard window").
    pub snapshot_valid: bool,
    pub snapshot_unix: Option<i64>,
}

pub(crate) struct Story<'a> {
    pub representative: &'a StoredObservation,
    pub all: Vec<&'a StoredObservation>,
    pub time: i64,
}

/// What an outage record's region id names: an autonomous system, or a
/// country when the provider calls the outage nationwide, else a region of
/// it. A connectivity-impact source (IODA) reports per entity, and its
/// adapter asks for country entities only, so its alpha-2 code is the
/// country itself.
fn entity_type(code: &str, observed_impact: Option<&str>, per_country: bool) -> &'static str {
    let asn = code
        .strip_prefix("AS")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    let alpha2 = code.len() == 2 && code.bytes().all(|b| b.is_ascii_uppercase());
    match (asn, observed_impact) {
        (true, _) => "network",
        (false, Some("nationwide")) => "country",
        (false, _) if per_country && alpha2 => "country",
        (false, _) => "region",
    }
}

pub(crate) fn ts(s: Option<&str>) -> Option<i64> {
    s.and_then(parse_rfc3339)
}

pub(crate) struct Deriver<'a> {
    pub cfg: &'a Config,
    pub as_of: i64,
    /// Every observation known at `as_of`, superseded revisions included.
    pub all: &'a [StoredObservation],
    /// Observations that pass the resolver's eligibility step.
    pub live: Vec<&'a StoredObservation>,
    pub states: BTreeMap<String, SourceState>,
    pub book: BTreeMap<String, Credit>,
    pub evidence: BTreeSet<i64>,
    pub rejected: BTreeSet<(String, String)>,
    pub lineage: LineageBook,
    /// Station-written claims (briefs, consumer advisory pages) whose ids
    /// view items are given once the claims are built.
    pub drafts: Vec<ClaimDraft>,
}

impl<'a> Deriver<'a> {
    fn new(cfg: &'a Config, snap: &'a Snapshot) -> Self {
        let as_of = snap.as_of;
        let mut newest: BTreeMap<&str, i64> = BTreeMap::new();
        for o in &snap.observations {
            let e = newest
                .entry(o.obs.source_id.as_str())
                .or_insert(o.last_received);
            *e = (*e).max(o.last_received);
        }
        let mut states = BTreeMap::new();
        for (id, source) in &cfg.sources {
            let checks = snap.checks.get(id).copied().unwrap_or_default();
            let received = newest.get(id.as_str()).copied();
            let last_fetched = received.max(checks.last_fetched);
            // A 304 or unchanged body shows the provider answered: it keeps
            // monitoring fresh, never evidence valid (02 "Polling").
            let last_contact = last_fetched.max(checks.last_checked);
            // Enabled: switched on in the registry, or already delivering.
            if !source.live_enabled && last_contact.is_none() {
                continue;
            }
            let freshness = match last_contact {
                None => Freshness::Unavailable,
                Some(t) if as_of - t <= rules::staleness_limit(source) => Freshness::Current,
                Some(_) => Freshness::Stale,
            };
            states.insert(
                id.clone(),
                SourceState {
                    class: rules::class_for_role(&source.role),
                    freshness,
                    last_fetched,
                    last_contact,
                },
            );
        }
        let mut live = Vec::new();
        let mut rejected = BTreeSet::new();
        for o in &snap.observations {
            // Headlines without a security signal stay discovery-only.
            if let Payload::News(n) = &o.obs.payload
                && cfg
                    .relevance
                    .admit(&o.obs.source_id, &n.title, &n.cves)
                    .is_none()
            {
                rejected.insert((o.evidence_id(), relevance::NOT_RELEVANT.to_string()));
                continue;
            }
            match resolver::check(cfg, o, as_of) {
                Ok(()) => live.push(o),
                // Superseded revisions are history, not rejected evidence.
                Err(Rejection::Superseded) => {}
                Err(r) => {
                    rejected.insert((o.evidence_id(), r.code().to_string()));
                }
            }
        }
        Deriver {
            cfg,
            as_of,
            all: &snap.observations,
            live,
            states,
            book: BTreeMap::new(),
            evidence: BTreeSet::new(),
            rejected,
            lineage: LineageBook::new(),
            drafts: Vec::new(),
        }
    }

    pub(crate) fn fresh(&self, source_id: &str) -> bool {
        self.states
            .get(source_id)
            .is_some_and(|s| s.freshness == Freshness::Current)
    }

    /// When the item was published, else when the feed says it was updated,
    /// falling back to when we first held it.
    pub(crate) fn item_time(o: &StoredObservation) -> i64 {
        Self::dated_time(o).unwrap_or(o.first_received)
    }

    /// The provider's own publication time, else its update time (the
    /// envelope's `observed_at`); `None` when the provider states neither.
    /// An undated advisory or headline is never current: its receipt time
    /// says nothing about its age.
    pub(crate) fn dated_time(o: &StoredObservation) -> Option<i64> {
        ts(o.obs.published_at.as_deref()).or_else(|| ts(o.obs.observed_at.as_deref()))
    }

    // ---- KEV ---------------------------------------------------------------

    fn kev_state(&self) -> KevState<'a> {
        let mut by_source: BTreeMap<&str, Vec<&'a StoredObservation>> = BTreeMap::new();
        for &o in &self.live {
            if matches!(o.obs.payload, Payload::Kev(_)) {
                by_source
                    .entry(o.obs.source_id.as_str())
                    .or_default()
                    .push(o);
            }
        }
        // One catalog: the best-ranked source that delivers KEV entries.
        let primary = by_source
            .keys()
            .min_by_key(|id| (self.cfg.authority_rank("known_exploitation", id), **id))
            .copied();
        let Some(primary) = primary else {
            return KevState {
                source_id: None,
                members: BTreeMap::new(),
                complete: false,
                fresh: false,
                snapshot_valid: false,
                snapshot_unix: None,
            };
        };
        let held = &by_source[primary];
        let newest = held.iter().map(|o| o.last_received).max().unwrap_or(0);
        let batch: Vec<_> = held
            .iter()
            .copied()
            .filter(|o| o.last_received == newest)
            .collect();
        let (num, den) = rules::KEV_COMPLETE_SNAPSHOT_FRACTION;
        let complete = batch.len() * den >= held.len() * num;
        let chosen = if complete { &batch } else { held };
        let mut members = BTreeMap::new();
        for &o in chosen {
            if let Payload::Kev(k) = &o.obs.payload {
                members.insert(k.cve.to_uppercase(), o);
            }
        }
        KevState {
            source_id: Some(primary.to_string()),
            members,
            complete,
            fresh: self.fresh(primary),
            snapshot_valid: self
                .states
                .get(primary)
                .and_then(|s| s.last_contact)
                .is_some_and(|t| self.as_of - t < self.cfg.evidence.fresh_for("kev")),
            snapshot_unix: Some(newest),
        }
    }

    fn kev_trend(&mut self, kev: &KevState<'a>) -> Option<KevTrend> {
        let source_id = kev.source_id.as_deref()?;
        if !kev.fresh || !kev.complete || kev.members.is_empty() {
            return None;
        }
        let today = day_of(self.as_of);
        let first = today - rules::KEV_TREND_DAYS;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "The KEV trend has a fixed window of 14 days"
        )]
        let mut counts = [0u32; rules::KEV_TREND_DAYS as usize];
        let mut counted = BTreeSet::new();
        for o in kev.members.values() {
            if let Payload::Kev(k) = &o.obs.payload
                && let Some(d) = parse_date(&k.date_added)
                && d >= first
                && d < today
            {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "The date is inside the 14-day trend window, so the offset is in 0 through 13"
                )]
                let index = (d - first) as usize;
                counts[index] += 1;
                self.evidence.insert(o.id);
                counted.insert(o.public_evidence_id());
            }
        }
        // The catalog as retrieved is the measurement; credit its issuer.
        let credit = credit_for_source(self.cfg, source_id, kev.snapshot_unix)?;
        let credit_evidence = counted
            .first()
            .map_or_default(|e: &String| BTreeMap::from([(credit.id.clone(), e.clone())]));
        let credit_ids = self.keep(vec![credit]);
        // The additions counted are the evidence; a window without
        // additions rests on the catalog retrieval alone (the credit).
        self.lineage.insert(
            "kev_trend".into(),
            Lineage {
                evidence_ids: counted,
                evidence_unix: kev.snapshot_unix,
                expires_unix: None,
                origins: 1,
                authoritative: self.cfg.authority_rank("known_exploitation", source_id)
                    != usize::MAX,
                credit_evidence,
            },
        );
        let half = counts.len() / 2;
        // A day's count is complete once a complete catalog was retrieved
        // after the day ended.
        let snapshot = kev.snapshot_unix.unwrap_or(i64::MIN);
        Some(KevTrend {
            days: (first..today)
                .zip(counts)
                .map(|(day, additions)| KevDay {
                    date: format_day(day),
                    additions,
                    complete: snapshot >= (day + 1) * DAY,
                })
                .collect(),
            previous_7_days: counts[..half].iter().sum(),
            last_7_days: counts[half..].iter().sum(),
            catalog_total: u32::try_from(kev.members.len()).unwrap_or(u32::MAX),
            credit_ids,
        })
    }

    // ---- advisories, news, bulletins ----------------------------------------

    /// Current stories, newest first, de-duplicated by (publisher group,
    /// native id) and then by normalized title. `lifetime` is per source.
    pub(crate) fn stories(&self, news: bool, lifetime: impl Fn(&str) -> i64) -> Vec<Story<'a>> {
        let mut rows: Vec<(Reverse<i64>, String, &'a StoredObservation, String, String)> =
            Vec::new();
        for &o in &self.live {
            let (native, title) = match (&o.obs.payload, news) {
                (Payload::News(n), true) => (&n.native_id, &n.title),
                (Payload::Advisory(a), false) => (&a.advisory_id, &a.title),
                _ => continue,
            };
            let Some(source) = self.cfg.source(&o.obs.source_id) else {
                continue;
            };
            let Some(time) = Self::dated_time(o) else {
                continue;
            };
            if time > self.as_of + rules::CLOCK_SKEW
                || self.as_of - time >= lifetime(&o.obs.source_id)
            {
                continue;
            }
            if sanitize(title, rules::MAX_TEXT_CHARS).is_empty() {
                continue;
            }
            rows.push((
                Reverse(time),
                o.evidence_id(),
                o,
                format!("{}\u{1f}{}", source.attribution.publisher_group, native),
                normalize_title(title),
            ));
        }
        rows.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
        let mut stories: Vec<Story<'a>> = Vec::new();
        let mut by_id: BTreeMap<String, usize> = BTreeMap::new();
        let mut by_title: BTreeMap<String, usize> = BTreeMap::new();
        for (Reverse(time), _, o, id_key, title_key) in rows {
            let found = by_id
                .get(&id_key)
                .or_else(|| by_title.get(&title_key).filter(|_| !title_key.is_empty()))
                .copied();
            let index = if let Some(i) = found {
                stories[i].all.push(o);
                i
            } else {
                stories.push(Story {
                    representative: o,
                    all: vec![o],
                    time,
                });
                stories.len() - 1
            };
            by_id.entry(id_key).or_insert(index);
            if !title_key.is_empty() {
                by_title.entry(title_key).or_insert(index);
            }
        }
        stories
    }

    pub(crate) fn story_credit(
        &mut self,
        key: &str,
        story: &Story<'a>,
    ) -> Option<crate::lineage::Credited> {
        let candidates: Vec<_> = story
            .all
            .iter()
            .map(|&o| Candidate {
                priority: 0,
                domain: Domain::Attributed,
                obs: o,
            })
            .collect();
        self.credit(key, &candidates, usize::MAX)
    }

    /// Allow-listed official bulletins, each with the scope its issuer
    /// addresses; they are also the outlook's official scoped evidence.
    fn bulletins(
        &mut self,
    ) -> (
        Vec<BulletinItem>,
        Vec<(Vec<Scope>, String, &'a StoredObservation)>,
    ) {
        let mut out = Vec::new();
        let mut evidence = Vec::new();
        for story in self.stories(false, |_| rules::BULLETIN_LIFETIME) {
            if out.len() == rules::MAX_BULLETINS {
                break;
            }
            let o = story.representative;
            let Payload::Advisory(a) = &o.obs.payload else {
                continue;
            };
            let title = a.title.to_lowercase();
            let Some(&(_, _, scope)) =
                rules::BULLETIN_ALLOW_LIST
                    .iter()
                    .find(|(issuer, phrase, _)| {
                        *issuer == o.obs.source_id && title.contains(&phrase.to_lowercase())
                    })
            else {
                continue;
            };
            let Some(source) = self.cfg.source(&o.obs.source_id) else {
                continue;
            };
            let issuer = source.attribution.display_name.clone();
            // Only the allow-listed issuer's own copy is credited.
            let candidates = [Candidate {
                priority: 0,
                domain: Domain::Attributed,
                obs: o,
            }];
            let bulletin_id = sanitize(&a.advisory_id, rules::MAX_TEXT_CHARS);
            let Some(credited) = self.credit(&format!("bulletin:{bulletin_id}"), &candidates, 1)
            else {
                continue;
            };
            let credit_ids = credited.ids;
            evidence.push((vec![scope], format!("bulletin\u{1f}{bulletin_id}"), o));
            out.push(BulletinItem {
                bulletin_id,
                headline: sanitize(&a.title, rules::MAX_TEXT_CHARS),
                action: None,
                expires_unix: story.time + rules::BULLETIN_LIFETIME,
                credit_ids,
                scope: Some(scope),
                issued_unix: ts(o.obs.published_at.as_deref()),
                issuer: Some(issuer),
            });
        }
        (out, evidence)
    }

    // ---- outages, media --------------------------------------------------------

    fn outage_items(&mut self) -> Vec<(OutageItem, &'a StoredObservation)> {
        let mut out: Vec<(OutageItem, &'a StoredObservation)> = Vec::new();
        let live = self.live.clone();
        for o in live {
            let Payload::Outage(x) = &o.obs.payload else {
                continue;
            };
            // Status-page incidents are the incident view's.
            let Some(source) = self.cfg.source(&o.obs.source_id) else {
                continue;
            };
            let class = rules::class_for_role(&source.role);
            if class == rules::SourceClass::ServiceStatus {
                continue;
            }
            let Some(code) = x.region_ids.first() else {
                continue;
            };
            let started = ts(o.obs.event_at.as_deref());
            let ended = (x.state == IncidentState::Resolved)
                .then(|| ts(Some(x.update_at.as_str())))
                .flatten();
            if started.is_some_and(|s| s > self.as_of + rules::CLOCK_SKEW) {
                continue;
            }
            // An end time in the future is a forecast, not an observation.
            let ended = ended.filter(|e| *e <= self.as_of);
            if ended.is_some_and(|e| self.as_of - e > rules::ENDED_OUTAGE_WINDOW) {
                continue;
            }
            let ongoing = ended.is_none() && self.fresh(&o.obs.source_id);
            if ended.is_none() && !ongoing {
                continue;
            }
            // Connectivity measurement (IODA) is a measured signal, not a
            // reported outage: shown, never an audience's evidence.
            let measured = class == rules::SourceClass::Outage;
            let candidates = [Candidate {
                priority: 0,
                domain: Domain::Connectivity,
                obs: o,
            }];
            let text = |s: &str| sanitize(s, rules::MAX_TEXT_CHARS);
            let key = format!("outage:{}", text(&x.incident_id));
            let Some(credited) = self.credit(&key, &candidates, usize::MAX) else {
                continue;
            };
            out.push((
                OutageItem {
                    event_id: text(&x.incident_id),
                    entity_type: entity_type(code, x.observed_impact.as_deref(), measured).into(),
                    entity_code: text(code),
                    entity_name: text(&x.title),
                    // A measured source's figures (IODA's unbounded scores,
                    // its datasource medians and window) are telemetry, not
                    // a scope a viewer can read: left out, never aired
                    // (docs/08 "Corrections cover aired claims").
                    scope: x
                        .observed_impact
                        .as_deref()
                        .filter(|_| !measured)
                        .map(text)
                        .filter(|s| !s.is_empty()),
                    cause: x.cause.as_deref().map(text).filter(|s| !s.is_empty()),
                    ongoing,
                    started_unix: started,
                    ended_unix: ended,
                    credit_ids: credited.ids,
                    overflow_credit_ids: credited.overflow,
                    coverage: None,
                    units: None,
                    measured_by: measured.then(|| source.attribution.display_name.clone()),
                },
                o,
            ));
        }
        out.sort_by(|a, b| {
            (
                !a.0.ongoing,
                Reverse(a.0.started_unix),
                &a.0.event_id,
                a.1.evidence_id(),
            )
                .cmp(&(
                    !b.0.ongoing,
                    Reverse(b.0.started_unix),
                    &b.0.event_id,
                    b.1.evidence_id(),
                ))
        });
        out
    }

    fn media(&mut self) -> Vec<MediaItem> {
        // (source, query) -> interval start -> bin; one bin per interval.
        let mut bins: BTreeMap<(String, String), BTreeMap<i64, &'a StoredObservation>> =
            BTreeMap::new();
        for &o in &self.live {
            let Payload::Media(m) = &o.obs.payload else {
                continue;
            };
            // A partial window from a stale source is not a comparable sum.
            if !self.fresh(&o.obs.source_id) {
                continue;
            }
            let (Some(start), Some(end)) = (parse_rfc3339(&m.start), parse_rfc3339(&m.end)) else {
                continue;
            };
            if end > self.as_of || end <= self.as_of - rules::MEDIA_WINDOW {
                continue;
            }
            let slot = bins
                .entry((o.obs.source_id.clone(), m.query_id.clone()))
                .or_default()
                .entry(start)
                .or_insert(o);
            if (o.last_received, &o.obs.digest) > (slot.last_received, &slot.obs.digest) {
                *slot = o;
            }
        }
        let mut out = Vec::new();
        for ((source, query), by_start) in bins {
            if out.len() == rules::MAX_MEDIA {
                break;
            }
            let (mut matched, mut total, mut first, mut last) = (0u64, 0u64, i64::MAX, i64::MIN);
            let mut candidates = Vec::new();
            for (start, o) in &by_start {
                let Payload::Media(m) = &o.obs.payload else {
                    continue;
                };
                matched = matched.saturating_add(m.matched);
                total = total.saturating_add(m.total);
                first = first.min(*start);
                last = last.max(parse_rfc3339(&m.end).unwrap_or(*start));
                candidates.push(Candidate {
                    priority: 0,
                    domain: Domain::MediaAttention,
                    obs: o,
                });
            }
            // No denominator, no ratio: abstain.
            if total == 0 {
                continue;
            }
            let Some(topic) = crate::media_topic::media_topic(&source) else {
                continue;
            };
            let query_id = sanitize(&query, rules::MAX_TEXT_CHARS);
            let Some(credited) = self.credit(&format!("media:{query_id}"), &candidates, 1) else {
                continue;
            };
            let credit_ids = credited.ids;
            out.push(MediaItem {
                query_id,
                label: topic.to_string(),
                matched,
                total,
                window_start_unix: first,
                window_end_unix: last,
                credit_ids,
            });
        }
        out
    }

    // ---- source health -------------------------------------------------------

    /// Every registry source with an explicit state: a source that is not
    /// enabled and has never delivered is `disabled`, not left out.
    fn source_health(&self) -> Vec<SourceHealth> {
        self.cfg
            .sources
            .iter()
            .map(|(id, source)| {
                let state = self.states.get(id);
                SourceHealth {
                    source_id: id.clone(),
                    display_name: source.attribution.display_name.clone(),
                    freshness: state.map_or(Freshness::Disabled, |s| s.freshness),
                    last_success_unix: state.and_then(|s| s.last_fetched),
                }
            })
            .collect()
    }
}

pub(crate) fn kev_ledger_item(cve: &str, source_id: &str, date_added: &str) -> LedgerItem {
    LedgerItem {
        key: format!("kev:{cve}"),
        kind: "kev".into(),
        source_id: source_id.into(),
        label: cve.into(),
        facts: date_added.into(),
        active: true,
        last_revision: None,
        last_publication_id: None,
    }
}

/// Derive every view. Same `cfg`, `snapshot` and `prior` always give the same
/// result.
pub fn derive(cfg: &Config, snapshot: &Snapshot, prior: &Prior) -> Derived {
    let mut d = Deriver::new(cfg, snapshot);
    let mut ledger: BTreeMap<String, LedgerItem> = BTreeMap::new();
    let kev = d.kev_state();

    let vulnerabilities = d.vulnerability_cards(&kev, &mut ledger);
    let (patches, guidance) = d.patches(&kev, &mut ledger);
    let advisories = d.advisories(&kev, &mut ledger);
    let (mut news, mut briefs, brief_keys) =
        d.news_desk(&kev, &vulnerabilities, prior, &mut ledger);
    let consumer_keys = d.consumer_pages(&advisories);
    let (bulletins, official) = d.bulletins();
    let kev_trend = d.kev_trend(&kev);

    // Incidents: every creditable, displayable one feeds the assessment; the
    // published list is bounded afterwards.
    let all_incidents = d.incidents();
    let rows = d.incident_rows(&all_incidents);
    let mut events = rows.events;

    let mut outage_rows = d.outage_items();
    // A measured signal may sit beside a reported outage on the radar but
    // never creates an event for an audience on its own (02 "Evidence":
    // measurement prompts discovery).
    for (item, obs) in &outage_rows {
        if item.ongoing && item.measured_by.is_none() {
            events.harm.push((
                rules::outage_scopes(&item.entity_type).to_vec(),
                *obs,
                false,
            ));
        }
    }
    outage_rows.truncate(rules::MAX_OUTAGES);

    // Media is derived after, and apart from, the assessment inputs.
    let inputs = d.classifier_inputs(&kev, events, official, guidance);
    let conditions = d.assess(&inputs);
    let media = d.media();

    let (corrections, new_corrections) = d.corrections(prior, &kev, &all_incidents, &mut ledger);
    let mut incidents = Vec::new();
    for (item, ledger_item) in rows.items {
        // What is on air now replaces any older ledger entry for the item.
        ledger.insert(ledger_item.key.clone(), ledger_item);
        incidents.push(item);
    }

    let views = Views {
        conditions,
        vulnerabilities,
        patches,
        advisories,
        news: Vec::new(),
        briefs: Vec::new(),
        consumer_advisories: Vec::new(),
        incidents,
        outages: outage_rows.into_iter().map(|(item, _)| item).collect(),
        media,
        kev_trend,
        bulletins,
        corrections,
        source_health: d.source_health(),
    };
    let credits: Vec<Credit> = d.book.into_values().collect();
    for draft in &d.drafts {
        if draft.lineage_key != draft.key
            && let Some(l) = d.lineage.get(&draft.lineage_key).cloned()
        {
            d.lineage.insert(draft.key.clone(), l);
        }
    }
    let claims = claims(
        cfg,
        &views,
        &d.drafts,
        &credits,
        &d.lineage,
        prior,
        snapshot.as_of,
    );
    let mut views = views;
    let by_key = crate::claims::ids_by_key(&claims);
    let id = |key: &str| by_key.get(key).map(|c| c.claim_id.clone());
    for ((brief, item), keys) in briefs.iter_mut().zip(news.iter_mut()).zip(&brief_keys) {
        brief.headline_claim_id = id(&keys.headline).unwrap_or_default();
        brief.body_claim_ids = keys.body.iter().filter_map(|k| id(k)).take(8).collect();
        if let Some(c) = by_key.get(keys.headline.as_str()) {
            item.title.clone_from(&c.text);
            // The page credits every reporting origin when the brief names
            // them, else the headline's source.
            let credited = keys
                .body
                .iter()
                .filter(|k| k.ends_with(":reporting"))
                .find_map(|k| by_key.get(k.as_str()))
                .unwrap_or(c);
            let mut ids: Vec<String> = credited
                .credits
                .iter()
                .map(|k| k.credit_id.clone())
                .collect();
            let shown = ids.len().min(cfg.provenance.max_display_credits);
            item.overflow_credit_ids = ids.split_off(shown);
            item.credit_ids = ids;
        }
    }
    briefs.retain(|b| !b.headline_claim_id.is_empty());
    news.retain(|n| !n.title.is_empty());
    views.news = news;
    views.briefs = briefs;
    for card in &mut views.vulnerabilities {
        card.action_claim_id = id(&crate::owasp::card_key(&card.cve_id));
    }
    views.consumer_advisories = consumer_keys
        .into_iter()
        .filter_map(|k| {
            Some(ConsumerAdvisory {
                advisory_id: k.advisory_id,
                title_claim_id: id(&k.title)?,
                body_claim_ids: k.body.iter().filter_map(|b| id(b)).collect(),
                action_claim_ids: std::iter::once(id(&k.action)?)
                    .chain(k.guidance.as_deref().and_then(id))
                    .collect(),
            })
        })
        .collect();
    Derived {
        views,
        credits,
        evidence: d.evidence,
        ledger: ledger.into_values().collect(),
        new_corrections,
        rejected: d.rejected,
        claims,
    }
}
