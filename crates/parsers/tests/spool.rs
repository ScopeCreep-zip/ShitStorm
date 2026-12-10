//! The file queue: raw pair in, observations or a rejection out.

pub mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{fixture, receipt_for};
use station_contracts::extension::{Extension, Facts};
use station_contracts::observation::{CheckOutcome, Observation, ReceiptRecord};
use station_parsers::spool::Spool;
use station_parsers::{Limits, PARSER_VERSION, canonical};

struct TempState(PathBuf);

impl TempState {
    fn new(tag: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("station-parser-test-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        TempState(dir)
    }
    fn path(&self, rel: &str) -> PathBuf {
        self.0.join(rel)
    }
}

impl Drop for TempState {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Write a raw pair the way the broker does; returns the receipt id.
fn enqueue(state: &Path, source: &str, adapter: &str, role: &str, body: &[u8]) -> String {
    let receipt = receipt_for(source, adapter, role, body);
    let dir = state.join("spool/raw").join(source);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(format!("{}.body", receipt.receipt_id)), body).unwrap();
    fs::write(
        dir.join(format!("{}.receipt.json", receipt.receipt_id)),
        serde_json::to_vec_pretty(&receipt).unwrap(),
    )
    .unwrap();
    receipt.receipt_id
}

fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = match fs::read_dir(dir) {
        Ok(rd) => rd
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect(),
        Err(_) => Vec::new(),
    };
    names.sort();
    names
}

#[test]
fn accepted_body_becomes_jsonl_and_the_raw_pair_is_removed() {
    let state = TempState::new("accept");
    let id = enqueue(
        &state.0,
        "kev",
        "kev_json",
        "exploitation evidence",
        &fixture("kev.json"),
    );
    let summary = Spool::new(&state.0)
        .process_once(&Limits::default())
        .unwrap();
    assert_eq!(
        (summary.accepted, summary.rejected, summary.observations),
        (1, 0, 3)
    );

    let out = fs::read_to_string(state.path(&format!("spool/observations/{id}.jsonl"))).unwrap();
    // Each KEV observation is followed by the sidecars for its stated
    // forensicTriage flag and its CWE ids (none for an empty `cwes`),
    // linked by digest.
    let mut current: Option<Observation> = None;
    let mut facts: Vec<(String, Facts)> = Vec::new();
    for line in out.lines() {
        if line.starts_with("{\"extension_version\":") {
            let ext: Extension = serde_json::from_str(line).unwrap();
            let o = current.as_ref().unwrap();
            assert_eq!((&ext.record_id, &ext.digest), (&o.record_id, &o.digest));
            facts.push((ext.record_id, ext.facts));
        } else {
            let o: Observation = serde_json::from_str(line).unwrap();
            assert_eq!((o.source_id.as_str(), o.payload.kind()), ("kev", "kev"));
            current = Some(o);
        }
    }
    let weak = |c: &str| Facts::Weaknesses {
        cwes: vec![c.into()],
    };
    let triage = |t| Facts::KevTriage { forensic_triage: t };
    assert_eq!(
        facts,
        [
            ("CVE-2026-142748".into(), triage(true)),
            ("CVE-2026-142748".into(), weak("CWE-77")),
            ("CVE-2024-4947".into(), triage(false)),
            ("CVE-2024-4947".into(), weak("CWE-843")),
            ("CVE-2021-44228".into(), triage(false)),
        ]
    );
    assert_eq!(
        files(&state.path("spool/observations")),
        vec![format!("{id}.jsonl"), format!("{id}.receipt.json")]
    );
    assert_eq!(files(&state.path("spool/raw/kev")), Vec::<String>::new());
    assert_eq!(files(&state.path("spool/rejected")), Vec::<String>::new());

    // The receipt record names the parser build; the broker gets an ack.
    let record: ReceiptRecord = serde_json::from_slice(
        &fs::read(state.path(&format!("spool/observations/{id}.receipt.json"))).unwrap(),
    )
    .unwrap();
    assert_eq!(record.outcome, CheckOutcome::Fetched);
    assert_eq!(record.observations, Some(3));
    assert_eq!(record.parser_version.as_deref(), Some(PARSER_VERSION));
    assert_eq!(
        record.sha256,
        Some(canonical::sha256_hex(&fixture("kev.json")))
    );
    assert_eq!(
        files(&state.path("spool/acks/kev")),
        vec![format!("{id}.accepted")]
    );

    // A second pass has nothing to do.
    let again = Spool::new(&state.0)
        .process_once(&Limits::default())
        .unwrap();
    assert_eq!((again.accepted, again.rejected), (0, 0));
}

