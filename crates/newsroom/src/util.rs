//! Small pure helpers shared across modules.

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use sha2::{Digest, Sha256};

pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut hex = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// `CVE-YYYY-NNNN+`, upper case.
pub fn is_cve_id(s: &str) -> bool {
    let Some(rest) = s.strip_prefix("CVE-") else {
        return false;
    };
    let Some((year, number)) = rest.split_once('-') else {
        return false;
    };
    year.len() == 4
        && year.bytes().all(|b| b.is_ascii_digit())
        && (4..=19).contains(&number.len())
        && number.bytes().all(|b| b.is_ascii_digit())
}

/// Upper-cased, well-formed, sorted, de-duplicated CVE ids.
pub fn normalize_cves(ids: &[String]) -> Vec<String> {
    let mut out: Vec<String> = ids
        .iter()
        .map(|c| c.trim().to_uppercase())
        .filter(|c| is_cve_id(c))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Make feed-supplied text inert and bounded: control characters removed,
/// whitespace collapsed, truncated to `max` characters.
pub fn sanitize(s: &str, max: usize) -> String {
    let joined = s
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    joined
        .chars()
        .take(max)
        .collect::<String>()
        .trim_end()
        .to_string()
}

/// Lower-cased alphanumeric tokens joined by single spaces; the duplicate key
/// for titles.
pub fn normalize_title(s: &str) -> String {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Write to a temporary sibling, sync, then rename into place, so a reader
/// never sees a partial file.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = dir.join(format!(".{name}.tmp-{}", std::process::id()));
    {
        let mut f = File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    if let Ok(d) = File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_helpers() {
        assert_eq!(sanitize("  a\tb\u{0007}c \n d ", 100), "a b c d");
        assert_eq!(sanitize("abcdef", 3), "abc");
        assert_eq!(sanitize("ab cd", 3), "ab");
        assert_eq!(
            normalize_title("Big  Breach: at ACME!"),
            "big breach at acme"
        );
        assert!(is_cve_id("CVE-2026-12345"));
        assert!(!is_cve_id("cve-2026-12345"));
        assert!(!is_cve_id("CVE-2026-123"));
        assert_eq!(
            normalize_cves(&["cve-2026-0002".into(), "x".into(), "CVE-2026-0002".into()]),
            vec!["CVE-2026-0002".to_string()]
        );
    }
}
