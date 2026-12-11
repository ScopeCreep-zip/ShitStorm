//! The forecast voice on the lower display line: the same statements as
//! the forecast pages, each with its own credits.

use station_contracts::publication::{IncidentItem, Publication, VulnerabilityCard};
use station_narration::forecast::UNKNOWN_ORDER;
use station_narration::{Evidence, ForecastLexicon};

use super::{
    KEV_SOURCE, Statement, capitalized, card_from, chance_statement, current_statements,
    incident_kind, incident_phrase, outlook_statements, product_name, rows, trend_statement,
    unknown_statement,
};
use crate::sourced::Credits;

/// The forecast statements for the lower display line: conditions first,
/// then the unknown audiences with their reasons, the EPSS chance and the
/// trend, each with its credits.
pub(crate) fn ticker_statements(publication: &Publication) -> Vec<(String, Credits)> {
    let lexicon = ForecastLexicon::builtin();
    let mut out: Vec<Statement> = current_statements(publication, lexicon)
        .into_iter()
        .chain(
            outlook_statements(publication, lexicon)
                .into_iter()
                .map(|(_, s)| s),
        )
        .filter(|s| s.attributed)
        .collect();
    // An audience is unknown on the ticker only with a stated reason.
    let rows = rows(publication);
    let reasons = UNKNOWN_ORDER.map(|r| unknown_statement(publication, &rows, Some(r), lexicon));
    out.extend(reasons.into_iter().flatten());
    out.extend(chance_statement(publication, lexicon));
    out.extend(trend_statement(publication, lexicon));
    out.into_iter()
        .map(|s| (format!("{}.", s.text), s.credits))
        .collect()
}

/// A KEV listing on the lower display line, in the lexicon's words,
/// credited to the catalog alone (the card's other credits back other
/// claims).
pub(crate) fn kev_ticker(publication: &Publication, card: &VulnerabilityCard) -> (String, Credits) {
    let lexicon = ForecastLexicon::builtin();
    let subject = product_name(card.vendor.as_deref(), card.product.as_deref())
        .unwrap_or_else(|| card.cve_id.clone());
    let watch = capitalized(
        &lexicon
            .evidence(Evidence::KevAdded)
            .fill(&[("subject", &subject)]),
    );
    // The one date form of the pages ("10 Dec", docs/08 "One date form").
    let text = match card
        .kev_date_added
        .as_deref()
        .and_then(crate::time::day_month)
    {
        Some(date) => format!(
            "{watch}: {} listed as known exploited on {date}.",
            card.cve_id
        ),
        None => format!("{watch}: {} listed as known exploited.", card.cve_id),
    };
    let catalog_only = card_from(publication, card, KEV_SOURCE);
    (
        text,
        Credits::of(publication, std::slice::from_ref(&catalog_only)),
    )
}

/// A provider incident on the lower display line: the lexicon phrase for
/// its stated phase, then the provider's own title.
pub(crate) fn incident_ticker_text(item: &IncidentItem) -> String {
    let phrase = capitalized(&incident_phrase(item, ForecastLexicon::builtin()));
    if incident_kind(item) == Evidence::ProviderReported {
        format!("{phrase}.")
    } else {
        format!("{phrase}: {}", item.title.trim())
    }
}
