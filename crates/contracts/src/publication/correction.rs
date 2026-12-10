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
        // A parenthesis that is not a vector stays.
        assert_eq!(
            without_vectors("Exchange (on premises)"),
            "Exchange (on premises)"
        );
    }
}
