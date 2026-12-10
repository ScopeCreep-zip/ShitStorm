//! RSS 2.0, Atom 1.0 and RSS 1.0 (RDF) feeds (`syndication`).
//!
//! Item identity, title, link, dates and the permitted summary (RSS
//! `description`, Atom `summary`) are read (02 "RSS/Atom"). The summary is
//! reduced to plain text: markup is removed, never interpreted. Advisories
//! keep a bounded copy; news only contributes the CVE ids it names, since
//! a feed summary is discovery, not a broadcast text. Content bodies and
//! enclosures are never touched. The XML parser refuses
//! documents that declare a DTD, so no internal or external entity is ever
//! expanded; node count and nesting depth are capped.
//!
//! The receipt's registry `role` selects the output kind: "advisory discovery"
//! gives `Advisory`, "media discovery" gives `News`. Any other role is refused
//! rather than guessed.

use roxmltree::{Document, Node, ParsingOptions};
use station_contracts::observation::{Advisory, News, Payload};

use super::TITLE_MAX;
use crate::canonical::sha256_hex;
use crate::sanitize::{clean, extract_cve_ids, safe_url, strip_markup};
use crate::{Draft, Limits, ParseError, Receipt, Sink, timefmt};

const ATOM_NS: &str = "http://www.w3.org/2005/Atom";
const RSS1_NS: &str = "http://purl.org/rss/1.0/";
const RDF_NS: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const DC_NS: &str = "http://purl.org/dc/elements/1.1/";

const TEXT_READ_MAX: usize = 8 * 1024;
const GUID_MAX: usize = 200;
const CVE_IDS_MAX: usize = 32;
/// Longest advisory summary kept, in bytes.
const SUMMARY_MAX: usize = 600;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Advisory,
    News,
}

fn kind_for_role(role: &str) -> Result<Kind, ParseError> {
    match role {
        "advisory discovery" => Ok(Kind::Advisory),
        "media discovery" => Ok(Kind::News),
        _ => Err(ParseError::new(
            "unsupported_role",
            "syndication needs a registry role of 'advisory discovery' or 'media discovery'",
        )),
    }
}

/// First element child with this local name in exactly this namespace.
fn child<'a, 'i>(node: Node<'a, 'i>, ns: Option<&str>, name: &str) -> Option<Node<'a, 'i>> {
    node.children()
        .find(|c| c.is_element() && c.tag_name().name() == name && c.tag_name().namespace() == ns)
}

/// Concatenated character data under a node, bounded.
fn text_of(node: Node<'_, '_>) -> String {
    let mut out = String::new();
    for t in node.descendants().filter(roxmltree::Node::is_text) {
        let piece = t.text().unwrap_or("");
        let room = TEXT_READ_MAX.saturating_sub(out.len());
        if room == 0 {
            break;
        }
        let mut cut = piece.len().min(room);
        while !piece.is_char_boundary(cut) {
            cut -= 1;
        }
        out.push_str(&piece[..cut]);
    }
    out
}

fn child_text(node: Node<'_, '_>, ns: Option<&str>, name: &str) -> Option<String> {
    child(node, ns, name).map(text_of)
}

struct Item {
    id: Option<String>,
    title: Option<String>,
    link: Option<String>,
    published: Option<String>,
    updated: Option<String>,
    summary: Option<String>,
}

fn rss_item(item: Node<'_, '_>, ns: Option<&str>) -> Item {
    Item {
        id: child_text(item, ns, "guid")
            .or_else(|| item.attribute((RDF_NS, "about")).map(str::to_string)),
        title: child_text(item, ns, "title"),
        link: child_text(item, ns, "link"),
        published: child_text(item, ns, "pubDate")
            .or_else(|| child_text(item, Some(DC_NS), "date")),
        updated: None,
        summary: child_text(item, ns, "description"),
    }
}

fn atom_entry(entry: Node<'_, '_>) -> Item {
    let links = || {
        entry.children().filter(|c| {
            c.is_element()
                && c.tag_name().name() == "link"
                && c.tag_name().namespace() == Some(ATOM_NS)
        })
    };
    let link = links()
        .find(|l| l.attribute("rel") == Some("alternate"))
        .or_else(|| links().find(|l| l.attribute("rel").is_none()))
        .and_then(|l| l.attribute("href"))
        .map(str::to_string);
    Item {
        id: child_text(entry, Some(ATOM_NS), "id"),
        title: child_text(entry, Some(ATOM_NS), "title"),
        link,
        published: child_text(entry, Some(ATOM_NS), "published"),
        updated: child_text(entry, Some(ATOM_NS), "updated"),
        summary: child_text(entry, Some(ATOM_NS), "summary"),
    }
}

fn check_depth(doc: &Document<'_>, max: usize) -> Result<(), ParseError> {
    // Bounded work per node: stop counting ancestors just past the cap.
    if doc
        .descendants()
        .any(|n| n.ancestors().take(max + 2).count() > max + 1)
    {
        return Err(ParseError::new(
            "too_deep",
            "XML nesting deeper than the cap",
        ));
    }
    Ok(())
}

