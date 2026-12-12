//! Page capacities, and how items are chosen for the first page.

use station_contracts::publication::{
    CurrentCondition, OutageItem, ScopeAssessment, ThreatOutlook,
};

/// How much each template holds. These mirror the renderer's page layouts
/// (`station_renderer::Renderer::page_capacity`, `crates/renderer/src/pages/`),
/// which draw at most this many items per page and never shrink text; the
/// products crate cannot depend on the renderer, so the numbers are fixed
/// here. Anything beyond them paginates, and pages that do not fit the slot
/// rotate to later blocks (04 "Scene grammar").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageLimits {
    /// The first conditions page: the most significant audience, drawn as
    /// one large panel.
    pub condition_lead_rows: usize,
    /// Later conditions pages: tall panels.
    pub condition_rows: usize,
    pub strategic_rows: usize,
    pub incidents: usize,
    /// Outages placed on the map (a country, a region of one, or a network
    /// in one country).
    pub outages: usize,
    /// Outages of networks with no geography, listed on their own pages.
    pub network_outages: usize,
    pub vulnerability_cards: usize,
    pub patches: usize,
    pub advisories: usize,
    pub headlines: usize,
    pub media_rows: usize,
    pub source_rows: usize,
    pub tips_per_scene: usize,
    pub corrections_per_block: usize,
    pub ticker_entries: usize,
    pub ticker_entry_chars: usize,
    pub ticker_kev: usize,
    pub ticker_incidents: usize,
    pub ticker_headlines: usize,
}

pub const LIMITS: PageLimits = PageLimits {
    condition_lead_rows: 1,
    condition_rows: 3,
    strategic_rows: 6,
    incidents: 3,
    outages: 6,
    network_outages: 6,
    // A board page; every card also gets a page of its own (one card
    // renders as the CVE detail page). Patches likewise.
    vulnerability_cards: 6,
    patches: 6,
    advisories: 2,
    headlines: 2,
    // The design's single fixed query a page (layouts.json `media`).
    media_rows: 1,
    source_rows: 5,
    tips_per_scene: 4,
    corrections_per_block: 2,
    ticker_entries: 12,
    ticker_entry_chars: 160,
    ticker_kev: 4,
    ticker_incidents: 3,
    ticker_headlines: 4,
};

/// How much one audience's assessment matters for the lead conditions page:
/// the more serious observed condition, then the stronger outlook.
pub(crate) fn significance(row: &ScopeAssessment) -> (u8, u8) {
    let current = match row.current {
        CurrentCondition::Unknown | CurrentCondition::NoNewReports => 0,
        CurrentCondition::NoWidespreadHarmEstablished => 1,
        CurrentCondition::Recovering => 2,
        CurrentCondition::LocalizedIncident => 3,
        CurrentCondition::SevereObserved => 4,
    };
    let outlook = match row.outlook {
        ThreatOutlook::Unknown => 0,
        ThreatOutlook::ResearchAdvisory => 1,
        ThreatOutlook::Watch => 2,
        ThreatOutlook::ScopedWarning => 3,
        ThreatOutlook::SevereThreatWarning => 4,
    };
    (current, outlook)
}

/// Whether one audience's assessment earns the board's lead page: a
/// condition observed beyond "no new reports", or a warning.
pub(crate) fn stands_out(row: &ScopeAssessment) -> bool {
    let (current, outlook) = significance(row);
    current > 0 || outlook >= 3
}

/// Whether an outage names a place the map can mark (a country, or a region
/// of one), as the renderer's radar map decides; networks are listed.
pub(crate) fn geographic(entity_type: &str) -> bool {
    matches!(
        entity_type.trim().to_ascii_lowercase().as_str(),
        "country" | "region" | "subdivision" | "state" | "province"
    )
}

/// The country the map marks for an outage: a country's own code, a
/// region's country, or the one country IODA relates a network to
/// (docs/08 "Network outages placed by country"). `None` for an outage
/// with no one place, which is listed instead.
pub(crate) fn place(item: &OutageItem) -> Option<&str> {
    if let Some(country) = item.network_country() {
        return Some(&country.code);
    }
    if !geographic(&item.entity_type) {
        return None;
    }
    let code = item.entity_code.trim();
    Some(code.split_once('-').map_or(code, |(country, _)| country))
}
