//! The calm radar: the map with no reported outage, credited to the
//! monitors that report nothing (04 "Current conditions": no new reports is
//! an accurately labelled ordinary observation, not source status), with
//! any measured connectivity drops marked as such.

use station_contracts::publication::{CurrentCondition, OutageItem, Scope, ScopeAssessment};
use station_contracts::scene::PageBody;

use crate::limits::LIMITS;
use crate::sourced::{Credits, Sourced};
use crate::{Compiler, Draft};

impl Compiler<'_> {
    /// With no outage and no incident to show, the radar is calm only when
    /// the newsroom says "no new reports" for internet infrastructure,
    /// which it does only while every monitor feeding that audience is
    /// current. The page names the radar's monitors that the "no new
    /// reports" rows credit; without one it is not built and the scene
    /// falls back to source status. `measured` holds the measured signals
    /// (no reported outage reaches here); those on the map are marked and
    /// credited, so an empty list draws the map with no marks. Each country
    /// they mark is then zoomed to on a page of its own.
    pub(crate) fn calm_radar(&self, title: &str, measured: Vec<OutageItem>) -> Option<Vec<Draft>> {
        let publication = self.live?;
        let calm = |r: &&ScopeAssessment| r.current == CurrentCondition::NoNewReports;
        let rows: Vec<&ScopeAssessment> =
            publication.views.conditions.iter().filter(calm).collect();
        if !rows
            .iter()
            .any(|r| r.scope == Scope::InternetInfrastructure)
        {
            return None;
        }
        let monitor = |source_id: &str| {
            self.station
                .sources
                .sources
                .iter()
                .any(|s| s.id == source_id && s.products.iter().any(|p| p == "radar"))
        };
        let mut credits = Credits::default();
        for row in rows {
            // The quiet condition's own credits: the fresh required
            // monitors, not the row's outlook sources.
            let ids: Vec<String> = row
                .current_credit_ids
                .iter()
                .filter(|id| {
                    publication
                        .credit(id)
                        .is_some_and(|c| monitor(&c.source_id))
                })
                .cloned()
                .collect();
            if !ids.is_empty() {
                credits.add_ids(publication, &ids, &[row.evidence_id()]);
            }
        }
        if credits.display.is_empty() {
            return None;
        }
        let items: Vec<OutageItem> = self
            .rotated(measured)
            .into_iter()
            .filter(|o| self.placed(o).is_some())
            .take(LIMITS.outages)
            .collect();
        for item in &items {
            credits.add(publication, item);
        }
        let zooms = self.zooms(title, &items);
        let mut drafts = vec![Draft::sourced(title, PageBody::Outages { items }, credits)];
        drafts.extend(zooms);
        Some(drafts)
    }
}
