//! Policy for the FLV stream arriving from playout. The framing has already
//! been checked by the parser; this checks that the content is the one kind
//! of stream this station sends: H.264 video, AAC audio, configuration before
//! media, timestamps that move forwards.

use station_flv::{Tag, TagKind};

/// Script tags are small property lists; anything larger is not metadata.
const MAX_SCRIPT_BYTES: usize = 64 * 1024;
/// Audio and video may interleave slightly out of order, never by much.
const MAX_INTERLEAVE_SKEW_MS: u32 = 5_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvalidStream {
    EmptyTag(TagKind),
    VideoCodec(u8),
    VideoFrameType(u8),
    AvcPacketType(u8),
    AudioFormat(u8),
    AacPacketType(u8),
    MediaBeforeConfig(TagKind),
    TimestampWentBack {
        kind: TagKind,
        previous: u32,
        found: u32,
    },
    StreamsDiverged {
        audio_ms: u32,
        video_ms: u32,
    },
    ScriptTooLarge(usize),
}

impl InvalidStream {
    #[must_use]
    pub fn class(&self) -> &'static str {
        match self {
            InvalidStream::EmptyTag(_) => "stream_empty_tag",
            InvalidStream::VideoCodec(_) => "stream_video_codec",
            InvalidStream::VideoFrameType(_) => "stream_video_frame_type",
            InvalidStream::AvcPacketType(_) => "stream_avc_packet_type",
            InvalidStream::AudioFormat(_) => "stream_audio_format",
            InvalidStream::AacPacketType(_) => "stream_aac_packet_type",
            InvalidStream::MediaBeforeConfig(_) => "stream_media_before_config",
            InvalidStream::TimestampWentBack { .. } => "stream_timestamp_went_back",
            InvalidStream::StreamsDiverged { .. } => "stream_av_diverged",
            InvalidStream::ScriptTooLarge(_) => "stream_script_too_large",
        }
    }
}

impl std::fmt::Display for InvalidStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({self:?})", self.class())
    }
}

#[derive(Debug, Default)]
pub struct StreamValidator {
    have_avc_config: bool,
    have_aac_config: bool,
    last_video_ms: Option<u32>,
    last_audio_ms: Option<u32>,
}

impl StreamValidator {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn check(&mut self, tag: &Tag) -> Result<(), InvalidStream> {
        match tag.kind {
            TagKind::Script => {
                if tag.data.len() > MAX_SCRIPT_BYTES {
                    return Err(InvalidStream::ScriptTooLarge(tag.data.len()));
                }
                Ok(())
            }
            TagKind::Video => {
                if tag.data.len() < 5 {
                    return Err(InvalidStream::EmptyTag(TagKind::Video));
                }
                let (frame_type, codec) = (tag.data[0] >> 4, tag.data[0] & 0x0F);
                if codec != 7 {
                    return Err(InvalidStream::VideoCodec(codec));
                }
                if frame_type != 1 && frame_type != 2 {
                    return Err(InvalidStream::VideoFrameType(frame_type));
                }
                match tag.data[1] {
                    0 => self.have_avc_config = true,
                    1 if !self.have_avc_config => {
                        return Err(InvalidStream::MediaBeforeConfig(TagKind::Video));
                    }
                    1 | 2 => {}
                    other => return Err(InvalidStream::AvcPacketType(other)),
                }
                Self::forwards(TagKind::Video, &mut self.last_video_ms, tag.timestamp_ms)?;
                self.skew()
            }
            TagKind::Audio => {
                if tag.data.len() < 2 {
                    return Err(InvalidStream::EmptyTag(TagKind::Audio));
                }
                let format = tag.data[0] >> 4;
                if format != 10 {
                    return Err(InvalidStream::AudioFormat(format));
                }
                match tag.data[1] {
                    0 => self.have_aac_config = true,
                    1 if !self.have_aac_config => {
                        return Err(InvalidStream::MediaBeforeConfig(TagKind::Audio));
                    }
                    1 => {}
                    other => return Err(InvalidStream::AacPacketType(other)),
                }
                Self::forwards(TagKind::Audio, &mut self.last_audio_ms, tag.timestamp_ms)?;
                self.skew()
            }
        }
    }

    fn forwards(kind: TagKind, last: &mut Option<u32>, found: u32) -> Result<(), InvalidStream> {
        if let Some(previous) = *last
            && found < previous
        {
            return Err(InvalidStream::TimestampWentBack {
                kind,
                previous,
                found,
            });
        }
        *last = Some(found);
        Ok(())
    }

