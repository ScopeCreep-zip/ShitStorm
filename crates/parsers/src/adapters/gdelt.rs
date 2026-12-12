//! GDELT DOC 2.0 `TimelineVolRaw` JSON (`gdelt`): matched article counts with
//! the `norm` denominator (all monitored articles) per interval.
//!
//! One registry source is one fixed query, so `query_id` is the source id.
//! The bin width is the stated `query_details.date_resolution` ("15m").
//! The live API leaves bins out (2026-12-10: two 15-minute bins for a
//! 24-hour span), so with a stated width every bin is its own interval
//! and a missing one is unreported, never a zero count; without one the
//! width is the bins' own even spacing. Bins with a zero denominator are
//! skipped, as is a final bin whose interval had not closed when the
//! response was retrieved.

use serde::Deserialize;
use serde_json::Value;
use station_contracts::observation::{Media, Payload};
use time::{Duration, OffsetDateTime};

use super::json;
use crate::{Draft, Limits, ParseError, Receipt, Sink, timefmt};

/// The coverage index the counts are drawn from: the DOC 2.0 API, the only
/// endpoint this adapter reads.
const INDEX: &str = "gdelt-doc-2.0";

#[derive(Deserialize)]
struct Document {
    #[serde(default)]
    query_details: Option<QueryDetails>,
    timeline: Vec<Series>,
}

#[derive(Deserialize)]
struct QueryDetails {
    #[serde(default)]
    date_resolution: Option<String>,
}

/// Seconds in a stated resolution: a whole number of minutes, hours or
/// days ("15m", "1h", "1d").
fn resolution(text: &str) -> Result<Duration, ParseError> {
    let bad = || ParseError::new("invalid_field", "date_resolution is not <n>m, <n>h or <n>d");
    let (n, unit) = text.split_at(text.len().saturating_sub(1));
    let n: i64 = n.parse().map_err(|_| bad())?;
    let unit = match unit {
        "m" => 60,
        "h" => 3600,
        "d" => 86_400,
        _ => return Err(bad()),
    };
    if !(1..=366).contains(&n) {
        return Err(bad());
    }
    Ok(Duration::seconds(n * unit))
}

#[derive(Deserialize)]
struct Series {
    data: Vec<Bin>,
}

#[derive(Deserialize)]
struct Bin {
    date: String,
    value: Value,
    norm: Value,
}

fn count(v: &Value, what: &str) -> Result<u64, ParseError> {
    let bad = || {
        ParseError::new(
            "invalid_field",
            format!("{what} is not a non-negative whole number"),
        )
    };
    match v {
        Value::Number(n) => {
            if let Some(u) = n.as_u64() {
                Ok(u)
            } else {
                let f = n.as_f64().ok_or_else(bad)?;
                if f.is_finite() && f >= 0.0 && f.fract() == 0.0 && f < 9.0e15 {
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "The GDELT count was checked to be a finite nonnegative integer below 9 quadrillion"
                    )]
                    let count = f as u64;
                    Ok(count)
                } else {
                    Err(bad())
                }
            }
        }
        _ => Err(bad()),
    }
}

pub fn parse(
    body: &[u8],
    receipt: &Receipt,
    limits: &Limits,
    sink: &mut Sink<'_>,
) -> Result<(), ParseError> {
    let doc: Document = json(body)?;
    let [series] = doc.timeline.as_slice() else {
        return Err(ParseError::malformed(
            "expected exactly one timeline series",
        ));
    };
    let bins = &series.data;
    if bins.len() > limits.timeline_max_bins {
        return Err(ParseError::new(
            "too_many_records",
            format!("{} bins", bins.len()),
        ));
    }
    let stated = doc
        .query_details
        .as_ref()
        .and_then(|q| q.date_resolution.as_deref())
        .map(resolution)
        .transpose()?;
    if bins.is_empty() || (stated.is_none() && bins.len() < 2) {
        return Err(ParseError::malformed(
            "too few bins for a stated or measured interval width",
        ));
    }
    let retrieved = timefmt::parse(&receipt.retrieved_at)
        .ok_or_else(|| ParseError::new("bad_receipt", "retrieved_at"))?;

    let mut starts = Vec::with_capacity(bins.len());
    for b in bins {
        let t = timefmt::parse_compact(&b.date)
            .ok_or_else(|| ParseError::new("invalid_field", "bin date is not YYYYMMDDTHHMMSSZ"))?;
        if starts.last().is_some_and(|prev| *prev >= t) {
            return Err(ParseError::new(
                "duplicate_id",
                "bins are not strictly increasing in time",
            ));
        }
        starts.push(t);
    }
    // Without a stated width there are at least two bins (checked above).
    let width = stated.unwrap_or_else(|| starts[1] - starts[0]);
    let off_grid = |w: &[OffsetDateTime]| {
        let gap = w[1] - w[0];
        if stated.is_some() {
            gap.whole_seconds() % width.whole_seconds() != 0 || gap <= Duration::ZERO
        } else {
            gap != width
        }
    };
    if starts.windows(2).any(off_grid) {
        return Err(ParseError::malformed("bins are off the interval grid"));
    }

    let mut out = Vec::new();
    for (b, start) in bins.iter().zip(&starts) {
        let matched = count(&b.value, "value")?;
        let total = count(&b.norm, "norm")?;
        if matched > total && total > 0 {
            return Err(ParseError::new(
                "invalid_field",
                "matched count exceeds the monitored total",
            ));
        }
        let end = *start + width;
        if total == 0 || end > retrieved {
            continue;
        }
        let interval_start = timefmt::format_utc(*start);
        let payload = Media {
            query_id: receipt.source_id.clone(),
            start: interval_start.clone(),
            end: timefmt::format_utc(end),
            matched,
            total,
            index: INDEX.to_string(),
        };
        let mut d = Draft::new(
            format!("{}:{}", receipt.source_id, interval_start),
            "",
            Payload::Media(payload),
        );
        d.observed_at = Some(interval_start);
        out.push(d.finish(receipt)?);
    }
    for o in out {
        sink(o.into())?;
    }
    Ok(())
}
