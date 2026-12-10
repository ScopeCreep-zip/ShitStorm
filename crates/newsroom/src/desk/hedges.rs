//! Scoped negation and hedge detection for news briefs, in the NegEx style
//! (Chapman et al. 2001; hedge cues after CoNLL-2010): separate negation and
//! hedge cue lists, pseudo-triggers that cancel a cue ("no doubt", "not
//! only"), and a limited window of words around an anchor term within one
//! clause. The design reference's flag is an unscoped word list that fires
//! on most headlines and misses "likely", "reportedly" and "claims".
//!
//! The cue lists are `production/news-hedges.json`, a reviewed, versioned
//! build-time rule file. A cue only ever keeps a brief off the air.

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::relevance::{positions, words};

pub const HEDGE_RULES_PATH: &str = "production/news-hedges.json";
pub const SHIPPED_HEDGE_RULES: &str = include_str!("../../../../production/news-hedges.json");

/// Characters that end a clause; a cue never reaches across one.
const CLAUSE_BREAKS: [char; 6] = ['.', ';', ':', '!', '?', '|'];

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleFile {
    version: String,
    rule_id: String,
    #[serde(rename = "note")]
    _note: String,
    window: usize,
    unconfirmed_clause: String,
    negation_cues: Vec<String>,
    hedge_cues: Vec<String>,
    pseudo_triggers: Vec<String>,
    terminators: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HedgeCueKind {
    Negation,
    Hedge,
}

impl HedgeCueKind {
    /// The discovery-only reason prefix.
    pub fn reason(self) -> &'static str {
        match self {
            HedgeCueKind::Negation => "negated",
            HedgeCueKind::Hedge => "hedged",
        }
    }
}

/// A cue found in an anchor's scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HedgeCue {
    pub kind: HedgeCueKind,
    pub cue: String,
}

#[derive(Debug, Clone)]
pub struct HedgeRules {
    pub version: String,
    pub rule_id: String,
    /// Said once on a news page that carries a brief no structured record
    /// backs (`NewsItem::unconfirmed`), in its caveat line.
    pub unconfirmed_clause: String,
    window: usize,
    cues: Vec<(HedgeCueKind, Vec<String>)>,
    pseudo: Vec<Vec<String>>,
    terminators: Vec<String>,
}

fn phrases(list: &[String], what: &str) -> Result<Vec<Vec<String>>> {
    list.iter()
        .map(|t| {
            let w = words(t);
            if w.is_empty() {
                Err(Error::Invalid(format!(
                    "{HEDGE_RULES_PATH}: empty {what} {t:?}"
                )))
            } else {
                Ok(w)
            }
        })
        .collect()
}

impl HedgeRules {
    pub fn from_json(text: &str) -> Result<Self> {
        let f: RuleFile = serde_json::from_str(text)?;
        if f.version.is_empty() || f.rule_id.is_empty() || f.window == 0 {
            return Err(Error::Invalid(format!(
                "{HEDGE_RULES_PATH}: version, rule_id and a non-zero window are required"
            )));
        }
        if !f.unconfirmed_clause.contains("not independently confirmed") {
            return Err(Error::Invalid(format!(
                "{HEDGE_RULES_PATH}: unconfirmed_clause must say \"not independently confirmed\""
            )));
        }
        let mut cues: Vec<(HedgeCueKind, Vec<String>)> = phrases(&f.negation_cues, "negation cue")?
            .into_iter()
            .map(|p| (HedgeCueKind::Negation, p))
            .chain(
                phrases(&f.hedge_cues, "hedge cue")?
                    .into_iter()
                    .map(|p| (HedgeCueKind::Hedge, p)),
            )
            .collect();
        // Longest cue first, so "no evidence" is reported over "no".
        cues.sort_by_key(|(_, p)| std::cmp::Reverse(p.len()));
        Ok(Self {
            version: f.version,
            rule_id: f.rule_id,
            window: f.window,
            unconfirmed_clause: f.unconfirmed_clause,
            cues,
            pseudo: phrases(&f.pseudo_triggers, "pseudo-trigger")?,
            terminators: f.terminators.iter().map(|t| t.to_lowercase()).collect(),
        })
    }

    /// The first negation or hedge cue within the window of any anchor
    /// phrase, in `title` then `excerpt`, clause by clause.
    pub fn find(&self, title: &str, excerpt: &str, anchors: &[&[String]]) -> Option<HedgeCue> {
        [title, excerpt]
            .into_iter()
            .flat_map(|t| t.split(CLAUSE_BREAKS))
            .flat_map(|clause| self.clauses(clause))
            .find_map(|clause| self.in_clause(&clause, anchors))
    }

    /// Words of `text` split further at terminator words ("but", ...).
    fn clauses(&self, text: &str) -> Vec<Vec<String>> {
        let mut out = vec![Vec::new()];
        for w in words(text) {
            if self.terminators.contains(&w) {
                out.push(Vec::new());
            } else if let Some(last) = out.last_mut() {
                last.push(w);
            }
        }
        out.retain(|c| !c.is_empty());
        out
    }