pub fn parse(
    body: &[u8],
    receipt: &Receipt,
    limits: &Limits,
    sink: &mut Sink<'_>,
) -> Result<(), ParseError> {
    let kind = kind_for_role(&receipt.role)?;
    let text = std::str::from_utf8(body).map_err(|_| ParseError::malformed("feed is not UTF-8"))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.contains('\0') {
        return Err(ParseError::new("nul_byte", "NUL byte in feed"));
    }
    let options = ParsingOptions {
        allow_dtd: false,
        nodes_limit: limits.xml_max_nodes,
        ..ParsingOptions::default()
    };
    let doc = Document::parse_with_options(text, options).map_err(|e| match e {
        roxmltree::Error::DtdDetected => ParseError::new("dtd_refused", "feed declares a DTD"),
        roxmltree::Error::NodesLimitReached => {
            ParseError::new("too_large", "XML node count exceeds the cap")
        }
        other => ParseError::malformed(format!("XML: {other}")),
    })?;
    check_depth(&doc, limits.xml_max_depth)?;

    let root = doc.root_element();
    let root_name = (root.tag_name().namespace(), root.tag_name().name());
    let items: Vec<Item> = match root_name {
        (None, "rss") => {
            let channel = child(root, None, "channel")
                .ok_or_else(|| ParseError::malformed("rss without channel"))?;
            let nodes = channel.children().filter(|c| {
                c.is_element()
                    && c.tag_name().name() == "item"
                    && c.tag_name().namespace().is_none()
            });
            collect(nodes, limits, |n| rss_item(n, None))
        }
        (Some(ATOM_NS), "feed") => {
            let nodes = root.children().filter(|c| {
                c.is_element()
                    && c.tag_name().name() == "entry"
                    && c.tag_name().namespace() == Some(ATOM_NS)
            });
            collect(nodes, limits, atom_entry)
        }
        (Some(RDF_NS), "RDF") => {
            let nodes = root.children().filter(|c| {
                c.is_element()
                    && c.tag_name().name() == "item"
                    && c.tag_name().namespace() == Some(RSS1_NS)
            });
            collect(nodes, limits, |n| rss_item(n, Some(RSS1_NS)))
        }
        _ => {
            return Err(ParseError::malformed(
                "root element is not rss, Atom feed or RDF",
            ));
        }
    };

    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let url = item.link.as_deref().and_then(safe_url);
        // Identity: the publisher's GUID / Atom id, else the link.
        let raw_id = match item.id.as_deref().map(|s| clean(s, 4096)).transpose()? {
            Some(id) if !id.is_empty() => id,
            _ => url.clone().ok_or_else(|| {
                ParseError::new(
                    "invalid_field",
                    "item has neither an identifier nor a usable link",
                )
            })?,
        };
        let id = if raw_id.len() <= GUID_MAX {
            raw_id
        } else {
            format!("sha256:{}", sha256_hex(raw_id.as_bytes()))
        };
        if !seen.insert(id.clone()) {
            continue; // the same entry repeated in one document is one record
        }
        let title = clean(
            &strip_markup(item.title.as_deref().unwrap_or("")),
            TITLE_MAX,
        )?;
        if title.is_empty() {
            return Err(ParseError::new("invalid_field", "item has no title"));
        }
        let plain = strip_markup(item.summary.as_deref().unwrap_or(""));
        // Identifiers in the title first, then the whole summary read (not
        // only the kept part), then the link: some CERTs name the page after
        // the CVE.
        let named = format!("{title}\n{plain}\n{}", url.as_deref().unwrap_or(""));
        let cve_ids = extract_cve_ids(&named, CVE_IDS_MAX);
        let summary = clean(&plain, SUMMARY_MAX)?;
        let published = timefmt::normalize_opt(item.published.as_deref());
        let updated = timefmt::normalize_opt(item.updated.as_deref());
        let payload = match kind {
            Kind::Advisory => Payload::Advisory(Advisory {
                advisory_id: id.clone(),
                title,
                url,
                cve_ids,
                updated_at: updated.clone(),
                summary: Some(summary).filter(|s| !s.is_empty()),
                withdrawn: false,
            }),
            Kind::News => Payload::News(News {
                guid: id.clone(),
                title,
                url,
                cve_ids,
                updated_at: updated.clone(),
            }),
        };
        let revision = updated
            .clone()
            .or_else(|| published.clone())
            .unwrap_or_default();
        let mut d = Draft::new(id, revision, payload);
        // Publication and update times stay separate (02 "RSS/Atom").
        d.published_at = published;
        out.push(d.finish(receipt)?);
    }
    for o in out {
        sink(o)?;
    }
    Ok(())
}

fn collect<'a, 'i: 'a>(
    nodes: impl Iterator<Item = Node<'a, 'i>>,
    limits: &Limits,
    read: impl Fn(Node<'a, 'i>) -> Item,
) -> Vec<Item> {
    // Feeds list newest first: keep the first items up to the cap and
    // ignore the older remainder rather than refusing the whole feed.
    nodes.take(limits.feed_max_items).map(read).collect()
}
