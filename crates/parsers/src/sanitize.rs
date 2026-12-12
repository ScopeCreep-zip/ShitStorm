//! Text hygiene for anything that may reach a screen or a voice.
//!
//! Display strings are data: control characters and Unicode directional
//! overrides are removed, whitespace is collapsed, length is bounded at a
//! character boundary. A NUL anywhere is treated as a hostile or corrupt
//! record and refused outright.

use crate::ParseError;

/// Characters that change rendering direction or are invisible carriers.
fn is_unsafe_format(c: char) -> bool {
    matches!(
        c,
        '\u{061C}'              // Arabic letter mark
        | '\u{200E}' | '\u{200F}' // LRM, RLM
        | '\u{202A}'..='\u{202E}' // embeddings and overrides
        | '\u{2066}'..='\u{2069}' // isolates
        | '\u{FEFF}'              // BOM / zero-width no-break space
        | '\u{FFF9}'..='\u{FFFB}' // interlinear annotation
        | '\u{E0000}'..='\u{E007F}' // tag characters
    )
}

fn is_line_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

fn scrub(input: &str, max_bytes: usize) -> String {
    let mut out = String::with_capacity(input.len().min(max_bytes));
    let mut pending_space = false;
    for c in input.chars() {
        if c == ' ' || c == '\u{A0}' || is_line_space(c) {
            pending_space = !out.is_empty();
            continue;
        }
        if c.is_control() || is_unsafe_format(c) {
            continue;
        }
        let need = c.len_utf8() + usize::from(pending_space);
        if out.len() + need > max_bytes {
            break;
        }
        if pending_space {
            out.push(' ');
            pending_space = false;
        }
        out.push(c);
    }
    out
}

/// Clean a display string, truncating to `max_bytes`. Errors only on NUL.
pub fn clean(input: &str, max_bytes: usize) -> Result<String, ParseError> {
    if input.contains('\0') {
        return Err(ParseError::new("nul_byte", "NUL character in a text field"));
    }
    Ok(scrub(input, max_bytes))
}

/// As [`clean`], for diagnostics: NULs are dropped instead of refused.
#[must_use]
pub fn clean_lossy(input: &str, max_bytes: usize) -> String {
    scrub(input, max_bytes)
}

/// Clean a field that must not be empty afterwards.
pub fn clean_required(input: &str, max_bytes: usize, what: &str) -> Result<String, ParseError> {
    let s = clean(input, max_bytes)?;
    if s.is_empty() {
        return Err(ParseError::new("invalid_field", format!("{what} is empty")));
    }
    Ok(s)
}

/// Remove anything shaped like a tag, decode the handful of entities that
/// survive double escaping, and remove tags again, for a bounded number of
/// rounds, so decoding can never reintroduce markup. The result contains no
/// tag-shaped span.
#[must_use]
pub fn strip_markup(input: &str) -> String {
    let mut text = strip_tags(input);
    for _ in 0..3 {
        if !text.contains('&') {
            break;
        }
        let decoded = strip_tags(&decode_entities(&text));
        if decoded == text {
            break;
        }
        text = decoded;
    }
    // Whatever escaping depth remains, it must not leave a tag behind.
    strip_tags(&text)
}

fn strip_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find('<') {
        let after = &rest[pos + 1..];
        let tag_like = after
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?'));
        if !tag_like {
            out.push_str(&rest[..=pos]);
            rest = after;
            continue;
        }
        out.push_str(&rest[..pos]);
        out.push(' ');
        match after.find('>') {
            Some(end) => rest = &after[end + 1..],
            None => return out, // unterminated tag: drop the remainder
        }
    }
    out.push_str(rest);
    out
}