#[test]
fn unparseable_body_is_moved_to_rejected_with_a_reason_and_no_output() {
    let state = TempState::new("reject");
    let mut bad = fixture("kev.json");
    bad.truncate(bad.len() - 40);
    let id = enqueue(&state.0, "kev", "kev_json", "exploitation evidence", &bad);
    let good = enqueue(
        &state.0,
        "github_status",
        "statuspage",
        "service impact",
        &fixture("statuspage_summary.json"),
    );
    let summary = Spool::new(&state.0)
        .process_once(&Limits::default())
        .unwrap();
    assert_eq!((summary.accepted, summary.rejected), (1, 1));

    // Only the good source produced output; no temp files remain.
    assert_eq!(
        files(&state.path("spool/observations")),
        vec![format!("{good}.jsonl"), format!("{good}.receipt.json")]
    );
    assert_eq!(
        files(&state.path("spool/acks/kev")),
        vec![format!("{id}.rejected")]
    );
    assert_eq!(files(&state.path("spool/raw/kev")), Vec::<String>::new());
    assert_eq!(
        files(&state.path("spool/rejected/kev")),
        vec![
            format!("{id}.body"),
            format!("{id}.reason.txt"),
            format!("{id}.receipt.json")
        ]
    );
    let reason =
        fs::read_to_string(state.path(&format!("spool/rejected/kev/{id}.reason.txt"))).unwrap();
    assert!(reason.starts_with("malformed\n"), "{reason}");
    assert_eq!(
        fs::read(state.path(&format!("spool/rejected/kev/{id}.body"))).unwrap(),
        bad
    );
}

#[test]
fn a_late_failure_leaves_no_partial_output() {
    // EPSS streams rows as it validates; a bad final row must discard them all.
    use std::io::Write;
    let state = TempState::new("partial");
    let mut text = String::from_utf8(fixture("epss.csv")).unwrap();
    text.push_str("CVE-2026-0002,7.5,0.1\n");
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(text.as_bytes()).unwrap();
    let id = enqueue(
        &state.0,
        "epss",
        "epss_csv",
        "probability",
        &enc.finish().unwrap(),
    );
    let summary = Spool::new(&state.0)
        .process_once(&Limits::default())
        .unwrap();
    assert_eq!(
        (summary.accepted, summary.rejected, summary.observations),
        (0, 1, 0)
    );
    assert_eq!(
        files(&state.path("spool/observations")),
        Vec::<String>::new()
    );
    let reason =
        fs::read_to_string(state.path(&format!("spool/rejected/epss/{id}.reason.txt"))).unwrap();
    assert!(reason.starts_with("invalid_field\n"));
}

