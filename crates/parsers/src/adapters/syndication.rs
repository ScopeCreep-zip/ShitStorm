//! RSS 2.0, Atom 1.0 and RSS 1.0 (RDF) feeds (`syndication`).
//!
//! Item identity, title, link, dates and the permitted summary (RSS
//! `description`, Atom `summary`) are read (02 "Acquisition contracts").
//! The summary becomes a bounded plain-text `excerpt`: markup is removed,
//! never interpreted. An excerpt is discovery evidence, not a broadcast
//! text. Content bodies and enclosures are never touched; links are inert
//! `https://` text and never fetched. The XML parser refuses
//! documents that declare a DTD, so no internal or external entity is ever
//! expanded; node count and nesting depth are capped.
//!
//! The receipt's registry `role` selects the output kind: "advisory discovery"
//! gives `Advisory`, "media discovery" gives `News`. Any other role is refused
//! rather than guessed.

use roxmltree::{Document, Node, ParsingOptions};
use station_contracts::observation::{Advisory, ContentClass, News, Payload};

use super::{CVES_MAX, EXCERPT_MAX, TITLE_MAX, https_url};
use crate::canonical::sha256_hex;
use crate::sanitize::{clean, extract_cve_ids, strip_markup};
use crate::{Draft, Limits, ParseError, Receipt, Sink, timefmt};

const ATOM_NS: &str = "http://www.w3.org/2005/Atom";
const RSS1_NS: &str = "http://purl.org/rss/1.0/";
const RDF_NS: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const DC_NS: &str = "http://purl.org/dc/elements/1.1/";

const TEXT_READ_MAX: usize = 8 * 1024;
const GUID_MAX: usize = 200;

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

/// One RSS item or Atom entry, as read: raw text, nothing normalised.
pub(crate) struct Item {
    pub id: Option<String>,
    pub title: Option<String>,
    pub link: Option<String>,
    pub published: Option<String>,
    pub updated: Option<String>,
    pub summary: Option<String>,
}

