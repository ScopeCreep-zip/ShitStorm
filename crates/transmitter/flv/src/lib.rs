//! Minimal FLV container reader and writer.
//!
//! The encoder process emits FLV on a pipe; playout cuts it into tags so it can
//! drop and resume on tag boundaries, and the transmitter parses it again as
//! untrusted input before anything is sent to the ingest. Only what an
//! H.264 + AAC live stream needs is implemented: the 9-byte file header, tag
//! framing and enough of the payload headers to recognise keyframes and codec
//! configuration records. No dependencies.

// Untrusted input: a panic here is a remote crash (06 "Input and availability").
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

use std::fmt;

/// File header (9 bytes) plus the zero `PreviousTagSize0` that follows it.
pub const HEADER_LEN: usize = 13;
/// Fixed part of every tag before the payload.
pub const TAG_HEADER_LEN: usize = 11;
/// Largest payload the 24-bit size field can describe.
pub const MAX_TAG_DATA: usize = 0x00FF_FFFF;
/// Default payload cap. A 1080p IDR picture at 4.5 Mb/s is a few hundred kB;
/// anything beyond this is treated as corruption rather than buffered.
pub const DEFAULT_MAX_TAG_DATA: usize = 4 * 1024 * 1024;

const TAG_AUDIO: u8 = 8;
const TAG_VIDEO: u8 = 9;
const TAG_SCRIPT: u8 = 18;

const CODEC_AVC: u8 = 7;
const SOUND_AAC: u8 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TagKind {
    Audio,
    Video,
    Script,
}

impl TagKind {
    fn code(self) -> u8 {
        match self {
            TagKind::Audio => TAG_AUDIO,
            TagKind::Video => TAG_VIDEO,
            TagKind::Script => TAG_SCRIPT,
        }
    }
}

/// One FLV tag. `data` is the tag payload, starting with the audio or video
/// tag header byte (it is exactly the body of the matching RTMP message).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    pub kind: TagKind,
    /// Decode timestamp in milliseconds, with the extension byte folded in.
    pub timestamp_ms: u32,
    pub data: Vec<u8>,
}

impl Tag {
    #[must_use]
    pub fn is_video(&self) -> bool {
        self.kind == TagKind::Video
    }

    #[must_use]
    pub fn is_audio(&self) -> bool {
        self.kind == TagKind::Audio
    }

    /// Video codec id from the low nibble of the first payload byte.
    #[must_use]
    pub fn video_codec(&self) -> Option<u8> {
        (self.kind == TagKind::Video)
            .then(|| self.data.first().map(|b| b & 0x0F))
            .flatten()
    }

    /// Audio format from the high nibble of the first payload byte.
    #[must_use]
    pub fn audio_format(&self) -> Option<u8> {
        (self.kind == TagKind::Audio)
            .then(|| self.data.first().map(|b| b >> 4))
            .flatten()
    }

    fn avc_packet_type(&self) -> Option<u8> {
        if self.video_codec() == Some(CODEC_AVC) {
            self.data.get(1).copied()
        } else {
            None
        }
    }

    /// `AVCDecoderConfigurationRecord` (SPS/PPS): must precede any picture.
    #[must_use]
    pub fn is_avc_sequence_header(&self) -> bool {
        self.avc_packet_type() == Some(0)
    }

    /// An IDR access unit: a point where a decoder can start.
    #[must_use]
    pub fn is_video_keyframe(&self) -> bool {
        self.avc_packet_type() == Some(1) && self.data[0] >> 4 == 1
    }

    /// A coded picture of any type (not configuration, not end-of-sequence).
    #[must_use]
    pub fn is_video_frame(&self) -> bool {
        self.avc_packet_type() == Some(1)
    }

    /// Signed composition time offset (PTS - DTS) in milliseconds.
    #[must_use]
    pub fn composition_time_ms(&self) -> Option<i32> {
        if self.avc_packet_type().is_none() || self.data.len() < 5 {
            return None;
        }
        let raw = (u32::from(self.data[2]) << 16)
            | (u32::from(self.data[3]) << 8)
            | u32::from(self.data[4]);
        // Sign-extend from 24 bits.
        Some((raw << 8).cast_signed() >> 8)
    }

