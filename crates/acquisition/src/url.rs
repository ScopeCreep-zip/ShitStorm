//! A deliberately small HTTPS-only URL type.
//!
//! The broker only ever needs to: check that a URL is absolute HTTPS, name its
//! origin, and resolve a `Location` header against it. Anything unusual
//! (user-info, non-ASCII, IPv6 literals, other schemes) is refused rather
//! than interpreted.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlError(pub &'static str);

impl fmt::Display for UrlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpsUrl {
    host: String,
    port: u16,
    /// Always begins with `/`.
    path: String,
    /// Without the leading `?`.
    query: Option<String>,
}

const MAX_LEN: usize = 4096;

fn has_scheme(s: &str) -> bool {
    let Some(colon) = s.find(':') else {
        return false;
    };
    let scheme = &s[..colon];
    !scheme.is_empty()
        && scheme.as_bytes()[0].is_ascii_alphabetic()
        && scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-'))
        && !s[..colon].contains('/')
}

fn check_chars(s: &str) -> Result<(), UrlError> {
    if s.is_empty() || s.len() > MAX_LEN {
        return Err(UrlError("URL empty or too long"));
    }
    if !s.bytes().all(|b| (0x21..=0x7e).contains(&b) && b != b'\\') {
        return Err(UrlError(
            "URL contains whitespace, control, backslash or non-ASCII characters",
        ));
    }
    Ok(())
}

fn remove_dot_segments(path: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    let trailing = path.ends_with('/') || path.ends_with("/.") || path.ends_with("/..");
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            s => out.push(s),
        }
    }
    let mut joined = String::from("/");
    joined.push_str(&out.join("/"));
    if trailing && !joined.ends_with('/') {
        joined.push('/');
    }
    joined
}

impl HttpsUrl {
    /// Parse an absolute `https://` URL. A fragment, if any, is dropped.
    pub fn parse(input: &str) -> Result<Self, UrlError> {
        check_chars(input)?;
        let (scheme, rest) = input
            .split_once("://")
            .ok_or(UrlError("URL is not absolute"))?;
        if !scheme.eq_ignore_ascii_case("https") {
            return Err(UrlError("URL scheme is not https"));
        }
        let rest = rest.split('#').next().unwrap_or("");
        let split = rest.find(['/', '?']).unwrap_or(rest.len());
        let (authority, tail) = rest.split_at(split);
        if authority.contains('@') {
            return Err(UrlError("URL contains user-info"));
        }
        let (host, port) = match authority.rsplit_once(':') {
            Some((h, p)) => {
                let port: u16 = p
                    .parse()
                    .ok()
                    .filter(|p| *p != 0 && !authority.ends_with(':'))
                    .ok_or(UrlError("URL port is invalid"))?;
                (h, port)
            }
            None => (authority, 443),
        };
        let host = host.to_ascii_lowercase();
        let host_ok = !host.is_empty()
            && host.len() <= 253
            && host
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-'))
            && !host.starts_with(['.', '-'])
            && !host.ends_with(['.', '-'])
            && !host.contains("..");
        if !host_ok {
            return Err(UrlError("URL host is not a plain DNS name or IPv4 address"));
        }
        let (path, query) = match tail.split_once('?') {
            Some((p, q)) => (p, Some(q.to_string())),
            None => (tail, None),
        };
        let path = if path.is_empty() {
            "/".to_string()
        } else {
            remove_dot_segments(path)
        };
        Ok(HttpsUrl {
            host,
            port,
            path,
            query,
        })
    }

    /// Parse a bare origin such as `https://example.org` or
    /// `https://example.org:8443`: no path, query or fragment.
    pub fn parse_origin(input: &str) -> Result<String, UrlError> {
        let url = Self::parse(input)?;
        if input.contains('#')
            || url.query.is_some()
            || url.path != "/"
            || input.trim_end_matches('/').len() != input.len()
        {
            return Err(UrlError("origin must be scheme and host only"));
        }
        Ok(url.origin())
    }

    #[must_use]
    pub fn origin(&self) -> String {
        if self.port == 443 {
            format!("https://{}", self.host)
        } else {
            format!("https://{}:{}", self.host, self.port)
        }
    }

    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The full URL, for the request line and (query included) nothing else.
    #[must_use]
    pub fn as_request_string(&self) -> String {
        match &self.query {
            Some(q) => format!("{}{}?{}", self.origin(), self.path, q),
            None => self.without_query(),
        }
    }

