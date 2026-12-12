//! FIRST EPSS daily scores (`epss_csv`): a gzip CSV whose first line is
//! `#model_version:<v>,score_date:<RFC 3339>` followed by `cve,epss,percentile`.
//!
//! Decompression is streamed under a hard expanded-size cap. Every row must
//! validate; the caller discards all output if any row fails.

use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read};

use flate2::read::GzDecoder;
use station_contracts::observation::{Epss, Payload};

use crate::sanitize::is_cve_id;
use crate::{Draft, Limits, ParseError, Receipt, Sink, timefmt};

const LINE_MAX: usize = 256;

fn next_line<R: BufRead>(
    reader: &mut R,
    buf: &mut Vec<u8>,
    budget: &mut u64,
) -> Result<bool, ParseError> {
    buf.clear();
    let n = reader
        .by_ref()
        .take(LINE_MAX as u64 + 1)
        .read_until(b'\n', buf)
        .map_err(|e| ParseError::malformed(format!("gzip stream: {e}")))?;
    if n == 0 {
        return Ok(false);
    }
    if n as u64 > *budget {
        return Err(ParseError::new(
            "too_large",
            "decompressed data exceeds the expanded-size cap",
        ));
    }
    *budget -= n as u64;
    if buf.last() != Some(&b'\n') && n > LINE_MAX {
        return Err(ParseError::malformed("line longer than 256 bytes"));
    }
    while matches!(buf.last(), Some(b'\n' | b'\r')) {
        buf.pop();
    }
    if buf.contains(&0) {
        return Err(ParseError::new("nul_byte", "NUL byte in CSV"));
    }
    Ok(true)
}

fn score(field: &str, what: &str, cve: &str) -> Result<f64, ParseError> {
    let plain = !field.is_empty()
        && field.len() <= 24
        && field
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'-' | b'+'));
    let v: f64 = if plain {
        field.parse().unwrap_or(f64::NAN)
    } else {
        f64::NAN
    };
    if v.is_finite() && (0.0..=1.0).contains(&v) {
        Ok(v)
    } else {
        Err(ParseError::new(
            "invalid_field",
            format!("{cve}: {what} is not a number in 0..=1"),
        ))
    }
}

pub fn parse(
    body: &[u8],
    receipt: &Receipt,
    limits: &Limits,
    sink: &mut Sink<'_>,
) -> Result<(), ParseError> {
    // The file is published as gzip. If a server labels it with
    // `Content-Encoding: gzip` the broker has already decoded it, so the
    // plain form is accepted too; the same caps and checks apply either way.
    let gzip = body.starts_with(&[0x1f, 0x8b]);
    if !gzip && !body.starts_with(b"#model_version") {
        return Err(ParseError::malformed(
            "neither a gzip stream nor an EPSS CSV",
        ));
    }
    let mut budget = limits.small_expanded_max_bytes;
    let source: Box<dyn Read + '_> = if gzip {
        Box::new(GzDecoder::new(body))
    } else {
        Box::new(body)
    };
    let mut reader = BufReader::new(source);
    let mut buf = Vec::with_capacity(LINE_MAX + 2);

    if !next_line(&mut reader, &mut buf, &mut budget)? {
        return Err(ParseError::malformed("empty file"));
    }
    let header =
        std::str::from_utf8(&buf).map_err(|_| ParseError::malformed("header is not UTF-8"))?;
    let header = header
        .strip_prefix('#')
        .ok_or_else(|| ParseError::malformed("missing #model_version header line"))?;
    let (mut model, mut date) = (None, None);
    for part in header.split(',') {
        match part.split_once(':') {
            Some(("model_version", v)) => model = Some(v),
            Some(("score_date", v)) => date = Some(v),
            _ => {}
        }
    }
    let model = model.ok_or_else(|| ParseError::malformed("header has no model_version"))?;
    if model.is_empty()
        || model.len() > 32
        || !model
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return Err(ParseError::new(
            "invalid_field",
            "model_version is not a bounded identifier",
        ));
    }
    let published = date
        .and_then(timefmt::normalize)
        .ok_or_else(|| ParseError::new("invalid_field", "score_date is not a timestamp"))?;
    let score_day = published[..10].to_string();
    let revision = format!("{score_day}/{model}");
    let model = model.to_string();

    if !next_line(&mut reader, &mut buf, &mut budget)? || buf != b"cve,epss,percentile" {
        return Err(ParseError::malformed("unexpected column header"));
    }

    let mut seen: HashSet<String> = HashSet::new();
    while next_line(&mut reader, &mut buf, &mut budget)? {
        if buf.is_empty() {
            continue;
        }
        let line =
            std::str::from_utf8(&buf).map_err(|_| ParseError::malformed("row is not UTF-8"))?;
        let mut cols = line.split(',');
        let (Some(cve), Some(p), Some(pct), None) =
            (cols.next(), cols.next(), cols.next(), cols.next())
        else {
            return Err(ParseError::malformed("row does not have three columns"));
        };
        if !is_cve_id(cve) {
            return Err(ParseError::new(
                "invalid_field",
                "row does not start with a CVE identifier",
            ));
        }
        if seen.len() >= limits.epss_max_records {
            return Err(ParseError::new(
                "too_many_records",
                "more rows than the EPSS record cap",
            ));
        }
        if !seen.insert(cve.to_string()) {
            return Err(ParseError::new(
                "duplicate_id",
                format!("{cve} appears twice"),
            ));
        }
        let epss = Epss {
            cve: cve.to_string(),
            probability: score(p, "epss", cve)?,
            percentile: score(pct, "percentile", cve)?,
            score_date: score_day.clone(),
            model_version: model.clone(),
        };
        // One record per CVE and score date, as the design's reference keys it.
        let mut d = Draft::new(
            format!("{cve}:{score_day}"),
            revision.clone(),
            Payload::Epss(epss),
        );
        d.published_at = Some(published.clone());
        d.effective_date = Some(score_day.clone());
        sink(d.finish(receipt)?.into())?;
    }
    if seen.is_empty() {
        return Err(ParseError::malformed("no score rows"));
    }
    Ok(())
}
