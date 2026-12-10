//! FFmpeg command construction and FLV parsing.

use super::*;

fn profile() -> TransmissionProfile {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = std::fs::read_to_string(root.join(station_contracts::TRANSMISSION_PATH)).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn strings(config: &FfmpegConfig) -> Vec<String> {
    config
        .args()
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

fn value_of<'a>(args: &'a [String], flag: &str) -> &'a str {
    let at = args
        .iter()
        .position(|a| a == flag)
        .unwrap_or_else(|| panic!("{flag} missing"));
    &args[at + 1]
}

#[test]
fn x264_arguments_follow_the_transmission_profile() {
    let config =
        FfmpegConfig::from_profile(Path::new("/usr/bin/ffmpeg"), VideoEncoder::X264, &profile())
            .unwrap();
    let args = strings(&config);
    assert_eq!(args[0], "-nostdin");
    assert_eq!(value_of(&args, "-video_size"), "1920x1080");
    assert_eq!(value_of(&args, "-framerate"), "30");
    assert_eq!(value_of(&args, "-c:v"), "libx264");
    assert_eq!(value_of(&args, "-profile:v"), "high");
    assert_eq!(value_of(&args, "-pix_fmt"), "yuv420p");
    for flag in ["-b:v", "-minrate", "-maxrate", "-bufsize"] {
        assert_eq!(value_of(&args, flag), "4500k", "{flag}");
    }
    assert_eq!(value_of(&args, "-g"), "60");
    assert_eq!(value_of(&args, "-keyint_min"), "60");
    assert_eq!(value_of(&args, "-sc_threshold"), "0");
    assert_eq!(value_of(&args, "-c:a"), "aac");
    assert_eq!(value_of(&args, "-b:a"), "160k");
    assert_eq!(value_of(&args, "-aac_is"), "0");
    assert_eq!(value_of(&args, "-f"), "rawvideo");
    for flag in ["-color_primaries", "-color_trc", "-colorspace"] {
        assert_eq!(value_of(&args, flag), "bt709", "{flag}");
    }
    assert_eq!(value_of(&args, "-color_range"), "tv");
    assert!(value_of(&args, "-vf").contains("out_color_matrix=bt709"));
    assert!(value_of(&args, "-vf").contains("out_range=tv"));
    assert_eq!(args.last().unwrap(), "pipe:1");
}

#[test]
fn vaapi_arguments_upload_nv12_and_ask_for_cbr() {
    let config = FfmpegConfig::from_profile(
        Path::new("/usr/bin/ffmpeg"),
        VideoEncoder::Vaapi,
        &profile(),
    )
    .unwrap();
    let args = strings(&config);
    assert_eq!(value_of(&args, "-vaapi_device"), "/dev/dri/renderD128");
    assert_eq!(value_of(&args, "-c:v"), "h264_vaapi");
    assert_eq!(value_of(&args, "-rc_mode"), "CBR");
    assert!(value_of(&args, "-vf").ends_with("format=nv12,hwupload"));
    for flag in ["-b:v", "-maxrate", "-bufsize"] {
        assert_eq!(value_of(&args, flag), "4500k", "{flag}");
    }
    assert_eq!(value_of(&args, "-g"), "60");
    assert!(!args.iter().any(|a| a == "libx264" || a == "-preset"));
}

#[test]
fn no_argument_names_a_network_destination_or_a_file() {
    for encoder in [VideoEncoder::X264, VideoEncoder::Vaapi] {
        let config =
            FfmpegConfig::from_profile(Path::new("/usr/bin/ffmpeg"), encoder, &profile()).unwrap();
        let args = strings(&config);
        for arg in &args {
            let lower = arg.to_ascii_lowercase();
            assert!(!lower.contains("://"), "{arg}");
            for scheme in [
                "rtmp", "rtmps", "http", "https", "tcp", "udp", "srt", "tls", "rtp", "ftp",
            ] {
                assert!(!lower.starts_with(&format!("{scheme}:")), "{arg}");
            }
        }
        // The only inputs and the only output are inherited descriptors.
        let inputs: Vec<&str> = args
            .iter()
            .enumerate()
            .filter(|(_, a)| *a == "-i")
            .map(|(i, _)| args[i + 1].as_str())
            .collect();
        assert_eq!(inputs, ["pipe:3", "pipe:4"]);
        assert_eq!(args.iter().filter(|a| a.starts_with("pipe:")).count(), 3);
        assert_eq!(
            args.iter().filter(|a| *a == "-protocol_whitelist").count(),
            2
        );
    }
}

#[test]
fn unsupported_profiles_are_refused() {
    let mut odd = profile();
    odd.pixel_format = "yuv444p".into();
    let err =
        FfmpegConfig::from_profile(Path::new("ffmpeg"), VideoEncoder::X264, &odd).unwrap_err();
    assert!(err.contains("pixel_format"), "{err}");
    let mut odd = profile();
    odd.color_range = "pc".into();
    assert!(FfmpegConfig::from_profile(Path::new("ffmpeg"), VideoEncoder::X264, &odd).is_err());
    let mut odd = profile();
    odd.channels = 6;
    assert!(FfmpegConfig::from_profile(Path::new("ffmpeg"), VideoEncoder::X264, &odd).is_err());
}

#[test]
fn missing_executable_is_a_clear_error() {
    let err = resolve_executable(Some(Path::new("/nonexistent/ffmpeg")), "ffmpeg").unwrap_err();
    assert!(err.contains("not an executable"), "{err}");
}
