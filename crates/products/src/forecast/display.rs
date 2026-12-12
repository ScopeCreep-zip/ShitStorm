//! The R08 screen forms of forecast lines: upper case fragments such as
//! "ISOLATED DISRUPTION...ENTERPRISE", at most 32 characters per line and
//! four lines. Each is built from the line's typed level, audiences or
//! subject, with its weather words taken from the lexicon phrase, never cut
//! from the spoken sentence: a form that does not fit is left out.

use station_contracts::publication::Scope;
use station_narration::forecast::Phrase;

use crate::display::{TITLE_LINES, lines};

/// The level words of a lexicon phrase: the words before its audience or
/// subject slot, without a leading article ("an isolated disruption for
/// {scope}" -> "ISOLATED DISRUPTION").
pub(super) fn level_words(phrase: &Phrase) -> String {
    let head = phrase
        .phrase
        .split('{')
        .next()
        .unwrap_or_default()
        .trim()
        .trim_end_matches(" for")
        .trim_end_matches(" over")
        .trim_end_matches(" at");
    let head = ["a ", "an "]
        .iter()
        .find_map(|a| head.strip_prefix(a))
        .unwrap_or(head);
    head.to_uppercase()
}

/// Where a level's evidence comes from, when its phrase says so after the
/// audiences ("…, from new vulnerability reports"): a disturbance on the
/// horizon that does not say what it is tells a viewer nothing (owner
/// review, docs/08 "Broadcast wording").
pub(super) fn evidence_words(phrase: &Phrase) -> Option<String> {
    let (_, tail) = phrase.phrase.split_once("{scope}, ")?;
    tail.starts_with("from ")
        .then(|| tail.trim().to_uppercase())
}

/// The audiences on screen: every one by name, or "ALL AUDIENCES" for six.
pub(super) fn audiences(scopes: &[Scope]) -> String {
    if scopes.len() == Scope::ALL.len() {
        return "ALL AUDIENCES".into();
    }
    let names: Vec<String> = scopes.iter().map(|s| s.label().to_uppercase()).collect();
    names.join(", ")
}

/// "LEVEL...WHO", wrapped on word boundaries; `None` past four lines or
/// with a word longer than a line.
pub(super) fn fragment(level: &str, who: &str) -> Option<String> {
    lines(
        &[&format!("{}...{}", level.trim(), who.trim())],
        TITLE_LINES,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use station_contracts::publication::{CurrentCondition, ThreatOutlook};
    use station_narration::ForecastLexicon;

    #[test]
    fn a_level_and_its_audiences_make_a_fragment_that_fits() {
        let lexicon = ForecastLexicon::builtin();
        let one = level_words(lexicon.current(CurrentCondition::LocalizedIncident, true));
        assert_eq!(one, "ISOLATED DISRUPTION");
        assert_eq!(
            fragment(&one, &audiences(&[Scope::Enterprise])).as_deref(),
            Some("ISOLATED DISRUPTION...ENTERPRISE")
        );
        let two = audiences(&[Scope::Enterprise, Scope::InternetInfrastructure]);
        let text = fragment(&one, &two).unwrap();
        assert!(
            text.lines()
                .all(|l| l.chars().count() <= crate::display::LINE_CHARS),
            "{text}"
        );
        assert_eq!(audiences(&Scope::ALL), "ALL AUDIENCES");
        let horizon = lexicon.outlook(ThreatOutlook::ResearchAdvisory);
        assert_eq!(
            fragment(
                &level_words(horizon),
                &format!(
                    "{}...{}",
                    audiences(&[Scope::CriticalInfrastructure]),
                    evidence_words(horizon).unwrap()
                )
            )
            .as_deref(),
            Some(
                "DISTURBANCE ON THE\nHORIZON...CRITICAL\nINFRASTRUCTURE...FROM NEW\nVULNERABILITY REPORTS"
            )
        );
        assert_eq!(
            evidence_words(lexicon.current(CurrentCondition::LocalizedIncident, true)),
            None
        );
        // A form that cannot fit is left out, never cut.
        assert_eq!(fragment(&"X".repeat(40), "ENTERPRISE"), None);
        assert_eq!(fragment(&"WORD ".repeat(40), "ENTERPRISE"), None);
    }
}
