//! The Local Forecast's R08 banner: the event, who it covers and until
//! when ("CYBER WATCH FOR ENTERPRISE, DEVELOPERS AND INTERNET
//! INFRASTRUCTURE UNTIL 17 DEC"). R08's own banner gives the event and its
//! window, the area being the station's; a cyber station has no area, so
//! the audiences stand in for it, as CAP pairs `event` with `areaDesc` and
//! `expires` (docs/08 "Local Forecast banner"). The outlook line the banner
//! states leaves the body, so it is never shown twice.

use station_contracts::publication::{Scope, ScopeAssessment, ThreatOutlook};
use station_contracts::scene::ForecastAlert;

use super::Statement;
use crate::display::lines_within;
use crate::time::{self, Zone};

/// The banner's inner field: R08's 32 columns less an asterisk and a
/// space at each side.
pub const BANNER_CHARS: usize = 28;
/// Rows the banner may take, leaving the body at least three.
const BANNER_LINES: usize = 3;

fn rank(outlook: ThreatOutlook) -> u8 {
    match outlook {
        ThreatOutlook::Watch => 1,
        ThreatOutlook::ScopedWarning => 2,
        ThreatOutlook::SevereThreatWarning => 3,
        ThreatOutlook::ResearchAdvisory | ThreatOutlook::Unknown => 0,
    }
}

/// The banner's event words; "storm" does not air on a banner before the
/// severe gate is calibrated.
fn event(outlook: ThreatOutlook) -> Option<&'static str> {
    match outlook {
        ThreatOutlook::Watch => Some("CYBER WATCH"),
        ThreatOutlook::ScopedWarning => Some("CYBER WARNING"),
        ThreatOutlook::SevereThreatWarning => Some("SEVERE THREAT WARNING"),
        ThreatOutlook::ResearchAdvisory | ThreatOutlook::Unknown => None,
    }
}

/// "A", "A AND B", "A, B AND C"; "ALL AUDIENCES" for all six.
fn audiences(scopes: &[Scope]) -> String {
    if scopes.len() == Scope::ALL.len() {
        return "ALL AUDIENCES".into();
    }
    let names: Vec<String> = scopes.iter().map(|s| s.label().to_uppercase()).collect();
    match names.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} AND {last}", init.join(", ")),
    }
}

/// "17 DEC", and the year when it is not the year of `now_unix`; with the
/// spoken "December 17" (and year) beside it.
fn until(valid_until_unix: i64, now_unix: i64, zone: &Zone) -> Option<(String, String)> {
    let (local, _) = zone.local(valid_until_unix);
    let iso = time::iso_date(local);
    let (year, _, _) = time::ymd(local);
    let (this_year, _, _) = time::ymd(zone.local(now_unix).0);
    let shown = time::day_month(&iso)?.to_uppercase();
    let said = time::long_date(&iso);
    if year == this_year {
        let said = said.split(',').next().unwrap_or(&said).to_string();
        Some((shown, said))
    } else {
        Some((format!("{shown} {year}"), said))
    }
}

/// The banner for the strongest outlook at a watch or above, with the
/// outlook statement it replaces taken out of `outlooks`. No banner, and
/// the statement left in place, when an audience under it has no expiry
/// or the banner does not fit three rows of the inner field.
pub(super) fn take(
    rows: &[ScopeAssessment],
    outlooks: &mut Vec<(ThreatOutlook, Statement)>,
    now_unix: i64,
    zone: &Zone,
) -> Option<(ForecastAlert, Statement)> {
    let outlook = rows
        .iter()
        .map(|r| r.outlook)
        .filter(|o| rank(*o) > 0)
        .max_by_key(|o| rank(*o))?;
    let under: Vec<&ScopeAssessment> = rows.iter().filter(|r| r.outlook == outlook).collect();
    let valid_until_unix = under
        .iter()
        .map(|r| r.outlook_valid_until_unix)
        .collect::<Option<Vec<i64>>>()?
        .into_iter()
        .max()?;
    let scopes: Vec<Scope> = under.iter().map(|r| r.scope).collect();
    let (shown, said) = until(valid_until_unix, now_unix, zone)?;
    let words = format!(
        "{} FOR {} UNTIL {shown}",
        event(outlook)?,
        audiences(&scopes)
    );
    let display = lines_within(&[&words], BANNER_CHARS, BANNER_LINES)?;
    let at = outlooks.iter().position(|(o, _)| *o == outlook)?;
    let (_, statement) = outlooks.remove(at);
    let alert = ForecastAlert {
        outlook,
        scopes,
        valid_until_unix,
        text: format!("{}, until {said}.", statement.text),
        display,
        credit_ids: statement.credits.ids.clone(),
        evidence_ids: statement.credits.evidence.clone(),
    };
    Some((alert, statement))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_banner_names_its_audiences_with_and() {
        assert_eq!(
            audiences(&[
                Scope::Enterprise,
                Scope::Developer,
                Scope::InternetInfrastructure
            ]),
            "ENTERPRISE, DEVELOPERS AND INTERNET INFRASTRUCTURE"
        );
        assert_eq!(audiences(&Scope::ALL), "ALL AUDIENCES");
    }
}
