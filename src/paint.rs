//! Drawing on plain memory: shapes, pictures, the time and words.
//!
//! It knows nothing about the island. `view.rs` decides what is drawn where.

use crate::text::{Figures, Words};
use crate::theme::Rgb;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, PixmapMut, Rect, Transform};

/// The screen wants blue first, so red and blue change places here and nowhere else.
fn colour(c: Rgb, a: f64) -> Color {
    Color::from_rgba(c[2] as f32 / 255.0, c[1] as f32 / 255.0, c[0] as f32 / 255.0, a.clamp(0.0, 1.0) as f32)
        .unwrap()
}
/// From `a` (0) to `b` (1).
pub fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// 5 by 7 dots, one byte a row.
const DIGITS: [[u8; 7]; 11] = [
    [14, 17, 17, 17, 17, 17, 14],
    [4, 12, 4, 4, 4, 4, 14],
    [14, 17, 1, 6, 8, 16, 31],
    [14, 17, 1, 6, 1, 17, 14],
    [2, 6, 10, 18, 31, 2, 2],
    [31, 16, 30, 1, 1, 17, 14],
    [6, 8, 16, 30, 17, 17, 14],
    [31, 1, 2, 4, 8, 8, 8],
    [14, 17, 17, 14, 17, 17, 14],
    [14, 17, 17, 15, 1, 2, 12],
    [0, 4, 4, 0, 4, 4, 0],
];

