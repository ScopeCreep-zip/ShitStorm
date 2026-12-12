//! End-to-end checks of the real encode chain: `station-playout` is run in
//! `--fast` mode against the installed `FFmpeg` and the file it writes is
//! inspected with ffprobe and by decoding it again.
//!
//! These tests need `ffmpeg` and `ffprobe` on PATH (with libx264). They fail,
//! rather than skip, when the tools are missing: a silent skip would read as
//! a pass for the format gate.

mod support;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

use station_media::testsrc::{BAR_COLOURS, PatternLayout};

const SECONDS: u32 = 20;
const FPS: u32 = 30;
const SAMPLE_RATE: u32 = 48_000;
const WIDTH: usize = 1920;
const HEIGHT: usize = 1080;
/// Far beyond a debug-build run of the 20-second fixture on a CI runner.
const PLAYOUT_LIMIT: Duration = Duration::from_secs(300);

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn tool(name: &str) -> PathBuf {
    station_media::ffmpeg::resolve_executable(None, name)
        .unwrap_or_else(|err| panic!("{err}. These tests need FFmpeg installed."))
}

fn run_playout(output: &Path, extra: &[&str]) -> String {
    let state = output.with_extension("state");
    let _ = std::fs::remove_dir_all(&state);
    let _ = std::fs::remove_file(output);
    let (status, log) = support::run_bounded(
        Command::new(env!("CARGO_BIN_EXE_station-playout"))
            .arg("--config")
            .arg(repo_root())
            .arg("--state")
            .arg(&state)
            .args([
                "--source",
                "test",
                "--fast",
                "--encoder",
                "x264",
                "--output-file",
            ])
            .arg(output)
            .args(extra),
        PLAYOUT_LIMIT,
    );
    assert!(status.success(), "station-playout failed: {log}");
    log
}

/// The 20-second fixture, produced once and shared by every test.
fn fixture() -> &'static Path {
    static FILE: OnceLock<PathBuf> = OnceLock::new();
    FILE.get_or_init(|| {
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("encode-chain-20s.flv");
        let log = run_playout(
            &path,
            &[
                "--duration-seconds",
                &SECONDS.to_string(),
                "--start-unix",
                "1800000000",
            ],
        );
        // FFmpeg runs at loglevel warning: any line from it is worth seeing.
        let warnings: Vec<&str> = log.lines().filter(|l| l.contains("[ffmpeg")).collect();
        assert!(warnings.is_empty(), "ffmpeg warned: {warnings:#?}");
        path
    })
}

