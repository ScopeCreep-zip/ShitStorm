//! Sourced content: each view of the publication ranked, rotated and
//! paginated into drafts. Every builder returns `None` when nothing eligible
//! exists, so the scene shows its fallback instead.

use station_contracts::publication::{
    CorrectionItem, CurrentCondition, IncidentItem, IncidentPhase, OutageItem, ScopeAssessment,
    StrategicSignificance, ThreatOutlook, VulnerabilityCard,
};
use station_contracts::scene::{ForecastLine, LocalForecast, PageBody};

use crate::limits::{LIMITS, significance, stands_out};
use crate::rotation::rotate;
use crate::sourced::{Credits, Sourced, eligible, has_credit};
use crate::{Compiler, Draft, time};

/// Titles of the forecast pages (05 R08, R03).
const LOCAL_FORECAST_TITLE: &str = "Local Forecast";
const EXTENDED_FORECAST_TITLE: &str = "Extended Forecast";

/// A product's own pages led by its forecast pages; tiling keeps the
/// product's lead page on the air (docs/08 "Local Forecast by axis").
/// Forecast pages resting on no credited evidence are left out,
/// so they never take the product to its fallback; without pages of its
/// own the product falls back, as the forecast restates them.
pub(crate) fn lead(forecast: Vec<Draft>, own: Option<Vec<Draft>>) -> Option<Vec<Draft>> {
    let own = own?;
    let forecast = forecast
        .into_iter()
        .filter(|d| !d.credits.display.is_empty());
    Some(forecast.chain(own).collect())
}

/// Which lines of the Local Forecast a page carries.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Horizon {
    /// Conditions, unknown audiences and incidents: with the Conditions.
    Now,
    /// Outlooks, the chance, the trend and dates: with the Extended Forecast.
    Ahead,
}

/// The credits behind a Local Forecast: every line's sources.
pub(crate) fn forecast_credits(
    publication: &station_contracts::publication::Publication,
    forecast: &LocalForecast,
) -> Credits {
    let mut credits = Credits::default();
    if let Some(alert) = &forecast.alert {
        credits.add_ids(publication, &alert.credit_ids, &alert.evidence_ids);
    }
    for line in forecast.periods.iter().flat_map(|p| &p.lines) {
        let mut evidence = line.evidence_ids.clone();
        evidence.push(crate::pack::line_key(line));
        credits.add_ids(publication, &line.credit_ids, &evidence);
    }
    credits
}

/// Every line of `forecast`, in order, with its period index.
pub(crate) fn lines_of(forecast: &LocalForecast) -> Vec<(usize, &ForecastLine)> {
    forecast
        .periods
        .iter()
        .enumerate()
        .flat_map(|(i, p)| p.lines.iter().map(move |l| (i, l)))
        .collect()
}

/// The given lines of `forecast` (with their period index) as a forecast
/// of their own, each period keeping its label.
pub(crate) fn forecast_part(
    lines: &[(usize, &ForecastLine)],
    forecast: &LocalForecast,
) -> LocalForecast {
    let mut part = LocalForecast {
        alert: forecast.alert.clone(),
        ..LocalForecast::default()
    };
    for (period, line) in lines {
        let label = &forecast.periods[*period].label;
        match part.periods.last_mut() {
            Some(last) if &last.label == label => last.lines.push((*line).clone()),
            _ => part.periods.push(station_contracts::scene::ForecastPeriod {
                label: label.clone(),
                lines: vec![(*line).clone()],
            }),
        }
    }
    part
}

