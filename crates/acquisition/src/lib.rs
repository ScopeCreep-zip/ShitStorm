//! The acquisition broker: the one station component allowed to reach the
//! network, and only to registered HTTPS origins.
//!
//! * [`config`] loads the source registry and the request budgets.
//! * [`client`] performs one bounded, policy-checked fetch.
//! * `discovery` picks the asset of a two-step fetch from its index.
//! * [`spool`] hands the body and its receipt to the parser as files.
//! * [`cursor`] persists per-source validators and scheduling state.
//! * [`pending`] holds validators until the parser accepts their body.
//! * [`broker`] decides what is due and applies retry and backoff.
//!
//! Nothing here interprets a response body beyond the discovery document
//! of a `discovery` source; parsing belongs to `station-parsers`.

// Untrusted input: a panic here is a remote crash (06 "Input and availability").
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

pub mod broker;
pub mod client;
pub mod config;
pub mod credentials;
pub mod cursor;
mod discovery;
pub mod lookup;
mod outcome;
pub mod pending;
pub mod spool;
pub mod timeutil;
pub mod url;

/// Generic, identifiable client name. No station, operator or host details.
pub const USER_AGENT: &str = concat!("station-broker/", env!("CARGO_PKG_VERSION"));
