//! Observation sidecars: SSVC and KEV forensic-triage facts the closed
//! observation schema has no field for travel beside the observation they
//! name by digest, and reach the vulnerability card attributed.

#[expect(
    dead_code,
    reason = "these tests publish; the derivation fixtures serve others"
)]
mod common;
mod pipeline;

use std::fs;

use common::*;
use pipeline::Pipeline;
use station_contracts::extension::{EXTENSION_VERSION, Extension, Facts, Ssvc};
use station_contracts::observation::Observation;
use station_newsroom::ingest;
use station_newsroom::timeutil::{DAY, HOUR};

fn line<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap()
}

fn sidecar(o: &Observation, facts: Facts) -> Extension {
    Extension {
        extension_version: EXTENSION_VERSION,
        source_id: o.source_id.clone(),
        record_id: o.record_id.clone(),
        digest: o.digest.clone(),
        facts,
    }
}

fn ssvc() -> Facts {
    Facts::Ssvc(Ssvc {
        version: "2.0.3".into(),
        assessed_at: Some("2026-12-08T10:00:00Z".into()),
        assessor: "CISA-ADP".into(),
        exploitation: "active".into(),
        automatable: "no".into(),
        technical_impact: "total".into(),
    })
}

#[test]
fn ssvc_and_forensic_triage_reach_the_card() {
    let cfg = config(&["kev", "cve"]);
    let t = now();
    let entry = kev("CVE-2026-1000", t - DAY, t - HOUR, None);
    let rec = record("cve", "CVE-2026-1000", 9.8, t - DAY);
    let mut p = Pipeline::new("sidecars-card");
    p.deliver_lines(
        &[
            line(&entry),
            line(&sidecar(
                &entry,
                Facts::KevTriage {
                    forensic_triage: true,
                },
            )),
            line(&rec),
            line(&sidecar(&rec, ssvc())),
        ],
        t - HOUR,
    );
    let publication = p.publish(&cfg, t);
    let card = &publication.views.vulnerabilities[0];
    assert_eq!(card.kev_forensic_triage, Some(true));
    let Facts::Ssvc(expected) = ssvc() else {
        unreachable!()
    };
    assert_eq!(card.ssvc.as_ref(), Some(&expected));
    // SSVC is attributed display: it does not make the card's CVE an
    // official warning on its own (03), so no scope changes because of it.
    let without = {
        let mut q = Pipeline::new("sidecars-card-plain");
        q.deliver(&[entry, rec], t - HOUR);
        q.publish(&cfg, t)
    };
    assert_eq!(without.views.vulnerabilities[0].ssvc, None);
    assert_eq!(without.views.vulnerabilities[0].kev_forensic_triage, None);
    assert_eq!(without.views.conditions, publication.views.conditions);
}

#[test]
fn a_sidecar_without_its_observation_rejects_the_file() {
    let t = now();
    let rec = record("cve", "CVE-2026-1001", 7.5, t - DAY);
    let mut p = Pipeline::new("sidecars-orphan");
    let spool = p.state.join(ingest::SPOOL_DIR);
    fs::write(
        spool.join("0001.jsonl"),
        line(&sidecar(&rec, ssvc())) + "\n",
    )
    .unwrap();
    let report = ingest::ingest_spool(&mut p.store, &p.state, t).unwrap();
    assert_eq!(report.rejected.len(), 1, "{report:?}");

    // On a kev observation, an SSVC sidecar is refused too.
    let entry = kev("CVE-2026-1001", t - DAY, t - HOUR, None);
    let text = [line(&entry), line(&sidecar(&entry, ssvc()))].join("\n") + "\n";
    fs::write(spool.join("0002.jsonl"), text).unwrap();
    let report = ingest::ingest_spool(&mut p.store, &p.state, t).unwrap();
    assert_eq!(report.rejected.len(), 1, "{report:?}");
    assert_eq!(p.store.observation_count().unwrap(), 0);
}
