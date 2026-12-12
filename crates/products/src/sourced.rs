//! What the compiler needs from any publication item, and the resolved
//! credits of a page.

use station_contracts::publication::{
    AdvisoryItem, BulletinItem, CorrectionItem, IncidentItem, IncidentPhase, IncidentSeverity,
    KevTrend, MediaItem, NewsItem, OutageItem, PatchItem, Publication, PublishedClaim,
    ScopeAssessment, VulnerabilityCard,
};
use station_contracts::scene::ConsumerItem;

/// An item's credits, the newest time it carries, roughly how many words a
/// viewer must read, its canonical id and its own expiry.
pub(crate) trait Sourced {
    fn credit_ids(&self) -> &[String];
    fn time(&self) -> Option<i64>;
    fn words(&self) -> u64;
    /// Stable id of the record, prefixed by its kind (`news:`, `cve:`...).
    /// Rotation, de-duplication and the as-aired log key on it.
    fn evidence_id(&self) -> String;
    fn expires(&self) -> Option<i64> {
        None
    }
    /// Urgent records rank ahead of routine ones and are never held back by
    /// the routine cooldown (04 "Product binding and admission"). Routine
    /// unless the record says otherwise.
    fn urgent(&self, _air_unix: i64) -> bool {
        false
    }
    /// A published claim the item names by id, shown and spoken with it.
    fn claim_id(&self) -> Option<&str> {
        None
    }
}

/// Days ahead within which a published action deadline makes a record
/// urgent: one working week (docs/08 "Product compiler notes").
pub(crate) const URGENT_DEADLINE_DAYS: i64 = 7;

/// Whether an ISO date deadline falls between `air_unix` and
/// `URGENT_DEADLINE_DAYS` later; a passed or malformed date is not urgent.
fn deadline_near(deadline: Option<&str>, air_unix: i64) -> bool {
    deadline.is_some_and(|d| {
        crate::time::is_iso_date(d)
            && d >= crate::time::iso_date(air_unix).as_str()
            && d <= crate::time::iso_date(air_unix + URGENT_DEADLINE_DAYS * 86_400).as_str()
    })
}

pub(crate) fn word_count(text: &str) -> u64 {
    text.split_whitespace().count() as u64
}

fn newest(a: Option<i64>, b: Option<i64>) -> Option<i64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (x, None) => x,
        (None, y) => y,
    }
}

fn earliest(a: Option<i64>, b: Option<i64>) -> Option<i64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (x, None) => x,
        (None, y) => y,
    }
}

impl Sourced for ScopeAssessment {
    fn credit_ids(&self) -> &[String] {
        &self.credit_ids
    }
    fn time(&self) -> Option<i64> {
        self.evidence_unix
    }
    fn words(&self) -> u64 {
        8
    }
    fn evidence_id(&self) -> String {
        format!("conditions:{}", self.scope.label().to_lowercase())
    }
}

impl Sourced for VulnerabilityCard {
    fn credit_ids(&self) -> &[String] {
        &self.credit_ids
    }
    /// None: the board and detail draw no guidance line (the detail draws
    /// CISA's own action, on the card's KEV credit), and a page credits and
    /// says only claims it draws (docs/08 "Credits for drawn claims").
    fn claim_id(&self) -> Option<&str> {
        None
    }
    fn time(&self) -> Option<i64> {
        None
    }
    fn words(&self) -> u64 {
        6
    }
    fn evidence_id(&self) -> String {
        format!("cve:{}", self.cve_id.to_ascii_uppercase())
    }
    fn urgent(&self, air_unix: i64) -> bool {
        self.known_ransomware_use == Some(true)
            || deadline_near(self.kev_due_date.as_deref(), air_unix)
    }
}

