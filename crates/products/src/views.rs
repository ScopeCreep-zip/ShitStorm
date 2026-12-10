//! Sourced content: each view of the publication ranked, rotated and
//! paginated into drafts. Every builder returns `None` when nothing eligible
//! exists, so the scene shows its fallback instead.

use station_contracts::publication::{
    AdvisoryItem, CorrectionItem, CurrentCondition, IncidentItem, IncidentPhase, NewsItem,
    OutageItem, Scope, ScopeAssessment, StrategicSignificance, ThreatOutlook, VulnerabilityCard,
};
use station_contracts::scene::PageBody;

use crate::limits::{LIMITS, geographic, significance};
use crate::rotation::rotate;
use crate::sourced::{Credits, Sourced, eligible, has_credit};
use crate::{Compiler, Draft, time};

impl Compiler<'_> {
    pub(crate) fn list<T: Sourced + Clone>(
        &self,
        title: &str,
        items: &[T],
        per_page: usize,
        body: fn(Vec<T>) -> PageBody,
    ) -> Option<Vec<Draft>> {
        let publication = self.live?;
        if items.is_empty() {
            return None;
        }
        Some(
            items
                .chunks(per_page.max(1))
                .map(|chunk| {
                    Draft::sourced(title, body(chunk.to_vec()), Credits::of(publication, chunk))
                })
                .collect(),
        )
    }

    /// The six-scope board. Scopes the publication does not cover, or covers
    /// without a resolvable credit, are shown as unknown rather than left out.
    /// `None` when no scope has a sourced assessment.
    pub(crate) fn condition_rows(&self) -> Option<Vec<ScopeAssessment>> {
        let publication = self.live?;
        let mut rows = Vec::new();
        let mut any = false;
        for scope in Scope::ALL {
            let found = publication
                .views
                .conditions
                .iter()
                .find(|row| row.scope == scope && has_credit(publication, *row));
            match found {
                Some(row) => {
                    any |= row.current != CurrentCondition::Unknown
                        || row.outlook != ThreatOutlook::Unknown;
                    rows.push(row.clone());
                }
                None => rows.push(ScopeAssessment::unknown(scope)),
            }
        }
        any.then_some(rows)
    }

    /// The most significant audience alone on the first page, then the
    /// others in scope order, a few per page.
    pub(crate) fn conditions(&self, title: &str) -> Option<Vec<Draft>> {
        let mut rows = self.condition_rows()?;
        let lead = rows
            .iter()
            .enumerate()
            .max_by_key(|(i, r)| (significance(r), std::cmp::Reverse(*i)))
            .map_or(0, |(i, _)| i);
        let first: Vec<ScopeAssessment> = rows
            .drain(lead..(lead + LIMITS.condition_lead_rows).min(rows.len()))
            .collect();
        let body = |rows| PageBody::Conditions { rows };
        let mut drafts = self.list(title, &first, LIMITS.condition_lead_rows, body)?;
        drafts.extend(
            self.list(title, &rows, LIMITS.condition_rows, body)
                .unwrap_or_default(),
        );
        Some(drafts)
    }

    /// Strategic outlook: only scopes with an attributed strategic
    /// assessment. Current conditions and threat outlook are blanked to
    /// unknown on these rows so the feature cannot restate the outlook board.
    pub(crate) fn strategic(&self, title: &str) -> Option<Vec<Draft>> {
        let publication = self.live?;
        let rows: Vec<ScopeAssessment> = publication
            .views
            .conditions
            .iter()
            .filter(|row| {
                row.strategic_significance != StrategicSignificance::Unknown
                    && has_credit(publication, *row)
            })
            .map(|row| ScopeAssessment {
                current: CurrentCondition::Unknown,
                outlook: ThreatOutlook::Unknown,
                current_event_count: 0,
                outlook_event_count: 0,
                ..row.clone()
            })
            .collect();
        if rows.is_empty() {
            return None;
        }
        self.list(title, &rows, LIMITS.strategic_rows, |rows| {
            PageBody::Conditions { rows }
        })
    }

    pub(crate) fn rotated<T: Sourced>(&self, items: Vec<T>) -> Vec<T> {
        let air = self.air_unix;
        rotate(
            items,
            Sourced::evidence_id,
            |item| item.urgent(air),
            self.history,
            air,
        )
    }

    pub(crate) fn vulnerability_cards(&self) -> Vec<VulnerabilityCard> {
        let Some(publication) = self.live else {
            return Vec::new();
        };
        let mut cards = eligible(publication, &publication.views.vulnerabilities);
        // Freshest catalog additions first, then known ransomware use, then
        // exploitation probability, then the stable identifier.
        cards.sort_by(|a, b| {
            b.kev_date_added
                .cmp(&a.kev_date_added)
                .then(b.known_ransomware_use.cmp(&a.known_ransomware_use))
                .then(
                    b.epss_probability
                        .unwrap_or(-1.0)
                        .total_cmp(&a.epss_probability.unwrap_or(-1.0)),
                )
                .then(a.cve_id.cmp(&b.cve_id))
        });
        cards
    }

    /// Board pages, then one detail page per card on them.
    pub(crate) fn vulnerabilities(&self, title: &str) -> Option<Vec<Draft>> {
        let cards = self.rotated(self.vulnerability_cards());
        let body = |cards| PageBody::Vulnerabilities { cards };
        let mut drafts = self.list(title, &cards, LIMITS.vulnerability_cards, body)?;
        if cards.len() > 1 {
            drafts.extend(self.list(title, &cards, 1, body).unwrap_or_default());
        }
        Some(drafts)
    }

    pub(crate) fn patches(&self, title: &str) -> Option<Vec<Draft>> {
        let publication = self.live?;
        let mut items = eligible(publication, &publication.views.patches);
        // Published deadlines first (soonest first), then newest, then stable.
        items.sort_by(|a, b| {
            a.deadline
                .is_none()
                .cmp(&b.deadline.is_none())
                .then(a.deadline.cmp(&b.deadline))
                .then(b.published_unix.cmp(&a.published_unix))
                .then(a.advisory_id.cmp(&b.advisory_id))
        });
        let items = self.rotated(items);
        let body = |items| PageBody::Patches { items };
        let mut drafts = self.list(title, &items, LIMITS.patches, body)?;
        if items.len() > 1 {
            drafts.extend(self.list(title, &items, 1, body).unwrap_or_default());
        }
        Some(drafts)
    }

    pub(crate) fn advisory_items(&self) -> Vec<AdvisoryItem> {
        let Some(publication) = self.live else {
            return Vec::new();
        };
        let mut items = eligible(publication, &publication.views.advisories);
        items.sort_by(|a, b| {
            b.published_unix
                .cmp(&a.published_unix)
                .then(a.advisory_id.cmp(&b.advisory_id))
        });
        items
    }

    pub(crate) fn advisories(&self, title: &str) -> Option<Vec<Draft>> {
        let items = self.rotated(self.advisory_items());
        self.list(title, &items, LIMITS.advisories, |items| {
            PageBody::Advisories { items }
        })
    }

    pub(crate) fn news_items(&self) -> Vec<NewsItem> {
        let Some(publication) = self.live else {
            return Vec::new();
        };
        let mut items = eligible(publication, &publication.views.news);
        items.sort_by(|a, b| {
            b.published_unix
                .cmp(&a.published_unix)
                .then(a.story_id.cmp(&b.story_id))
        });
        items
    }

    pub(crate) fn headlines(&self, title: &str) -> Option<Vec<Draft>> {
        let items = self.rotated(self.news_items());
        self.list(title, &items, LIMITS.headlines, |items| PageBody::News {
            items,
        })
    }

    pub(crate) fn incident_items(&self) -> Vec<IncidentItem> {
        let Some(publication) = self.live else {
            return Vec::new();
        };
        let mut items = eligible(publication, &publication.views.incidents);
        let phase_rank = |phase: IncidentPhase| match phase {
            IncidentPhase::Disruption => 0,
            IncidentPhase::Recovering => 1,
            IncidentPhase::Resolved => 2,
        };
        items.sort_by(|a, b| {
            phase_rank(a.phase)
                .cmp(&phase_rank(b.phase))
                .then(b.provider_severity.cmp(&a.provider_severity))
                .then(b.updated_unix.cmp(&a.updated_unix))
                .then(a.incident_id.cmp(&b.incident_id))
        });
        items
    }

    pub(crate) fn outage_items(&self) -> Vec<OutageItem> {
        let Some(publication) = self.live else {
            return Vec::new();
        };
        let mut items = eligible(publication, &publication.views.outages);
        items.sort_by(|a, b| {
            b.ongoing
                .cmp(&a.ongoing)
                .then(b.started_unix.cmp(&a.started_unix))
                .then(a.event_id.cmp(&b.event_id))
        });
        items
    }

    /// Measured outages if there are any, otherwise provider-reported
    /// incidents. Never a synthesized map.
    pub(crate) fn radar(&self, title: &str, by_region: bool) -> Option<Vec<Draft>> {
        let mut outages = self.outage_items();
        if !outages.is_empty() {
            if by_region {
                outages.sort_by(|a, b| {
                    a.entity_type
                        .cmp(&b.entity_type)
                        .then(a.entity_name.cmp(&b.entity_name))
                        .then(a.event_id.cmp(&b.event_id))
                });
            }
            let (mapped, networks): (Vec<OutageItem>, Vec<OutageItem>) = self
                .rotated(outages)
                .into_iter()
                .partition(|o| geographic(&o.entity_type));
            let body = |items| PageBody::Outages { items };
            let mut drafts = self
                .list(title, &mapped, LIMITS.outages, body)
                .unwrap_or_default();
            drafts.extend(
                self.list(title, &networks, LIMITS.network_outages, body)
                    .unwrap_or_default(),
            );
            return Some(drafts);
        }
        let mut incidents = self.incident_items();
        if by_region {
            incidents.sort_by(|a, b| {
                a.provider
                    .cmp(&b.provider)
                    .then(a.incident_id.cmp(&b.incident_id))
            });
        }
        let incidents = self.rotated(incidents);
        self.list(title, &incidents, LIMITS.incidents, |items| {
            PageBody::Incidents { items }
        })
    }

    pub(crate) fn media(&self, title: &str) -> Option<Vec<Draft>> {
        let publication = self.live?;
        let items = eligible(publication, &publication.views.media);
        self.list(title, &items, LIMITS.media_rows, |items| PageBody::Media {
            items,
        })
    }

    pub(crate) fn trend(&self, title: &str) -> Option<Vec<Draft>> {
        let publication = self.live?;
        let trend = publication
            .views
            .kev_trend
            .as_ref()
            .filter(|t| has_credit(publication, *t))?;
        Some(vec![Draft::sourced(
            title,
            PageBody::Trend {
                trend: trend.clone(),
            },
            Credits::of(publication, std::slice::from_ref(trend)),
        )])
    }

    /// A defensive action: the patch item with the soonest published
    /// remediation deadline that has not passed, as a typed patch page so
    /// narration can state the deadline and credit the authority that set
    /// it. Every open catalog deadline is a patch item (the newsroom adds
    /// catalog-only items), so no other view is consulted.
    pub(crate) fn deadline_action(&self, title: &str) -> Option<Draft> {
        let publication = self.live?;
        let today = time::iso_date(self.now_unix);
        let item = eligible(publication, &publication.views.patches)
            .into_iter()
            .filter(|item| {
                item.deadline
                    .as_deref()
                    .is_some_and(|d| time::is_iso_date(d) && d >= today.as_str())
            })
            .min_by(|a, b| {
                a.deadline
                    .cmp(&b.deadline)
                    .then(a.advisory_id.cmp(&b.advisory_id))
            })?;
        let credits = Credits::of(publication, std::slice::from_ref(&item));
        Some(Draft::sourced(
            title,
            PageBody::Patches { items: vec![item] },
            credits,
        ))
    }

    pub(crate) fn corrections(&self) -> Vec<CorrectionItem> {
        let Some(publication) = self.live else {
            return Vec::new();
        };
        let mut items = eligible(publication, &publication.views.corrections);
        items.sort_by(|a, b| {
            b.issued_unix
                .cmp(&a.issued_unix)
                .then(a.correction_id.cmp(&b.correction_id))
        });
        items.truncate(LIMITS.corrections_per_block);
        items
    }
}