fn decode_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + 1..];
        let end = after.bytes().take(10).position(|b| b == b';');
        let decoded = end.and_then(|end| {
            let name = &after[..end];
            let c = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ => name
                    .strip_prefix("#x")
                    .or_else(|| name.strip_prefix("#X"))
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok()))
                    .and_then(char::from_u32),
            };
            c.map(|c| (c, end))
        });
        if let Some((c, end)) = decoded {
            out.push(c);
            rest = &after[end + 1..];
        } else {
            out.push('&');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

pub use station_contracts::lookups::is_cve_id;

/// Widest range an issuer writes out as its two ends that is expanded:
/// CERT Polska's widest on 11 December 2026 spanned 14 ids.
const CVE_RANGE_SPAN_MAX: u64 = 64;

/// The ids strictly between the ends of each range the text writes as
/// "from CVE-Y-A to CVE-Y-B" (CERT Polska: "from CVE-2026-141248 to
/// CVE-2026-141251"), keyed by the first id. Only a range within one year,
/// ascending and at most [`CVE_RANGE_SPAN_MAX`] wide is expanded.
fn written_ranges(text: &str) -> Vec<(String, Vec<String>)> {
    let words: Vec<&str> = text.split_whitespace().collect();
    words
        .windows(4)
        .filter_map(|w| {
            let [from, first, to, last] = w else {
                return None;
            };
            let last = last.trim_end_matches(|c: char| !c.is_ascii_digit());
            if !from.eq_ignore_ascii_case("from")
                || !to.eq_ignore_ascii_case("to")
                || !is_cve_id(first)
                || !is_cve_id(last)
            {
                return None;
            }
            let (year, a) = first.strip_prefix("CVE-")?.split_once('-')?;
            let (last_year, b) = last.strip_prefix("CVE-")?.split_once('-')?;
            let (a, b): (u64, u64) = (a.parse().ok()?, b.parse().ok()?);
            (year == last_year && a < b && b - a <= CVE_RANGE_SPAN_MAX).then(|| {
                let middle = (a + 1..b).map(|n| format!("CVE-{year}-{n:04}")).collect();
                ((*first).to_string(), middle)
            })
        })
        .collect()
}

/// Strict `CVE-\d{4}-\d{4,}` matches in free text, in order, de-duplicated,
/// at most `max`. A match must not be glued to a preceding letter or digit,
/// and a run of more than 19 sequence digits is not an identifier. A range
/// the text writes out by its ends contributes the ids between them,
/// after its first.
pub fn extract_cve_ids(text: &str, max: usize) -> Vec<String> {
    let b = text.as_bytes();
    let ranges = written_ranges(text);
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i + 13 <= b.len() && out.len() < max {
        if &b[i..i + 4] != b"CVE-"
            || (i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'-'))
        {
            i += 1;
            continue;
        }
        let year_ok = b[i + 4..i + 8].iter().all(u8::is_ascii_digit) && b[i + 8] == b'-';
        if !year_ok {
            i += 4;
            continue;
        }
        let start = i + 9;
        let mut end = start;
        while end < b.len() && b[end].is_ascii_digit() {
            end += 1;
        }
        if (4..=19).contains(&(end - start)) {
            let id = &text[i..end];
            if !out.iter().any(|x| x == id) {
                out.push(id.to_string());
            }
            for (_, middle) in ranges.iter().filter(|(first, _)| first == id) {
                for m in middle {
                    if out.len() < max && !out.contains(m) {
                        out.push(m.clone());
                    }
                }
            }
        }
        i = end.max(i + 4);
    }
    out
}

