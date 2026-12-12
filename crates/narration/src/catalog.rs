//! The reviewed sentence catalog (`production/narration/catalog.json`).

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::forecast::{ForecastLexicon, SHIPPED_FORECAST_LEXICON};
use crate::format::Slot;
use crate::lexicon::Lexicon;
use crate::vocabulary::Vocabulary;

/// The vocabulary file, beside the catalog in the same directory.
pub const VOCABULARY_FILE: &str = "vocabulary.json";

/// How a template's claim is attributed on air.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Attribution {
    /// Local station phrasing: no external fact.
    None,
    /// States an external fact and names its source in `{source}`/`{sources}`.
    Source,
    /// A derived assessment or station statement, attributed via `{station}`.
    Station,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTemplate {
    id: String,
    text: String,
    fields: Vec<String>,
    attribution: Attribution,
    // The v0.21 authorization class and binding note are contract data for
    // the design tools; speech never branches on them (docs/08 "v0.21
    // conformance", C1 and C10).
    #[serde(rename = "authorization")]
    _authorization: String,
    #[serde(rename = "dynamic_binding")]
    _dynamic_binding: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Literal(String),
    Slot(String),
}

#[derive(Debug, Clone)]
pub struct Template {
    pub id: String,
    pub family: String,
    pub text: String,
    pub fields: Vec<String>,
    pub attribution: Attribution,
    parts: Vec<Part>,
}

#[derive(Debug, Clone)]
pub struct Catalog {
    templates: BTreeMap<String, Template>,
    pub vocabulary: Vocabulary,
    /// SHA-256 of the catalog file, the vocabulary file and the forecast
    /// lexicon: the template version in speech cache keys.
    pub digest: String,
}

/// Split template text into literals and `{slot}` references. Braces must
/// pair and slot names are lowercase identifiers.
fn parse(text: &str) -> Result<Vec<Part>, String> {
    let mut parts = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        if rest[..open].contains('}') {
            return Err("unmatched '}'".into());
        }
        if open > 0 {
            parts.push(Part::Literal(rest[..open].to_string()));
        }
        let close = rest[open..].find('}').ok_or("unmatched '{'")? + open;
        let name = &rest[open + 1..close];
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') {
            return Err(format!("bad slot name {name:?}"));
        }
        parts.push(Part::Slot(name.to_string()));
        rest = &rest[close + 1..];
    }
    if rest.contains('}') {
        return Err("unmatched '}'".into());
    }
    if !rest.is_empty() {
        parts.push(Part::Literal(rest.to_string()));
    }
    Ok(parts)
}

impl Template {
    /// Slot names in order of first use.
    #[must_use]
    pub fn slots(&self) -> Vec<&str> {
        let mut v: Vec<&str> = Vec::new();
        for p in &self.parts {
            if let Part::Slot(s) = p
                && !v.contains(&s.as_str())
            {
                v.push(s);
            }
        }
        v
    }

    /// Fill the template. Returns `(caption, spoken)`, or `None` if any slot
    /// has no value. The caption uses display values and the literal text;
    /// the spoken form uses spoken values and the lexicon on literal text.
    #[must_use]
    pub fn render(&self, lexicon: &Lexicon, slots: &[(&str, &Slot)]) -> Option<(String, String)> {
        let mut caption = String::new();
        let mut spoken = String::new();
        for part in &self.parts {
            match part {
                Part::Literal(l) => {
                    caption.push_str(l);
                    spoken.push_str(&lexicon.apply(l));
                }
                Part::Slot(name) => {
                    let (_, slot) = slots.iter().find(|(n, _)| n == name)?;
                    caption.push_str(&slot.display);
                    spoken.push_str(&slot.spoken);
                }
            }
        }
        if caption.trim().is_empty() {
            return None;
        }
        Some((tidy(&caption), tidy(&spoken)))
    }
}