fn ffprobe_json(file: &Path, args: &[&str]) -> serde_json::Value {
    let out = Command::new(tool("ffprobe"))
        .args(["-v", "error", "-of", "json"])
        .args(args)
        .arg(file)
        .output()
        .expect("run ffprobe");
    assert!(
        out.status.success(),
        "ffprobe: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("ffprobe json")
}

fn ffmpeg_decode(file: &Path, args: &[&str]) -> Vec<u8> {
    let out = Command::new(tool("ffmpeg"))
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(file)
        .args(args)
        // Decode what is there: without this FFmpeg pads the 21 ms before the
        // first video frame (the AAC priming offset) with a duplicate.
        .args(["-fps_mode", "passthrough"])
        .arg("pipe:1")
        .output()
        .expect("run ffmpeg");
    assert!(
        out.status.success(),
        "ffmpeg: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

struct Packet {
    pts: f64,
    dts: f64,
    size: u64,
    key: bool,
}

fn packets(file: &Path, stream: &str) -> Vec<Packet> {
    let json = ffprobe_json(
        file,
        &[
            "-select_streams",
            stream,
            "-show_entries",
            "packet=pts_time,dts_time,size,flags",
        ],
    );
    json["packets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| Packet {
            pts: p["pts_time"].as_str().unwrap().parse().unwrap(),
            dts: p["dts_time"].as_str().unwrap().parse().unwrap(),
            size: p["size"].as_str().unwrap().parse().unwrap(),
            key: p["flags"].as_str().unwrap().starts_with('K'),
        })
        .collect()
}

#[test]
fn format_matches_the_transmission_profile() {
    let file = fixture();
    let json = ffprobe_json(file, &["-show_streams", "-show_format"]);
    let streams = json["streams"].as_array().unwrap();
    assert_eq!(streams.len(), 2, "one video and one audio stream");
    let video = streams.iter().find(|s| s["codec_type"] == "video").unwrap();
    let audio = streams.iter().find(|s| s["codec_type"] == "audio").unwrap();

    assert_eq!(video["codec_name"], "h264");
    assert_eq!(video["profile"], "High");
    assert_eq!(video["width"], 1920);
    assert_eq!(video["height"], 1080);
    assert_eq!(video["pix_fmt"], "yuv420p");
    assert_eq!(video["sample_aspect_ratio"], "1:1");
    assert_eq!(video["r_frame_rate"], "30/1");
    assert_eq!(video["avg_frame_rate"], "30/1");
    assert_eq!(video["color_range"], "tv");
    assert_eq!(video["color_space"], "bt709");
    assert_eq!(video["color_transfer"], "bt709");
    assert_eq!(video["color_primaries"], "bt709");
    assert_eq!(video["field_order"], "progressive");

    assert_eq!(audio["codec_name"], "aac");
    assert_eq!(audio["profile"], "LC");
    assert_eq!(audio["sample_rate"], "48000");
    assert_eq!(audio["channels"], 2);
    assert_eq!(audio["channel_layout"], "stereo");

    println!(
        "format: {} {} {}x{} {} sar {} {} fps, range {} matrix {} transfer {} primaries {}; {} {} {} Hz {} ch",
        video["codec_name"],
        video["profile"],
        video["width"],
        video["height"],
        video["pix_fmt"],
        video["sample_aspect_ratio"],
        video["r_frame_rate"],
        video["color_range"],
        video["color_space"],
        video["color_transfer"],
        video["color_primaries"],
        audio["codec_name"],
        audio["profile"],
        audio["sample_rate"],
        audio["channels"],
    );
}

#[test]
fn video_is_constant_frame_rate_with_a_keyframe_every_60_frames_at_4500_kbps() {
    let video = packets(fixture(), "v:0");
    assert_eq!(
        video.len(),
        usize::try_from(SECONDS * FPS).unwrap(),
        "600 video frames"
    );

    // Constant frame rate: every timestamp is its index over 30, to the
    // millisecond FLV can express, and decode order is presentation order.
    let first = video[0].pts;
    for (index, packet) in video.iter().enumerate() {
        let nominal = first + f64::from(u32::try_from(index).unwrap()) / f64::from(FPS);
        assert!(
            (packet.pts - nominal).abs() <= 0.001,
            "frame {index}: pts {} vs {nominal}",
            packet.pts
        );
        assert_eq!(packet.pts, packet.dts, "no reordering in this profile");
    }
    for pair in video.windows(2) {
        assert!(pair[1].dts > pair[0].dts, "timestamps increase");
    }

    let keyframes: Vec<usize> = video
        .iter()
        .enumerate()
        .filter(|(_, p)| p.key)
        .map(|(i, _)| i)
        .collect();
    let expected: Vec<usize> = (0..usize::try_from(SECONDS).unwrap()
        * usize::try_from(FPS).unwrap())
        .step_by(60)
        .collect();
    assert_eq!(keyframes, expected, "IDR exactly every 60 frames");

    let bytes: u64 = video.iter().map(|p| p.size).sum();
    let kbps = f64::from(u32::try_from(bytes).unwrap()) * 8.0 / f64::from(SECONDS) / 1000.0;
    assert!(
        (kbps - 4500.0).abs() <= 4500.0 * 0.03,
        "average video bitrate {kbps:.1} kb/s"
    );

    // Constant bitrate, not just on average: every 1-second window (the VBV
    // buffer length) stays close to the target.
    let mut worst: f64 = 0.0;
    for window in video.chunks(usize::try_from(FPS).unwrap()) {
        let window_kbps =
            f64::from(u32::try_from(window.iter().map(|p| p.size).sum::<u64>()).unwrap()) * 8.0
                / 1000.0;
        worst = worst.max((window_kbps - 4500.0).abs());
        assert!(
            (window_kbps - 4500.0).abs() <= 4500.0 * 0.15,
            "1 s window at {window_kbps:.0} kb/s"
        );
    }
    println!(
        "video: {} frames, keyframes at {:?}, average {kbps:.1} kb/s, worst 1 s window deviation {worst:.0} kb/s",
        video.len(),
        keyframes
    );
}

#[test]
fn audio_is_20_seconds_of_aac_within_one_frame() {
    let file = fixture();
    let audio = packets(file, "a:0");
    // 960 000 samples need 938 AAC frames of 1024; the encoder adds one frame
    // of priming, which FLV cannot signal, so 939 packets is exact.
    let samples = audio.len() as u64 * 1024;
    let seconds = f64::from(u32::try_from(samples).unwrap()) / f64::from(SAMPLE_RATE);
    let aac_frame = 1024.0 / f64::from(SAMPLE_RATE);
    assert!(
        (seconds - f64::from(SECONDS)).abs() <= aac_frame * 1.51,
        "{} packets = {seconds} s",
        audio.len()
    );
    assert!(
        audio.len() == 938 || audio.len() == 939,
        "{} AAC frames",
        audio.len()
    );
    for pair in audio.windows(2) {
        assert!(pair[1].pts > pair[0].pts);
    }
    let span = audio.last().unwrap().pts - audio[0].pts + aac_frame;
    let bytes: u64 = audio.iter().map(|p| p.size).sum();
    let kbps = f64::from(u32::try_from(bytes).unwrap()) * 8.0 / span / 1000.0;
    assert!((kbps - 160.0).abs() <= 16.0, "audio bitrate {kbps:.1} kb/s");

    // Decoded, it is the same length and stereo.
    let pcm = ffmpeg_decode(
        file,
        &["-map", "0:a:0", "-f", "f32le", "-acodec", "pcm_f32le"],
    );
    let decoded = pcm.len() as u64 / 8;
    assert!(
        decoded.abs_diff(u64::from(SECONDS * SAMPLE_RATE)) <= 1024 * 2,
        "{decoded} decoded samples per channel"
    );
    println!(
        "audio: {} AAC frames ({seconds:.3} s incl. 1024 priming samples), packet span {span:.3} s, \
         {kbps:.1} kb/s, {decoded} decoded samples/channel ({:.3} s)",
        audio.len(),
        f64::from(u32::try_from(decoded).unwrap()) / f64::from(SAMPLE_RATE)
    );
}

/// BT.709 limited-range Y'`CbCr` for an 8-bit full-range RGB triple.
fn bt709_limited(rgb: [u8; 3]) -> [f64; 3] {
    let [r, g, b] = rgb.map(|c| f64::from(c) / 255.0);
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let cb = (b - y) / 1.8556;
    let cr = (r - y) / 1.5748;
    [16.0 + 219.0 * y, 128.0 + 224.0 * cb, 128.0 + 224.0 * cr]
}

#[test]
fn decoded_colour_bars_are_bt709_limited_range_not_just_tagged() {
    let file = fixture();
    // Frame 45 has no flash. Decode to the stream's own yuv420p: no colour
    // conversion happens on the way out, so these are the coded values.
    let raw = ffmpeg_decode(
        file,
        &[
            "-map",
            "0:v:0",
            "-vf",
            "select=eq(n\\,45)",
            "-frames:v",
            "1",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "yuv420p",
        ],
    );
    assert_eq!(raw.len(), WIDTH * HEIGHT * 3 / 2);
    let (luma, chroma) = raw.split_at(WIDTH * HEIGHT);
    let (cb_plane, cr_plane) = chroma.split_at(WIDTH * HEIGHT / 4);
    let layout = PatternLayout::new(WIDTH, HEIGHT);

    let mut report = Vec::new();
    for (index, colour) in BAR_COLOURS.iter().enumerate() {
        let x = index * layout.bar_width() + layout.bar_width() / 2;
        let y = 100; // well away from the moving block
        let got = [
            f64::from(luma[y * WIDTH + x]),
            f64::from(cb_plane[(y / 2) * (WIDTH / 2) + x / 2]),
            f64::from(cr_plane[(y / 2) * (WIDTH / 2) + x / 2]),
        ];
        let want = bt709_limited(*colour);
        for plane in 0..3 {
            assert!(
                (got[plane] - want[plane]).abs() <= 3.0,
                "bar {index} {colour:?}: decoded {got:?}, BT.709 limited expects {want:.1?}"
            );
        }
        report.push(format!("{colour:?}->{got:?}"));
    }
    // The discriminating case: BT.601 would put pure green at Y 145, not 173,
    // and full range would put white at 255, not 235.
    let green = f64::from(luma[100 * WIDTH + 3 * layout.bar_width() + layout.bar_width() / 2]);
    assert!((green - 172.6).abs() <= 3.0 && (green - 144.5).abs() > 20.0);

    // The ramp spans 16..235 and never leaves the legal range.
    let ramp_row = usize::midpoint(layout.bars_bottom, layout.ramp_bottom);
    let ramp = &luma[ramp_row * WIDTH..(ramp_row + 1) * WIDTH];
    assert!((i32::from(ramp[2]) - 16).abs() <= 3 && (i32::from(ramp[WIDTH - 3]) - 235).abs() <= 3);
    let (lowest, highest) = luma
        .iter()
        .fold((255u8, 0u8), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    assert!(
        lowest >= 12 && highest <= 239,
        "luma {lowest}..{highest} strays outside the limited range"
    );
    for pair in ramp.windows(64).step_by(64) {
        assert!(pair[63] >= pair[0], "ramp is monotonic");
    }
    println!(
        "colour (R,G,B)->(Y,Cb,Cr): {}; luma range {lowest}..{highest}",
        report.join(" ")
    );
}

#[test]
fn flash_and_click_are_within_one_frame_of_each_other() {
    let file = fixture();
    let layout = PatternLayout::new(WIDTH, HEIGHT);
    let flash = layout.flash;

    // Video: mean level of the flash box, one byte per frame.
    let crop = format!(
        "crop={}:{}:{}:{},scale=1:1:flags=area",
        flash.w, flash.h, flash.x, flash.y
    );
    let levels = ffmpeg_decode(
        file,
        &[
            "-map", "0:v:0", "-vf", &crop, "-f", "rawvideo", "-pix_fmt", "gray",
        ],
    );
    assert_eq!(levels.len(), usize::try_from(SECONDS * FPS).unwrap());
    let flashes: Vec<usize> = levels
        .iter()
        .enumerate()
        .filter(|(_, v)| **v > 128)
        .map(|(i, _)| i)
        .collect();
    let expected: Vec<usize> = (0..usize::try_from(SECONDS).unwrap())
        .map(|s| s * usize::try_from(FPS).unwrap())
        .collect();
    assert_eq!(
        flashes, expected,
        "one flash frame per second, on the second"
    );

    // Audio: first sample of each burst well above the -18 dBFS tone.
    let pcm = ffmpeg_decode(
        file,
        &[
            "-map",
            "0:a:0",
            "-ac",
            "1",
            "-f",
            "f32le",
            "-acodec",
            "pcm_f32le",
        ],
    );
    let samples: Vec<f32> = pcm
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    let mut clicks = Vec::new();
    let mut quiet_until = 0usize;
    for (index, value) in samples.iter().enumerate() {
        if index >= quiet_until && value.abs() > 0.4 {
            clicks.push(index);
            quiet_until = index + usize::try_from(SAMPLE_RATE).unwrap() / 2;
        }
    }
    assert_eq!(
        clicks.len(),
        flashes.len(),
        "one click per flash: {clicks:?}"
    );

    // Presentation times, as a player would compute them: each stream's start
    // time from the container plus the position within the decoded stream.
    let video_packets = packets(file, "v:0");
    let audio_start = packets(file, "a:0")[0].pts;
    let frame_seconds = 1.0 / f64::from(FPS);
    let mut worst_ms: f64 = 0.0;
    let mut offsets = Vec::new();
    for (frame, sample) in flashes.iter().zip(&clicks) {
        let video_time = video_packets[*frame].pts;
        let audio_time =
            audio_start + f64::from(u32::try_from(*sample).unwrap()) / f64::from(SAMPLE_RATE);
        let offset_ms = (audio_time - video_time) * 1000.0;
        offsets.push(offset_ms);
        worst_ms = if offset_ms.abs() > worst_ms.abs() {
            offset_ms
        } else {
            worst_ms
        };
        assert!(
            offset_ms.abs() <= frame_seconds * 1000.0,
            "flash at frame {frame}, click at sample {sample}: {offset_ms:.2} ms"
        );

        // The cruder comparison the gate describes, on raw indices.
        let click_in_frames =
            f64::from(u32::try_from(*sample).unwrap()) / f64::from(SAMPLE_RATE / FPS);
        assert!(
            (click_in_frames - f64::from(u32::try_from(*frame).unwrap())).abs() < 1.0,
            "frame {frame} vs sample {sample}"
        );
    }
    // No drift from the first second to the last.
    let drift = offsets.last().unwrap() - offsets[0];
    assert!(
        drift.abs() < 1.0,
        "sync drifted {drift:.3} ms over {SECONDS} s"
    );
    println!(
        "sync: {} flash/click pairs; audio-minus-video offset first {:.2} ms, last {:.2} ms, worst {worst_ms:.2} ms \
         (positive = sound late); first click at decoded sample {}, first flash at frame {} (pts {:.3} s, audio start {:.3} s)",
        flashes.len(),
        offsets[0],
        offsets.last().unwrap(),
        clicks[0],
        flashes[0],
        video_packets[flashes[0]].pts,
        audio_start,
    );
}

#[test]
fn fast_runs_from_the_same_instant_show_the_same_programme_and_mp4_remux_works() {
    // Three seconds starting two frames before a block boundary, as MP4.
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let mp4 = dir.join("encode-chain-rollover.mp4");
    let start = (1_800_000_000u64 / 600 + 1) * 600 - 1; // one second before a boundary
    run_playout(
        &mp4,
        &[
            "--duration-seconds",
            "3",
            "--start-unix",
            &start.to_string(),
            "--audio",
            "silence",
        ],
    );
    assert!(
        !mp4.with_extension("mp4.flv").exists(),
        "intermediate FLV is removed"
    );

    let json = ffprobe_json(&mp4, &["-show_streams", "-show_format", "-count_frames"]);
    assert!(
        json["format"]["format_name"]
            .as_str()
            .unwrap()
            .contains("mp4")
    );
    let video = json["streams"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["codec_type"] == "video")
        .unwrap();
    assert_eq!(video["nb_read_frames"], "90");
    assert_eq!(video["color_primaries"], "bt709");

    // The flash box lights on the frames where a second begins: frame 0 of
    // the run is :59 of the old block, frame 30 is frame 0 of the next block.
    let layout = PatternLayout::new(WIDTH, HEIGHT);
    let crop = format!(
        "crop={}:{}:{}:{},scale=1:1:flags=area",
        layout.flash.w, layout.flash.h, layout.flash.x, layout.flash.y
    );
    let levels = ffmpeg_decode(
        &mp4,
        &[
            "-map", "0:v:0", "-vf", &crop, "-f", "rawvideo", "-pix_fmt", "gray",
        ],
    );
    let flashes: Vec<usize> = levels
        .iter()
        .enumerate()
        .filter(|(_, v)| **v > 128)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(flashes, [0, 30, 60]);

    // Two runs from the same instant produce the same pictures. zerolatency
    // turns on x264 sliced threads, whose CBR row control varies with thread
    // scheduling (3 distinct encodes in 12 under load), so both runs here use
    // frame threads, which x264 keeps repeatable.
    let deterministic = |file: &Path| {
        run_playout(
            file,
            &[
                "--duration-seconds",
                "3",
                "--start-unix",
                &start.to_string(),
                "--audio",
                "silence",
                "--x264-tune",
                "none",
            ],
        );
    };
    let first = dir.join("encode-chain-rollover-first.mp4");
    let again = dir.join("encode-chain-rollover-again.mp4");
    deterministic(&first);
    deterministic(&again);
    let hash = |file: &Path| ffmpeg_decode(file, &["-map", "0:v:0", "-f", "framemd5"]);
    assert_eq!(
        hash(&first),
        hash(&again),
        "decoded frames differ between identical runs"
    );
}
