//! The static public site: HTML pages and RSS 2.0, Atom and JSON Feed
//! syndication of the current report and its corrections.
//!
//! Every text node and attribute value is escaped. Links are either relative
//! paths inside the site or `https://` public locators with
//! `rel="nofollow noopener noreferrer"` and no referrer. No public origin is
//! configured (the separate publisher owns it), so feed links are relative
//! to the site root and feed ids are `urn:` identifiers.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde_json::{Value, json};
use station_contracts::aired::AiredStatus;
use station_contracts::publication::{CorrectionItem, Credit, Publication};

use super::project::headline;
use super::{AdvisoryEntry, ReportSummary};
use crate::claims::ClaimRecord;
use crate::timeutil::{day_of, format_day, format_rfc3339};

pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// A link inside the site. `path` is one of the site's own relative paths.
fn internal(path: &str, text: &str) -> String {
    format!("<a href=\"{}\">{}</a>", escape(path), escape(text))
}

/// A link to a source's public page; plain text unless it is `https://`.
fn external(url: Option<&str>, text: &str) -> String {
    match url.filter(|u| u.starts_with("https://")) {
        Some(u) => format!(
            "<a href=\"{}\" rel=\"nofollow noopener noreferrer\" referrerpolicy=\"no-referrer\">{}</a>",
            escape(u),
            escape(text)
        ),
        None => escape(text),
    }
}

fn page(station: &str, title: &str, depth: usize, body: &str) -> String {
    let up = "../".repeat(depth);
    let nav = [
        ("index.html", "Current report"),
        ("history.html", "History"),
        ("advisories.html", "Advisories"),
        ("corrections.html", "Corrections"),
        ("methodology.html", "Methodology"),
        ("credits.html", "Credits"),
    ]
    .iter()
    .map(|(p, t)| internal(&format!("{up}{p}"), t))
    .collect::<Vec<_>>()
    .join(" | ");
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"referrer\" content=\"no-referrer\">\n\
         <title>{} — {}</title>\n</head>\n<body>\n<nav>{nav}</nav>\n<h1>{}</h1>\n{body}\n</body>\n</html>\n",
        escape(station),
        escape(title),
        escape(title)
    )
}

fn claim_html(claim: &ClaimRecord, credits: &BTreeMap<&str, &Credit>) -> String {
    let mut out = format!(
        "<li><p>{}</p><p>Status: {}",
        escape(&claim.text),
        escape(claim.verification)
    );
    if let Some(by) = &claim.derived_by {
        let _ = write!(out, "; derived by {}", escape(by));
    }
    out.push_str("</p>");
    let names: Vec<String> = claim
        .credits
        .iter()
        .filter_map(|c| credits.get(c.credit_id.as_str()))
        .map(|c| {
            let when = c
                .evidence_unix
                .map_or_else(|| "undated".into(), format_rfc3339);
            let label = match &c.advisory_id {
                Some(a) => format!("{} {a} ({when})", c.display_name),
                None => format!("{} ({when})", c.display_name),
            };
            external(c.public_url.as_deref(), &label)
        })
        .collect();
    if !names.is_empty() {
        let _ = write!(out, "<p>Sources: {}</p>", names.join("; "));
    }
    if !claim.evidence_ids.is_empty() {
        let _ = write!(
            out,
            "<p>Evidence: {}</p>",
            escape(&claim.evidence_ids.join(", "))
        );
    }
    out.push_str("</li>");
    out
}

fn correction_html(c: &CorrectionItem) -> String {
    let mut out = format!(
        "<li><p>A correction to an earlier report, issued {}.</p><p>Was: {}</p>",
        escape(&format_rfc3339(c.issued_unix)),
        escape(&c.withdrawn)
    );
    if let Some(r) = &c.replacement {
        let _ = write!(out, "<p>Now: {}</p>", escape(r));
    }
    if let (Some(id), Some(rev)) = (&c.prior_publication_id, c.prior_revision) {
        let _ = write!(
            out,
            "<p>Corrects {} revision {}: {}</p>",
            escape(id),
            rev,
            internal(&format!("revisions/{rev}.json"), "as published")
        );
    }
    match &c.aired {
        AiredStatus::Aired(a) => {
            let _ = write!(
                out,
                "<p>Last aired in {} revision {}, {}.</p>",
                escape(&a.publication_id),
                a.publication_revision,
                escape(&format_rfc3339(a.aired_unix))
            );
        }
        AiredStatus::NotYetAired => {
            out.push_str("<p>The corrected statement had not yet aired.</p>");
        }
        AiredStatus::Unknown => {}
    }
    out.push_str("</li>");
    out
}

pub struct Site<'a> {
    pub station: &'a str,
    pub publication: &'a Publication,
    pub claims: &'a [ClaimRecord],
    pub archive: &'a [CorrectionItem],
    pub history: &'a [ReportSummary],
    pub advisories: &'a [AdvisoryEntry],
    pub methodology: &'a Value,
    pub credits: &'a Value,
    pub now: i64,
}

