//! Scheduling, retry and backoff around [`HttpClient::fetch`].
//!
//! Only sources with `live_enabled: true` that the registry marks fetchable
//! are ever requested. Each is polled on its `poll_minutes` with jitter.
//! Concurrency is bounded globally, per origin and for bulk transfers.
//! Within a cycle a transient failure is retried a bounded number of times
//! with a short exponential delay; after that the source backs off
//! exponentially across cycles, capped by the profile. A provider
//! `Retry-After` always wins when it is longer.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use station_contracts::observation::CheckOutcome;
use time::OffsetDateTime;

use crate::client::{FailureKind, FetchError, FetchOutcome, FetchRequest, HttpClient};
use crate::config::{BodyClass, Budgets, Registry, Source, incidents_cursor_key};
use crate::cursor::{Cursor, CursorStore};
use crate::spool::{self, RECEIPT_VERSION, Receipt};
use crate::{credentials, pending, timeutil};

/// Delays that the runtime profile does not define.
#[derive(Debug, Clone)]
pub struct RetryPolicy {
    /// First in-cycle retry delay; doubles per attempt.
    pub in_cycle_base: Duration,
    /// Longest the broker will sleep inside a cycle for one source. A longer
    /// required wait ends the cycle for that source instead.
    pub in_cycle_max_wait: Duration,
    /// First across-cycle backoff step, unless the poll interval is shorter.
    pub backoff_base: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        RetryPolicy {
            in_cycle_base: Duration::from_secs(2),
            in_cycle_max_wait: Duration::from_secs(30),
            backoff_base: Duration::from_secs(15 * 60),
        }
    }
}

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
    Disabled,
    Blocked(&'static str),
    NotDue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceReport {
    pub source_id: String,
    pub outcome: Outcome,
}

pub struct Broker {
    registry: Registry,
    budgets: Budgets,
    client: HttpClient,
    state_dir: PathBuf,
    credentials_dir: Option<PathBuf>,
    cursors: Mutex<CursorStore>,
    retry: RetryPolicy,
    /// Held for the broker's lifetime: one broker per state directory.
    _lock: std::fs::File,
}

struct Schedule<'a> {
    pending: VecDeque<&'a Source>,
    busy_origins: HashMap<&'a str, usize>,
    bulk_busy: usize,
}

impl Broker {
    /// Open the state directory. Fails if another broker process holds it:
    /// two writers would race on cursors and on each other's temp files.
    pub fn new(
        registry: Registry,
        budgets: Budgets,
        client: HttpClient,
        state_dir: &Path,
        credentials_dir: Option<&Path>,
    ) -> std::io::Result<Self> {
        let cursors = CursorStore::open(state_dir)?;
        let lock = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(state_dir.join("acquisition/broker.lock"))?;
        lock.try_lock().map_err(|_| {
            std::io::Error::new(
                std::io::ErrorKind::WouldBlock,
                "another station-broker is using this state directory",
            )
        })?;
        Ok(Broker {
            registry,
            budgets,
            client,
            state_dir: state_dir.to_path_buf(),
            credentials_dir: credentials_dir.map(Path::to_path_buf),
            cursors: Mutex::new(cursors),
            retry: RetryPolicy::default(),
            _lock: lock,
        })
    }

    pub fn with_retry_policy(mut self, retry: RetryPolicy) -> Self {
        self.retry = retry;
        self
    }

    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    pub fn cursor(&self, source_id: &str) -> Cursor {
        self.cursors
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(source_id)
    }

    fn due(&self, source: &Source, now: OffsetDateTime, ignore_poll_time: bool) -> bool {
        let cursor = self.cursor(&source.id);
        let reached = |t: &Option<String>| {
            t.as_deref()
                .and_then(timeutil::parse_rfc3339)
                .is_none_or(|t| now >= t)
        };
        reached(&cursor.backoff_until) && (ignore_poll_time || reached(&cursor.next_poll_at))
    }

    /// When the next enabled, fetchable source becomes due.
    pub fn next_due(&self) -> Option<OffsetDateTime> {
        self.registry
            .sources
            .iter()
            .filter(|s| s.live_enabled && s.blocked_reason().is_none())
            .map(|s| {
                let c = self.cursor(&s.id);
                let t = |v: &Option<String>| {
                    v.as_deref()
                        .and_then(timeutil::parse_rfc3339)
                        .unwrap_or(OffsetDateTime::UNIX_EPOCH)
                };
                t(&c.backoff_until).max(t(&c.next_poll_at))
            })
            .min()
    }

