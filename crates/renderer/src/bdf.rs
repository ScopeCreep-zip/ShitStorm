//! A bounded reader for the bundled BDF bitmap strikes (Spleen). The files
//! are hash-checked against `assets/fonts/manifest.json` before they reach
//! this parser; it still refuses anything outside the subset it needs, so a
//! malformed file is an error, never a partly drawn face.
//!
//! Subset: `FONTBOUNDINGBOX`, `FONT_ASCENT`, and per glyph `ENCODING`,
//! `DWIDTH`, `BBX` and `BITMAP` rows of hex. Glyphs with a negative
//! encoding (unencoded) are skipped.

use std::collections::HashMap;

/// Largest file and cell the parser accepts: Spleen's biggest bundled
/// strike is about 270 KB with 16x32 cells.
const MAX_BYTES: usize = 1 << 20;
const MAX_CELL: u32 = 64;
const MAX_GLYPHS: usize = 4_096;

/// One glyph as rows of bits, MSB first, `width` bits per row.
#[derive(Debug, Clone)]
pub struct BitmapGlyph {
    pub width: u32,
    pub height: u32,
    /// Left edge from the pen position.
    pub x_off: i32,
    /// Bottom edge from the baseline (negative is below).
    pub y_off: i32,
    pub advance: u32,
    pub rows: Vec<u64>,
}

impl BitmapGlyph {
    #[must_use]
    pub fn bit(&self, x: u32, y: u32) -> bool {
        self.rows
            .get(y as usize)
            .is_some_and(|row| (row >> (self.width - 1 - x)) & 1 == 1)
    }
}

/// A strike: one pixel size of the face.
#[derive(Debug)]
pub struct Strike {
    /// Cell height in pixels (`FONTBOUNDINGBOX` height).
    pub cell_height: u32,
    pub cell_width: u32,
    pub ascent: i32,
    pub glyphs: HashMap<char, BitmapGlyph>,
}

fn number<T: std::str::FromStr>(field: Option<&str>, what: &str) -> Result<T, String> {
    field
        .and_then(|f| f.parse().ok())
        .ok_or_else(|| format!("bad {what}"))
}

/// Parse a BDF file.
pub fn parse(bytes: &[u8]) -> Result<Strike, String> {
    if bytes.len() > MAX_BYTES {
        return Err(format!("larger than {MAX_BYTES} bytes"));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "not UTF-8".to_string())?;
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("STARTFONT 2.1") {
        return Err("not a BDF 2.1 file".into());
    }
    let mut cell: Option<(u32, u32)> = None;
    let mut ascent: Option<i32> = None;
    let mut glyphs = HashMap::new();
    while let Some(line) = lines.next() {
        let mut fields = line.split_ascii_whitespace();
        match fields.next() {
            Some("FONTBOUNDINGBOX") => {
                let w: u32 = number(fields.next(), "bounding box")?;
                let h: u32 = number(fields.next(), "bounding box")?;
                if w == 0 || h == 0 || w > MAX_CELL || h > MAX_CELL {
                    return Err(format!("bounding box {w}x{h} out of range"));
                }
                cell = Some((w, h));
            }
            Some("FONT_ASCENT") => ascent = Some(number(fields.next(), "ascent")?),
            Some("STARTCHAR") => {
                if glyphs.len() >= MAX_GLYPHS {
                    return Err(format!("more than {MAX_GLYPHS} glyphs"));
                }
                if let Some((ch, glyph)) = glyph(&mut lines)? {
                    glyphs.insert(ch, glyph);
                }
            }
            Some("ENDFONT") => break,
            _ => {}
        }
    }
    let (cell_width, cell_height) = cell.ok_or("no FONTBOUNDINGBOX")?;
    let ascent = ascent.ok_or("no FONT_ASCENT")?;
    if glyphs.is_empty() {
        return Err("no glyphs".into());
    }
    Ok(Strike {
        cell_height,
        cell_width,
        ascent,
        glyphs,
    })
}