impl Site<'_> {
    /// Every HTML page and feed, as (relative path, contents).
    pub fn files(&self) -> Vec<(String, String)> {
        let mut out = vec![
            ("index.html".to_string(), self.index()),
            ("corrections.html".into(), self.corrections()),
            ("methodology.html".into(), self.methodology_page()),
            ("credits.html".into(), self.credits_page()),
            ("history.html".into(), self.history_page()),
            ("advisories.html".into(), self.advisories_page()),
            ("feed.xml".into(), self.rss()),
            ("atom.xml".into(), self.atom()),
            ("feed.json".into(), self.json_feed()),
        ];
        for (day, reports) in self.days() {
            let items = reports
                .iter()
                .map(|r| {
                    format!(
                        "<li>{} — {}</li>",
                        escape(&format_rfc3339(r.created_unix)),
                        internal(
                            &format!("../revisions/{}.json", r.revision),
                            &format!("revision {}", r.revision)
                        )
                    )
                })
                .collect::<Vec<_>>()
                .concat();
            let body = format!("<ul>{items}</ul>");
            out.push((
                format!("archive/{day}.html"),
                page(self.station, &format!("Reports of {day}"), 1, &body),
            ));
        }
        out
    }

    /// Retained reports per UTC day, oldest day first.
    pub fn days(&self) -> BTreeMap<String, Vec<&ReportSummary>> {
        let mut days: BTreeMap<String, Vec<&ReportSummary>> = BTreeMap::new();
        for r in self.history {
            days.entry(format_day(day_of(r.created_unix)))
                .or_default()
                .push(r);
        }
        days
    }

    fn credit_map(&self) -> BTreeMap<&str, &Credit> {
        self.publication
            .credits
            .iter()
            .map(|c| (c.id.as_str(), c))
            .collect()
    }

    fn index(&self) -> String {
        let p = self.publication;
        let stale = !p.is_current(self.now);
        let credits = self.credit_map();
        let claims: String = self
            .claims
            .iter()
            .map(|c| claim_html(c, &credits))
            .collect();
        let corrections: String = p.views.corrections.iter().map(correction_html).collect();
        let body = format!(
            "<p>Report {} revision {}, assessed {}, valid until {}. Status at {}: {}. \
             The live airing status is published beside this site as airing.json.</p>\n<h2>Claims</h2>\n<ul>{claims}</ul>\n<h2>Corrections</h2>\n<ul>{corrections}</ul>",
            escape(&p.publication_id),
            p.revision,
            escape(&format_rfc3339(p.created_unix)),
            escape(&format_rfc3339(p.valid_until_unix)),
            escape(&format_rfc3339(self.now)),
            if stale { "stale" } else { "current" },
        );
        page(self.station, &headline(p), 0, &body)
    }

    fn corrections(&self) -> String {
        let items: String = self.archive.iter().rev().map(correction_html).collect();
        page(self.station, "Corrections", 0, &format!("<ul>{items}</ul>"))
    }

    fn methodology_page(&self) -> String {
        let mut body = format!(
            "<p>Methodology version {}.</p>",
            escape(
                self.methodology["methodology_version"]
                    .as_str()
                    .unwrap_or("")
            )
        );
        for s in self.methodology["sections"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let _ = write!(
                body,
                "<h2>{}</h2><p>{}</p>",
                escape(s["heading"].as_str().unwrap_or("")),
                escape(s["text"].as_str().unwrap_or(""))
            );
        }
        page(self.station, "Methodology", 0, &body)
    }

    fn credits_page(&self) -> String {
        let items = self.credits["credits"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| {
                let s = |k: &str| c[k].as_str().unwrap_or("");
                let mut li = format!(
                    "<li>{} ({}){} — {}",
                    external(c["source"].as_str(), s("title")),
                    escape(s("kind")),
                    c["author"]
                        .as_str()
                        .map(|a| format!(" by {}", escape(a)))
                        .unwrap_or_default(),
                    escape(s("license"))
                );
                if let Some(t) = c["credit_text"].as_str() {
                    let _ = write!(li, "<br>{}", escape(t));
                }
                li.push_str("</li>");
                li
            })
            .collect::<Vec<_>>()
            .concat();
        page(
            self.station,
            "Asset and music credits",
            0,
            &format!("<ul>{items}</ul>"),
        )
    }

    fn history_page(&self) -> String {
        let items = self
            .days()
            .keys()
            .rev()
            .map(|day| format!("<li>{}</li>", internal(&format!("archive/{day}.html"), day)))
            .collect::<Vec<_>>()
            .concat();
        page(self.station, "History", 0, &format!("<ul>{items}</ul>"))
    }

    fn advisories_page(&self) -> String {
        let items = self
            .advisories
            .iter()
            .map(|a| {
                format!(
                    "<li>{} — {} ({})</li>",
                    escape(&format_rfc3339(a.first_unix)),
                    escape(&a.text),
                    internal(
                        &format!("revisions/{}.json", a.first_revision),
                        &format!("revision {}", a.first_revision)
                    )
                )
            })
            .collect::<Vec<_>>()
            .concat();
        page(
            self.station,
            "Advisory index",
            0,
            &format!("<ul>{items}</ul>"),
        )
    }

    /// Feed entries: the current report's claims, then the corrections it
    /// carries. (id, title, text, time)
    fn entries(&self) -> Vec<(String, String, String, i64)> {
        let p = self.publication;
        let mut out: Vec<(String, String, String, i64)> = self
            .claims
            .iter()
            .map(|c| {
                (
                    format!("urn:packetweather:claim:{}", c.claim_id),
                    c.text.chars().take(120).collect(),
                    c.text.clone(),
                    p.created_unix,
                )
            })
            .collect();
        for c in &p.views.corrections {
            let text = match &c.replacement {
                Some(r) => format!("Was: {} Now: {r}", c.withdrawn),
                None => format!("Withdrawn: {}", c.withdrawn),
            };
            out.push((
                format!("urn:packetweather:correction:{}", c.correction_id),
                "Correction to an earlier report".into(),
                text,
                c.issued_unix,
            ));
        }
        out
    }

    fn rss(&self) -> String {
        let items = self
            .entries()
            .iter()
            .map(|(id, title, text, at)| {
                format!(
                    "<item><title>{}</title><description>{}</description><guid isPermaLink=\"false\">{}</guid><pubDate>{}</pubDate></item>",
                    escape(title),
                    escape(text),
                    escape(id),
                    escape(&rfc2822(*at))
                )
            })
            .collect::<Vec<_>>()
            .concat();
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<rss version=\"2.0\"><channel><title>{}</title><link>index.html</link><description>{}</description><lastBuildDate>{}</lastBuildDate>{items}</channel></rss>\n",
            escape(self.station),
            escape(&headline(self.publication)),
            escape(&rfc2822(self.publication.created_unix))
        )
    }

    fn atom(&self) -> String {
        let p = self.publication;
        let entries = self
            .entries()
            .iter()
            .map(|(id, title, text, at)| {
                format!(
                    "<entry><id>{}</id><title>{}</title><updated>{}</updated><content type=\"text\">{}</content></entry>",
                    escape(id),
                    escape(title),
                    escape(&format_rfc3339(*at)),
                    escape(text)
                )
            })
            .collect::<Vec<_>>()
            .concat();
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<feed xmlns=\"http://www.w3.org/2005/Atom\"><id>urn:packetweather:report:{}</id><title>{}</title><updated>{}</updated><author><name>{}</name></author><link rel=\"alternate\" href=\"index.html\"/>{entries}</feed>\n",
            escape(&p.publication_id),
            escape(self.station),
            escape(&format_rfc3339(p.created_unix)),
            escape(self.station)
        )
    }

    fn json_feed(&self) -> String {
        let items: Vec<Value> = self
            .entries()
            .into_iter()
            .map(|(id, title, text, at)| {
                json!({"id": id, "title": title, "content_text": text,
                       "date_published": format_rfc3339(at)})
            })
            .collect();
        // JSON Feed readers render `content_text` as text, but a feed is
        // also a public export: its strings are made inert like the others.
        let feed = super::safety::inert(json!({
            "version": "https://jsonfeed.org/version/1.1",
            "title": self.station,
            "description": headline(self.publication),
            "items": items,
        }));
        format!("{feed}\n")
    }
}

