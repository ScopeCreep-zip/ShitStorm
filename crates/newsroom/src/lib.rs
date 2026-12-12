//! The newsroom: ingest observation files into SQLite, derive claims and
//! assessments by fixed deterministic rules, and publish an immutable
//! `Publication`. No network, no editor, no model: every rule is a pure
//! function of stored observations and an explicit `as_of`.

mod advisory;
pub mod aired;
pub mod assess;
pub mod claims;
pub mod config;
pub mod consumer;
mod corrections;
pub mod derive;
mod desk;
pub mod error;
pub mod evidence;
pub mod export;
pub mod impact;
pub mod ingest;
pub mod legacy;
pub mod lineage;
pub mod media_topic;
mod owasp;
pub mod publish;
pub mod relevance;
pub mod resolver;
pub mod rules;
pub mod runner;
pub mod status;
pub mod store;
pub mod timeutil;
pub mod util;
pub mod vulns;

pub use config::Config;
pub use error::{Error, Result};
pub use store::Store;

/// Database location under the state directory.
pub const DATABASE_PATH: &str = "newsroom/newsroom.sqlite";
