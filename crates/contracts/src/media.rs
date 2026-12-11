//! The seams between playout, rendering, audio and encoding.

/// Output raster. Frames are tightly packed 8-bit RGBA, row-major, opaque.
pub const FRAME_WIDTH: u32 = 1920;
pub const FRAME_HEIGHT: u32 = 1080;
pub const FRAME_BYTES: usize = (FRAME_WIDTH as usize) * (FRAME_HEIGHT as usize) * 4;

pub const AUDIO_CHANNELS: usize = 2;

/// Produces video frames on demand from the master clock's frame index.
/// Implementations must never block on the network or a database.
pub trait FrameSource {
    /// Render programme frame `frame` (the master clock's frame index) into
    /// `out` (`FRAME_BYTES` long). Must always fill the whole buffer.
    /// Returns whether the frame opens a programme block, a safe place to
    /// rotate the encoder session.
    fn render(&mut self, frame: u64, out: &mut [u8]) -> bool;
}

/// Produces programme audio on demand from the master clock's sample index.
pub trait AudioSource {
    /// Fill `out` with interleaved stereo f32 samples in -1.0..=1.0 starting at
    /// absolute sample `first_sample` (samples since the Unix epoch at the
    /// station sample rate). Silence is a valid output.
    fn fill(&mut self, first_sample: u64, out: &mut [f32]);
}

/// Silence; the fallback whenever approved audio is unavailable.
pub struct Silence;

impl AudioSource for Silence {
    fn fill(&mut self, _first_sample: u64, out: &mut [f32]) {
        out.fill(0.0);
    }
}