    /// Origin and path only: safe to log and to store.
    #[must_use]
    pub fn without_query(&self) -> String {
        format!("{}{}", self.origin(), self.path)
    }

    /// Resolve a `Location` value. Non-HTTPS targets are an error.
    pub fn join(&self, location: &str) -> Result<Self, UrlError> {
        let location = location.trim();
        check_chars(location)?;
        if has_scheme(location) {
            return Self::parse(location);
        }
        if let Some(rest) = location.strip_prefix("//") {
            return Self::parse(&format!("https://{rest}"));
        }
        let location = location.split('#').next().unwrap_or("");
        let (path_part, query) = match location.split_once('?') {
            Some((p, q)) => (p, Some(q.to_string())),
            None => (location, None),
        };
        let path = if path_part.is_empty() {
            self.path.clone()
        } else if path_part.starts_with('/') {
            remove_dot_segments(path_part)
        } else {
            let dir = &self.path[..=self.path.rfind('/').unwrap_or(0)];
            remove_dot_segments(&format!("{dir}{path_part}"))
        };
        let query = if path_part.is_empty() && query.is_none() {
            self.query.clone()
        } else {
            query
        };
        Ok(HttpsUrl {
            host: self.host.clone(),
            port: self.port,
            path,
            query,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_names_origins() {
        let u = HttpsUrl::parse("HTTPS://Example.ORG/a/b?x=1#frag").unwrap();
        assert_eq!(u.origin(), "https://example.org");
        assert_eq!(u.as_request_string(), "https://example.org/a/b?x=1");
        assert_eq!(u.without_query(), "https://example.org/a/b");
        assert_eq!(
            HttpsUrl::parse("https://example.org:8443")
                .unwrap()
                .origin(),
            "https://example.org:8443"
        );
        assert_eq!(
            HttpsUrl::parse("https://example.org:443/x")
                .unwrap()
                .origin(),
            "https://example.org"
        );
        assert_eq!(
            HttpsUrl::parse_origin("https://example.org").unwrap(),
            "https://example.org"
        );
        assert!(HttpsUrl::parse_origin("https://example.org/").is_err());
        assert!(HttpsUrl::parse_origin("https://example.org/path").is_err());
    }

    #[test]
    fn refuses_anything_unusual() {
        for bad in [
            "http://example.org/",
            "ftp://example.org/",
            "file:///etc/passwd",
            "//example.org/",
            "/just/a/path",
            "https://user:pw@example.org/",
            "https://example.org@evil.example/",
            "https://[::1]/",
            "https://exa mple.org/",
            "https://example.org/\u{202e}",
            "https://example.org\\@evil.example/",
            "https://example.org:0/",
            "https://example.org:99999/",
            "https://example.org:/",
            "https:///nohost",
            "https://.example.org/",
            "https://ex..ample.org/",
            "",
        ] {
            assert!(HttpsUrl::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn resolves_locations() {
        let base = HttpsUrl::parse("https://epss.example/dir/current.csv.gz?a=1").unwrap();
        let j = |loc: &str| base.join(loc).map(|u| u.as_request_string());
        assert_eq!(
            j("scores-2026-12-09.csv.gz").unwrap(),
            "https://epss.example/dir/scores-2026-12-09.csv.gz"
        );
        assert_eq!(
            j("/root.gz?b=2").unwrap(),
            "https://epss.example/root.gz?b=2"
        );
        assert_eq!(j("../up/x").unwrap(), "https://epss.example/up/x");
        assert_eq!(
            j("../../../../etc/passwd").unwrap(),
            "https://epss.example/etc/passwd"
        );
        assert_eq!(
            j("?b=2").unwrap(),
            "https://epss.example/dir/current.csv.gz?b=2"
        );
        assert_eq!(
            j("https://other.example/x").unwrap(),
            "https://other.example/x"
        );
        assert_eq!(j("//cdn.example/x").unwrap(), "https://cdn.example/x");
        assert!(j("http://epss.example/plain").is_err());
        assert!(j("javascript:alert(1)").is_err());
        assert!(j("file:///etc/passwd").is_err());
        assert!(j("https://user@other.example/").is_err());
        assert!(j("a b").is_err());
    }
}
