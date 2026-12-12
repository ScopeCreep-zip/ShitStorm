//! Decoding of local WAV, FLAC and MP3 files to float PCM, resampling, and a
//! small WAV writer. Any other container is rejected by its magic bytes.

use std::fmt;
use std::io::Cursor;
use std::path::Path;

/// Station sample rate.
pub const SAMPLE_RATE: u32 = 48_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Container {
    Wav,
    Flac,
    Mp3,
}

#[derive(Debug)]
pub enum DecodeError {
    Io(std::io::Error),
    /// Not a RIFF/WAVE or FLAC stream.
    UnsupportedContainer,
    UnsupportedFormat(String),
    Malformed(String),
    TooLong,
    NonFinite,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecodeError::Io(e) => write!(f, "io: {e}"),
            DecodeError::UnsupportedContainer => write!(f, "not a WAV, FLAC or MP3 file"),
            DecodeError::UnsupportedFormat(s) => write!(f, "unsupported format: {s}"),
            DecodeError::Malformed(s) => write!(f, "malformed audio: {s}"),
            DecodeError::TooLong => write!(f, "audio exceeds the duration bound"),
            DecodeError::NonFinite => write!(f, "audio contains non-finite samples"),
        }
    }
}

impl std::error::Error for DecodeError {}

impl From<std::io::Error> for DecodeError {
    fn from(e: std::io::Error) -> Self {
        DecodeError::Io(e)
    }
}

/// Stream parameters read from a header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Probe {
    pub container: Container,
    pub sample_rate: u32,
    pub channels: u16,
    /// Frames (samples per channel) at the file's own rate.
    pub frames: u64,
}

/// Decoded audio at the file's own rate, interleaved.
#[derive(Debug, Clone, PartialEq)]
pub struct RawAudio {
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
}

impl RawAudio {
    #[must_use]
    pub fn frames(&self) -> usize {
        self.samples.len() / self.channels.max(1) as usize
    }
}

pub fn sniff(bytes: &[u8]) -> Result<Container, DecodeError> {
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
        Ok(Container::Wav)
    } else if bytes.len() >= 4 && &bytes[0..4] == b"fLaC" {
        Ok(Container::Flac)
    } else if (bytes.len() >= 3 && &bytes[0..3] == b"ID3")
        || (bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] & 0xE0 == 0xE0)
    {
        Ok(Container::Mp3)
    } else {
        Err(DecodeError::UnsupportedContainer)
    }
}

fn check_stream(sample_rate: u32, channels: u32) -> Result<(), DecodeError> {
    if !(8_000..=192_000).contains(&sample_rate) {
        return Err(DecodeError::UnsupportedFormat(format!(
            "sample rate {sample_rate}"
        )));
    }
    if !(1..=2).contains(&channels) {
        return Err(DecodeError::UnsupportedFormat(format!(
            "{channels} channels"
        )));
    }
    Ok(())
}

pub fn probe_bytes(bytes: &[u8]) -> Result<Probe, DecodeError> {
    match sniff(bytes)? {
        Container::Wav => {
            let r = hound::WavReader::new(Cursor::new(bytes))
                .map_err(|e| DecodeError::Malformed(e.to_string()))?;
            let spec = r.spec();
            check_stream(spec.sample_rate, u32::from(spec.channels))?;
            Ok(Probe {
                container: Container::Wav,
                sample_rate: spec.sample_rate,
                channels: spec.channels,
                frames: u64::from(r.duration()),
            })
        }
        Container::Flac => {
            let r = claxon::FlacReader::new(Cursor::new(bytes))
                .map_err(|e| DecodeError::Malformed(e.to_string()))?;
            let info = r.streaminfo();
            check_stream(info.sample_rate, info.channels)?;
            let frames = info
                .samples
                .ok_or_else(|| DecodeError::Malformed("FLAC without a sample count".into()))?;
            #[expect(
                clippy::cast_possible_truncation,
                reason = "check_stream has already restricted FLAC input to one or two channels"
            )]
            let channels = info.channels as u16;
            Ok(Probe {
                container: Container::Flac,
                sample_rate: info.sample_rate,
                channels,
                frames,
            })
        }
        Container::Mp3 => {
            // MP3 has no reliable length header: decode to measure.
            let raw = decode_mp3(bytes, u64::MAX)?;
            Ok(Probe {
                container: Container::Mp3,
                sample_rate: raw.sample_rate,
                channels: raw.channels,
                frames: raw.frames() as u64,
            })
        }
    }
}