    /// `AudioSpecificConfig`: must precede any AAC frame.
    #[must_use]
    pub fn is_aac_sequence_header(&self) -> bool {
        self.audio_format() == Some(SOUND_AAC) && self.data.get(1) == Some(&0)
    }

    #[must_use]
    pub fn is_aac_frame(&self) -> bool {
        self.audio_format() == Some(SOUND_AAC) && self.data.get(1) == Some(&1)
    }

    /// Codec configuration that a late joiner needs before media.
    #[must_use]
    pub fn is_sequence_header(&self) -> bool {
        self.is_avc_sequence_header() || self.is_aac_sequence_header()
    }

    #[must_use]
    pub fn is_metadata(&self) -> bool {
        self.kind == TagKind::Script
    }

    /// Bytes this tag occupies in a file, including the trailing size field.
    #[must_use]
    pub fn encoded_len(&self) -> usize {
        TAG_HEADER_LEN + self.data.len() + 4
    }

    /// Append the tag in file framing: header, payload, `PreviousTagSize`.
    pub fn encode_into(&self, out: &mut Vec<u8>) {
        debug_assert!(self.data.len() <= MAX_TAG_DATA);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "FLV tag payloads have a 24-bit length and encode_into asserts the format bound"
        )]
        let size = self.data.len() as u32;
        let ts = self.timestamp_ms;
        out.reserve(self.encoded_len());
        out.push(self.kind.code());
        out.extend_from_slice(&size.to_be_bytes()[1..]);
        out.extend_from_slice(&ts.to_be_bytes()[1..]);
        out.push((ts >> 24) as u8);
        out.extend_from_slice(&[0, 0, 0]);
        out.extend_from_slice(&self.data);
        out.extend_from_slice(&(size + 11_u32).to_be_bytes());
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.encode_into(&mut out);
        out
    }
}

/// The FLV file header followed by `PreviousTagSize0`.
#[must_use]
pub fn header_bytes(has_audio: bool, has_video: bool) -> [u8; HEADER_LEN] {
    let flags = (u8::from(has_audio) << 2) | u8::from(has_video);
    [b'F', b'L', b'V', 1, flags, 0, 0, 0, 9, 0, 0, 0, 0]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub has_audio: bool,
    pub has_video: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Header(Header),
    Tag(Tag),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlvError {
    BadSignature,
    UnsupportedVersion(u8),
    BadHeaderLength(u32),
    UnknownTagType(u8),
    /// Encrypted ("filtered") tags are not part of this profile.
    FilteredTag,
    Oversized {
        size: usize,
        max: usize,
    },
    NonZeroStreamId,
    PreviousTagSizeMismatch {
        expected: u32,
        found: u32,
    },
    /// The stream ended in the middle of the header or a tag.
    Truncated {
        pending_bytes: usize,
    },
}

impl FlvError {
    /// Short stable identifier for health files and logs.
    #[must_use]
    pub fn class(&self) -> &'static str {
        match self {
            FlvError::BadSignature => "flv_bad_signature",
            FlvError::UnsupportedVersion(_) => "flv_unsupported_version",
            FlvError::BadHeaderLength(_) => "flv_bad_header_length",
            FlvError::UnknownTagType(_) => "flv_unknown_tag_type",
            FlvError::FilteredTag => "flv_filtered_tag",
            FlvError::Oversized { .. } => "flv_oversized_tag",
            FlvError::NonZeroStreamId => "flv_nonzero_stream_id",
            FlvError::PreviousTagSizeMismatch { .. } => "flv_previous_tag_size_mismatch",
            FlvError::Truncated { .. } => "flv_truncated",
        }
    }
}

