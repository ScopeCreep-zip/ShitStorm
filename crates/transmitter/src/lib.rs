//! `station-transmitter`: the only process that holds the stream key and the
//! only one allowed to reach the ingest.
//!
//! It accepts one FLV stream at a time from playout on a Unix socket, treats
//! it as untrusted input, and publishes it over RTMP inside TLS. Nothing in
//! the media stream can choose where it is sent: the destination comes from
//! an allow-list on disk and the key from a credential file.

pub mod config;
pub mod health;
pub mod key;
pub mod rtmp;
pub mod server;
pub mod tls;
pub mod uplink;
pub mod validate;