    fn in_clause(&self, clause: &[String], anchors: &[&[String]]) -> Option<HedgeCue> {
        let anchored: Vec<(usize, usize)> = anchors
            .iter()
            .flat_map(|a| positions(clause, a).into_iter().map(|p| (p, p + a.len())))
            .collect();
        if anchored.is_empty() {
            return None;
        }
        let mut cancelled = vec![false; clause.len()];
        for p in &self.pseudo {
            for start in positions(clause, p) {
                cancelled[start..start + p.len()].fill(true);
            }
        }
        for (kind, cue) in &self.cues {
            for start in positions(clause, cue) {
                let end = start + cue.len();
                if cancelled[start..end].iter().any(|&c| c) {
                    continue;
                }
                let near = anchored.iter().any(|&(a, b)| {
                    // Words strictly between the cue and the anchor.
                    let gap = a.saturating_sub(end).max(start.saturating_sub(b));
                    gap < self.window
                });
                if near {
                    return Some(HedgeCue {
                        kind: *kind,
                        cue: cue.join(" "),
                    });
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> HedgeRules {
        HedgeRules::from_json(SHIPPED_HEDGE_RULES).unwrap()
    }

    fn find(title: &str, excerpt: &str, anchors: &[&str]) -> Option<(HedgeCueKind, String)> {
        let anchors: Vec<Vec<String>> = anchors.iter().map(|a| words(a)).collect();
        let refs: Vec<&[String]> = anchors.iter().map(Vec::as_slice).collect();
        rules().find(title, excerpt, &refs).map(|c| (c.kind, c.cue))
    }

    #[test]
    fn news_hedges_the_reference_list_misses_are_found() {
        let hedge = |cue: &str| Some((HedgeCueKind::Hedge, cue.to_string()));
        assert_eq!(
            find(
                "UK says Iranian state actors likely carried out July cyberattack",
                "",
                &["cyberattack"]
            ),
            hedge("likely")
        );
        assert_eq!(
            find(
                "Fortinet reportedly patches VPN flaw",
                "",
                &["Fortinet", "flaw"]
            ),
            hedge("reportedly")
        );
        assert_eq!(
            find("Group claims Oracle vulnerability", "", &["Oracle"]),
            hedge("claims")
        );
    }

    #[test]
    fn negation_is_its_own_kind_and_prefers_the_longer_cue() {
        assert_eq!(
            find("Cisco finds no evidence of router flaw use", "", &["Cisco"]),
            Some((HedgeCueKind::Negation, "no evidence".into()))
        );
        assert_eq!(
            find(
                "Microsoft denies Exchange vulnerability report",
                "",
                &["Exchange"]
            ),
            Some((HedgeCueKind::Negation, "denies".into()))
        );
    }

    #[test]
    fn pseudo_triggers_cancel_their_cue_words() {
        assert_eq!(
            find(
                "Not only Firefox patches the vulnerability",
                "",
                &["Firefox"]
            ),
            None
        );
        assert_eq!(
            find(
                "Ivanti, which could not be reached, patches VPN vulnerability",
                "",
                &["Ivanti"]
            ),
            None
        );
        assert_eq!(
            find(
                "There is no doubt the Apple update fixes the flaw",
                "",
                &["Apple"]
            ),
            None
        );
    }

    #[test]
    fn cues_outside_the_window_or_the_clause_do_not_count() {
        // Six words between "may" and the anchor: outside a window of 5.
        assert_eq!(
            find(
                "Analysts say prices may rise as one two three four Cisco patches",
                "",
                &["Cisco"]
            ),
            None
        );
        assert_eq!(
            find(
                "Prices may rise. Cisco patches router vulnerability",
                "",
                &["Cisco"]
            ),
            None
        );
        assert_eq!(
            find(
                "Markets could dip, but VMware patches its hypervisor",
                "",
                &["VMware"]
            ),
            None
        );
        // The same cue next to the anchor counts, in the excerpt as well.
        assert_eq!(
            find(
                "VMware patches hypervisor",
                "The update may also fix VMware Tools.",
                &["VMware"]
            ),
            Some((HedgeCueKind::Hedge, "may".into()))
        );
    }

    #[test]
    fn a_report_without_an_anchor_has_no_scope() {
        assert_eq!(find("This may not matter", "", &["Cisco"]), None);
    }

    #[test]
    fn the_rule_file_needs_a_window_and_non_empty_cues() {
        let bad = SHIPPED_HEDGE_RULES.replace("\"window\": 5", "\"window\": 0");
        assert!(HedgeRules::from_json(&bad).is_err());
        let empty = SHIPPED_HEDGE_RULES.replace("\"likely\"", "\"--\"");
        assert!(HedgeRules::from_json(&empty).is_err());
        let vague = SHIPPED_HEDGE_RULES.replace("not independently confirmed", "unverified");
        assert!(HedgeRules::from_json(&vague).is_err());
    }
}
