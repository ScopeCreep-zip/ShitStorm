//! How a correction may air.

use super::CorrectionItem;

/// `text` without the parenthesised CVSS vectors earlier releases put in
/// correction statements ("9.8 (\"CVSS:3.1/AV:N/…\")"), quoted or not.
fn without_vectors(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find(" (") {
        let Some(close) = rest[open..].find(')').map(|i| open + i) else {
            break;
        };
        out.push_str(&rest[..open]);
        if !rest[open..close].contains("CVSS:") {
            out.push_str(&rest[open..=close]);
        }
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out
}

impl CorrectionItem {
    /// The correction as it may air: its statements without raw CVSS
    /// vectors; `None` when, with them gone, nothing the station said
    /// changed (a vector's temporal metrics revised under an unchanged
    /// score). The stored record is kept as issued.
    #[must_use]
    pub fn aired_form(&self) -> Option<Self> {
        let withdrawn = without_vectors(&self.withdrawn);
        let replacement = self.replacement.as_deref().map(without_vectors);
        if replacement.as_deref() == Some(withdrawn.as_str()) {
            return None;
        }
        Some(Self {
            withdrawn,
            replacement,
            ..self.clone()
        })
    }
}

impl CorrectionItem {
    /// The correction as one sentence holding the old and the new claim
    /// (04 "persistent correction strip with explicit old/new claim"),
    /// shown still: "CVE-1: CVSS 3.1 base score corrected from 9.8 to
    /// 7.2". The words both statements share are said once; the subject
    /// before ": " leads when both name it.
    #[must_use]
    pub fn sentence(&self) -> String {
        let Some(replacement) = self.replacement.as_deref() else {
            return format!("{}: withdrawn, with no replacement issued", self.withdrawn);
        };
        let (subject, was, now) = match (
            self.withdrawn.split_once(": "),
            replacement.split_once(": "),
        ) {
            (Some((a, was)), Some((b, now))) if a == b => (Some(a), was, now),
            _ => (None, self.withdrawn.as_str(), replacement),
        };
        // Two prose statements with no words in common at either end
        // read as a new statement and the one it withdraws, not as one
        // claim "corrected from" one whole sentence to another.
        let (first_was, first_now) = (was.split(' ').next(), now.split(' ').next());
        let (last_was, last_now) = (was.rsplit(' ').next(), now.rsplit(' ').next());
        if subject.is_none() && first_was != first_now && last_was != last_now {
            return format!("{} Withdrawn: {}", stop(now), stop(was));
        }
        let (facts_was, facts_now): (Vec<&str>, Vec<&str>) =
            (was.split("; ").collect(), now.split("; ").collect());
        let changes: Vec<String> = if facts_was.len() == facts_now.len() {
            facts_was
                .iter()
                .zip(&facts_now)
                .filter(|(a, b)| a != b)
                .map(|(a, b)| change(a, b))
                .collect()
        } else {
            vec![change(was, now)]
        };
        let mut out = String::new();
        if let Some(subject) = subject {
            out.push_str(subject);
            out.push_str(": ");
        }
        out.push_str(&changes.join("; "));
        out
    }
}

/// `text` ending as a sentence.
fn stop(text: &str) -> String {
    if text.ends_with(['.', '!', '?']) {
        text.to_string()
    } else {
        format!("{text}.")
    }
}

/// One changed fact: the words both forms share said once around
/// "corrected from <old> to <new>".
fn change(was: &str, now: &str) -> String {
    let was: Vec<&str> = was.split(' ').collect();
    let now: Vec<&str> = now.split(' ').collect();
    let head = was.iter().zip(&now).take_while(|(a, b)| a == b).count();
    let tail = was[head..]
        .iter()
        .rev()
        .zip(now[head..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let changed = |w: &[&str]| {
        let text = w.join(" ");
        if text.is_empty() {
            "nothing stated".to_string()
        } else {
            text
        }
    };
    let mut out = String::new();
    if head > 0 {
        out.push_str(&was[..head].join(" "));
        out.push(' ');
    }
    out.push_str("corrected from ");
    out.push_str(&changed(&was[head..was.len() - tail]));
    out.push_str(" to ");
    out.push_str(&changed(&now[head..now.len() - tail]));
    if tail > 0 {
        out.push(' ');
        out.push_str(&was[was.len() - tail..].join(" "));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(withdrawn: &str, replacement: &str) -> CorrectionItem {
        CorrectionItem {
            correction_id: "corr-1".into(),
            withdrawn: withdrawn.into(),
            replacement: Some(replacement.into()),
            ..CorrectionItem::default()
        }
    }

    #[test]
    fn a_stored_vector_only_correction_leaves_the_air() {
        // As issued on 10 December 2026 (corr-f1a0e85069f07a98).
        let item = stored(
            "CVE-2026-142748: CVSS 3.1 9.8 (\"CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:H/E:U/RL:O/RC:C\")",
            "CVE-2026-142748: CVSS 3.1 9.8 (CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:H/E:F/RL:O/RC:C)",
        );
        assert_eq!(item.aired_form(), None);
    }

    #[test]
    fn a_stored_score_correction_airs_without_its_vectors() {
        let item = stored(
            "CVE-1: CVSS 3.1 9.8 (\"CVSS:3.1/AV:N\"); EPSS 0.1 on 2026-12-09",
            "CVE-1: CVSS 3.1 7.2 (CVSS:3.1/AV:L); EPSS 0.2 on 2026-12-09",
        );
        let aired = item.aired_form().unwrap();
        assert_eq!(
            aired.withdrawn,
            "CVE-1: CVSS 3.1 9.8; EPSS 0.1 on 2026-12-09"
        );
        assert_eq!(
            aired.replacement.as_deref(),
            Some("CVE-1: CVSS 3.1 7.2; EPSS 0.2 on 2026-12-09")
        );
        assert_eq!(
            aired.sentence(),
            "CVE-1: CVSS 3.1 corrected from 9.8 to 7.2; EPSS corrected from 0.1 to 0.2 on 2026-12-09"
        );
        // A parenthesis that is not a vector stays.
        assert_eq!(
            without_vectors("Exchange (on premises)"),
            "Exchange (on premises)"
        );
    }

    #[test]
    fn a_correction_is_one_sentence_with_the_old_and_the_new_claim() {
        let score = stored(
            "CVE-2026-0001: CVSS 3.1 base score 9.8",
            "CVE-2026-0001: CVSS 3.1 base score 7.2",
        );
        assert_eq!(
            score.sentence(),
            "CVE-2026-0001: CVSS 3.1 base score corrected from 9.8 to 7.2"
        );
        let rejected = stored(
            "CVE-1: reported as a published CVE record",
            "CVE-1: the CVE record was rejected",
        );
        assert_eq!(
            rejected.sentence(),
            "CVE-1: corrected from reported as a published CVE record to the CVE record was rejected"
        );
        let prose = stored(
            "An earlier report said the flaw affected VPN Concentrator.",
            "The affected product is Edge Gateway",
        );
        assert_eq!(
            prose.sentence(),
            "The affected product is Edge Gateway. Withdrawn: An earlier report said the flaw affected VPN Concentrator."
        );
        let withdrawn = CorrectionItem {
            replacement: None,
            ..stored("Example advisory: published advisory", "")
        };
        assert_eq!(
            withdrawn.sentence(),
            "Example advisory: published advisory: withdrawn, with no replacement issued"
        );
    }
}