/// Nothing is drawn outside these edges.
#[derive(Clone, Copy)]
pub struct Clip {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

/// One picture being drawn. All measures are in points; `scale` turns them into pixels.
pub struct Canvas<'a> {
    /// Blue, green, red, alpha for every pixel, row by row.
    pub bytes: &'a mut [u8],
    /// Size in pixels.
    pub w: u32,
    pub h: u32,
    pub scale: f64,
}
impl Canvas<'_> {
    fn map(&mut self) -> (PixmapMut<'_>, Transform) {
        let t = Transform::from_scale(self.scale as f32, self.scale as f32);
        (PixmapMut::from_bytes(self.bytes, self.w, self.h).unwrap(), t)
    }
    /// Make everything see-through.
    pub fn clear(&mut self) {
        self.bytes.fill(0);
    }
    /// A picture made for this screen, on whole dots so it stays sharp.
    pub fn picture(&mut self, p: &tiny_skia::Pixmap, x: f64, y: f64, a: f64) {
        let s = self.scale;
        let paint = tiny_skia::PixmapPaint { opacity: a.clamp(0.0, 1.0) as f32, ..Default::default() };
        let (mut m, _) = self.map();
        m.draw_pixmap(
            (x * s).round() as i32,
            (y * s).round() as i32,
            p.as_ref(),
            &paint,
            Transform::identity(),
            None,
        );
    }
    /// A rounded box whose corners flow into the sides, as on a phone.
    #[allow(clippy::too_many_arguments)]
    pub fn body(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, c: Rgb, a: f64) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
        let q = r * 0.5523;
        let (x1, y1) = (x + w, y + h);
        let f = |v: f64| v as f32;
        let mut b = PathBuilder::new();
        b.move_to(f(x + r), f(y));
        b.line_to(f(x1 - r), f(y));
        b.cubic_to(f(x1 - r + q), f(y), f(x1), f(y + r - q), f(x1), f(y + r));
        b.line_to(f(x1), f(y1 - r));
        b.cubic_to(f(x1), f(y1 - r + q), f(x1 - r + q), f(y1), f(x1 - r), f(y1));
        b.line_to(f(x + r), f(y1));
        b.cubic_to(f(x + r - q), f(y1), f(x), f(y1 - r + q), f(x), f(y1 - r));
        b.line_to(f(x), f(y + r));
        b.cubic_to(f(x), f(y + r - q), f(x + r - q), f(y), f(x + r), f(y));
        b.close();
        self.fill(b, c, a);
    }
    fn fill(&mut self, b: PathBuilder, c: Rgb, a: f64) {
        let Some(path) = b.finish() else { return };
        let mut p = Paint { anti_alias: true, ..Default::default() };
        p.set_color(colour(c, a));
        let (mut m, t) = self.map();
        m.fill_path(&path, &p, FillRule::Winding, t, None);
    }
    /// A round dot; `x`, `y` is its middle.
    pub fn dot(&mut self, x: f64, y: f64, r: f64, c: Rgb, a: f64) {
        if r > 0.0 {
            let mut b = PathBuilder::new();
            b.push_circle(x as f32, y as f32, r as f32);
            self.fill(b, c, a);
        }
    }
    /// A plain box with sharp corners.
    pub fn flat(&mut self, x: f64, y: f64, w: f64, h: f64, c: Rgb, a: f64) {
        let Some(r) = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) else { return };
        let mut p = Paint { anti_alias: true, ..Default::default() };
        p.set_color(colour(c, a));
        let (mut m, t) = self.map();
        m.fill_rect(r, &p, t, None);
    }
    /// Hours and minutes, figures `tall` high, from the top left. The colon has a colour of its own.
    #[allow(clippy::too_many_arguments)]
    pub fn figures(
        &mut self,
        f: &Figures,
        (hour, minute): (u32, u32),
        x: f64,
        y: f64,
        tall: f64,
        c: Rgb,
        colon: Rgb,
    ) {
        let (size, s) = (tall / f.tall as f64, self.scale);
        let mut at = x;
        for (n, d) in [hour / 10, hour % 10, 10, minute / 10, minute % 10].into_iter().enumerate() {
            if let Some(Some(p)) = f.shapes.get(d as usize) {
                let mut paint = Paint { anti_alias: true, ..Default::default() };
                paint.set_color(colour(if n == 2 { colon } else { c }, 1.0));
                let t = Transform::from_row(
                    (size * s) as f32,
                    0.0,
                    0.0,
                    (size * s) as f32,
                    (at * s) as f32,
                    ((y + tall) * s) as f32,
                );
                let (mut m, _) = self.map();
                m.fill_path(p, &paint, FillRule::Winding, t, None);
            }
            at += size * if n == 2 { f.colon } else { f.wide } as f64;
        }
    }
    /// Hours and minutes in dots, `cell` apart. 27.2 cells wide, 7 high.
    pub fn dots(&mut self, hour: u32, minute: u32, x: f64, y: f64, cell: f64, c: Rgb) {
        let mut b = PathBuilder::new();
        let size = (cell * 0.88) as f32;
        for (n, d) in [hour / 10, hour % 10, 10, minute / 10, minute % 10].into_iter().enumerate() {
            for (ry, row) in DIGITS[d as usize].iter().enumerate() {
                for rx in 0..5 {
                    if row >> (4 - rx) & 1 == 1 {
                        let (dx, dy) = (x + (n as f64 * 5.55 + rx as f64) * cell, y + ry as f64 * cell);
                        if let Some(r) = Rect::from_xywh(dx as f32, dy as f32, size, size) {
                            b.push_rect(r);
                        }
                    }
                }
            }
        }
        self.fill(b, c, 1.0);
    }
    /// `x`, `y` is the top left. Nothing is drawn outside `clip`. Returns the width.
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        words: &mut Words,
        text: &str,
        x: f64,
        y: f64,
        size: f64,
        c: Rgb,
        a: f64,
        clip: Clip,
    ) -> f64 {
        if text.is_empty() || a <= 0.0 {
            return 0.0;
        }
        let s = self.scale;
        let (w, h) = (self.w as i32, self.h as i32);
        let l = words.line(text, (size * s) as f32);
        let (ox, oy) = ((x * s).round() as i32, (y * s).round() as i32);
        let (x0, y0) = (((clip.left * s) as i32).max(0).max(ox), ((clip.top * s) as i32).max(0).max(oy));
        let (x1, y1) = (
            ((clip.right * s) as i32).min(w).min(ox + l.w as i32),
            ((clip.bottom * s) as i32).min(h).min(oy + l.h as i32),
        );
        let a = (a.min(1.0) * 256.0) as i32;
        for r in y0..y1 {
            for q in x0..x1 {
                let v = (l.alpha[(r - oy) as usize * l.w + (q - ox) as usize] as i32 * a) >> 8;
                if v > 0 {
                    let o = (r * w + q) as usize * 4;
                    for k in 0..3 {
                        let d = self.bytes[o + k] as i32;
                        self.bytes[o + k] = (d + (c[2 - k] as i32 - d) * v / 255) as u8;
                    }
                }
            }
        }
        (l.w as f64 - 2.0) / s
    }
}