impl fmt::Display for FlvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FlvError::BadSignature => write!(f, "not an FLV stream"),
            FlvError::UnsupportedVersion(v) => write!(f, "unsupported FLV version {v}"),
            FlvError::BadHeaderLength(n) => write!(f, "FLV header length {n}, expected 9"),
            FlvError::UnknownTagType(t) => write!(f, "unknown FLV tag type {t}"),
            FlvError::FilteredTag => write!(f, "filtered (encrypted) FLV tag"),
            FlvError::Oversized { size, max } => {
                write!(f, "FLV tag of {size} bytes exceeds the {max} byte limit")
            }
            FlvError::NonZeroStreamId => write!(f, "FLV tag with a non-zero stream id"),
            FlvError::PreviousTagSizeMismatch { expected, found } => {
                write!(f, "FLV previous-tag-size is {found}, expected {expected}")
            }
            FlvError::Truncated { pending_bytes } => {
                write!(
                    f,
                    "FLV stream ended inside a tag ({pending_bytes} bytes pending)"
                )
            }
        }
    }
}

impl std::error::Error for FlvError {}

/// Incremental FLV parser. Feed it bytes as they arrive with [`Parser::push`]
/// and drain events with [`Parser::next_event`]. After any error the parser is
/// poisoned and keeps returning that error: an FLV stream cannot be
/// resynchronised, the connection has to be dropped.
#[derive(Debug)]
pub struct Parser {
    buf: Vec<u8>,
    pos: usize,
    seen_header: bool,
    max_tag_data: usize,
    failed: Option<FlvError>,
}

impl Default for Parser {
    fn default() -> Self {
        Self::new()
    }
}

impl Parser {
    #[must_use]
    pub fn new() -> Self {
        Self::with_max_tag_data(DEFAULT_MAX_TAG_DATA)
    }

    #[must_use]
    pub fn with_max_tag_data(max_tag_data: usize) -> Self {
        Self {
            buf: Vec::new(),
            pos: 0,
            seen_header: false,
            max_tag_data: max_tag_data.min(MAX_TAG_DATA),
            failed: None,
        }
    }

    pub fn push(&mut self, bytes: &[u8]) {
        if self.failed.is_some() {
            return;
        }
        // Compact before growing so the buffer stays about one tag long.
        if self.pos > 0 && (self.pos == self.buf.len() || self.pos >= 64 * 1024) {
            self.buf.drain(..self.pos);
            self.pos = 0;
        }
        self.buf.extend_from_slice(bytes);
    }

    /// Bytes received but not yet returned as part of an event.
    #[must_use]
    pub fn pending_bytes(&self) -> usize {
        self.buf.len() - self.pos
    }

    /// The next complete event, `Ok(None)` if more bytes are needed.
    pub fn next_event(&mut self) -> Result<Option<Event>, FlvError> {
        if let Some(err) = &self.failed {
            return Err(err.clone());
        }
        match self.parse() {
            Ok(event) => Ok(event),
            Err(err) => {
                self.failed = Some(err.clone());
                self.buf = Vec::new();
                self.pos = 0;
                Err(err)
            }
        }
    }

    /// Call at end of stream: an incomplete trailing tag is an error.
    pub fn finish(&self) -> Result<(), FlvError> {
        if let Some(err) = &self.failed {
            return Err(err.clone());
        }
        match self.pending_bytes() {
            0 if self.seen_header => Ok(()),
            pending_bytes => Err(FlvError::Truncated { pending_bytes }),
        }
    }

