//! Optional per-source API tokens, read from files in the credentials
//! directory. The file is named after the source id. A token is only ever
//! placed in a request header to the source's own origin; it is never
//! logged, never put in a URL, a receipt or a cursor.

use std::fmt;
use std::fs;
use std::io::Read;
use std::path::Path;

const MAX_BYTES: u64 = 4096;

pub struct Secret(String);

impl Secret {
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<redacted>)")
    }
}

/// `Ok(None)` when there is no file for this source.
pub fn load(dir: &Path, source_id: &str) -> Result<Option<Secret>, &'static str> {
    let path = dir.join(source_id);
    let meta = match fs::metadata(&path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("credential file is not readable"),
    };
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return Err("credential is not a small regular file");
    }
    let mut text = String::new();
    fs::File::open(&path)
        .and_then(|f| f.take(MAX_BYTES + 1).read_to_string(&mut text))
        .map_err(|_| "credential file is not readable text")?;
    let token = text.trim_end_matches(['\n', '\r', ' ', '\t']);
    if token.is_empty() || !token.bytes().all(|b| (0x21..=0x7e).contains(&b)) {
        return Err("credential is empty or not a single printable token");
    }
    Ok(Some(Secret(token.to_string())))
}