    /// One cycle: fetch every source that is enabled, fetchable and due at
    /// `now`. With `only`, consider just that source and ignore its regular
    /// poll time (a failure backoff or `Retry-After` is still honoured).
    pub fn run_cycle(&self, now: OffsetDateTime, only: Option<&str>) -> Vec<SourceReport> {
        let mut reports = Vec::new();
        let mut jobs: VecDeque<&Source> = VecDeque::new();
        for source in &self.registry.sources {
            if only.is_some_and(|id| id != source.id) {
                continue;
            }
            let skip = if !source.live_enabled {
                Some(Outcome::Disabled)
            } else if let Some(reason) = source.blocked_reason() {
                Some(Outcome::Blocked(reason))
            } else if !self.due(source, now, only.is_some()) {
                Some(Outcome::NotDue)
            } else {
                None
            };
            match skip {
                // Disabled sources are only worth a line when asked for by name.
                Some(Outcome::Disabled) if only.is_none() => {}
                Some(outcome) => reports.push(SourceReport {
                    source_id: source.id.clone(),
                    outcome,
                }),
                None => jobs.push_back(source),
            }
        }
        if jobs.is_empty() {
            return reports;
        }

        let workers = self.budgets.concurrent_global.min(jobs.len());
        let schedule = Mutex::new(Schedule {
            pending: jobs,
            busy_origins: HashMap::new(),
            bulk_busy: 0,
        });
        let wake = Condvar::new();
        let done: Mutex<Vec<SourceReport>> = Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    loop {
                        let source = {
                            let mut s = schedule
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                            loop {
                                if s.pending.is_empty() {
                                    return;
                                }
                                let pick = s.pending.iter().position(|j| {
                                    let origin_free = s
                                        .busy_origins
                                        .get(j.allowed_origin.as_str())
                                        .copied()
                                        .unwrap_or(0)
                                        < self.budgets.concurrent_per_origin;
                                    let bulk_free = j.body_class != BodyClass::Bulk
                                        || s.bulk_busy < self.budgets.bulk_concurrent;
                                    origin_free && bulk_free
                                });
                                if let Some(job) = pick.and_then(|i| s.pending.remove(i)) {
                                    *s.busy_origins
                                        .entry(job.allowed_origin.as_str())
                                        .or_insert(0) += 1;
                                    if job.body_class == BodyClass::Bulk {
                                        s.bulk_busy += 1;
                                    }
                                    break job;
                                }
                                s = wake
                                    .wait(s)
                                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                            }
                        };
                        let outcome = self.poll(source, now);
                        log_outcome(&source.id, &outcome);
                        done.lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .push(SourceReport {
                                source_id: source.id.clone(),
                                outcome,
                            });
                        let mut s = schedule
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        if let Some(n) = s.busy_origins.get_mut(source.allowed_origin.as_str()) {
                            *n -= 1;
                        }
                        if source.body_class == BodyClass::Bulk {
                            s.bulk_busy -= 1;
                        }
                        drop(s);
                        wake.notify_all();
                    }
                });
            }
        });
        reports.extend(
            done.into_inner()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        reports.sort_by(|a, b| a.source_id.cmp(&b.source_id));
        reports
    }

    fn jittered(&self, base: Duration) -> Duration {
        let j = self.budgets.jitter_fraction;
        base.mul_f64(1.0 + j * (fastrand::f64() * 2.0 - 1.0))
    }

    /// Fetch with in-cycle retries; the error is the last attempt's.
    fn fetch_with_retries(
        &self,
        source: &Source,
        cursor: &Cursor,
        endpoint: &str,
    ) -> (Result<Done, FetchError>, u32) {
        let mut attempts = 0u32;
        loop {
            attempts += 1;
            match self.attempt(source, cursor, endpoint) {
                Ok(done) => return (Ok(done), attempts),
                Err(e) => {
                    let more = e.retryable && attempts < self.budgets.retry_attempts_per_cycle_max;
                    let wait = self
                        .retry
                        .in_cycle_base
                        .saturating_mul(1 << (attempts - 1).min(16))
                        .max(e.retry_after.unwrap_or_default());
                    if !more || wait > self.retry.in_cycle_max_wait {
                        return (Err(e), attempts);
                    }
                    std::thread::sleep(wait);
                }
            }
        }
    }

    /// Fold a successful fetch into the cursor.
    fn record_success(done: Done, cursor: &mut Cursor, now: OffsetDateTime) -> Outcome {
        match done {
            Done::NotModified => {
                // Checked, nothing new: validators and success time stay put.
                cursor.last_checked_at = Some(timeutil::rfc3339(now));
                Outcome::NotModified
            }
            Done::Unchanged {
                sha256,
                etag,
                last_modified,
            } => {
                cursor.last_checked_at = Some(timeutil::rfc3339(now));
                pending::refresh(cursor, &sha256, etag, last_modified);
                Outcome::Unchanged
            }
            Done::Spooled {
                receipt,
                etag,
                last_modified,
            } => {
                cursor.last_checked_at = Some(receipt.retrieved_at.clone());
                cursor.last_success_at = Some(receipt.retrieved_at.clone());
                cursor.last_receipt_id = Some(receipt.receipt_id.clone());
                pending::hold(
                    cursor,
                    &receipt.receipt_id,
                    &receipt.sha256,
                    etag,
                    last_modified,
                );
                Outcome::Fetched {
                    receipt_id: receipt.receipt_id.clone(),
                    bytes: receipt.bytes,
                }
            }
        }
    }

    fn save_cursor(&self, key: &str, cursor: Cursor) {
        if let Err(e) = self
            .cursors
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .put(key, cursor)
        {
            eprintln!(
                "station-broker: source={key} could not persist cursor: {}",
                e.kind()
            );
        }
    }

    /// Fetch one source with in-cycle retries, then record the result.
    fn poll(&self, registered: &Source, now: OffsetDateTime) -> Outcome {
        let request = registered.at(now.unix_timestamp());
        let source = &request;
        let mut cursor = self.cursor(&source.id);
        cursor.last_attempt_at = Some(timeutil::rfc3339(now));
        pending::settle(&self.state_dir, &source.id, &mut cursor);

        let (result, attempts) = self.fetch_with_retries(source, &cursor, "");
        let outcome = match result {
            Ok(done) => Self::record_success(done, &mut cursor, now),
            Err(e) => {
                cursor.consecutive_failures = cursor.consecutive_failures.saturating_add(1);
                cursor.last_failure = Some(e.kind.code().to_string());
                let cap = self.budgets.backoff_max();
                let base = self.retry.backoff_base.min(source.poll_interval());
                let exponential = base
                    .saturating_mul(1u32 << (cursor.consecutive_failures - 1).min(20))
                    .min(cap);
                let wait = self
                    .jittered(exponential)
                    .min(cap)
                    .max(e.retry_after.unwrap_or_default().min(cap));
                cursor.backoff_until = Some(timeutil::rfc3339(now + wait));
                Outcome::Failed {
                    kind: e.kind.code(),
                    status: e.status,
                    detail: e.detail,
                    attempts,
                }
            }
        };
        if !matches!(outcome, Outcome::Failed { .. }) {
            cursor.consecutive_failures = 0;
            cursor.last_failure = None;
            cursor.backoff_until = None;
            cursor.next_poll_at = Some(timeutil::rfc3339(
                now + self.jittered(source.poll_interval()),
            ));
        }
        self.save_cursor(&source.id, cursor);
        if !matches!(outcome, Outcome::Failed { .. })
            && let Some(endpoint) = source.incidents_endpoint()
        {
            self.poll_incidents(&endpoint, now);
        }
        outcome
    }

    /// The recent-incidents endpoint rides on its source's schedule and
    /// backoff; it keeps its own validators and logs its own result.
    fn poll_incidents(&self, endpoint: &Source, now: OffsetDateTime) {
        let key = incidents_cursor_key(&endpoint.id);
        let mut cursor = self
            .cursors
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(&key);
        cursor.last_attempt_at = Some(timeutil::rfc3339(now));
        pending::settle(&self.state_dir, &endpoint.id, &mut cursor);
        let (result, attempts) = self.fetch_with_retries(endpoint, &cursor, "-incidents");
        let outcome = match result {
            Ok(done) => Self::record_success(done, &mut cursor, now),
            Err(e) => {
                cursor.last_failure = Some(e.kind.code().to_string());
                Outcome::Failed {
                    kind: e.kind.code(),
                    status: e.status,
                    detail: e.detail,
                    attempts,
                }
            }
        };
        log_outcome(&key, &outcome);
        self.save_cursor(&key, cursor);
    }

    /// One request. `endpoint` tells the source's own URL (`""`) from its
    /// incidents endpoint in check-record ids.
    fn attempt(
        &self,
        source: &Source,
        cursor: &Cursor,
        endpoint: &str,
    ) -> Result<Done, FetchError> {
        let fail = |kind: FailureKind, detail: &str| FetchError {
            kind,
            status: None,
            detail: detail.to_string(),
            retryable: false,
            retry_after: None,
        };
        let credential = match (&source.credential, &self.credentials_dir) {
            (Some(_), Some(dir)) => {
                credentials::load(dir, &source.id).map_err(|e| fail(FailureKind::Credential, e))?
            }
            _ => None,
        };
        if credential.is_none() && source.credential.as_ref().is_some_and(|c| c.required) {
            return Err(fail(
                FailureKind::Credential,
                "required credential is not available",
            ));
        }
        let (dir, waiting) = spool::prepare(&self.state_dir, &source.id)
            .map_err(|e| fail(FailureKind::Io, &format!("spool: {}", e.kind())))?;
        if waiting >= spool::BACKLOG_MAX {
            return Err(fail(
                FailureKind::SpoolBacklog,
                "earlier fetches are still waiting for the parser",
            ));
        }
        let request = FetchRequest {
            source,
            etag: cursor.etag.as_deref(),
            last_modified: cursor.last_modified.as_deref(),
            credential: credential.as_ref(),
            tmp_dir: &dir,
        };
        let check = |outcome, sha: Option<&str>| {
            let record = pending::check_record(source, endpoint, timeutil::now(), outcome, sha);
            // Monitoring freshness only; losing one costs nothing but a
            // slightly older last-checked time downstream.
            if let Err(e) = spool::write_check(&dir, &record) {
                eprintln!(
                    "station-broker: source={} could not spool check: {}",
                    source.id,
                    e.kind()
                );
            }
        };
        let fetched = match self.client.fetch(&request)? {
            FetchOutcome::NotModified => {
                check(CheckOutcome::NotModified, None);
                return Ok(Done::NotModified);
            }
            FetchOutcome::Fetched(f) => f,
        };
        if pending::already_spooled(cursor, &fetched.sha256) {
            let _ = std::fs::remove_file(&fetched.tmp_path);
            check(CheckOutcome::Unchanged, Some(&fetched.sha256));
            return Ok(Done::Unchanged {
                sha256: fetched.sha256,
                etag: fetched.etag,
                last_modified: fetched.last_modified,
            });
        }
        let retrieved = timeutil::now();
        let receipt = Receipt {
            receipt_version: RECEIPT_VERSION,
            source_id: source.id.clone(),
            adapter: source.adapter.clone(),
            role: source.role.clone(),
            receipt_id: spool::receipt_id(
                &source.id,
                &timeutil::compact(retrieved),
                &fetched.sha256,
            ),
            url: fetched.url,
            retrieved_at: timeutil::rfc3339(retrieved),
            http_status: fetched.status,
            content_type: fetched.content_type,
            sha256: fetched.sha256,
            bytes: fetched.bytes,
        };
        if let Err(e) = spool::commit(&dir, &fetched.tmp_path, &receipt) {
            let _ = std::fs::remove_file(&fetched.tmp_path);
            return Err(fail(FailureKind::Io, &format!("spool: {}", e.kind())));
        }
        Ok(Done::Spooled {
            receipt: Box::new(receipt),
            etag: fetched.etag,
            last_modified: fetched.last_modified,
        })
    }

    /// Poll until `stop` returns true.
    pub fn run_loop(&self, stop: impl Fn() -> bool) {
        while !stop() {
            let now = timeutil::now();
            self.run_cycle(now, None);
            let until_due = self.next_due().map_or(u64::MAX, |t| {
                u64::try_from((t - timeutil::now()).whole_seconds()).unwrap_or(0)
            });
            // Wake at least every 30 s to notice a stop request.
            let nap = until_due.clamp(1, 30);
            for _ in 0..nap {
                if stop() {
                    return;
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        }
    }
}

enum Done {
    NotModified,
    Unchanged {
        sha256: String,
        etag: Option<String>,
        last_modified: Option<String>,
    },
    Spooled {
        receipt: Box<Receipt>,
        etag: Option<String>,
        last_modified: Option<String>,
    },
}

/// One bounded line of metadata per result. Never a credential, header value,
/// query string or body content.
fn log_outcome(source_id: &str, outcome: &Outcome) {
    match outcome {
        Outcome::Fetched { receipt_id, bytes } => eprintln!(
            "station-broker: source={source_id} outcome=fetched bytes={bytes} receipt={receipt_id}"
        ),
        Outcome::NotModified => {
            eprintln!("station-broker: source={source_id} outcome=not_modified");
        }
        Outcome::Unchanged => eprintln!("station-broker: source={source_id} outcome=unchanged"),
        Outcome::Failed {
            kind,
            status,
            detail,
            attempts,
        } => {
            let status = status.map(|s| s.to_string()).unwrap_or_else(|| "-".into());
            eprintln!(
                "station-broker: source={source_id} outcome=failed kind={kind} status={status} attempts={attempts} detail=\"{detail}\""
            );
        }
        Outcome::Disabled | Outcome::Blocked(_) | Outcome::NotDue => {}
    }
}