    fn parse(&mut self) -> Result<Option<Event>, FlvError> {
        let avail = &self.buf[self.pos..];
        if !self.seen_header {
            // Reject a wrong signature as soon as the bytes that disprove it arrive.
            let have = avail.len().min(3);
            if avail[..have] != b"FLV"[..have] {
                return Err(FlvError::BadSignature);
            }
            if avail.len() < HEADER_LEN {
                return Ok(None);
            }
            if avail[3] != 1 {
                return Err(FlvError::UnsupportedVersion(avail[3]));
            }
            let header_len = u32::from_be_bytes([avail[5], avail[6], avail[7], avail[8]]);
            if header_len != 9 {
                return Err(FlvError::BadHeaderLength(header_len));
            }
            let prev = u32::from_be_bytes([avail[9], avail[10], avail[11], avail[12]]);
            if prev != 0 {
                return Err(FlvError::PreviousTagSizeMismatch {
                    expected: 0,
                    found: prev,
                });
            }
            let header = Header {
                has_audio: avail[4] & 0x04 != 0,
                has_video: avail[4] & 0x01 != 0,
            };
            self.seen_header = true;
            self.pos += HEADER_LEN;
            return Ok(Some(Event::Header(header)));
        }

        if avail.is_empty() {
            return Ok(None);
        }
        // Validate the fixed header before waiting for the payload, so a
        // hostile size field is rejected without buffering towards it.
        let first = avail[0];
        if first & 0x20 != 0 {
            return Err(FlvError::FilteredTag);
        }
        let kind = match first {
            TAG_AUDIO => TagKind::Audio,
            TAG_VIDEO => TagKind::Video,
            TAG_SCRIPT => TagKind::Script,
            other => return Err(FlvError::UnknownTagType(other)),
        };
        if avail.len() < 4 {
            return Ok(None);
        }
        let size =
            (usize::from(avail[1]) << 16) | (usize::from(avail[2]) << 8) | usize::from(avail[3]);
        if size > self.max_tag_data {
            return Err(FlvError::Oversized {
                size,
                max: self.max_tag_data,
            });
        }
        if avail.len() < TAG_HEADER_LEN {
            return Ok(None);
        }
        if avail[8..11] != [0, 0, 0] {
            return Err(FlvError::NonZeroStreamId);
        }
        let total = TAG_HEADER_LEN + size + 4;
        if avail.len() < total {
            return Ok(None);
        }
        let timestamp_ms = (u32::from(avail[7]) << 24)
            | (u32::from(avail[4]) << 16)
            | (u32::from(avail[5]) << 8)
            | u32::from(avail[6]);
        let trailer = &avail[TAG_HEADER_LEN + size..total];
        let found = u32::from_be_bytes([trailer[0], trailer[1], trailer[2], trailer[3]]);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "The FLV tag length is decoded from three bytes plus the 11-byte header"
        )]
        let expected = (TAG_HEADER_LEN + size) as u32;
        if found != expected {
            return Err(FlvError::PreviousTagSizeMismatch { expected, found });
        }
        let data = avail[TAG_HEADER_LEN..TAG_HEADER_LEN + size].to_vec();
        self.pos += total;
        Ok(Some(Event::Tag(Tag {
            kind,
            timestamp_ms,
            data,
        })))
    }
}

/// The handful of `onMetaData` properties worth forwarding to an ingest.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Metadata {
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub framerate: Option<f64>,
    pub video_data_rate_kbps: Option<f64>,
    pub video_codec_id: Option<f64>,
    pub audio_data_rate_kbps: Option<f64>,
    pub audio_sample_rate: Option<f64>,
    pub audio_codec_id: Option<f64>,
    pub stereo: Option<bool>,
}

/// Read `onMetaData` from a script tag payload. Returns `None` for any other
/// script data or anything malformed; unknown properties are skipped. This is
/// a bounded reader for the flat object `FFmpeg` and OBS write, not a general
/// AMF0 decoder: nested values end the scan.
#[must_use]
pub fn parse_metadata(data: &[u8]) -> Option<Metadata> {
    let mut r = Amf { data, pos: 0 };
    if r.u8()? != 0x02 || r.short_string()? != b"onMetaData" {
        return None;
    }
    match r.u8()? {
        0x08 => {
            r.take(4)?; // approximate element count
        }
        0x03 => {}
        _ => return None,
    }
    let mut meta = Metadata::default();
    // Bounded: a real onMetaData has a couple of dozen properties.
    for _ in 0..128 {
        let Some(name) = r.short_string() else { break };
        let Some(marker) = r.u8() else { break };
        if name.is_empty() && marker == 0x09 {
            break;
        }
        match marker {
            0x00 => {
                let Some(bytes) = r.take(8) else { break };
                let value = f64::from_be_bytes(bytes.try_into().ok()?);
                match name {
                    b"width" => meta.width = Some(value),
                    b"height" => meta.height = Some(value),
                    b"framerate" => meta.framerate = Some(value),
                    b"videodatarate" => meta.video_data_rate_kbps = Some(value),
                    b"videocodecid" => meta.video_codec_id = Some(value),
                    b"audiodatarate" => meta.audio_data_rate_kbps = Some(value),
                    b"audiosamplerate" => meta.audio_sample_rate = Some(value),
                    b"audiocodecid" => meta.audio_codec_id = Some(value),
                    _ => {}
                }
            }
            0x01 => {
                let Some(value) = r.u8() else { break };
                if name == b"stereo" {
                    meta.stereo = Some(value != 0);
                }
            }
            0x02 => {
                if r.short_string().is_none() {
                    break;
                }
            }
            0x05 | 0x06 => {}
            _ => break,
        }
    }
    Some(meta)
}

