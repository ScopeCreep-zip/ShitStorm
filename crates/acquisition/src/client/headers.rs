//! Response headers the broker keeps: the validators of a conditional
//! request and the provider's next page.

use ureq::http::HeaderMap;

const HEADER_VALUE_MAX: usize = 512;
/// A `Link` header names several pages (GitHub: next and prev, about 420
/// bytes), each a full URL with the query.
const LINK_VALUE_MAX: usize = 2048;

pub(super) struct Validators {
    pub(super) etag: Option<String>,
    pub(super) last_modified: Option<String>,
    pub(super) next: Option<String>,
}

/// The header's value, trimmed, if it is printable ASCII within `max`.
fn printable<'h>(headers: &'h HeaderMap, name: &str, max: usize) -> Option<&'h str> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|v| {
            !v.is_empty() && v.len() <= max && v.bytes().all(|b| (0x20..=0x7e).contains(&b))
        })
}

impl Validators {
    pub(super) fn from(headers: &HeaderMap) -> Self {
        let pick = |name: &str| printable(headers, name, HEADER_VALUE_MAX).map(str::to_string);
        Validators {
            etag: pick("etag"),
            last_modified: pick("last-modified"),
            next: printable(headers, "link", LINK_VALUE_MAX).and_then(next_link),
        }
    }
}

/// The target of the `rel="next"` link in an RFC 8288 `Link` value
/// (`<url>; rel="next", <url>; rel="prev"`).
fn next_link(value: &str) -> Option<String> {
    value.split(',').find_map(|link| {
        let (target, params) = link.trim().strip_prefix('<')?.split_once('>')?;
        let next = params.split(';').any(|p| {
            let Some((name, rel)) = p.split_once('=') else {
                return false;
            };
            name.trim().eq_ignore_ascii_case("rel")
                && rel
                    .trim()
                    .trim_matches('"')
                    .split_ascii_whitespace()
                    .any(|r| r.eq_ignore_ascii_case("next"))
        });
        (next && !target.is_empty()).then(|| target.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::next_link;

    #[test]
    fn the_next_link_is_read_from_among_several() {
        // As GitHub's global advisories API answered on 11 December 2026.
        let value = "<https://api.github.com/advisories?per_page=20&after=Y3Vy%3D%3D>; \
                     rel=\"next\", <https://api.github.com/advisories?before=Y3Vy%3D%3D>; \
                     rel=\"prev\"";
        assert_eq!(
            next_link(value).as_deref(),
            Some("https://api.github.com/advisories?per_page=20&after=Y3Vy%3D%3D")
        );
        assert_eq!(next_link("<https://a.example/?p=2>; rel=\"prev\""), None);
        assert_eq!(next_link("<https://a.example/?p=2>; title=\"next\""), None);
        assert_eq!(
            next_link("<https://a.example/?p=2>; rel=\"last next\"").as_deref(),
            Some("https://a.example/?p=2")
        );
        assert_eq!(next_link("https://a.example/?p=2; rel=next"), None);
    }
}