    fn skew(&self) -> Result<(), InvalidStream> {
        if let (Some(audio_ms), Some(video_ms)) = (self.last_audio_ms, self.last_video_ms)
            && audio_ms.abs_diff(video_ms) > MAX_INTERLEAVE_SKEW_MS
        {
            return Err(InvalidStream::StreamsDiverged { audio_ms, video_ms });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(kind: TagKind, ts: u32, data: &[u8]) -> Tag {
        Tag {
            kind,
            timestamp_ms: ts,
            data: data.to_vec(),
        }
    }

    fn started() -> StreamValidator {
        let mut v = StreamValidator::new();
        v.check(&tag(TagKind::Script, 0, b"\x02\x00\x0aonMetaData"))
            .unwrap();
        v.check(&tag(TagKind::Video, 0, &[0x17, 0, 0, 0, 0, 1]))
            .unwrap();
        v.check(&tag(TagKind::Audio, 0, &[0xAF, 0, 0x11, 0x90]))
            .unwrap();
        v
    }

    #[test]
    fn a_normal_stream_passes() {
        let mut v = started();
        for i in 0..300u32 {
            let key = i % 60 == 0;
            v.check(&tag(
                TagKind::Video,
                i * 33,
                &[if key { 0x17 } else { 0x27 }, 1, 0, 0, 0, 9],
            ))
            .unwrap();
            v.check(&tag(TagKind::Audio, i * 33 + 5, &[0xAF, 1, 1, 2]))
                .unwrap();
            // Equal timestamps are fine.
            v.check(&tag(TagKind::Audio, i * 33 + 5, &[0xAF, 1, 1, 2]))
                .unwrap();
        }
        // End-of-sequence marker at the end.
        v.check(&tag(TagKind::Video, 300 * 33, &[0x17, 2, 0, 0, 0]))
            .unwrap();
    }

    #[test]
    fn other_codecs_and_shapes_are_refused() {
        let mut v = started();
        assert_eq!(
            v.check(&tag(TagKind::Video, 0, &[0x12, 1, 0, 0, 0])),
            Err(InvalidStream::VideoCodec(2))
        );
        assert_eq!(
            v.check(&tag(TagKind::Video, 0, &[0x1C, 1, 0, 0, 0])),
            Err(InvalidStream::VideoCodec(12))
        );
        assert_eq!(
            v.check(&tag(TagKind::Video, 0, &[0x57, 1, 0, 0, 0])),
            Err(InvalidStream::VideoFrameType(5))
        );
        assert_eq!(
            v.check(&tag(TagKind::Video, 0, &[0x17, 7, 0, 0, 0])),
            Err(InvalidStream::AvcPacketType(7))
        );
        assert_eq!(
            v.check(&tag(TagKind::Video, 0, &[0x17, 1])),
            Err(InvalidStream::EmptyTag(TagKind::Video))
        );
        assert_eq!(
            v.check(&tag(TagKind::Audio, 0, &[0x2F, 1])),
            Err(InvalidStream::AudioFormat(2))
        );
        assert_eq!(
            v.check(&tag(TagKind::Audio, 0, &[0xAF, 3])),
            Err(InvalidStream::AacPacketType(3))
        );
        assert_eq!(
            v.check(&tag(TagKind::Audio, 0, &[])),
            Err(InvalidStream::EmptyTag(TagKind::Audio))
        );
        assert_eq!(
            v.check(&tag(TagKind::Script, 0, &vec![0; MAX_SCRIPT_BYTES + 1])),
            Err(InvalidStream::ScriptTooLarge(MAX_SCRIPT_BYTES + 1))
        );
    }

    #[test]
    fn media_before_configuration_is_refused() {
        let mut v = StreamValidator::new();
        assert_eq!(
            v.check(&tag(TagKind::Video, 0, &[0x17, 1, 0, 0, 0, 1])),
            Err(InvalidStream::MediaBeforeConfig(TagKind::Video))
        );
        assert_eq!(
            v.check(&tag(TagKind::Audio, 0, &[0xAF, 1, 0])),
            Err(InvalidStream::MediaBeforeConfig(TagKind::Audio))
        );
    }

    #[test]
    fn timestamps_must_not_go_back_or_diverge() {
        let mut v = started();
        v.check(&tag(TagKind::Video, 1000, &[0x17, 1, 0, 0, 0]))
            .unwrap();
        assert_eq!(
            v.check(&tag(TagKind::Video, 999, &[0x27, 1, 0, 0, 0])),
            Err(InvalidStream::TimestampWentBack {
                kind: TagKind::Video,
                previous: 1000,
                found: 999
            })
        );
        let mut v = started();
        v.check(&tag(TagKind::Audio, 4000, &[0xAF, 1, 0])).unwrap();
        v.check(&tag(TagKind::Video, 4000, &[0x17, 1, 0, 0, 0]))
            .unwrap();
        assert_eq!(
            v.check(&tag(TagKind::Video, 9001, &[0x27, 1, 0, 0, 0])),
            Err(InvalidStream::StreamsDiverged {
                audio_ms: 4000,
                video_ms: 9001
            })
        );
    }
}