struct Amf<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Amf<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(n)?;
        let slice = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(slice)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    fn short_string(&mut self) -> Option<&'a [u8]> {
        let len = self.take(2)?;
        self.take(usize::from(u16::from_be_bytes([len[0], len[1]])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(ts: u32, keyframe: bool, len: usize) -> Tag {
        let mut data = vec![if keyframe { 0x17 } else { 0x27 }, 1, 0, 0, 0];
        data.resize(5 + len, 0xAB);
        Tag {
            kind: TagKind::Video,
            timestamp_ms: ts,
            data,
        }
    }

    fn stream(tags: &[Tag]) -> Vec<u8> {
        let mut out = header_bytes(true, true).to_vec();
        for tag in tags {
            tag.encode_into(&mut out);
        }
        out
    }

    fn parse_all(bytes: &[u8]) -> Result<Vec<Event>, FlvError> {
        let mut parser = Parser::new();
        parser.push(bytes);
        let mut events = Vec::new();
        while let Some(event) = parser.next_event()? {
            events.push(event);
        }
        parser.finish()?;
        Ok(events)
    }

    #[test]
    fn round_trips_tags_and_classifies_them() {
        let avc_config = Tag {
            kind: TagKind::Video,
            timestamp_ms: 0,
            data: vec![0x17, 0, 0, 0, 0, 1, 100, 0, 40],
        };
        let aac_config = Tag {
            kind: TagKind::Audio,
            timestamp_ms: 0,
            data: vec![0xAF, 0, 0x11, 0x90],
        };
        let aac = Tag {
            kind: TagKind::Audio,
            timestamp_ms: 21,
            data: vec![0xAF, 1, 1, 2, 3],
        };
        let key = video(33, true, 1000);
        let inter = video(67, false, 10);
        let tags = [
            avc_config.clone(),
            aac_config.clone(),
            aac.clone(),
            key.clone(),
            inter.clone(),
        ];
        let events = parse_all(&stream(&tags)).unwrap();
        assert_eq!(
            events[0],
            Event::Header(Header {
                has_audio: true,
                has_video: true
            })
        );
        let parsed: Vec<Tag> = events[1..]
            .iter()
            .map(|e| match e {
                Event::Tag(t) => t.clone(),
                other @ Event::Header(_) => panic!("unexpected {other:?}"),
            })
            .collect();
        assert_eq!(parsed, tags);

        assert!(avc_config.is_avc_sequence_header() && avc_config.is_sequence_header());
        assert!(!avc_config.is_video_keyframe() && !avc_config.is_video_frame());
        assert!(aac_config.is_aac_sequence_header() && !aac_config.is_aac_frame());
        assert!(aac.is_aac_frame() && !aac.is_sequence_header());
        assert!(key.is_video_keyframe() && key.is_video_frame());
        assert!(inter.is_video_frame() && !inter.is_video_keyframe());
        assert_eq!(key.encoded_len(), key.encode().len());
    }

    #[test]
    fn byte_at_a_time_input_gives_the_same_tags() {
        let tags = [
            video(0, true, 300),
            video(33, false, 7),
            video(67, false, 0),
        ];
        let bytes = stream(&tags);
        let mut parser = Parser::new();
        let mut seen = Vec::new();
        for byte in &bytes {
            parser.push(std::slice::from_ref(byte));
            while let Some(event) = parser.next_event().unwrap() {
                if let Event::Tag(tag) = event {
                    seen.push(tag);
                }
            }
        }
        parser.finish().unwrap();
        assert_eq!(seen, tags);
    }

    #[test]
    fn extended_timestamp_and_composition_time() {
        let mut tag = video(0x0123_4567, false, 4);
        // Composition offset of -2 ms as a signed 24-bit value.
        tag.data[2..5].copy_from_slice(&[0xFF, 0xFF, 0xFE]);
        let events = parse_all(&stream(std::slice::from_ref(&tag))).unwrap();
        let Event::Tag(parsed) = &events[1] else {
            panic!()
        };
        assert_eq!(parsed.timestamp_ms, 0x0123_4567);
        assert_eq!(parsed.composition_time_ms(), Some(-2));
        tag.data[2..5].copy_from_slice(&[0, 0, 67]);
        assert_eq!(tag.composition_time_ms(), Some(67));
    }

    #[test]
    fn truncated_streams_are_reported() {
        let bytes = stream(&[video(0, true, 100), video(33, false, 50)]);
        // Cut inside the second tag's payload, inside its header, inside the
        // trailing size field, and inside the file header.
        for cut in [bytes.len() - 1, bytes.len() - 10, HEADER_LEN + 120 + 5, 7] {
            let mut parser = Parser::new();
            parser.push(&bytes[..cut]);
            while parser.next_event().unwrap().is_some() {}
            assert!(parser.pending_bytes() > 0, "cut at {cut}");
            assert_eq!(
                parser.finish(),
                Err(FlvError::Truncated {
                    pending_bytes: parser.pending_bytes()
                }),
                "cut at {cut}"
            );
        }
        // Nothing at all is also not a stream.
        assert_eq!(
            Parser::new().finish(),
            Err(FlvError::Truncated { pending_bytes: 0 })
        );
        // A clean end after whole tags is fine.
        assert!(parse_all(&bytes).is_ok());
    }

    #[test]
    fn oversized_tags_are_rejected_from_the_size_field_alone() {
        let mut parser = Parser::with_max_tag_data(1024);
        parser.push(&header_bytes(true, true));
        assert!(matches!(parser.next_event(), Ok(Some(Event::Header(_)))));
        // Only type + size: the parser must not wait for 1025 bytes of payload.
        parser.push(&[TAG_VIDEO, 0x00, 0x04, 0x01]);
        assert_eq!(
            parser.next_event(),
            Err(FlvError::Oversized {
                size: 1025,
                max: 1024
            })
        );
        // Poisoned: later input is ignored and the error repeats.
        parser.push(&video(0, true, 1).encode());
        assert_eq!(
            parser.next_event(),
            Err(FlvError::Oversized {
                size: 1025,
                max: 1024
            })
        );
        assert_eq!(parser.pending_bytes(), 0);
        assert!(parser.finish().is_err());

        // Exactly at the limit is accepted.
        let mut parser = Parser::with_max_tag_data(1024);
        parser.push(&stream(&[video(0, true, 1024 - 5)]));
        assert!(matches!(parser.next_event(), Ok(Some(Event::Header(_)))));
        assert!(matches!(parser.next_event(), Ok(Some(Event::Tag(_)))));

        // The default cap is below what the 24-bit field can express.
        let mut parser = Parser::new();
        parser.push(&header_bytes(true, true));
        parser.next_event().unwrap();
        parser.push(&[TAG_VIDEO, 0xFF, 0xFF, 0xFF]);
        assert!(matches!(
            parser.next_event(),
            Err(FlvError::Oversized {
                size: MAX_TAG_DATA,
                ..
            })
        ));
    }

    #[test]
    fn malformed_framing_is_rejected() {
        assert_eq!(
            parse_all(b"FLX\x01\x05\0\0\0\x09\0\0\0\0"),
            Err(FlvError::BadSignature)
        );
        assert_eq!(
            parse_all(b"GET / HTTP/1.1\r\n"),
            Err(FlvError::BadSignature)
        );
        assert_eq!(
            parse_all(b"FLV\x02\x05\0\0\0\x09\0\0\0\0"),
            Err(FlvError::UnsupportedVersion(2))
        );
        assert_eq!(
            parse_all(b"FLV\x01\x05\0\0\0\x0A\0\0\0\0"),
            Err(FlvError::BadHeaderLength(10))
        );

        let good = stream(&[video(0, true, 20)]);

        let mut bad_type = good.clone();
        bad_type[HEADER_LEN] = 10;
        assert_eq!(parse_all(&bad_type), Err(FlvError::UnknownTagType(10)));

        let mut filtered = good.clone();
        filtered[HEADER_LEN] |= 0x20;
        assert_eq!(parse_all(&filtered), Err(FlvError::FilteredTag));

        let mut stream_id = good.clone();
        stream_id[HEADER_LEN + 10] = 1;
        assert_eq!(parse_all(&stream_id), Err(FlvError::NonZeroStreamId));

        let mut trailer = good.clone();
        let last = trailer.len() - 1;
        trailer[last] ^= 0xFF;
        assert!(matches!(
            parse_all(&trailer),
            Err(FlvError::PreviousTagSizeMismatch { .. })
        ));
    }

    #[test]
    fn empty_payloads_do_not_panic_the_classifiers() {
        for kind in [TagKind::Audio, TagKind::Video, TagKind::Script] {
            let tag = Tag {
                kind,
                timestamp_ms: 0,
                data: Vec::new(),
            };
            assert!(!tag.is_video_keyframe() && !tag.is_sequence_header() && !tag.is_aac_frame());
            assert_eq!(tag.composition_time_ms(), None);
            let events = parse_all(&stream(std::slice::from_ref(&tag))).unwrap();
            assert_eq!(events[1], Event::Tag(tag));
        }
        let short = Tag {
            kind: TagKind::Video,
            timestamp_ms: 0,
            data: vec![0x17],
        };
        assert!(!short.is_video_keyframe() && !short.is_avc_sequence_header());
    }

    fn amf_string(out: &mut Vec<u8>, s: &str) {
        out.extend_from_slice(&(u16::try_from(s.len()).unwrap()).to_be_bytes());
        out.extend_from_slice(s.as_bytes());
    }

    #[test]
    fn reads_on_metadata_and_ignores_garbage() {
        let mut data = vec![0x02];
        amf_string(&mut data, "onMetaData");
        data.push(0x08);
        data.extend_from_slice(&5u32.to_be_bytes());
        for (name, value) in [
            ("width", 1920.0f64),
            ("height", 1080.0),
            ("framerate", 30.0),
            ("videodatarate", 4394.5),
        ] {
            amf_string(&mut data, name);
            data.push(0x00);
            data.extend_from_slice(&value.to_be_bytes());
        }
        amf_string(&mut data, "encoder");
        data.push(0x02);
        amf_string(&mut data, "Lavf");
        amf_string(&mut data, "stereo");
        data.extend_from_slice(&[0x01, 0x01]);
        amf_string(&mut data, "");
        data.push(0x09);

        let meta = parse_metadata(&data).unwrap();
        assert_eq!(meta.width, Some(1920.0));
        assert_eq!(meta.height, Some(1080.0));
        assert_eq!(meta.framerate, Some(30.0));
        assert_eq!(meta.video_data_rate_kbps, Some(4394.5));
        assert_eq!(meta.stereo, Some(true));
        assert_eq!(meta.audio_sample_rate, None);

        // Every truncation either yields a partial result or None, never a panic.
        for cut in 0..data.len() {
            let _ = parse_metadata(&data[..cut]);
        }
        assert_eq!(parse_metadata(b""), None);
        assert_eq!(parse_metadata(b"\x02\x00\x05hello"), None);
    }
}
