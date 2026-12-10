//! The technical-difficulty slate.
//!
//! Shown when the frame source cannot deliver (06 "Technical difficulty":
//! station name, "Programme will resume", UTC time). It is drawn here with
//! a built-in 5x7 bitmap font so it depends on nothing the publication,
//! the renderer or the asset tree provides: the one picture that must work
//! when everything else has failed.

use std::path::Path;
use std::sync::Arc;

const BACKGROUND: [u8; 3] = [16, 24, 40];
const BAND: [u8; 3] = [48, 72, 110];
const TEXT: [u8; 3] = [236, 240, 246];
const MUTED: [u8; 3] = [170, 184, 204];

/// Glyph rows, five bits each, most significant bit leftmost.
fn glyph(c: char) -> [u8; 7] {
    match c {
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [14, 17, 16, 23, 17, 17, 15],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'J' => [7, 2, 2, 2, 2, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 17, 25, 21, 19, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 21, 10],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [31, 2, 4, 2, 1, 17, 14],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 30, 1, 1, 17, 14],
        '6' => [6, 8, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 2, 12],
        ':' => [0, 12, 12, 0, 12, 12, 0],
        '.' => [0, 0, 0, 0, 0, 12, 12],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        '\'' => [4, 4, 8, 0, 0, 0, 0],
        '&' => [12, 18, 20, 8, 21, 18, 13],
        '/' => [1, 1, 2, 4, 8, 16, 16],
        _ => [0; 7],
    }
}

/// Pixels a glyph advances at `scale`: five columns and one of spacing.
fn advance(scale: usize) -> usize {
    6 * scale
}

fn fill(out: &mut [u8], width: usize, (x, y, w, h): (usize, usize, usize, usize), rgb: [u8; 3]) {
    for row in y..y + h {
        let start = (row * width + x) * 4;
        for pixel in out[start..start + w * 4].as_chunks_mut::<4>().0 {
            pixel.copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
    }
}

/// Draw `text` centred on row `y`, upper-cased, at the largest scale up to
/// `scale` at which it fits nine tenths of the width. Characters the font
/// lacks are left blank.
fn line(
    out: &mut [u8],
    width: usize,
    height: usize,
    y: usize,
    text: &str,
    scale: usize,
    rgb: [u8; 3],
) {
    let upper: Vec<char> = text.chars().flat_map(char::to_uppercase).collect();
    let n = upper.len();
    if n == 0 {
        return;
    }
    let mut scale = scale;
    while scale > 1 && n * advance(scale) > width * 9 / 10 {
        scale -= 1;
    }
    let shown = n.min(width / advance(scale));
    let mut x = (width.saturating_sub(shown * advance(scale) - scale)) / 2;
    for c in upper.into_iter().take(shown) {
        for (row, bits) in glyph(c).iter().enumerate() {
            for col in 0..5 {
                let py = y + row * scale;
                if bits & (0b10000 >> col) != 0 && py + scale <= height {
                    fill(out, width, (x + col * scale, py, scale, scale), rgb);
                }
            }
        }
        x += advance(scale);
    }
}

/// "HH:MM UTC" for a Unix time.
#[must_use]
pub fn utc_label(unix: i64) -> String {
    let of_day = unix.rem_euclid(86_400);
    format!("{:02}:{:02} UTC", of_day / 3600, of_day % 3600 / 60)
}

/// Draw the slate into `out` (RGBA, `width` x `height`).
pub fn draw(out: &mut [u8], width: usize, height: usize, station: &str, unix: Option<i64>) {
    fill(out, width, (0, 0, width, height), BACKGROUND);
    let unit = (height / 135).max(1);
    fill(
        out,
        width,
        (width / 8, height * 7 / 16, width * 3 / 4, height / 8),
        BAND,
    );
    line(out, width, height, height * 9 / 40, station, unit * 2, TEXT);
    line(
        out,
        width,
        height,
        height * 7 / 16 + height / 32,
        "Technical difficulty",
        unit + unit / 2,
        TEXT,
    );
    line(
        out,
        width,
        height,
        height * 5 / 8,
        "Programme will resume",
        unit,
        MUTED,
    );
    if let Some(t) = unix {
        line(
            out,
            width,
            height,
            height * 3 / 4,
            &utc_label(t),
            unit,
            MUTED,
        );
    }
}

/// A freshly drawn slate.
#[must_use]
pub fn render(width: usize, height: usize, station: &str, unix: Option<i64>) -> Vec<u8> {
    let mut out = vec![0u8; width * height * 4];
    draw(&mut out, width, height, station, unix);
    out
}

/// The on-air station name from `config/station.json`.
pub fn station_name(config_dir: &Path) -> Result<String, String> {
    let path = config_dir.join("config/station.json");
    let bytes = std::fs::read(&path).map_err(|err| format!("{}: {err}", path.display()))?;
    let value: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|err| format!("{}: {err}", path.display()))?;
    value
        .get("name")
        .and_then(serde_json::Value::as_str)
        .filter(|n| !n.trim().is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("{}: no station name", path.display()))
}

