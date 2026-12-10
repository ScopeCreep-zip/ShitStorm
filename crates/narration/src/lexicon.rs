//! The pronunciation lexicon: reviewed token-boundary substitutions applied
//! to spoken text only. Captions are never modified.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::format;

#[derive(Debug, Deserialize)]
struct LexiconFile {
    version: u32,
    locale: String,
    overrides: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct Lexicon {
    pub version: u32,
    pub locale: String,
    /// Longest key first, so the longest match wins.
    entries: Vec<(String, String)>,
    /// SHA-256 of the lexicon file; part of the speech cache key.
    pub digest: String,
}

fn boundary(c: Option<char>) -> bool {
    c.is_none_or(|c| !c.is_alphanumeric())
}

impl Lexicon {
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::from_bytes(&bytes)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let file: LexiconFile = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let mut entries: Vec<(String, String)> = Vec::new();
        for (k, v) in file.overrides {
            if k.trim() != k || k.is_empty() || format::clean_text(&v, 120).is_none() {
                return Err(format!("lexicon entry {k:?} is not plain bounded text"));
            }
            entries.push((k, v));
        }
        entries.sort_by(|a, b| {
            b.0.chars()
                .count()
                .cmp(&a.0.chars().count())
                .then(a.0.cmp(&b.0))
        });
        let digest = station_contracts::observation::lower_hex(&Sha256::digest(bytes));
        Ok(Lexicon {
            version: file.version,
            locale: file.locale,
            entries,
            digest,
        })
    }

    /// Spoken form of `text`: CVE identifiers are read by the CVE rule and
    /// lexicon keys are replaced where they stand as whole tokens (case
    /// sensitive, longest match first). Everything else passes through
    /// unchanged, so negations and qualifiers are never touched.
    #[must_use]
    pub fn apply(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len() + 16);
        let mut prev: Option<char> = None;
        let mut rest = text;
        'outer: while let Some(c) = rest.chars().next() {
            if boundary(prev) && c.is_alphanumeric() {
                // A CVE identifier is one token.
                let token_len = rest
                    .char_indices()
                    .find(|(_, ch)| !(ch.is_ascii_alphanumeric() || *ch == '-'))
                    .map_or(rest.len(), |(i, _)| i);
                let token = rest[..token_len].trim_end_matches('-');
                if let Some(spoken) = format::cve_spoken(token) {
                    out.push_str(&spoken);
                    prev = token.chars().next_back();
                    rest = &rest[token.len()..];
                    continue;
                }
                for (key, value) in &self.entries {
                    if rest.starts_with(key.as_str()) && boundary(rest[key.len()..].chars().next())
                    {
                        out.push_str(value);
                        prev = key.chars().next_back();
                        rest = &rest[key.len()..];
                        continue 'outer;
                    }
                }
            }
            out.push(c);
            prev = Some(c);
            rest = &rest[c.len_utf8()..];
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lex() -> Lexicon {
        Lexicon::from_bytes(
            br#"{"version":1,"locale":"en-US","overrides":{
            "CVE":"C V E","XZ":"X Z","XZ Utils":"X Z utilities","SQL":"S Q L","SaaS":"sass",
            "KEV":"known exploited vulnerabilities catalog","ML-KEM":"M L Kem","DNS":"D N S"}}"#,
        )
        .unwrap()
    }

    #[test]
    fn replaces_whole_tokens_only() {
        let l = lex();
        assert_eq!(l.apply("A SQL flaw"), "A S Q L flaw");
        assert_eq!(
            l.apply("MySQL and SQLite and NoSQL"),
            "MySQL and SQLite and NoSQL"
        );
        assert_eq!(l.apply("SQL."), "S Q L.");
        assert_eq!(l.apply("(DNS)"), "(D N S)");
        assert_eq!(l.apply("DNSSEC"), "DNSSEC");
        assert_eq!(l.apply("sql"), "sql", "case sensitive");
        assert_eq!(l.apply("SaaS provider"), "sass provider");
    }

    #[test]
    fn longest_match_wins() {
        let l = lex();
        assert_eq!(l.apply("XZ Utils backdoor"), "X Z utilities backdoor");
        assert_eq!(l.apply("XZ backdoor"), "X Z backdoor");
        assert_eq!(l.apply("XZ Utilsx"), "X Z Utilsx");
        assert_eq!(l.apply("ML-KEM adoption"), "M L Kem adoption");
    }

    #[test]
    fn cve_ids_use_the_cve_rule_not_the_acronym_entry() {
        let l = lex();
        assert_eq!(
            l.apply("Patch for CVE-2026-12345, now."),
            "Patch for C V E twenty twenty-six, one two three four five, now."
        );
        assert_eq!(l.apply("a CVE record"), "a C V E record");
        // Not a valid identifier: the acronym entry applies and digits stay.
        assert_eq!(l.apply("CVE-26-1"), "C V E-26-1");
    }

    #[test]
    fn negation_and_uncertainty_pass_through() {
        let l = lex();
        let s = "Exploitation has not been established and may never be; no KEV entry.";
        let spoken = l.apply(s);
        for w in ["not", "may", "never", "no"] {
            assert!(
                spoken.split(|c: char| !c.is_alphanumeric()).any(|t| t == w),
                "{w}"
            );
        }
        assert!(spoken.ends_with("no known exploited vulnerabilities catalog entry."));
    }

    #[test]
    fn production_lexicon_loads() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let l = Lexicon::load(&root.join(crate::LEXICON_PATH)).unwrap();
        assert_eq!(l.locale, "en-US");
        assert_eq!(l.digest.len(), 64);
        assert_eq!(l.apply("CISA and NIST on TLS"), "Sissa and Nist on T L S");
    }

    #[test]
    fn hostile_lexicon_is_refused() {
        assert!(
            Lexicon::from_bytes(br#"{"version":1,"locale":"en-US","overrides":{"X":"<speak>"}}"#)
                .is_err()
        );
        assert!(
            Lexicon::from_bytes(
                br#"{"version":1,"locale":"en-US","overrides":{"X":"see http://x"}}"#
            )
            .is_err()
        );
    }
}
