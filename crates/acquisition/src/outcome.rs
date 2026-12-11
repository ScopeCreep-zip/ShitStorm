//! What one fetch came to, and the single log line that reports it.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Fetched {
        receipt_id: String,
        bytes: u64,
    },
    /// 304: checked, nothing new.
    NotModified,
    /// 200 with bytes identical to the last spooled body.
    Unchanged,
    Failed {
        kind: &'static str,
        status: Option<u16>,
        detail: String,
        attempts: u32,
    },
    /// A lookup the provider answered 404: it holds no record for the id
    /// (OSV for a CVE no package ecosystem lists). An answer, not a fault.
    NotHeld,
    Disabled,
    Blocked(&'static str),
    NotDue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceReport {
    pub source_id: String,
    pub outcome: Outcome,
}

/// One bounded line of metadata per result. Never a credential, header value,
/// query string or body content.
pub(crate) fn log_outcome(source_id: &str, outcome: &Outcome) {
    match outcome {
        Outcome::Fetched { receipt_id, bytes } => eprintln!(
            "station-broker: source={source_id} outcome=fetched bytes={bytes} receipt={receipt_id}"
        ),
        Outcome::NotModified => {
            eprintln!("station-broker: source={source_id} outcome=not_modified");
        }
        Outcome::Unchanged => eprintln!("station-broker: source={source_id} outcome=unchanged"),
        Outcome::NotHeld => eprintln!("station-broker: source={source_id} outcome=not_held"),
        Outcome::Failed {
            kind,
            status,
            detail,
            attempts,
        } => {
            let status = status.map_or_else(|| "-".into(), |s| s.to_string());
            eprintln!(
                "station-broker: source={source_id} outcome=failed kind={kind} status={status} attempts={attempts} detail=\"{detail}\""
            );
        }
        Outcome::Disabled | Outcome::Blocked(_) | Outcome::NotDue => {}
    }
}
