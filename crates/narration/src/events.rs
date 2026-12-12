//! How many events a group of audiences rests on, so a word that counts
//! ("an isolated disruption", "scattered disruptions") matches the evidence
//! rather than the number of audiences it touches.

use station_contracts::publication::ScopeAssessment;

/// Whether the audiences in `group`, all in one current condition, rest on
/// a single event between them: no row counts more than one, and with more
/// than one row every row's current condition rests on the same credits
/// (`current_credit_ids`: one provider incident counted under two scopes is
/// one observation, so one credit). Rows that do not say what their current
/// condition rests on are not taken to share an event.
#[must_use]
pub fn single_event(group: &[&ScopeAssessment]) -> bool {
    if group.iter().any(|r| r.current_event_count > 1) {
        return false;
    }
    let behind = |r: &ScopeAssessment| {
        let mut ids = r.current_credit_ids.clone();
        ids.sort();
        ids.dedup();
        ids
    };
    match group {
        [] | [_] => true,
        [first, rest @ ..] => {
            let event = behind(first);
            !event.is_empty() && rest.iter().all(|r| behind(r) == event)
        }
    }
}
