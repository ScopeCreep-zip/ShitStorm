use tiny_skia::{FillRule, Paint, PathBuilder, PixmapMut, Stroke, Transform};

use super::{Painter, Rgb, Shape, WHITE};
use crate::text::Face;

impl Painter<'_> {
    pub fn polygon(&mut self, points: &[(f32, f32)], color: Rgb, stroke: Option<f32>) {
        let mut builder = PathBuilder::new();
        for (index, (x, y)) in points.iter().enumerate() {
            if index == 0 {
                builder.move_to(*x, *y);
            } else {
                builder.line_to(*x, *y);
            }
        }
        builder.close();
        self.path(builder, color, stroke);
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "the 1920x1080 frame and ticker strips at most 60,000x64 fit tiny-skia dimensions"
    )]
    fn path(&mut self, builder: PathBuilder, color: Rgb, stroke: Option<f32>) {
        let (Some(path), Some(mut pixmap)) = (
            builder.finish(),
            PixmapMut::from_bytes(
                &mut self.data[..self.width * self.height * 4],
                self.width as u32,
                self.height as u32,
            ),
        ) else {
            return;
        };
        let mut paint = Paint::default();
        paint.set_color_rgba8(color[0], color[1], color[2], 255);
        paint.anti_alias = true;
        match stroke {
            Some(width) => {
                let stroke = Stroke {
                    width,
                    ..Stroke::default()
                };
                pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
            }
            None => pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            ),
        }
    }

    /// A status mark centred on (`cx`, `cy`) with radius `r`.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the exclamation mark uses whole pixels within the 1920x1080 canvas"
    )]
    pub fn shape(&mut self, shape: Shape, cx: f32, cy: f32, r: f32, color: Rgb) {
        let line = (r / 4.0).max(3.0);
        let triangle = [
            (cx, cy - r),
            (cx + r, cy + r * 0.82),
            (cx - r, cy + r * 0.82),
        ];
        match shape {
            Shape::Ring | Shape::RingDot => {
                let mut ring = PathBuilder::new();
                ring.push_circle(cx, cy, r - line / 2.0);
                self.path(ring, color, Some(line));
                if shape == Shape::RingDot {
                    let mut dot = PathBuilder::new();
                    dot.push_circle(cx, cy, r * 0.36);
                    self.path(dot, color, None);
                }
            }
            Shape::Diamond => {
                self.polygon(
                    &[(cx, cy - r), (cx + r, cy), (cx, cy + r), (cx - r, cy)],
                    color,
                    None,
                );
            }
            Shape::TriangleOutline => {
                let inset = line / 2.0;
                self.polygon(
                    &[
                        (cx, cy - r + line),
                        (cx + r - line, cy + r * 0.82 - inset),
                        (cx - r + line, cy + r * 0.82 - inset),
                    ],
                    color,
                    Some(line),
                );
            }
            Shape::Triangle => self.polygon(&triangle, color, None),
            Shape::TriangleBang => {
                self.polygon(&triangle, color, None);
                let w = (r / 5.0).max(2.0);
                self.rect(
                    (cx - w / 2.0) as i32,
                    (cy - r * 0.38) as i32,
                    w.ceil() as i32,
                    (r * 0.68) as i32,
                    WHITE,
                );
                self.rect(
                    (cx - w / 2.0) as i32,
                    (cy + r * 0.48) as i32,
                    w.ceil() as i32,
                    w.ceil() as i32,
                    WHITE,
                );
            }
            Shape::Octagon => {
                let k = r * 0.414;
                let points = [
                    (cx - k, cy - r),
                    (cx + k, cy - r),
                    (cx + r, cy - k),
                    (cx + r, cy + k),
                    (cx + k, cy + r),
                    (cx - k, cy + r),
                    (cx - r, cy + k),
                    (cx - r, cy - k),
                ];
                self.polygon(&points, color, None);
                let inner: Vec<(f32, f32)> = points
                    .iter()
                    .map(|(x, y)| (cx + (x - cx) * 0.72, cy + (y - cy) * 0.72))
                    .collect();
                self.polygon(&inner, WHITE, Some((line * 0.6).max(2.0)));
            }
            Shape::Square | Shape::Question => {
                let half = r - line / 2.0;
                self.polygon(
                    &[
                        (cx - half, cy - half),
                        (cx + half, cy - half),
                        (cx + half, cy + half),
                        (cx - half, cy + half),
                    ],
                    color,
                    Some(line),
                );
                if shape == Shape::Question {
                    // The mark's question mark is lettering too: never
                    // below the 30 px minimum.
                    let px = (r * 1.5).max(30.0);
                    let width = self.fonts.width(Face::Primary, "?", px);
                    self.glyphs(
                        Face::Primary,
                        "?",
                        cx - width / 2.0,
                        cy + px * 0.34,
                        px,
                        color,
                    );
                }
            }
            Shape::ArrowUp => {
                let points = [
                    (cx, cy - r),
                    (cx + r, cy),
                    (cx + r * 0.4, cy),
                    (cx + r * 0.4, cy + r),
                    (cx - r * 0.4, cy + r),
                    (cx - r * 0.4, cy),
                    (cx - r, cy),
                ];
                self.polygon(&points, color, None);
            }
        }
    }
}