/// An absolute http(s) URL made only of unreserved-looking ASCII, kept as
/// inert text. Never dereferenced by any station component.
#[must_use]
pub fn safe_url(input: &str) -> Option<String> {
    let s = input.trim();
    let rest = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))?;
    if rest.is_empty() || s.len() > 2048 {
        return None;
    }
    let ok = s.bytes().all(|b| {
        (0x21..=0x7e).contains(&b)
            && !matches!(
                b,
                b'<' | b'>' | b'"' | b'\\' | b'`' | b'{' | b'}' | b'|' | b'^'
            )
    });
    ok.then(|| s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_controls_and_bidi_but_keeps_international_text() {
        let hostile = "Pat\u{202E}ch\u{2066} now\u{7}\u{1b}[31m \t\r\n  für  日本語\u{200F}";
        assert_eq!(clean(hostile, 200).unwrap(), "Patch now[31m für 日本語");
    }

    #[test]
    fn nul_is_refused() {
        assert_eq!(clean("a\0b", 10).unwrap_err().code, "nul_byte");
    }

    #[test]
    fn truncates_on_a_char_boundary() {
        let s = "é".repeat(100);
        let cut = clean(&s, 51).unwrap();
        assert_eq!(cut.len(), 50);
        assert!(cut.chars().all(|c| c == 'é'));
        assert_eq!(clean("ab  cd", 3).unwrap(), "ab");
    }

    #[test]
    fn markup_is_removed_even_when_double_escaped() {
        assert_eq!(
            clean(&strip_markup("<b>Bold</b> <script>alert(1)</script>"), 100).unwrap(),
            "Bold alert(1)"
        );
        assert_eq!(
            clean(
                &strip_markup("AT&amp;T &lt;img src=x onerror=y&gt; outage"),
                100
            )
            .unwrap(),
            "AT&T outage"
        );
        assert_eq!(strip_markup("1 < 2 and 3 > 2"), "1 < 2 and 3 > 2");
        assert_eq!(clean(&strip_markup("cut <a href='x"), 100).unwrap(), "cut");
    }

    #[test]
    fn cve_extraction_is_strict() {
        let t = "Fix for CVE-2026-1234, cve-2026-9999, XCVE-2026-5555, CVE-2026-123, CVE-2026-142748 and CVE-2026-1234 again; CVE-2026-12345678901234567890";
        assert_eq!(
            extract_cve_ids(t, 10),
            vec!["CVE-2026-1234", "CVE-2026-142748"]
        );
        assert_eq!(extract_cve_ids(t, 1), vec!["CVE-2026-1234"]);
        assert!(is_cve_id("CVE-2026-142748"));
        assert!(!is_cve_id("CVE-2026-123"));
        assert!(!is_cve_id("CVE-2026-1234 "));
    }

    #[test]
    fn an_issuer_written_range_contributes_the_ids_between_its_ends() {
        // CERT Polska, 11 December 2026.
        let t = "Vulnerabilities from CVE-2026-141248 to CVE-2026-141251 in SDMC routers.";
        assert_eq!(
            extract_cve_ids(t, 10),
            [
                "CVE-2026-141248",
                "CVE-2026-141249",
                "CVE-2026-141250",
                "CVE-2026-141251"
            ]
        );
        // Padded to four digits, as CVE ids are.
        assert_eq!(
            extract_cve_ids("from CVE-2026-0998 to CVE-2026-1001.", 10),
            [
                "CVE-2026-0998",
                "CVE-2026-0999",
                "CVE-2026-1000",
                "CVE-2026-1001"
            ]
        );
        // The bound on ids holds inside a range.
        assert_eq!(extract_cve_ids(t, 2).len(), 2);
        // Not a range: across years, descending, too wide, or not "from … to".
        for t in [
            "from CVE-2025-9998 to CVE-2026-0002",
            "from CVE-2026-1005 to CVE-2026-1001",
            "from CVE-2026-1000 to CVE-2026-1065",
            "CVE-2026-1000 and CVE-2026-1003",
            "from CVE-2026-1000 until CVE-2026-1003",
        ] {
            assert_eq!(extract_cve_ids(t, 100).len(), 2, "{t}");
        }
        // Exactly the widest span expanded.
        assert_eq!(
            extract_cve_ids("from CVE-2026-1000 to CVE-2026-1064", 100).len(),
            65
        );
    }

    #[test]
    fn urls_are_inert_and_bounded() {
        assert_eq!(
            safe_url(" https://example.org/a?b=c ").as_deref(),
            Some("https://example.org/a?b=c")
        );
        for bad in [
            "javascript:alert(1)",
            "https://",
            "https://a b",
            "https://a/\"x",
            "ftp://a",
            "https://a/\u{202e}",
        ] {
            assert_eq!(safe_url(bad), None, "{bad}");
        }
    }
}