#[test]
fn tampered_or_mismatched_spool_entries_are_rejected() {
    let state = TempState::new("tamper");
    let spool = Spool::new(&state.0);

    // Body changed after the receipt was written.
    let id = enqueue(&state.0, "kev", "kev_json", "", &fixture("kev.json"));
    fs::write(state.path(&format!("spool/raw/kev/{id}.body")), b"{}").unwrap();
    assert_eq!(spool.process_once(&Limits::default()).unwrap().rejected, 1);
    assert!(
        fs::read_to_string(state.path(&format!("spool/rejected/kev/{id}.reason.txt")))
            .unwrap()
            .starts_with("digest_mismatch")
    );

    // Receipt filed under another source's directory.
    let body = fixture("kev.json");
    let receipt = receipt_for("kev", "kev_json", "", &body);
    let dir = state.path("spool/raw/other");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(format!("{}.body", receipt.receipt_id)), &body).unwrap();
    fs::write(
        dir.join(format!("{}.receipt.json", receipt.receipt_id)),
        serde_json::to_vec(&receipt).unwrap(),
    )
    .unwrap();
    assert_eq!(spool.process_once(&Limits::default()).unwrap().rejected, 1);
    assert!(
        fs::read_to_string(state.path(&format!(
            "spool/rejected/other/{}.reason.txt",
            receipt.receipt_id
        )))
        .unwrap()
        .starts_with("bad_receipt")
    );

    // Receipt without a body, receipt that is not JSON, unknown adapter.
    let dir = state.path("spool/raw/gcp");
    fs::create_dir_all(&dir).unwrap();
    let lonely = receipt_for("gcp", "gcp_incidents", "", b"[]");
    fs::write(dir.join("lonely.receipt.json"), serde_json::to_vec(&serde_json::json!({"receipt_version": 1, "source_id": "gcp", "adapter": "gcp_incidents", "role": "", "receipt_id": "lonely", "url": "https://x.example/", "retrieved_at": lonely.retrieved_at, "http_status": 200, "content_type": null, "sha256": lonely.sha256, "bytes": 2})).unwrap()).unwrap();
    fs::write(dir.join("garbage.receipt.json"), b"\xff\xfe not json").unwrap();
    fs::write(dir.join("garbage.body"), b"x").unwrap();
    let unknown = enqueue(&state.0, "aws", "unresolved", "service impact", b"<rss/>");
    let summary = spool.process_once(&Limits::default()).unwrap();
    assert_eq!((summary.accepted, summary.rejected), (0, 3));
    let read = |p: &str| fs::read_to_string(state.path(p)).unwrap();
    assert!(read("spool/rejected/gcp/lonely.reason.txt").starts_with("missing_body"));
    assert!(read("spool/rejected/gcp/garbage.reason.txt").starts_with("bad_receipt"));
    assert!(
        read(&format!("spool/rejected/aws/{unknown}.reason.txt"))
            .starts_with("unsupported_adapter")
    );
    assert_eq!(
        files(&state.path("spool/observations")),
        Vec::<String>::new()
    );
    assert_eq!(files(&state.path("spool/raw/gcp")), Vec::<String>::new());
}

#[test]
fn symlinked_body_or_receipt_is_rejected_as_unsafe_and_never_read() {
    let state = TempState::new("symlink");
    let id = enqueue(
        &state.0,
        "kev",
        "kev_json",
        "exploitation evidence",
        &fixture("kev.json"),
    );
    let dir = state.path("spool/raw/kev");
    let body = dir.join(format!("{id}.body"));
    let elsewhere = state.path("elsewhere.json");
    fs::rename(&body, &elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &body).unwrap();

    let mut linked = receipt_for("kev", "kev_json", "", b"{}");
    linked.receipt_id = "linked".into();
    let real = state.path("real.receipt.json");
    fs::write(&real, serde_json::to_vec(&linked).unwrap()).unwrap();
    std::os::unix::fs::symlink(
        &real,
        dir.join(format!("{}.receipt.json", linked.receipt_id)),
    )
    .unwrap();

    let summary = Spool::new(&state.0)
        .process_once(&Limits::default())
        .unwrap();
    assert_eq!((summary.accepted, summary.rejected), (0, 2));
    for stem in [&id, &linked.receipt_id] {
        let reason =
            fs::read_to_string(state.path(&format!("spool/rejected/kev/{stem}.reason.txt")))
                .unwrap();
        assert!(
            reason.starts_with("unsafe_file\nspool file refused: is a symbolic link"),
            "{reason}"
        );
    }
    assert_eq!(
        files(&state.path("spool/observations")),
        Vec::<String>::new()
    );
}

#[test]
fn committed_output_is_not_reprocessed_after_a_crash_before_cleanup() {
    let state = TempState::new("idempotent");
    let id = enqueue(&state.0, "kev", "kev_json", "", &fixture("kev.json"));
    fs::create_dir_all(state.path("spool/observations")).unwrap();
    fs::write(
        state.path(&format!("spool/observations/{id}.jsonl")),
        b"already committed\n",
    )
    .unwrap();
    let summary = Spool::new(&state.0)
        .process_once(&Limits::default())
        .unwrap();
    assert_eq!((summary.accepted, summary.rejected), (0, 0));
    assert_eq!(
        fs::read(state.path(&format!("spool/observations/{id}.jsonl"))).unwrap(),
        b"already committed\n"
    );
    assert_eq!(files(&state.path("spool/raw/kev")), Vec::<String>::new());
}

