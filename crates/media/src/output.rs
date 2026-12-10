//! Where the encoded stream goes.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use crate::sink::{FileSink, FlvSink, SharedSinks, SinkSet, SocketSink, SocketSinkConfig};
use crate::stats::Counters;

/// Remux a finished FLV into MP4 without re-encoding. Local files only.
pub fn remux_to_mp4(ffmpeg: &Path, flv: &Path, mp4: &Path) -> Result<(), String> {
    let status = Command::new(ffmpeg)
        .args([
            "-nostdin",
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(flv)
        .args(["-c", "copy", "-movflags", "+faststart", "-f", "mp4"])
        .arg(mp4)
        .env_clear()
        .stdin(Stdio::null())
        .status()
        .map_err(|err| format!("cannot run ffmpeg to remux: {err}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("remux to {} failed: {status}", mp4.display()))
    }
}

pub type RemuxPaths = (PathBuf, PathBuf);

/// Create the sinks the encoded stream goes to: a file (remuxed to MP4 on
/// exit when the name says so) or the transmitter socket. Called only once
/// the self-test has passed: this is where the transmitter first hears
/// from playout.
pub fn output_sinks(
    output_file: Option<&Path>,
    socket: &Path,
    fast: bool,
    counters: &Arc<Counters>,
    gop_frames: u32,
) -> Result<(SharedSinks, Option<RemuxPaths>), String> {
    // Where the encoded stream goes.
    let mut remux: Option<RemuxPaths> = None;
    let sinks: Vec<Box<dyn FlvSink>> = if let Some(path) = output_file {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)
                .map_err(|err| format!("{}: {err}", parent.display()))?;
        }
        let is_mp4 = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("mp4"));
        let flv_path = if is_mp4 {
            path.with_extension("mp4.flv")
        } else {
            path.to_path_buf()
        };
        if is_mp4 {
            remux = Some((flv_path.clone(), path.to_path_buf()));
        }
        vec![Box::new(FileSink::new(&flv_path))]
    } else {
        let mut config = SocketSinkConfig::new(socket);
        config.lossless = fast;
        vec![Box::new(SocketSink::new(config, Arc::clone(counters)))]
    };
    let sinks = SinkSet::new(sinks, Arc::clone(counters), u64::from(gop_frames)).shared();
    Ok((sinks, remux))
}
