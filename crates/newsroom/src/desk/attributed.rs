//! Attributed-report briefs: admission of a cluster under a reviewed
//! template (`production/news-briefs.json`), and the words its headline
//! is filled with. Nothing here copies a report's wording: only names the
//! station already knows, CVE ids and the outlets' registry names.

use station_contracts::publication::vendor_product;

use super::{Plan, Report, Vocabulary};
use crate::derive::Deriver;
use crate::relevance::{positions, words};

/// "A", "A and B", or the first `named` outlets and the count of the rest
/// ("A, B and 2 other outlets"). `named` is the display-credit allowance,
/// so every outlet a brief names is among the item's shown credits and
/// none of them is left to the overflow (02 "Resolver contract" step 3).
pub(super) fn outlet_list(names: &[String], named: usize) -> String {
    let named = named.max(1);
    match names {
        [] => String::new(),
        [one] => one.clone(),
        _ if names.len() <= named => format!(
            "{} and {}",
            names[..names.len() - 1].join(", "),
            names[names.len() - 1]
        ),
        _ => {
            let rest = names.len() - named;
            let others = if rest == 1 {
                "other outlet"
            } else {
                "other outlets"
            };
            format!("{} and {rest} {others}", names[..named].join(", "))
        }
    }
}

/// Words as published (case kept), split as `relevance::words` splits.
fn cased_words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// The one product of `vendor` that the reports name with its published
/// capitalisation, joined to the vendor; `None` when they name none or
/// several. A name inside a longer matched name does not count again.
pub(super) fn named_product(
    vendor: &str,
    texts: &[String],
    vocabulary: &Vocabulary,
) -> Option<String> {
    let texts: Vec<Vec<String>> = texts.iter().map(|t| cased_words(t)).collect();
    let mut found: Vec<Vec<String>> = Vec::new();
    for (_, name, owner) in vocabulary {
        if !owner.eq_ignore_ascii_case(vendor) || name.eq_ignore_ascii_case(vendor) {
            continue;
        }
        let cased = cased_words(name);
        let named = texts.iter().any(|t| !positions(t, &cased).is_empty());
        if named && !found.iter().any(|f| !positions(f, &cased).is_empty()) {
            found.push(cased);
        }
    }
    match found.as_slice() {
        [one] => vendor_product(Some(vendor), Some(&one.join(" "))),
        _ => None,
    }
}

impl<'a> Deriver<'a> {
    /// A template plan for a cluster whose lead names a known entity under
    /// a reviewed topic, with the members whose own report passes the same
    /// checks; the rest stay discovery-only with their reason.
    pub(super) fn template_plan(
        &mut self,
        cluster: &[usize],
        reports: &[Report<'a>],
        vocabulary: &Vocabulary,
    ) -> Option<(Plan<'a>, Vec<usize>)> {
        let lead = &reports[cluster[0]];
        let excerpt = |r: &Report<'_>| r.news.excerpt.clone().unwrap_or_default();
        let title = &lead.news.title;
        if let Some(why) = self.cfg.briefs.blocked(title, &excerpt(lead)) {
            return self.discovery_only(cluster, reports, &format!("discovery_only:{why}"));
        }
        let Some(template) = self.cfg.briefs.template(title).cloned() else {
            return self.discovery_only(cluster, reports, "discovery_only:no_template");
        };
        let text = words(title);
        let Some((entity_words, entity, vendor)) = vocabulary
            .iter()
            .find(|(w, _, _)| !positions(&text, w).is_empty())
        else {
            return self.discovery_only(cluster, reports, "discovery_only:no_entity");
        };
        // A cue scoped to what the brief would state (its entity, its topic,
        // a security term) would be flattened by the template.
        let anchors: Vec<&[String]> = std::iter::once(entity_words.as_slice())
            .chain(template.terms())
            .chain(self.cfg.relevance.security_terms())
            .collect();
        // A member is credited only for what its own title reports: the
        // same reviewed topic, so a fix for an update-caused fault is never
        // credited as new security updates.
        let verdicts: Vec<(usize, Option<String>)> = cluster
            .iter()
            .map(|&i| {
                let r = &reports[i];
                let excerpt = excerpt(r);
                let why = self
                    .cfg
                    .briefs
                    .blocked(&r.news.title, &excerpt)
                    .or_else(|| {
                        let own = self.cfg.briefs.template(&r.news.title);
                        (own.map(|t| &t.topic) != Some(&template.topic))
                            .then(|| "topic_mismatch".to_string())
                    })
                    .or_else(|| {
                        let cue = self.cfg.hedges.find(&r.news.title, &excerpt, &anchors)?;
                        Some(format!("{}:{}", cue.kind.reason(), cue.cue))
                    });
                (i, why.map(|w| format!("discovery_only:{w}")))
            })
            .collect();
        if let (_, Some(why)) = &verdicts[0] {
            return self.discovery_only(cluster, reports, why);
        }
        let mut kept = Vec::new();
        for (i, why) in verdicts {
            match why {
                Some(why) => {
                    self.rejected.insert((reports[i].obs.evidence_id(), why));
                }
                None => kept.push(i),
            }
        }
        let plan = Plan::Template {
            template,
            entity: entity.clone(),
            vendor: vendor.clone(),
        };
        Some((plan, kept))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(n: usize) -> Vec<String> {
        ["The Record", "BBC News", "WIRED", "NPR"][..n]
            .iter()
            .map(|s| (*s).to_string())
            .collect()
    }

    #[test]
    fn outlets_are_listed_up_to_the_credit_allowance_then_counted() {
        assert_eq!(outlet_list(&names(1), 2), "The Record");
        assert_eq!(outlet_list(&names(2), 2), "The Record and BBC News");
        assert_eq!(
            outlet_list(&names(3), 2),
            "The Record, BBC News and 1 other outlet"
        );
        assert_eq!(
            outlet_list(&names(4), 2),
            "The Record, BBC News and 2 other outlets"
        );
        assert_eq!(outlet_list(&names(3), 3), "The Record, BBC News and WIRED");
    }

    fn vocabulary() -> Vec<(Vec<String>, String, String)> {
        let mut v: Vec<_> = [
            ("Microsoft", "Microsoft"),
            ("Exchange Server", "Microsoft"),
            ("Exchange", "Microsoft"),
            ("Teams", "Microsoft"),
            ("Windows", "Microsoft"),
            ("Kernel", "Linux"),
        ]
        .iter()
        .map(|(n, v)| (words(n), (*n).to_string(), (*v).to_string()))
        .collect();
        v.sort_by_key(|(w, n, _)| (std::cmp::Reverse(w.len()), n.clone()));
        v
    }

    #[test]
    fn the_product_is_named_only_when_the_reports_name_exactly_one() {
        let v = vocabulary();
        let texts = |t: &[&str]| t.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        assert_eq!(
            named_product(
                "Microsoft",
                &texts(&["Microsoft fixes flaw", "The bug is in Exchange Server."]),
                &v
            )
            .as_deref(),
            Some("Microsoft Exchange Server"),
            "a name inside a longer one counts once"
        );
        assert_eq!(
            named_product("Microsoft", &texts(&["Fixes for Windows and Exchange"]), &v),
            None,
            "two products: the vendor alone"
        );
        assert_eq!(
            named_product("Microsoft", &texts(&["Advice for security teams"]), &v),
            None,
            "a lower-case common word is not the product"
        );
        assert_eq!(
            named_product("Linux", &texts(&["A Kernel bug"]), &v).as_deref(),
            Some("Linux Kernel")
        );
    }
}
