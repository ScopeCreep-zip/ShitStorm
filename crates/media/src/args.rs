//! Command-line arguments for `station-playout`.

use std::path::PathBuf;

pub(crate) const USAGE: &str = "\
station-playout: the real-time media engine

USAGE: station-playout [options]

  --config <dir>           directory holding config/ and production/ (default .)
  --state <dir>            state directory (default ./state)
  --socket <path>          transmitter socket to connect to (default <state>/run/transmit.sock)
  --source station|test    the programme (default) or the built-in test pattern
  --audio tone|click|silence
                           test source audio: 1 kHz tone, tone + sync click (default), or silence
  --encoder x264|vaapi|auto
                           video encoder (default auto: VA-API if a probe encode works, else x264)
  --ffmpeg <path>          ffmpeg executable (default: found on PATH)
  --vaapi-device <path>    VA-API render node (default /dev/dri/renderD128)
  --x264-preset <name>     x264 preset (default veryfast)
  --x264-tune <name|none>  x264 tune (default zerolatency)
  --slate-rgba <path>      continuity slate as raw 1920x1080 RGBA (default: the built-in
                           technical-difficulty slate with the station name and UTC time)
  --renderer-timeout-seconds <n>
                           exit non-zero after n seconds without a fresh frame (default 30)
  --output-file <path>     write FLV to a file instead of the transmitter socket
                           (a .mp4 path is remuxed from FLV on exit)
  --duration-seconds <n>   stop after n seconds of media
  --start-unix <t>         programme position as if started at Unix time t (default: now)
  --fast                   run faster than real time, dropping nothing (offline and tests)
  --rotation-seconds <n>   testing only: rotate the session after n seconds instead of the
                           profile's planned_session_rotation_hours
  --help
";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EncoderChoice {
    X264,
    Vaapi,
    Auto,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AudioChoice {
    Tone,
    Click,
    Silence,
}

#[derive(Debug, Clone)]
pub(crate) struct Args {
    pub(crate) config: PathBuf,
    pub(crate) state: PathBuf,
    pub(crate) socket: Option<PathBuf>,
    pub(crate) source: String,
    pub(crate) audio: AudioChoice,
    pub(crate) encoder: EncoderChoice,
    pub(crate) ffmpeg: Option<PathBuf>,
    pub(crate) vaapi_device: Option<PathBuf>,
    pub(crate) x264_preset: Option<String>,
    pub(crate) x264_tune: Option<String>,
    pub(crate) slate_rgba: Option<PathBuf>,
    pub(crate) output_file: Option<PathBuf>,
    pub(crate) duration_seconds: Option<u64>,
    pub(crate) start_unix: Option<u64>,
    pub(crate) fast: bool,
    pub(crate) rotation_seconds: Option<u64>,
    pub(crate) renderer_timeout_seconds: u64,
}

pub(crate) fn parse_args(argv: impl Iterator<Item = String>) -> Result<Option<Args>, String> {
    let mut args = Args {
        config: PathBuf::from("."),
        state: PathBuf::from("./state"),
        socket: None,
        source: "station".into(),
        audio: AudioChoice::Click,
        encoder: EncoderChoice::Auto,
        ffmpeg: None,
        vaapi_device: None,
        x264_preset: None,
        x264_tune: None,
        slate_rgba: None,
        output_file: None,
        duration_seconds: None,
        start_unix: None,
        fast: false,
        rotation_seconds: None,
        renderer_timeout_seconds: 30,
    };
    let mut argv = argv;
    while let Some(flag) = argv.next() {
        let mut value = |name: &str| argv.next().ok_or_else(|| format!("{name} needs a value"));
        match flag.as_str() {
            "--help" | "-h" => return Ok(None),
            "--config" => args.config = value("--config")?.into(),
            "--state" => args.state = value("--state")?.into(),
            "--socket" => args.socket = Some(value("--socket")?.into()),
            "--source" => args.source = value("--source")?,
            "--audio" => {
                args.audio = match value("--audio")?.as_str() {
                    "tone" => AudioChoice::Tone,
                    "click" => AudioChoice::Click,
                    "silence" => AudioChoice::Silence,
                    other => return Err(format!("unknown --audio `{other}`")),
                }
            }
            "--encoder" => {
                args.encoder = match value("--encoder")?.as_str() {
                    "x264" => EncoderChoice::X264,
                    "vaapi" => EncoderChoice::Vaapi,
                    "auto" => EncoderChoice::Auto,
                    other => return Err(format!("unknown --encoder `{other}`")),
                }
            }
            "--ffmpeg" => args.ffmpeg = Some(value("--ffmpeg")?.into()),
            "--vaapi-device" => args.vaapi_device = Some(value("--vaapi-device")?.into()),
            "--x264-preset" => args.x264_preset = Some(value("--x264-preset")?),
            "--x264-tune" => args.x264_tune = Some(value("--x264-tune")?),
            "--slate-rgba" => args.slate_rgba = Some(value("--slate-rgba")?.into()),
            "--output-file" => args.output_file = Some(value("--output-file")?.into()),
            "--duration-seconds" => {
                let text = value("--duration-seconds")?;
                args.duration_seconds = Some(
                    text.parse()
                        .map_err(|_| format!("bad --duration-seconds `{text}`"))?,
                );
            }
            "--start-unix" => {
                let text = value("--start-unix")?;
                args.start_unix = Some(
                    text.parse()
                        .map_err(|_| format!("bad --start-unix `{text}`"))?,
                );
            }
            "--fast" => args.fast = true,
            "--rotation-seconds" => {
                let text = value("--rotation-seconds")?;
                args.rotation_seconds = Some(
                    text.parse()
                        .map_err(|_| format!("bad --rotation-seconds `{text}`"))?,
                );
            }
            "--renderer-timeout-seconds" => {
                let text = value("--renderer-timeout-seconds")?;
                args.renderer_timeout_seconds = text
                    .parse()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or_else(|| format!("bad --renderer-timeout-seconds `{text}`"))?;
            }
            other => return Err(format!("unknown argument `{other}`")),
        }
    }
    if args.source != "station" && args.source != "test" {
        return Err(format!(
            "unknown --source `{}`; use `station` or `test`",
            args.source
        ));
    }
    if args.fast && args.start_unix.is_none() {
        // A fast run has no relation to the wall clock; make it reproducible.
        args.start_unix = Some(0);
    }
    Ok(Some(args))
}
