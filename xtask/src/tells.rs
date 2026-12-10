//! Patterns that mark unfinished or generated-and-unreviewed code. Adapted
//! from Rekindle's AI-attestation scan, but blocking: the station runs
//! unattended, so a stub that compiles is a silent on-air failure.

use std::fs;
use std::path::Path;

use crate::Findings;
use crate::source::{is_test_path, rel, rust_files, walk};

/// (needle, why). Matched case-insensitively against comment text only.
const COMMENT_TELLS: &[(&str, &str)] = &[
    (
        "todo",
        "unfinished work; do it or open an issue and delete the comment",
    ),
    ("fixme", "unfinished work"),
    ("xxx", "unfinished work"),
    ("hack", "explain the constraint instead"),
    ("placeholder", "placeholder left in"),
    ("for now", "temporary code with no exit condition"),
    ("in a real implementation", "stub admitted in a comment"),
    ("in production you would", "stub admitted in a comment"),
    ("simplified version", "stub admitted in a comment"),
    ("as an ai", "assistant text pasted into the source"),
    ("language model", "assistant text pasted into the source"),
    ("rest of the code", "elided code"),
    ("implementation goes here", "elided code"),
    ("add more", "elided code"),
];

/// Code patterns, matched on code with comments stripped.
const CODE_TELLS: &[(&str, &str)] = &[
    ("assert!(true", "tautological assertion"),
    ("assert_eq!(1, 1", "tautological assertion"),
    ("assert_eq!(true, true", "tautological assertion"),
    (
        "let _ = std::process::Command",
        "spawned process result ignored",
    ),
];

fn split_comment(line: &str) -> (&str, Option<&str>) {
    // Good enough for this codebase: `//` outside a string literal.
    let mut in_str = false;
    let bytes = line.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        match bytes[i] {
            b'\\' if in_str => i += 1,
            b'"' => in_str = !in_str,
            b'/' if !in_str && bytes[i + 1] == b'/' => return (&line[..i], Some(&line[i + 2..])),
            _ => {}
        }
        i += 1;
    }
    (line, None)
}

fn word_match(haystack: &str, needle: &str) -> bool {
    haystack.match_indices(needle).any(|(i, _)| {
        let before = haystack[..i].chars().next_back();
        let after = haystack[i + needle.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

pub fn check(root: &Path) -> Findings {
    let mut findings = Vec::new();
    let mut files = rust_files(root);
    walk(&root.join("tools"), &mut |p| files.push(p.to_path_buf()));
    walk(&root.join("deploy"), &mut |p| files.push(p.to_path_buf()));
    for path in files {
        if path.starts_with(root.join("xtask/src/tells.rs")) {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let rust = path.extension().is_some_and(|e| e == "rs");
        for (n, line) in text.lines().enumerate() {
            let (code, comment) = if rust {
                split_comment(line)
            } else {
                line.split_once('#')
                    .map_or((line, None), |(c, m)| (c, Some(m)))
            };
            if let Some(comment) = comment {
                let lower = comment.to_lowercase();
                for (needle, why) in COMMENT_TELLS {
                    if word_match(&lower, needle) {
                        findings.push(format!(
                            "{}:{}: \"{needle}\": {why}",
                            rel(root, &path),
                            n + 1
                        ));
                    }
                }
            }
            if rust {
                for (needle, why) in CODE_TELLS {
                    if code.replace(' ', "").contains(&needle.replace(' ', "")) {
                        findings.push(format!("{}:{}: {why}", rel(root, &path), n + 1));
                    }
                }
                if !is_test_path(&path)
                    && (code.contains("todo!(") || code.contains("unimplemented!("))
                {
                    findings.push(format!(
                        "{}:{}: stub macro in shipped code",
                        rel(root, &path),
                        n + 1
                    ));
                }
            }
        }
    }
    findings
}
