//! A state directory with a spool and a store, for tests that run ingest
//! and publishing end to end.

use std::fs;
use std::path::{Path, PathBuf};

use station_contracts::observation::Observation;
use station_contracts::publication::Publication;
use station_newsroom::publish::{self, PublishOutcome};
use station_newsroom::{Config, DATABASE_PATH, Store, ingest};

pub struct Pipeline {
    pub state: PathBuf,
    pub store: Store,
    files: usize,
}

impl Pipeline {
    pub fn new(name: &str) -> Self {
        let state = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("pipeline-{name}"));
        let _ = fs::remove_dir_all(&state);
        fs::create_dir_all(state.join(ingest::SPOOL_DIR)).unwrap();
        let store = Store::open(&state.join(DATABASE_PATH)).unwrap();
        Pipeline {
            state,
            store,
            files: 0,
        }
    }

    /// Deliver one spool file and ingest it at `at`.
    pub fn deliver(&mut self, observations: &[Observation], at: i64) {
        let lines: Vec<String> = observations
            .iter()
            .map(|o| serde_json::to_string(o).unwrap())
            .collect();
        self.deliver_lines(&lines, at);
    }

    /// Deliver raw spool lines (such as version 1 records written before
    /// v0.21) as one file and ingest it at `at`.
    pub fn deliver_lines(&mut self, lines: &[String], at: i64) {
        self.files += 1;
        let text: String = lines.iter().map(|l| l.clone() + "\n").collect();
        let name = format!("{:04}.jsonl", self.files);
        fs::write(self.state.join(ingest::SPOOL_DIR).join(name), text).unwrap();
        let report = ingest::ingest_spool(&mut self.store, &self.state, at).unwrap();
        assert!(report.rejected.is_empty(), "{:?}", report.rejected);
    }

    pub fn publish(&mut self, cfg: &Config, at: i64) -> Publication {
        match publish::publish(cfg, &self.state, &mut self.store, at).unwrap() {
            PublishOutcome::Published(p) => *p,
            PublishOutcome::Paused => panic!("unexpectedly paused"),
        }
    }
}