/// A slot that already ends a sentence must not produce doubled punctuation,
/// and a sentence that opens with a slot ("the CVE Program reports") starts
/// with a capital.
fn tidy(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    if let Some(first) = chars.next() {
        out.extend(first.to_uppercase());
    }
    let s = chars.as_str();
    let mut prev = out.chars().next_back().unwrap_or(' ');
    for c in s.chars() {
        if c == '.' && matches!(prev, '.' | '?' | '!') {
            continue;
        }
        out.push(c);
        prev = c;
    }
    out
}

impl Catalog {
    /// Load the catalog at `path` and the vocabulary file beside it.
    pub fn load(path: &Path) -> Result<Self, Vec<String>> {
        let read = |p: &Path| std::fs::read(p).map_err(|e| vec![format!("{}: {e}", p.display())]);
        let bytes = read(path)?;
        let vocabulary = read(&path.with_file_name(VOCABULARY_FILE))?;
        Self::from_bytes(&bytes, &vocabulary)
    }

    /// Parse and validate. Every problem is reported; a catalog with any
    /// problem is not usable.
    pub fn from_bytes(bytes: &[u8], vocabulary_bytes: &[u8]) -> Result<Self, Vec<String>> {
        let vocabulary = Vocabulary::from_bytes(vocabulary_bytes).map_err(|e| vec![e])?;
        let raw: BTreeMap<String, Vec<RawTemplate>> =
            serde_json::from_slice(bytes).map_err(|e| vec![e.to_string()])?;
        let mut errors = Vec::new();
        let mut templates = BTreeMap::new();
        for (family, list) in raw {
            for t in list {
                let parts = match parse(&t.text) {
                    Ok(p) => p,
                    Err(e) => {
                        errors.push(format!("{}: {e}", t.id));
                        continue;
                    }
                };
                let tpl = Template {
                    id: t.id.clone(),
                    family: family.clone(),
                    text: t.text,
                    fields: t.fields,
                    attribution: t.attribution,
                    parts,
                };
                if !tpl.id.starts_with(&format!("{family}.")) {
                    errors.push(format!("{}: id does not belong to family {family}", tpl.id));
                }
                let used = tpl.slots();
                for f in &tpl.fields {
                    if !used.contains(&f.as_str()) {
                        errors.push(format!("{}: field {f} is declared but not used", tpl.id));
                    }
                }
                for s in &used {
                    if !tpl.fields.iter().any(|f| f == s) {
                        errors.push(format!("{}: slot {{{s}}} is not declared", tpl.id));
                    }
                }
                let mut sorted = tpl.fields.clone();
                sorted.sort();
                sorted.dedup();
                if sorted.len() != tpl.fields.len() {
                    errors.push(format!("{}: duplicate field declaration", tpl.id));
                }
                let has = |n: &str| used.contains(&n);
                let sourced = has("source") || has("sources");
                let ok = match tpl.attribution {
                    Attribution::Source => sourced,
                    Attribution::Station => has("station"),
                    Attribution::None => !sourced && !has("station"),
                };
                if !ok {
                    errors.push(format!("{}: attribution does not match its slots", tpl.id));
                }
                if templates.insert(tpl.id.clone(), tpl).is_some() {
                    errors.push(format!("{}: duplicate id", t.id));
                }
            }
        }
        // Weather words in a template's own text need a reviewed class.
        errors.extend(ForecastLexicon::builtin().check_catalog(templates.values()));
        if !errors.is_empty() {
            return Err(errors);
        }
        let digest = station_contracts::observation::lower_hex(
            &Sha256::new()
                .chain_update(bytes)
                .chain_update(vocabulary_bytes)
                .chain_update(SHIPPED_FORECAST_LEXICON)
                .finalize(),
        );
        Ok(Catalog {
            templates,
            vocabulary,
            digest,
        })
    }

    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Template> {
        self.templates.get(id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Template> {
        self.templates.values()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.templates.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.templates.is_empty()
    }
}