impl Sourced for PatchItem {
    fn credit_ids(&self) -> &[String] {
        &self.credit_ids
    }
    fn time(&self) -> Option<i64> {
        self.published_unix
    }
    fn words(&self) -> u64 {
        4 + word_count(&self.vendor) + word_count(&self.product)
    }
    fn evidence_id(&self) -> String {
        format!("patch:{}", self.advisory_id)
    }
    fn urgent(&self, air_unix: i64) -> bool {
        deadline_near(self.deadline.as_deref(), air_unix)
    }
}

impl Sourced for AdvisoryItem {
    fn credit_ids(&self) -> &[String] {
        &self.credit_ids
    }
    fn time(&self) -> Option<i64> {
        self.published_unix
    }
    fn words(&self) -> u64 {
        2 + word_count(&self.title)
    }
    fn evidence_id(&self) -> String {
        format!("advisory:{}", self.advisory_id)
    }
}

impl Sourced for ConsumerItem {
    fn credit_ids(&self) -> &[String] {
        &self.credit_ids
    }
    fn time(&self) -> Option<i64> {
        self.published_unix
    }
    fn words(&self) -> u64 {
        word_count(&self.title)
            + self
                .body
                .iter()
                .chain(self.actions.iter().map(|c| &c.text))
                .map(|t| word_count(t))
                .sum::<u64>()
    }
    fn evidence_id(&self) -> String {
        format!("advisory:{}", self.advisory_id)
    }
}

impl Sourced for NewsItem {
    fn credit_ids(&self) -> &[String] {
        &self.credit_ids
    }
    fn time(&self) -> Option<i64> {
        self.published_unix
    }
    fn words(&self) -> u64 {
        1 + word_count(&self.title)
    }
    fn evidence_id(&self) -> String {
        format!("news:{}", self.story_id)
    }
}

impl Sourced for IncidentItem {
    fn credit_ids(&self) -> &[String] {
        &self.credit_ids
    }
    fn time(&self) -> Option<i64> {
        newest(self.updated_unix, self.started_unix)
    }
    fn words(&self) -> u64 {
        3 + word_count(&self.provider) + word_count(&self.title)
    }
    fn evidence_id(&self) -> String {
        format!("incident:{}", self.incident_id)
    }
    fn urgent(&self, _air_unix: i64) -> bool {
        self.phase == IncidentPhase::Disruption
            && matches!(
                self.provider_severity,
                Some(IncidentSeverity::Major | IncidentSeverity::Critical)
            )
    }
}

impl Sourced for OutageItem {
    fn credit_ids(&self) -> &[String] {
        &self.credit_ids
    }
    fn time(&self) -> Option<i64> {
        newest(self.ended_unix, self.started_unix)
    }
    fn words(&self) -> u64 {
        6
    }
    fn evidence_id(&self) -> String {
        format!("outage:{}", self.event_id)
    }
    /// An ongoing reported outage; a measured signal is context only.
    fn urgent(&self, _air_unix: i64) -> bool {
        self.ongoing && self.measured_by.is_none()
    }
}

impl Sourced for MediaItem {
    fn credit_ids(&self) -> &[String] {
        &self.credit_ids
    }
    fn time(&self) -> Option<i64> {
        Some(self.window_end_unix)
    }
    fn words(&self) -> u64 {
        6
    }
    fn evidence_id(&self) -> String {
        format!("media:{}", self.query_id)
    }
}

impl Sourced for KevTrend {
    fn credit_ids(&self) -> &[String] {
        &self.credit_ids
    }
    fn time(&self) -> Option<i64> {
        None
    }
    fn words(&self) -> u64 {
        20
    }
    fn evidence_id(&self) -> String {
        "kev-trend".to_string()
    }
}

impl Sourced for BulletinItem {
    fn credit_ids(&self) -> &[String] {
        &self.credit_ids
    }
    fn time(&self) -> Option<i64> {
        self.issued_unix
    }
    fn words(&self) -> u64 {
        word_count(&self.headline) + self.action.as_deref().map_or(0, word_count)
    }
    fn evidence_id(&self) -> String {
        format!("bulletin:{}", self.bulletin_id)
    }
    fn expires(&self) -> Option<i64> {
        Some(self.expires_unix)
    }
}