/// RFC 2822 date for RSS, in UTC.
fn rfc2822(unix: i64) -> String {
    let Ok(t) = time::OffsetDateTime::from_unix_timestamp(unix) else {
        return "Thu, 01 Jan 1970 00:00:00 +0000".into();
    };
    let weekday = t.weekday().to_string();
    let month = t.month().to_string();
    format!(
        "{}, {:02} {} {:04} {:02}:{:02}:{:02} +0000",
        &weekday[..3],
        t.day(),
        &month[..3],
        t.year(),
        t.hour(),
        t.minute(),
        t.second()
    )
}

/// The site's own HTML/XML safety rules, checked on every generated file:
/// no script, no event-handler attribute, no `javascript:`, and every `href`
/// relative (no scheme, no `//`) or `https://`.
pub fn check_markup(text: &str) -> std::result::Result<(), String> {
    let lower = text.to_ascii_lowercase();
    for bad in [
        "<script",
        "javascript:",
        "<iframe",
        "<object",
        "<embed",
        "<form",
        "srcdoc",
    ] {
        if lower.contains(bad) {
            return Err(format!("forbidden markup {bad:?}"));
        }
    }
    let bytes = lower.as_bytes();
    for (i, _) in lower.match_indices(" on") {
        let rest = &bytes[i + 3..];
        let name_len = rest.iter().take_while(|b| b.is_ascii_lowercase()).count();
        if name_len > 0 && rest.get(name_len) == Some(&b'=') {
            return Err("event-handler attribute".into());
        }
    }
    for (i, _) in lower.match_indices("href=\"") {
        let value = &lower[i + 6..];
        let value = &value[..value.find('"').unwrap_or(value.len())];
        let relative = !value.contains(':') && !value.starts_with("//") && !value.starts_with('/');
        if !(relative || value.starts_with("https://")) {
            return Err(format!(
                "unsafe link {:?}",
                value.chars().take(40).collect::<String>()
            ));
        }
    }
    Ok(())
}