/// What the engine puts on air when it has no picture.
pub struct Slate {
    width: usize,
    height: usize,
    /// None for a fixed picture supplied whole.
    station: Option<String>,
    minute: Option<i64>,
    frame: Arc<Vec<u8>>,
}

impl From<Arc<Vec<u8>>> for Slate {
    fn from(frame: Arc<Vec<u8>>) -> Self {
        Slate::fixed(frame)
    }
}

impl Slate {
    /// A picture used as it is (an operator-supplied slate, or tests).
    #[must_use]
    pub fn fixed(frame: Arc<Vec<u8>>) -> Self {
        Self {
            width: 0,
            height: 0,
            station: None,
            minute: None,
            frame,
        }
    }

    /// The labelled slate, its clock redrawn once a minute.
    #[must_use]
    pub fn labelled(width: usize, height: usize, station: &str) -> Self {
        Self {
            width,
            height,
            station: Some(station.to_string()),
            minute: None,
            frame: Arc::new(render(width, height, station, None)),
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.frame.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.frame.is_empty()
    }

    /// The slate for Unix time `unix`. Redraws only when the minute changes,
    /// into the same buffer when nobody else still holds it.
    pub fn frame(&mut self, unix: i64) -> Arc<Vec<u8>> {
        let minute = unix.div_euclid(60);
        if let Some(station) = &self.station
            && self.minute != Some(minute)
        {
            self.minute = Some(minute);
            if let Some(buf) = Arc::get_mut(&mut self.frame) {
                draw(buf, self.width, self.height, station, Some(unix));
            } else {
                self.frame = Arc::new(render(self.width, self.height, station, Some(unix)));
            }
        }
        Arc::clone(&self.frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 480;
    const H: usize = 270;

    fn lit(frame: &[u8], rows: std::ops::Range<usize>) -> usize {
        frame[rows.start * W * 4..rows.end * W * 4]
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[..3] == TEXT || p[..3] == MUTED)
            .count()
    }

    #[test]
    fn the_slate_carries_name_message_and_time() {
        let with_time = render(W, H, "PacketWeather", Some(3_723));
        let without = render(W, H, "PacketWeather", None);
        // Name, the two message lines and the clock each put text on air.
        assert!(lit(&with_time, H * 9 / 40..H * 9 / 40 + 14) > 50);
        assert!(lit(&with_time, H * 7 / 16..H * 9 / 16) > 50);
        assert!(lit(&with_time, H * 5 / 8..H * 5 / 8 + 7) > 30);
        assert!(lit(&with_time, H * 3 / 4..H * 3 / 4 + 7) > 30);
        assert_eq!(lit(&without, H * 3 / 4..H * 3 / 4 + 7), 0);
        assert_ne!(render(W, H, "Other Station", None), without);
        assert!(with_time.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        assert_eq!(utc_label(3_723), "01:02 UTC");
        assert_eq!(utc_label(-60), "23:59 UTC");
    }

    #[test]
    fn the_clock_is_redrawn_once_a_minute_in_place() {
        let mut slate = Slate::labelled(W, H, "PacketWeather");
        let a = slate.frame(120);
        let ptr = Arc::as_ptr(&a);
        drop(a);
        let b = slate.frame(150);
        assert_eq!(Arc::as_ptr(&b), ptr, "same minute: no redraw");
        drop(b);
        let c = slate.frame(185);
        assert_eq!(Arc::as_ptr(&c), ptr, "redrawn into the same buffer");
        assert_eq!(*c, render(W, H, "PacketWeather", Some(185)));
        let held = c;
        let d = slate.frame(245);
        assert_ne!(*d, *held, "a held frame is not overwritten");
        let mut fixed = Slate::fixed(Arc::new(vec![7; 8]));
        assert_eq!(*fixed.frame(1_000), vec![7; 8]);
    }

    #[test]
    fn the_station_name_comes_from_config() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert_eq!(station_name(&root).unwrap(), "PacketWeather");
        assert!(station_name(Path::new("/nonexistent")).is_err());
    }
}