/// A feed's own title and its items, newest first as the feed lists them.
pub(crate) struct Feed {
    pub title: Option<String>,
    pub items: Vec<Item>,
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

/// Parse an RSS 2.0, Atom 1.0 or RSS 1.0 document under the node and depth
/// caps, refusing DTDs.
pub(crate) fn read_feed(body: &[u8], limits: &Limits) -> Result<Feed, ParseError> {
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
    let feed = match root_name {
        (None, "rss") => {
            let channel = child(root, None, "channel")
                .ok_or_else(|| ParseError::malformed("rss without channel"))?;
            let nodes = channel.children().filter(|c| {
                c.is_element()
                    && c.tag_name().name() == "item"
                    && c.tag_name().namespace().is_none()
            });
            Feed {
                title: child_text(channel, None, "title"),
                items: collect(nodes, limits, |n| rss_item(n, None)),
            }
        }
        (Some(ATOM_NS), "feed") => {
            let nodes = root.children().filter(|c| {
                c.is_element()
                    && c.tag_name().name() == "entry"
                    && c.tag_name().namespace() == Some(ATOM_NS)
            });
            Feed {
                title: child_text(root, Some(ATOM_NS), "title"),
                items: collect(nodes, limits, atom_entry),
            }
        }
        (Some(RDF_NS), "RDF") => {
            let nodes = root.children().filter(|c| {
                c.is_element()
                    && c.tag_name().name() == "item"
                    && c.tag_name().namespace() == Some(RSS1_NS)
            });
            Feed {
                title: child(root, Some(RSS1_NS), "channel")
                    .and_then(|c| child_text(c, Some(RSS1_NS), "title")),
                items: collect(nodes, limits, |n| rss_item(n, Some(RSS1_NS))),
            }
        }
        _ => {
            return Err(ParseError::malformed(
                "root element is not rss, Atom feed or RDF",
            ));
        }
    };
    Ok(feed)
}

pub fn parse(
    body: &[u8],
    receipt: &Receipt,
    limits: &Limits,
    sink: &mut Sink<'_>,
) -> Result<(), ParseError> {
    let kind = kind_for_role(&receipt.role)?;
    let items = read_feed(body, limits)?.items;

    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let url = item.link.as_deref().and_then(https_url);
        let title = clean(
            &strip_markup(item.title.as_deref().unwrap_or("")),
            TITLE_MAX,
        )?;
        if title.is_empty() {
            return Err(ParseError::new("invalid_field", "item has no title"));
        }
        let published = timefmt::normalize_opt(item.published.as_deref());
        let updated = timefmt::normalize_opt(item.updated.as_deref());
        // Identity: the publisher's GUID / Atom id; without one, a hash of
        // the link, title and publication time (adapter contract).
        let raw_id = match item.id.as_deref().map(|s| clean(s, 4096)).transpose()? {
            Some(id) if !id.is_empty() => id,
            _ => {
                let link = item.link.as_deref().map(|l| clean(l, 4096)).transpose()?;
                if link.as_deref().unwrap_or("").is_empty() {
                    return Err(ParseError::new(
                        "invalid_field",
                        "item has neither an identifier nor a link",
                    ));
                }
                let key = format!(
                    "{}\u{1f}{title}\u{1f}{}",
                    link.unwrap_or_default(),
                    published.as_deref().unwrap_or("")
                );
                format!("sha256:{}", sha256_hex(key.as_bytes()))
            }
        };
        let id = if raw_id.len() <= GUID_MAX {
            raw_id
        } else {
            format!("sha256:{}", sha256_hex(raw_id.as_bytes()))
        };
        if !seen.insert(id.clone()) {
            continue; // the same entry repeated in one document is one record
        }
        let plain = strip_markup(item.summary.as_deref().unwrap_or(""));
        let plain = without_syndication_footer(&plain);
        // Exact CVE tokens in the title and the whole summary read, not only
        // the part kept as the excerpt.
        let cves = extract_cve_ids(&format!("{title}\n{plain}"), CVES_MAX);
        let excerpt = Some(clean(plain, EXCERPT_MAX)?).filter(|e| !e.is_empty());
        let payload = match kind {
            Kind::Advisory => Payload::Advisory(Advisory {
                advisory_id: id.clone(),
                title,
                cves,
                excerpt,
                url,
                // A feed has no structured guidance field.
                guidance: None,
            }),
            Kind::News => Payload::News(News {
                native_id: id.clone(),
                title,
                excerpt,
                url,
                cves,
                // Neither the registry nor the feed states one.
                content_class: ContentClass::Unknown,
            }),
        };
        let revision = updated
            .clone()
            .or_else(|| published.clone())
            .unwrap_or_default();
        let mut d = Draft::new(id, revision, payload);
        // Publication and update times stay separate (02 "RSS/Atom"); the
        // update time is the provider's latest observation of the item.
        d.published_at = published;
        d.observed_at = updated;
        out.push(d.finish(receipt)?);
    }
    for o in out {
        sink(o.into())?;
    }
    Ok(())
}

/// The summary without the footer WordPress appends to every feed item,
/// "The post <title> appeared first on <site>." (CyberScoop and
/// SecurityWeek, on all 20 items each on 11 December 2026): it restates the
/// headline and the outlet, and its shared words made unrelated stories of
/// one outlet look alike when stories are grouped.
fn without_syndication_footer(text: &str) -> &str {
    const LEAD: &str = "The post ";
    const MIDDLE: &str = " appeared first on ";
    let trimmed = text.trim_end();
    let Some(at) = trimmed.rfind(LEAD) else {
        return text;
    };
    let footer = &trimmed[at..];
    if footer.contains(MIDDLE) && footer.ends_with('.') {
        trimmed[..at].trim_end()
    } else {
        text
    }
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
