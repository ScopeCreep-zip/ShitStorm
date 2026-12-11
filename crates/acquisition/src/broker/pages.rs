//! A poll's later pages: the provider's `Link` `rel="next"` chain after a
//! source's first page (GitHub's cursor paging, `adapter-contracts.json`
//! `github_advisory`: "approved same-origin Link rel=next"). Each page is
//! spooled as its own body under the source and parsed on its own.
//!
//! A page is asked for only after a first page that brought a new body, so
//! a 304 or an unchanged first page ends the chain. Pages carry no
//! validators and go only to the source's own origin (`HttpClient::fetch`
//! refuses any other). The chain is cut at the source's `next_pages`; a
//! cut or a failed page is logged with its cause. A source with a
//! `time_window` asks for its whole window again on each poll, so a page
//! that failed is asked for again while its records are inside the window.

use super::{Broker, Done};
use crate::config::Source;
use crate::cursor::Cursor;
use crate::outcome::{Outcome, log_outcome};

impl Broker {
    pub(super) fn follow_pages(&self, source: &Source, mut next: Option<String>) {
        for page in 2..=source.next_pages.saturating_add(1) {
            let Some(url) = next.take() else {
                return;
            };
            let endpoint = Source {
                url,
                ..source.clone()
            };
            let key = format!("{}#page{page}", source.id);
            let (result, attempts) =
                self.fetch_with_retries(&endpoint, &Cursor::default(), "-page");
            let outcome = match result {
                Ok(Done::Spooled {
                    receipt, next: n, ..
                }) => {
                    next = n;
                    Outcome::Fetched {
                        receipt_id: receipt.receipt_id.clone(),
                        bytes: receipt.bytes,
                    }
                }
                // Without validators a page is fetched or failed.
                Ok(Done::NotModified) => Outcome::NotModified,
                Ok(Done::Unchanged { .. }) => Outcome::Unchanged,
                Ok(Done::AssetPending) => Outcome::AssetPending,
                Err(e) => Outcome::Failed {
                    kind: e.kind.code(),
                    status: e.status,
                    detail: e.detail,
                    attempts,
                },
            };
            log_outcome(&key, &outcome);
        }
        if next.is_some() {
            eprintln!(
                "station-broker: source={} outcome=pages_cut pages={} detail=\"the provider lists more pages than next_pages allows; the rest is not fetched\"",
                source.id,
                source.next_pages.saturating_add(1)
            );
        }
    }
}