/// Decode an MP3 stream with symphonia, bounded by `max_frames`.
fn decode_mp3(bytes: &[u8], max_frames: u64) -> Result<RawAudio, DecodeError> {
    use symphonia::core::codecs::audio::AudioDecoderOptions;
    use symphonia::core::errors::Error;
    use symphonia::core::formats::probe::Hint;
    use symphonia::core::formats::{FormatOptions, TrackType};
    use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
    use symphonia::core::meta::MetadataOptions;

    let malformed = |e: Error| DecodeError::Malformed(e.to_string());
    let mss = MediaSourceStream::new(
        Box::new(Cursor::new(bytes.to_vec())),
        MediaSourceStreamOptions::default(),
    );
    let mut hint = Hint::new();
    hint.with_extension("mp3");
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(malformed)?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| DecodeError::Malformed("no audio track".into()))?;
    let track_id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|params| params.audio())
        .ok_or_else(|| DecodeError::Malformed("no audio codec parameters".into()))?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(malformed)?;
    let mut samples = Vec::new();
    let (mut rate, mut channels) = (0u32, 0u16);
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(malformed(e)),
        };
        if packet.track_id != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            // A corrupt frame is skipped, as players do.
            Err(Error::DecodeError(_)) => continue,
            Err(e) => return Err(malformed(e)),
        };
        let spec = decoded.spec();
        let count = spec.channels().count();
        let ch = u16::try_from(count)
            .map_err(|_| DecodeError::UnsupportedFormat(format!("{count} channels")))?;
        if rate == 0 {
            check_stream(spec.rate(), u32::from(ch))?;
            (rate, channels) = (spec.rate(), ch);
        } else if (rate, channels) != (spec.rate(), ch) {
            return Err(DecodeError::UnsupportedFormat(
                "stream parameters change mid-file".into(),
            ));
        }
        let start = samples.len();
        samples.resize(start + decoded.samples_interleaved(), 0.0f32);
        decoded.copy_to_slice_interleaved(&mut samples[start..]);
        if (samples.len() / channels as usize) as u64 > max_frames {
            return Err(DecodeError::TooLong);
        }
    }
    if samples.is_empty() {
        return Err(DecodeError::Malformed("no decodable MP3 frames".into()));
    }
    if samples.iter().any(|s| !s.is_finite()) {
        return Err(DecodeError::NonFinite);
    }
    Ok(RawAudio {
        sample_rate: rate,
        channels,
        samples,
    })
}

/// Decode a whole WAV or FLAC stream held in memory. `max_frames` bounds the
/// decoded length at the file's own rate.
pub fn decode_bytes(bytes: &[u8], max_frames: u64) -> Result<RawAudio, DecodeError> {
    if sniff(bytes)? == Container::Mp3 {
        return decode_mp3(bytes, max_frames);
    }
    let probe = probe_bytes(bytes)?;
    if probe.frames > max_frames {
        return Err(DecodeError::TooLong);
    }
    let expected = usize::try_from(probe.frames)
        .ok()
        .and_then(|frames| frames.checked_mul(usize::from(probe.channels)))
        .ok_or(DecodeError::TooLong)?;
    let mut samples: Vec<f32> = Vec::with_capacity(expected);
    match probe.container {
        Container::Wav => {
            let mut r = hound::WavReader::new(Cursor::new(bytes))
                .map_err(|e| DecodeError::Malformed(e.to_string()))?;
            let spec = r.spec();
            match (spec.sample_format, spec.bits_per_sample) {
                (hound::SampleFormat::Float, 32) => {
                    for s in r.samples::<f32>() {
                        samples.push(s.map_err(|e| DecodeError::Malformed(e.to_string()))?);
                    }
                }
                (hound::SampleFormat::Int, bits @ (8 | 16 | 24 | 32)) => {
                    #[expect(
                        clippy::cast_precision_loss,
                        reason = "The PCM scale denominator is a power of two and is exactly representable in f32"
                    )]
                    let scale = 1.0 / (1u64 << (bits - 1)) as f32;
                    for s in r.samples::<i32>() {
                        let v = s.map_err(|e| DecodeError::Malformed(e.to_string()))?;
                        #[expect(
                            clippy::cast_precision_loss,
                            reason = "Integer PCM is deliberately rounded to the f32 precision of decoded audio"
                        )]
                        samples.push(v as f32 * scale);
                    }
                }
                (fmt, bits) => {
                    return Err(DecodeError::UnsupportedFormat(format!(
                        "{fmt:?} {bits}-bit WAV"
                    )));
                }
            }
        }
        Container::Flac => {
            let mut r = claxon::FlacReader::new(Cursor::new(bytes))
                .map_err(|e| DecodeError::Malformed(e.to_string()))?;
            let bits = r.streaminfo().bits_per_sample;
            if !(8..=32).contains(&bits) {
                return Err(DecodeError::UnsupportedFormat(format!("{bits}-bit FLAC")));
            }
            #[expect(
                clippy::cast_precision_loss,
                reason = "The PCM scale denominator is a power of two and is exactly representable in f32"
            )]
            let scale = 1.0 / (1u64 << (bits - 1)) as f32;
            for s in r.samples() {
                let v = s.map_err(|e| DecodeError::Malformed(e.to_string()))?;
                if samples.len() >= expected {
                    return Err(DecodeError::Malformed("more samples than declared".into()));
                }
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "Integer PCM is deliberately rounded to the f32 precision of decoded audio"
                )]
                samples.push(v as f32 * scale);
            }
        }
        Container::Mp3 => unreachable!("handled above"),
    }
    if samples.len() != expected {
        return Err(DecodeError::Malformed(format!(
            "declared {expected} samples, decoded {}",
            samples.len()
        )));
    }
    if samples.iter().any(|s| !s.is_finite()) {
        return Err(DecodeError::NonFinite);
    }
    Ok(RawAudio {
        sample_rate: probe.sample_rate,
        channels: probe.channels,
        samples,
    })
}

