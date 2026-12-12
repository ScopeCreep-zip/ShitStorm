//! What actually aired, from playout's read-only aired-items index
//! (`station_contracts::aired`): a correction cites the revision in which
//! the corrected statement last aired, or says it has not aired yet.

use std::io::Read as _;
use std::path::Path;

use station_contracts::aired::{AIRED_INDEX_PATH, AiredIndex, AiredStatus};
use station_contracts::spool_file;

use crate::store::LedgerItem;

/// Largest index read (2048 items of about 150 bytes, with room).
const INDEX_MAX_BYTES: u64 = 1024 * 1024;

/// The index, opened like a spool file (no links, owned by its directory's
/// owner). A missing index means nothing has aired yet; any other failure
/// is logged with its cause and leaves airing unknown (`None`).
pub fn load(state: &Path) -> Option<AiredIndex> {
    let path = state.join(AIRED_INDEX_PATH);
    let file = match spool_file::open(&path) {
        Ok(file) => file,
        Err(e) if e.is_not_found() => return Some(AiredIndex::default()),
        Err(e) => {
            eprintln!("newsroom: aired index not read: {e}");
            return None;
        }
    };
    let mut text = String::new();
    if let Err(e) = file.take(INDEX_MAX_BYTES + 1).read_to_string(&mut text) {
        eprintln!("newsroom: aired index not read: {e}");
        return None;
    }
    if text.len() as u64 > INDEX_MAX_BYTES {
        eprintln!("newsroom: aired index larger than {INDEX_MAX_BYTES} bytes");
        return None;
    }
    AiredIndex::from_json(&text)
        .map_err(|e| eprintln!("newsroom: aired index not read: {e}"))
        .ok()
}

/// The id pages carry for the item a ledger row records (products'
/// `Sourced::evidence_id`): `cve:<CVE>` for KEV entries and cards,
/// `patch:<advisory>`, `advisory:<id>`, `incident:<id>`. `None` for a kind
/// no page lists.
pub(crate) fn page_item_id(item: &LedgerItem) -> Option<String> {
    let rest = item.key.split_once(':')?.1;
    match item.kind.as_str() {
        "kev" | "card" => Some(format!("cve:{}", rest.to_ascii_uppercase())),
        // Key `incident:<source>:<id>`; the page names the incident alone.
        "incident" => Some(format!("incident:{}", rest.split_once(':')?.1)),
        // Label `<advisory id>: <title>`.
        "advisory" => Some(format!("advisory:{}", item.label.split_once(": ")?.0)),
        // Label `<vendor> <product> (<advisory id>)`.
        "patch" => {
            let open = item.label.rfind(" (")?;
            let id = item.label[open + 2..].strip_suffix(')')?;
            Some(format!("patch:{id}"))
        }
        _ => None,
    }
}

/// What a correction of `item` says about its airing.
pub(crate) fn status(index: Option<&AiredIndex>, item: &LedgerItem) -> AiredStatus {
    let (Some(index), Some(id)) = (index, page_item_id(item)) else {
        return AiredStatus::Unknown;
    };
    index
        .items
        .get(&id)
        .map_or(AiredStatus::NotYetAired, |a| AiredStatus::Aired(a.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use station_contracts::aired::AiredItem;

    fn item(kind: &str, key: &str, label: &str) -> LedgerItem {
        LedgerItem {
            key: key.into(),
            kind: kind.into(),
            source_id: "s".into(),
            label: label.into(),
            facts: String::new(),
            active: true,
            last_revision: Some(7),
            last_publication_id: Some("pub-7".into()),
        }
    }

    #[test]
    fn ledger_rows_map_to_the_ids_pages_carry() {
        let id = |k, key, label| page_item_id(&item(k, key, label));
        assert_eq!(
            id("kev", "kev:cve-2026-0001", ""),
            Some("cve:CVE-2026-0001".into())
        );
        assert_eq!(
            id("card", "card:CVE-2026-0001", ""),
            Some("cve:CVE-2026-0001".into())
        );
        assert_eq!(
            id(
                "incident",
                "incident:github_status:abc123",
                "GitHub: Actions"
            ),
            Some("incident:abc123".into())
        );
        assert_eq!(
            id("advisory", "advisory:msrc:r1", "MS-26-001: Windows update"),
            Some("advisory:MS-26-001".into())
        );
        assert_eq!(
            id(
                "patch",
                "patch:msrc:r1:0",
                "Microsoft Windows (x64) (KB500)"
            ),
            Some("patch:KB500".into())
        );
        assert_eq!(id("news", "news:story-1", ""), None);
    }

    #[test]
    fn status_cites_the_aired_revision_or_says_not_yet_aired() {
        let mut index = AiredIndex::default();
        let aired = AiredItem {
            publication_id: "pub-5".into(),
            publication_revision: 5,
            aired_unix: 100,
        };
        index
            .items
            .insert("cve:CVE-2026-0001".into(), aired.clone());
        let card = item("card", "card:CVE-2026-0001", "");
        assert_eq!(status(Some(&index), &card), AiredStatus::Aired(aired));
        let other = item("kev", "kev:CVE-2026-0002", "");
        assert_eq!(status(Some(&index), &other), AiredStatus::NotYetAired);
        assert_eq!(status(None, &card), AiredStatus::Unknown);
        assert_eq!(
            status(Some(&index), &item("other", "x:y", "")),
            AiredStatus::Unknown
        );
    }
}
