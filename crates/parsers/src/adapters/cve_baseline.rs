//! The CVE List midnight baseline: a zip whose single entry is itself a zip
//! of CVE records (`<date>_all_CVEs_at_midnight.zip.zip`).
//!
//! The outer entry gets the same hygiene as any archive entry (safe name, no
//! link, not encrypted, bounded declared size and compression ratio). A zip
//! can only be read seekably, so the inner archive is copied to a scratch
//! file beside the spooled body, bounded again on the decompressed stream by
//! the bulk-response budget, and removed afterwards whatever the outcome. The
//! inner archive is then read exactly like a delta, with the baseline's own
//! entry ceiling; an archive nested inside it is refused.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, Read, Seek};
use std::path::Path;

use zip::ZipArchive;

use super::cve_release::{archive_err, check_name, open, ratio, records};
use crate::{Limits, ParseError, Receipt, Sink};

/// The index of the single nested archive entry, if the outer archive is a
/// baseline: exactly one entry, named `*.zip`.
pub(crate) fn nested_entry<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
) -> Result<Option<usize>, ParseError> {
    if zip.len() != 1 {
        return Ok(None);
    }
    let entry = zip
        .by_index_raw(0)
        .map_err(|e| archive_err(format!("entry 0: {e}")))?;
    let nested = check_name(entry.name_raw())?.is_some_and(|b| {
        std::path::Path::new(b)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    });
    Ok(nested.then_some(0))
}

/// Removes the scratch file when dropped, so no path leaves it behind.
struct Scratch<'a>(&'a Path);

impl Drop for Scratch<'_> {
    fn drop(&mut self) {
        match fs::remove_file(self.0) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                eprintln!(
                    "station-parser: cannot remove baseline scratch file {}: {e}",
                    self.0.display()
                );
            }
            _ => {}
        }
    }
}

pub(crate) fn parse<R: Read + Seek>(
    mut outer: ZipArchive<R>,
    index: usize,
    scratch: &Path,
    receipt: &Receipt,
    limits: &Limits,
    sink: &mut Sink<'_>,
) -> Result<(), ParseError> {
    let cap = limits.bulk_body_max_bytes;
    {
        let entry = outer
            .by_index_raw(index)
            .map_err(|e| archive_err(format!("baseline entry: {e}")))?;
        if entry.is_symlink()
            || entry
                .unix_mode()
                .is_some_and(|m| m & 0o170_000 == 0o120_000)
        {
            return Err(archive_err("archive contains a symbolic link"));
        }
        if entry.encrypted() {
            return Err(archive_err("archive contains an encrypted entry"));
        }
        if entry.size() > cap {
            return Err(ParseError::new(
                "too_large",
                "nested baseline archive exceeds the bulk-response budget",
            ));
        }
        if ratio(entry.size(), entry.compressed_size()) > limits.archive_max_ratio {
            return Err(ParseError::new(
                "too_large",
                "nested baseline compression ratio exceeds the cap",
            ));
        }
    }
    let io = |what: &str, e: io::Error| archive_err(format!("baseline scratch {what}: {e}"));
    // A file left by a crashed run is stale; never append to it.
    match fs::remove_file(scratch) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(io("remove", e)),
        _ => {}
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(scratch)
        .map_err(|e| io("create", e))?;
    let guard = Scratch(scratch);
    let entry = outer
        .by_index(index)
        .map_err(|e| archive_err(format!("baseline entry: {e}")))?;
    let copied = io::copy(&mut entry.take(cap + 1), &mut file).map_err(|e| io("write", e))?;
    if copied > cap {
        return Err(ParseError::new(
            "too_large",
            "nested baseline archive expands beyond the bulk-response budget",
        ));
    }
    file.sync_all().map_err(|e| io("sync", e))?;
    drop(file);
    let inner = File::open(scratch).map_err(|e| io("open", e))?;
    let mut zip = open(BufReader::new(inner), limits.baseline_max_entries)?;
    if nested_entry(&mut zip)?.is_some() {
        return Err(archive_err("baseline archive nests another archive"));
    }
    let result = records(zip, receipt, limits, sink);
    drop(guard);
    result
}