/// Read a file with a size bound. Never follows the bound past `max_bytes`.
pub fn read_bounded(path: &Path, max_bytes: u64) -> Result<Vec<u8>, DecodeError> {
    use std::io::Read;
    let f = std::fs::File::open(path)?;
    let len = f.metadata()?.len();
    if len > max_bytes {
        return Err(DecodeError::TooLong);
    }
    let mut buf = Vec::with_capacity(usize::try_from(len).map_err(|_| DecodeError::TooLong)?);
    f.take(max_bytes + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > max_bytes {
        return Err(DecodeError::TooLong);
    }
    Ok(buf)
}

/// Number of output frames `resample` produces.
#[must_use]
pub fn resampled_len(frames: u64, in_rate: u32, out_rate: u32) -> u64 {
    if in_rate == out_rate {
        frames
    } else {
        let frames = (u128::from(frames) * u128::from(out_rate)).div_ceil(u128::from(in_rate));
        u64::try_from(frames % (u128::from(u64::MAX) + 1)).expect("reduced to a 64-bit frame count")
    }
}

/// Windowed-sinc resampler for one channel (Hann window, 16 zero crossings
/// each side, weights normalised so DC gain is exactly one).
#[must_use]
pub fn resample(input: &[f32], in_rate: u32, out_rate: u32) -> Vec<f32> {
    if in_rate == out_rate || input.is_empty() {
        return input.to_vec();
    }
    const ZERO_CROSSINGS: f64 = 16.0;
    let n_out = usize::try_from(resampled_len(input.len() as u64, in_rate, out_rate))
        .expect("resampled output must fit in a single buffer");
    let scale = (f64::from(out_rate) / f64::from(in_rate)).min(1.0);
    let half_width = ZERO_CROSSINGS / scale;
    let mut out = Vec::with_capacity(n_out);
    for j in 0..n_out {
        #[expect(
            clippy::cast_precision_loss,
            reason = "The output frame index becomes a fractional input position for sinc interpolation"
        )]
        let pos = j as f64 * f64::from(in_rate) / f64::from(out_rate);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "The lower edge is rounded up to a whole frame and clamped to zero"
        )]
        let lo = (pos - half_width).ceil().max(0.0) as usize;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "The upper edge is rounded down to a whole frame and capped at the last input sample"
        )]
        let hi = ((pos + half_width).floor() as usize).min(input.len() - 1);
        let mut acc = 0.0f64;
        let mut wsum = 0.0f64;
        for (k, x) in input.iter().enumerate().take(hi + 1).skip(lo) {
            #[expect(
                clippy::cast_precision_loss,
                reason = "The input frame index is converted to f64 to compute its distance from the sinc center"
            )]
            let d = pos - k as f64;
            let t = d * scale * std::f64::consts::PI;
            let sinc = if t.abs() < 1e-12 { 1.0 } else { t.sin() / t };
            let w = sinc * 0.5 * (1.0 + (std::f64::consts::PI * d / half_width).cos());
            acc += f64::from(*x) * w;
            wsum += w;
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "The f64 sinc sum is rounded once to the f32 output sample precision"
        )]
        let sample = if wsum.abs() > 1e-9 {
            (acc / wsum) as f32
        } else {
            0.0
        };
        out.push(sample);
    }
    out
}