#[test]
fn stray_files_and_unsafe_names_are_ignored() {
    let state = TempState::new("stray");
    let dir = state.path("spool/raw/kev");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("in-flight.body.tmp"), b"partial").unwrap();
    fs::write(dir.join("in-flight.receipt.json.tmp"), b"{").unwrap();
    fs::write(dir.join("orphan.body"), b"no receipt yet").unwrap();
    fs::create_dir_all(state.path("spool/raw/.hidden")).unwrap();
    fs::write(state.path("spool/raw/.hidden/x.receipt.json"), b"{}").unwrap();
    let summary = Spool::new(&state.0)
        .process_once(&Limits::default())
        .unwrap();
    assert_eq!((summary.accepted, summary.rejected), (0, 0));
    assert_eq!(files(&dir).len(), 3);
}

#[test]
fn archive_adapter_runs_from_the_spool_file() {
    use std::io::{Cursor, Write};
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    w.start_file(
        "deltaCves/CVE-2024-4947.json",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    w.write_all(&fixture("CVE-2024-4947.json")).unwrap();
    let body = w.finish().unwrap().into_inner();
    let state = TempState::new("archive");
    let id = enqueue(
        &state.0,
        "cve",
        "cve_release",
        "vulnerability identity",
        &body,
    );
    let summary = Spool::new(&state.0)
        .process_once(&Limits::default())
        .unwrap();
    assert_eq!((summary.accepted, summary.observations), (1, 1));
    let line = fs::read_to_string(state.path(&format!("spool/observations/{id}.jsonl"))).unwrap();
    let lines: Vec<&str> = line.lines().collect();
    let o: Observation = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(o.record_id, "CVE-2024-4947");
    let ext: Extension = serde_json::from_str(lines[1]).unwrap();
    assert_eq!(ext.digest, o.digest);
    let Facts::Ssvc(ssvc) = ext.facts else {
        panic!("unexpected sidecar {:?}", ext.facts);
    };
    assert_eq!(
        (
            ssvc.exploitation.as_str(),
            ssvc.automatable.as_str(),
            ssvc.technical_impact.as_str(),
            ssvc.version.as_str(),
            ssvc.assessor.as_str(),
            ssvc.assessed_at.as_deref(),
        ),
        (
            "active",
            "no",
            "total",
            "2.0.3",
            "CISA-ADP",
            Some("2024-05-23T20:01:07Z")
        )
    );
}

#[test]
fn rejected_directory_is_bounded() {
    let state = TempState::new("prune");
    let spool = Spool::new(&state.0);
    let dir = state.path("spool/raw/kev");
    fs::create_dir_all(&dir).unwrap();
    let total = station_parsers::spool::REJECTED_KEEP + 5;
    for i in 0..total {
        let body = format!("not json {i}");
        let mut receipt = receipt_for("kev", "kev_json", "", body.as_bytes());
        receipt.receipt_id = format!("kev-20261209T18{i:02}00Z-0123456789abcdef");
        fs::write(dir.join(format!("{}.body", receipt.receipt_id)), &body).unwrap();
        fs::write(
            dir.join(format!("{}.receipt.json", receipt.receipt_id)),
            serde_json::to_vec(&receipt).unwrap(),
        )
        .unwrap();
    }
    assert_eq!(
        spool.process_once(&Limits::default()).unwrap().rejected,
        total
    );
    let kept = files(&state.path("spool/rejected/kev"));
    assert_eq!(kept.len(), station_parsers::spool::REJECTED_KEEP * 3);
    // The oldest five are gone, the newest remain.
    assert!(kept.iter().all(|f| !f.starts_with("kev-20261209T180400Z")));
    assert!(kept.contains(&"kev-20261209T180500Z-0123456789abcdef.reason.txt".to_string()));
    assert!(kept.contains(&format!(
        "kev-20261209T18{:02}00Z-0123456789abcdef.body",
        total - 1
    )));
}

fn check_json(source: &str, id: &str, outcome: &str, extra: &str) -> String {
    format!(
        "{{\"record_version\":1,\"source_id\":\"{source}\",\"receipt_id\":\"{id}\",\"retrieved_at\":\"2026-12-09T18:05:00Z\",\"outcome\":\"{outcome}\",\"http_status\":304,\"sha256\":null,\"observations\":null,\"parser_version\":null{extra}}}"
    )
}

#[test]
fn broker_checks_pass_through_as_receipt_records() {
    let state = TempState::new("checks");
    let dir = state.path("spool/raw/github_status");
    fs::create_dir_all(&dir).unwrap();
    let id = "github_status-20261209T180500Z-check";
    fs::write(
        dir.join(format!("{id}.check.json")),
        check_json("github_status", id, "not_modified", ""),
    )
    .unwrap();
    // A check filed under the wrong id, and one claiming a fetched body.
    let wrong = "github_status-20261209T180600Z-check";
    fs::write(
        dir.join(format!("{wrong}.check.json")),
        check_json("github_status", "someone-else", "not_modified", ""),
    )
    .unwrap();
    let fetched = "github_status-20261209T180700Z-check";
    fs::write(
        dir.join(format!("{fetched}.check.json")),
        check_json("github_status", fetched, "fetched", ""),
    )
    .unwrap();

    let summary = Spool::new(&state.0)
        .process_once(&Limits::default())
        .unwrap();
    assert_eq!(
        (summary.checks, summary.rejected, summary.accepted),
        (1, 2, 0)
    );
    let record: ReceiptRecord = serde_json::from_slice(
        &fs::read(state.path(&format!("spool/observations/{id}.receipt.json"))).unwrap(),
    )
    .unwrap();
    assert_eq!(record.outcome, CheckOutcome::NotModified);
    assert_eq!(record.retrieved_at, "2026-12-09T18:05:00Z");
    assert_eq!(record.observations, Some(0));
    assert_eq!(record.parser_version.as_deref(), Some(PARSER_VERSION));
    assert_eq!(files(&dir), Vec::<String>::new());
    let rejected = files(&state.path("spool/rejected/github_status"));
    assert!(rejected.contains(&format!("{wrong}.check.json")));
    assert!(rejected.contains(&format!("{fetched}.reason.txt")));
    // Checks are not fetches: the broker waits on no acknowledgement.
    assert_eq!(
        files(&state.path("spool/acks/github_status")),
        Vec::<String>::new()
    );
}

#[test]
fn a_crash_after_the_output_still_writes_the_record_and_ack() {
    let state = TempState::new("record-recovery");
    let id = enqueue(&state.0, "kev", "kev_json", "", &fixture("kev.json"));
    fs::create_dir_all(state.path("spool/observations")).unwrap();
    fs::write(
        state.path(&format!("spool/observations/{id}.jsonl")),
        b"{}\n{}\n",
    )
    .unwrap();
    Spool::new(&state.0)
        .process_once(&Limits::default())
        .unwrap();
    let record: ReceiptRecord = serde_json::from_slice(
        &fs::read(state.path(&format!("spool/observations/{id}.receipt.json"))).unwrap(),
    )
    .unwrap();
    assert_eq!(record.observations, Some(2));
    assert_eq!(
        files(&state.path("spool/acks/kev")),
        vec![format!("{id}.accepted")]
    );
}

#[test]
fn acknowledgements_are_bounded() {
    let state = TempState::new("acks");
    let acks = state.path("spool/acks");
    let total = station_parsers::record::ACK_KEEP + 3;
    for i in 0..total {
        station_parsers::record::acknowledge(
            &acks,
            "kev",
            &format!("kev-20261209T18{i:02}00Z-0123456789abcdef"),
            i % 2 == 0,
        )
        .unwrap();
    }
    let kept = files(&acks.join("kev"));
    assert_eq!(kept.len(), station_parsers::record::ACK_KEEP);
    assert!(kept.iter().all(|f| !f.starts_with("kev-20261209T180200Z")));
    // A later verdict for the same receipt replaces the earlier one.
    let last = format!("kev-20261209T18{:02}00Z-0123456789abcdef", total - 1);
    station_parsers::record::acknowledge(&acks, "kev", &last, false).unwrap();
    let kept = files(&acks.join("kev"));
    assert!(kept.contains(&format!("{last}.rejected")));
    assert!(!kept.contains(&format!("{last}.accepted")));
}
