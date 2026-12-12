//! Public source locators: the only form of a URL that may leave the station
//! (02 "Data flow and ownership", "Companion public ledger").

/// Longest locator kept (the provenance schema's `public_url` bound).
pub const LOCATOR_MAX: usize = 2048;

/// `https://host/path` from `input`, or `None`. The query string and
/// fragment are dropped (they carry tracking and session parameters), and a
/// URL with credentials, a port, a non-https scheme, whitespace, control or
/// markup characters is refused rather than repaired.
#[must_use]
pub fn public_locator(input: &str) -> Option<String> {
    let rest = input.trim().strip_prefix("https://")?;
    let end = rest.find(['?', '#']).unwrap_or(rest.len());
    let rest = &rest[..end];
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let host_ok = !host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
        && !host.starts_with(['.', '-']);
    let path_ok = path.bytes().all(|b| {
        (0x21..=0x7e).contains(&b)
            && !matches!(
                b,
                b'<' | b'>' | b'"' | b'\'' | b'\\' | b'`' | b'{' | b'}' | b'|' | b'^' | b'@'
            )
    });
    let out = format!("https://{host}{path}");
    (host_ok && path_ok && out.len() <= LOCATOR_MAX).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::public_locator;

    #[test]
    fn keeps_only_plain_https_locators() {
        assert_eq!(
            public_locator("https://example.org/a/b?utm_source=x#frag").as_deref(),
            Some("https://example.org/a/b")
        );
        assert_eq!(
            public_locator(" https://example.org ").as_deref(),
            Some("https://example.org")
        );
        for bad in [
            "http://example.org/a",
            "javascript:alert(1)",
            "https://user:pw@example.org/",
            "https://example.org:8443/",
            "https:///path",
            "https://example.org/a\"onmouseover=x",
            "https://example.org/<script>",
            "ftp://example.org/",
        ] {
            assert_eq!(public_locator(bad), None, "{bad}");
        }
    }
}