/// Downmix to mono at the file's own rate.
#[must_use]
pub fn to_mono(raw: &RawAudio) -> Vec<f32> {
    match raw.channels {
        1 => raw.samples.clone(),
        _ => raw
            .samples
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| f32::midpoint(c[0], c[1]))
            .collect(),
    }
}

/// Convert to interleaved stereo at 48 kHz.
#[must_use]
pub fn to_stereo_48k(raw: &RawAudio) -> Vec<f32> {
    let (l, r): (Vec<f32>, Vec<f32>) = match raw.channels {
        1 => (raw.samples.clone(), Vec::new()),
        _ => raw
            .samples
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| (c[0], c[1]))
            .unzip(),
    };
    let l48 = resample(&l, raw.sample_rate, SAMPLE_RATE);
    let r48 = if raw.channels == 1 {
        None
    } else {
        Some(resample(&r, raw.sample_rate, SAMPLE_RATE))
    };
    let mut out = Vec::with_capacity(l48.len() * 2);
    for (i, s) in l48.iter().enumerate() {
        out.push(*s);
        out.push(r48.as_ref().map_or(*s, |r| r[i]));
    }
    out
}

/// Write 16-bit PCM WAV bytes (used for the speech cache and by tests).
#[must_use]
pub fn wav16_bytes(sample_rate: u32, channels: u16, interleaved: &[f32]) -> Vec<u8> {
    let mut cur = Cursor::new(Vec::new());
    {
        let spec = hound::WavSpec {
            channels,
            sample_rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::new(&mut cur, spec).expect("in-memory WAV header");
        for s in interleaved {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "Clamping to signed unit amplitude and scaling by 32767 bounds the quantized i16 sample"
            )]
            let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
            w.write_sample(v).expect("in-memory WAV sample");
        }
        w.finalize().expect("in-memory WAV finalize");
    }
    cur.into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "The test generator computes phase in f64 and emits f32 PCM samples"
    )]
    fn sine(rate: u32, hz: f64, amp: f64, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| {
                (amp * (2.0 * std::f64::consts::PI * hz * i as f64 / f64::from(rate)).sin()) as f32
            })
            .collect()
    }

    #[test]
    fn rejects_other_containers() {
        // An ID3 header is MP3, but a truncated one does not decode.
        assert!(matches!(
            sniff(b"ID3\x04\x00\x00\x00\x00\x00\x00\x00\x00"),
            Ok(Container::Mp3)
        ));
        assert!(matches!(
            decode_bytes(b"ID3\x04\x00\x00\x00\x00\x00\x00\x00\x00", 10),
            Err(DecodeError::Malformed(_))
        ));
        assert!(matches!(
            decode_bytes(b"OggS\0\0\0\0\0\0\0\0\0\0", 10),
            Err(DecodeError::UnsupportedContainer)
        ));
        assert!(matches!(
            decode_bytes(b"RIFF\0\0\0\0WAVEjunk", 10),
            Err(DecodeError::Malformed(_))
        ));
    }

    #[test]
    fn wav_round_trip_and_bounds() {
        let x = sine(48_000, 440.0, 0.5, 4800);
        let bytes = wav16_bytes(48_000, 1, &x);
        let raw = decode_bytes(&bytes, 4800).unwrap();
        assert_eq!(
            (raw.sample_rate, raw.channels, raw.frames()),
            (48_000, 1, 4800)
        );
        for (a, b) in raw.samples.iter().zip(&x) {
            assert!((a - b).abs() < 1.0 / 16_000.0);
        }
        assert!(matches!(
            decode_bytes(&bytes, 4799),
            Err(DecodeError::TooLong)
        ));
        let st = to_stereo_48k(&raw);
        assert_eq!(st.len(), 9600);
        assert_eq!(st[100].to_bits(), st[101].to_bits());
    }

    #[test]
    fn resampler_preserves_a_sine() {
        let x = sine(22_050, 1000.0, 0.5, 22_050);
        let y = resample(&x, 22_050, 48_000);
        assert_eq!(y.len(), 48_000);
        let ideal = sine(48_000, 1000.0, 0.5, 48_000);
        // Ignore the edges, where the kernel is truncated.
        let err = y[500..47_500]
            .iter()
            .zip(&ideal[500..47_500])
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(err < 2e-3, "max error {err}");
        // Downsampling keeps level too.
        let z = resample(&ideal, 48_000, 22_050);
        let err = z[500..21_500]
            .iter()
            .zip(&x[500..21_500])
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(err < 2e-3, "max error {err}");
    }
}