/// One `STARTCHAR` .. `ENDCHAR` record; `None` for an unencoded glyph.
fn glyph<'a>(
    lines: &mut impl Iterator<Item = &'a str>,
) -> Result<Option<(char, BitmapGlyph)>, String> {
    let mut encoding: Option<i64> = None;
    let mut advance: Option<u32> = None;
    let mut bbx: Option<(u32, u32, i32, i32)> = None;
    for line in lines.by_ref() {
        let mut fields = line.split_ascii_whitespace();
        match fields.next() {
            Some("ENCODING") => encoding = Some(number(fields.next(), "encoding")?),
            Some("DWIDTH") => advance = Some(number(fields.next(), "advance")?),
            Some("BBX") => {
                let w: u32 = number(fields.next(), "glyph box")?;
                let h: u32 = number(fields.next(), "glyph box")?;
                let x: i32 = number(fields.next(), "glyph box")?;
                let y: i32 = number(fields.next(), "glyph box")?;
                if w > MAX_CELL || h > MAX_CELL || x.abs() > 64 || y.abs() > 64 {
                    return Err(format!("glyph box {w}x{h} {x} {y} out of range"));
                }
                bbx = Some((w, h, x, y));
            }
            Some("BITMAP") => break,
            Some("ENDCHAR") => return Err("glyph without BITMAP".into()),
            _ => {}
        }
    }
    let (width, height, x_off, y_off) = bbx.ok_or("glyph without BBX")?;
    let mut rows = Vec::with_capacity(height as usize);
    for line in lines.by_ref() {
        let line = line.trim();
        if line == "ENDCHAR" {
            break;
        }
        if rows.len() == height as usize || line.len() > 16 {
            return Err("glyph bitmap larger than its box".into());
        }
        let value = u64::from_str_radix(line, 16).map_err(|_| "bad bitmap row".to_string())?;
        // Rows are padded to whole bytes on the right.
        let padded = u32::try_from(line.len() * 4).map_err(|_| "bad bitmap row".to_string())?;
        if padded < width {
            return Err("bitmap row narrower than its box".into());
        }
        rows.push(value >> (padded - width));
    }
    if rows.len() != height as usize {
        return Err("glyph bitmap shorter than its box".into());
    }
    let Some(code) = encoding.filter(|e| *e >= 0) else {
        return Ok(None);
    };
    let ch = u32::try_from(code)
        .ok()
        .and_then(char::from_u32)
        .ok_or_else(|| format!("encoding {code} is not a character"))?;
    let advance = advance.ok_or("glyph without DWIDTH")?;
    Ok(Some((
        ch,
        BitmapGlyph {
            width,
            height,
            x_off,
            y_off,
            advance,
            rows,
        },
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "STARTFONT 2.1\nFONTBOUNDINGBOX 4 4 0 -1\nSTARTPROPERTIES 1\nFONT_ASCENT 3\nENDPROPERTIES\nCHARS 2\nSTARTCHAR A\nENCODING 65\nDWIDTH 4 0\nBBX 4 4 0 -1\nBITMAP\n60\n90\nF0\n90\nENDCHAR\nSTARTCHAR none\nENCODING -1\nDWIDTH 4 0\nBBX 4 4 0 -1\nBITMAP\n00\n00\n00\n00\nENDCHAR\nENDFONT\n";

    #[test]
    fn reads_glyph_bits_and_skips_unencoded_glyphs() {
        let strike = parse(SAMPLE.as_bytes()).unwrap();
        assert_eq!(
            (strike.cell_width, strike.cell_height, strike.ascent),
            (4, 4, 3)
        );
        assert_eq!(strike.glyphs.len(), 1);
        let a = &strike.glyphs[&'A'];
        assert!(a.bit(1, 0) && a.bit(2, 0) && !a.bit(0, 0));
        assert!((0..4).all(|x| a.bit(x, 2)));
    }

    #[test]
    fn malformed_files_are_refused() {
        assert!(parse(b"STARTFONT 3.0\n").is_err());
        let tall = SAMPLE.replace(
            "F0\n90\nENDCHAR\nSTARTCHAR none",
            "F0\n90\n90\nENDCHAR\nSTARTCHAR none",
        );
        assert!(parse(tall.as_bytes()).is_err());
        let huge = SAMPLE.replace("FONTBOUNDINGBOX 4 4", "FONTBOUNDINGBOX 400 4");
        assert!(parse(huge.as_bytes()).is_err());
        assert!(parse(&vec![b' '; MAX_BYTES + 1]).is_err());
    }
}