/// `rows` in pages of at most `per_page`, `lead` first on the first. Each
/// page opens with the first row left (scope order) and takes, one at a
/// time, the row that adds the fewest credit names not yet on it (ties in
/// scope order).
fn pages_by_sources(
    publication: &station_contracts::publication::Publication,
    lead: Option<ScopeAssessment>,
    mut rows: Vec<ScopeAssessment>,
    per_page: usize,
) -> Vec<Vec<ScopeAssessment>> {
    let names = |row: &ScopeAssessment| -> Vec<String> {
        row.credit_ids
            .iter()
            .filter_map(|id| publication.credit(id))
            .map(|c| c.display_name.clone())
            .collect()
    };
    let mut pages = Vec::new();
    let mut opener = lead;
    while let Some(first) = opener
        .take()
        .or_else(|| (!rows.is_empty()).then(|| rows.remove(0)))
    {
        let mut on: Vec<String> = names(&first);
        let mut page = vec![first];
        while page.len() < per_page.max(1) && !rows.is_empty() {
            let added =
                |row: &ScopeAssessment| names(row).iter().filter(|n| !on.contains(n)).count();
            let best = (0..rows.len())
                .min_by_key(|&i| added(&rows[i]))
                .unwrap_or(0);
            let row = rows.remove(best);
            for name in names(&row) {
                if !on.contains(&name) {
                    on.push(name);
                }
            }
            page.push(row);
        }
        pages.push(page);
    }
    pages
}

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

    /// Every audience, as the forecast pages see it: credited rows as
    /// published, an uncredited row that states nothing kept with its
    /// reason, and an audience the publication omits unknown. `None` when
    /// no audience has a sourced condition or outlook: with nothing
    /// observed the scene shows source health instead.
    pub(crate) fn condition_rows(&self) -> Option<Vec<ScopeAssessment>> {
        let rows = crate::forecast::rows(self.live?);
        let stated = |r: &ScopeAssessment| {
            r.current != CurrentCondition::Unknown || r.outlook != ThreatOutlook::Unknown
        };
        rows.iter().any(stated).then_some(rows)
    }

    /// The board: an audience with an observed condition or a warning
    /// alone on the first page; when none stands out, the most significant
    /// leads the first page. The others follow a few per page, each page
    /// filled with the audiences that add the fewest sources to its
    /// credits, so a page's credits fit its footer instead of the page
    /// splitting in two. A lead page of its own, or a split, costs the
    /// slot a page of at least 10 s, and six audiences on more than five
    /// pages cannot air in the 52 s conditions slot (docs/08 "Conditions
    /// board").
    pub(crate) fn conditions(&self, title: &str) -> Option<Vec<Draft>> {
        let mut rows = self.condition_rows()?;
        let lead = rows
            .iter()
            .enumerate()
            .max_by_key(|(i, r)| (significance(r), std::cmp::Reverse(*i)))
            .map_or(0, |(i, _)| i);
        let first = rows.remove(lead);
        let alone = stands_out(&first);
        Some(self.board(title, first, rows, alone))
    }

    /// The board's pages: `lead` alone on the first when `alone`, else
    /// first on the first shared page; `rest` (in scope order) after it.
    pub(crate) fn board(
        &self,
        title: &str,
        lead: ScopeAssessment,
        rest: Vec<ScopeAssessment>,
        alone: bool,
    ) -> Vec<Draft> {
        let Some(publication) = self.live else {
            return Vec::new();
        };
        let (mut pages, lead) = if alone {
            (vec![vec![lead]], None)
        } else {
            (Vec::new(), Some(lead))
        };
        pages.extend(pages_by_sources(
            publication,
            lead,
            rest,
            LIMITS.condition_rows,
        ));
        let mut drafts: Vec<Draft> = pages
            .into_iter()
            .map(|rows| {
                let credits = Credits::of(publication, &rows);
                Draft::sourced(title, PageBody::Conditions { rows }, credits)
            })
            .collect();
        // A page of only unknown audiences, beside the sourced ones, is the
        // station's own statement of what it cannot see, valid as long as
        // the publication.
        for draft in drafts.iter_mut().filter(|d| d.credits.display.is_empty()) {
            draft.credits.display = vec![self.station.name.clone()];
            draft.credits.spoken = vec![self.station.name.clone()];
            draft.credits.expires = Some(publication.valid_until_unix);
        }
        drafts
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

    /// Board pages, then one detail page per card on them. The board
    /// rotates through every card, new listings first (user review: a
    /// board whose urgent cards led every block looked frozen and held a
    /// 14-day listing off the air); due dates show on the rows instead.
    pub(crate) fn vulnerabilities(&self, title: &str) -> Option<Vec<Draft>> {
        let cards = crate::rotation::rotate_all(
            self.vulnerability_cards(),
            Sourced::evidence_id,
            self.history,
        );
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
        // The nearest deadline not passed opens the board, the slot's
        // anchor page (docs/08 "Pages per slot"); then every other item in
        // turn, new ones first, as the vulnerability board.
        let today = time::iso_date(self.air_unix);
        let nearest = items
            .iter()
            .position(|i| i.deadline.as_ref().is_some_and(|d| *d >= today));
        let (due, rest): (Vec<_>, Vec<_>) = items
            .into_iter()
            .enumerate()
            .partition(|(n, _)| Some(*n) == nearest);
        let due: Vec<_> = due.into_iter().map(|(_, i)| i).collect();
        let rest: Vec<_> = rest.into_iter().map(|(_, i)| i).collect();
        let mut items = due;
        items.extend(crate::rotation::rotate_all(
            rest,
            Sourced::evidence_id,
            self.history,
        ));
        let body = |items| PageBody::Patches { items };
        let mut drafts = self.list(title, &items, LIMITS.patches, body)?;
        if items.len() > 1 {
            drafts.extend(self.list(title, &items, 1, body).unwrap_or_default());
        }
        Some(drafts)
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

    /// Reported outages if there are any, with the measured signals beside
    /// them, otherwise provider-reported incidents, otherwise the calm
    /// radar with the measured signals alone. Never a synthesized map. The
    /// regional feature shows measured signals as they are.
    pub(crate) fn radar(&self, title: &str, by_region: bool) -> Option<Vec<Draft>> {
        let mut outages = self.outage_items();
        let reported = outages.iter().any(|o| o.measured_by.is_none());
        if reported || (by_region && !outages.is_empty()) {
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
                .partition(|o| self.placed(o).is_some());
            let body = |items| PageBody::Outages { items };
            let mut drafts = self
                .list(title, &mapped, LIMITS.outages, body)
                .unwrap_or_default();
            if !by_region {
                drafts.extend(self.zooms(title, &mapped));
            }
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
        // Regional conditions air the calm map as the radar does; only
        // with nothing known do they fall back (docs/08 "Radar").
        if incidents.is_empty() {
            return self.calm_radar(title, outages);
        }
        let mut drafts = self.list(title, &incidents, LIMITS.incidents, |items| {
            PageBody::Incidents { items }
        })?;
        // Measured outages air beside the provider incidents, on the map,
        // credited to the measurement alone: the incidents' band has no
        // place for them, and they are not a calm statement here.
        let measured: Vec<OutageItem> = self
            .rotated(outages)
            .into_iter()
            .filter(|o| self.placed(o).is_some())
            .collect();
        drafts.extend(
            self.list(title, &measured, LIMITS.outages, |items| {
                PageBody::Outages { items }
            })
            .unwrap_or_default(),
        );
        drafts.extend(self.zooms(title, &measured));
        Some(drafts)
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
        // The history pages have a turn of their own (docs/08 "History
        // feature"), so the chart has the slot to itself.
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

    /// The part of the Local Forecast for when the scene airs that says
    /// what holds now, or what lies ahead, as one draft credited to the
    /// sources of its lines; tiling packs it into pages
    /// (docs/08 "Local Forecast by axis"). Empty when the part says nothing.
    pub(crate) fn local_forecast(&self, horizon: Horizon) -> Vec<Draft> {
        let Some(publication) = self.live else {
            return Vec::new();
        };
        let (forecast, current) =
            crate::forecast::local_forecast_split(publication, self.air_unix, &self.station.zone);
        let lines = lines_of(&forecast);
        let (now, ahead) = lines.split_at(current.min(lines.len()));
        let part = match horizon {
            Horizon::Now => now,
            Horizon::Ahead => ahead,
        };
        if part.is_empty() {
            return Vec::new();
        }
        let mut part = forecast_part(part, &forecast);
        // The banner heads the outlook it states, not what holds now.
        if matches!(horizon, Horizon::Now) {
            part.alert = None;
        }
        let credits = forecast_credits(publication, &part);
        vec![Draft::sourced(
            LOCAL_FORECAST_TITLE,
            PageBody::LocalForecast { forecast: part },
            credits,
        )]
    }

    /// The Extended Forecast: today and the next two days.
    pub(crate) fn extended_forecast(&self) -> Vec<Draft> {
        let Some(publication) = self.live else {
            return Vec::new();
        };
        let forecast =
            crate::forecast::extended_forecast(publication, self.air_unix, &self.station.zone);
        if forecast.panels.is_empty() {
            return Vec::new();
        }
        let mut credits = Credits::default();
        for panel in &forecast.panels {
            credits.add_ids(
                publication,
                &panel.credit_ids,
                &[crate::pack::EXTENDED_KEY.to_string()],
            );
        }
        vec![Draft::sourced(
            EXTENDED_FORECAST_TITLE,
            PageBody::ExtendedForecast { forecast },
            credits,
        )]
    }

    pub(crate) fn corrections(&self) -> Vec<CorrectionItem> {
        let Some(publication) = self.live else {
            return Vec::new();
        };
        // As the newsroom airs them: never a raw CVSS vector, and not a
        // correction that, without one, changes nothing (docs/08
        // "Corrections cover aired claims").
        let mut items: Vec<CorrectionItem> = eligible(publication, &publication.views.corrections)
            .iter()
            .filter_map(CorrectionItem::aired_form)
            .collect();
        items.sort_by(|a, b| {
            b.issued_unix
                .cmp(&a.issued_unix)
                .then(a.correction_id.cmp(&b.correction_id))
        });
        items.truncate(LIMITS.corrections_per_block);
        items
    }
}