impl Sourced for CorrectionItem {
    fn credit_ids(&self) -> &[String] {
        &self.credit_ids
    }
    fn time(&self) -> Option<i64> {
        Some(self.issued_unix)
    }
    fn words(&self) -> u64 {
        4 + word_count(&self.withdrawn) + self.replacement.as_deref().map_or(0, word_count)
    }
    fn evidence_id(&self) -> String {
        format!("correction:{}", self.correction_id)
    }
}

/// Resolved credits of a page: display and spoken names in first-use order,
/// the credit and evidence ids behind it, the newest evidence time and the
/// earliest expiry.
#[derive(Debug, Default, Clone)]
pub(crate) struct Credits {
    pub display: Vec<String>,
    pub spoken: Vec<String>,
    pub as_of: Option<i64>,
    pub ids: Vec<String>,
    pub evidence: Vec<String>,
    pub expires: Option<i64>,
    /// The claims the items name, with their credits on the page.
    pub claims: Vec<PublishedClaim>,
}

impl Credits {
    pub fn add<T: Sourced>(&mut self, publication: &Publication, item: &T) {
        self.add_parts(
            publication,
            item.credit_ids(),
            item.time(),
            std::iter::once(item.evidence_id()),
            item.expires(),
        );
        // A named claim that does not resolve is left off, and so unsaid.
        let claim = item.claim_id().and_then(|id| publication.claim(id));
        if let Some(claim) = claim.filter(|c| !self.claims.contains(c)) {
            self.add_parts(
                publication,
                &claim.credit_ids,
                None,
                std::iter::empty(),
                None,
            );
            self.claims.push(claim.clone());
        }
    }

    /// A statement that carries its own credit and evidence ids (a
    /// forecast line or panel); its time is its credits' evidence time.
    pub fn add_ids(
        &mut self,
        publication: &Publication,
        credit_ids: &[String],
        evidence: &[String],
    ) {
        self.add_parts(
            publication,
            credit_ids,
            None,
            evidence.iter().cloned(),
            None,
        );
    }

    fn add_parts(
        &mut self,
        publication: &Publication,
        credit_ids: &[String],
        time: Option<i64>,
        evidence_keys: impl Iterator<Item = String>,
        expires: Option<i64>,
    ) {
        let mut evidence = None;
        for id in credit_ids {
            if let Some(credit) = publication.credit(id) {
                evidence = newest(evidence, credit.evidence_unix);
                if !self.display.contains(&credit.display_name) {
                    self.display.push(credit.display_name.clone());
                    self.spoken.push(credit.spoken_name.clone());
                }
                if !self.ids.contains(id) {
                    self.ids.push(id.clone());
                }
            }
        }
        // An item's own time is more specific than its credit's fetch time.
        self.as_of = newest(self.as_of, time.or(evidence));
        for key in evidence_keys {
            if !self.evidence.contains(&key) {
                self.evidence.push(key);
            }
        }
        self.expires = earliest(
            self.expires,
            earliest(expires, Some(publication.valid_until_unix)),
        );
    }

    pub fn of<T: Sourced>(publication: &Publication, items: &[T]) -> Self {
        let mut credits = Self::default();
        for item in items {
            credits.add(publication, item);
        }
        credits
    }
}

pub(crate) fn has_credit<T: Sourced>(publication: &Publication, item: &T) -> bool {
    item.credit_ids()
        .iter()
        .any(|id| publication.credit(id).is_some())
}

pub(crate) fn eligible<T: Sourced + Clone>(publication: &Publication, items: &[T]) -> Vec<T> {
    items
        .iter()
        .filter(|item| has_credit(publication, *item))
        .cloned()
        .collect()
}
