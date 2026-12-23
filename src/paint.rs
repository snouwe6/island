//! Drawing on plain memory: shapes, the dotted time, and words.
use std::collections::HashMap;
use swash::{FontRef, scale::{Render, ScaleContext, Source}, shape::ShapeContext, zeno::{Command, Format, PathData}};
use tiny_skia::{Color, FillRule, Paint, Path, PathBuilder, PixmapMut, Rect, Transform};

pub type Rgb = [u8; 3];
/// The screen wants blue first, so red and blue change places here and nowhere else.
fn colour(c: Rgb, a: f64) -> Color { Color::from_rgba(c[2] as f32 / 255.0, c[1] as f32 / 255.0, c[0] as f32 / 255.0, a.clamp(0.0, 1.0) as f32).unwrap() }
/// Black or white, whichever reads better on `c` (WCAG 2).
pub fn on(c: Rgb) -> Rgb { let l = |v: u8| { let v = v as f64 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }; let y = 0.2126 * l(c[0]) + 0.7152 * l(c[1]) + 0.0722 * l(c[2]); if (y + 0.05) / 0.05 >= 1.05 / (y + 0.05) { [0; 3] } else { [0xff; 3] } }
pub fn mix(a: f64, b: f64, t: f64) -> f64 { a + (b - a) * t }

pub struct Line { w: usize, h: usize, a: Vec<u8>, used: u32 }
/// Words, drawn once and kept while they are in use.
pub struct Words { font: &'static [u8], kept: HashMap<(String, u32), Line>, turn: u32, shape: ShapeContext, scale: ScaleContext }
/// The figures as shapes, so they grow with the panel without a jump. In parts of the font size, all figures equally wide.
pub struct Figures { shapes: Vec<Option<Path>>, wide: f32, colon: f32, tall: f32 }
impl Figures { /// Width of a time whose figures are `tall` high.
    pub fn width(&self, tall: f64) -> f64 { (self.wide * 4.0 + self.colon) as f64 / self.tall as f64 * tall } }
const WEIGHT: [(&str, f32); 1] = [("wght", 500.0)];
impl Words {
    pub fn new(font: Vec<u8>) -> Option<Self> { let font: &'static [u8] = font.leak(); FontRef::from_index(font, 0)?; Some(Words { font, kept: HashMap::new(), turn: 0, shape: ShapeContext::new(), scale: ScaleContext::new() }) }
    pub fn figures(&mut self) -> Figures {
        let font = FontRef::from_index(self.font, 0).unwrap(); let (mut ids, mut wide, mut colon) = (vec![], 0.0f32, 0.0f32);
        let mut shaper = self.shape.builder(font).size(1.0).variations(&[("wght", 600.0)]).features(&[("tnum", 1)]).build(); shaper.add_str("0123456789:");
        shaper.shape_with(|c| for g in c.glyphs { if ids.len() < 10 { wide = wide.max(g.advance) } else { colon = g.advance } ids.push((g.id, g.advance)); });
        let mut s = self.scale.builder(font).size(1000.0).hint(false).variations(&[("wght", 600.0)]).build(); let mut tall = 0.7;
        let mut shapes: Vec<Option<Path>> = vec![];
        for (n, (id, adv)) in ids.iter().enumerate() {
            let slot = if n < 10 { wide } else { *adv }; let Some(o) = s.scale_outline(*id) else { shapes.push(None); continue }; let b = o.bounds(); if n == 1 { tall = b.max.y / 1000.0; }
            let (dx, dy) = ((slot - adv) / 2.0, if n == 10 { tall / 2.0 - (b.min.y + b.max.y) / 2000.0 } else { 0.0 }); // the colon stands at half height
            let f = |p: swash::zeno::Point| (p.x / 1000.0 + dx, -(p.y / 1000.0 + dy)); let mut pb = PathBuilder::new();
            for c in o.path().commands() { match c { Command::MoveTo(p) => { let p = f(p); pb.move_to(p.0, p.1) } Command::LineTo(p) => { let p = f(p); pb.line_to(p.0, p.1) } Command::QuadTo(a, p) => { let (a, p) = (f(a), f(p)); pb.quad_to(a.0, a.1, p.0, p.1) } Command::CurveTo(a, b, p) => { let (a, b, p) = (f(a), f(b), f(p)); pb.cubic_to(a.0, a.1, b.0, b.1, p.0, p.1) } Command::Close => pb.close() } }
            shapes.push(pb.finish());
        }
        Figures { shapes, wide, colon, tall }
    }
    /// Forget what the last few pictures did not need.
    pub fn sweep(&mut self) { self.turn += 1; let t = self.turn; self.kept.retain(|_, l| t - l.used < 3); }
    fn line(&mut self, text: &str, px: f32) -> &Line {
        let key = (text.to_string(), (px * 64.0) as u32); let turn = self.turn;
        if !self.kept.contains_key(&key) { let l = self.make(text, px); self.kept.insert(key.clone(), l); }
        let l = self.kept.get_mut(&key).unwrap(); l.used = turn; l
    }
    fn make(&mut self, text: &str, px: f32) -> Line {
        let font = FontRef::from_index(self.font, 0).unwrap(); let mut shaper = self.shape.builder(font).size(px).variations(&WEIGHT).build(); shaper.add_str(text);
        let (mut glyphs, mut x) = (vec![], 0.0); shaper.shape_with(|c| for g in c.glyphs { glyphs.push((g.id, x + g.x)); x += g.advance; });
        let (w, h) = (x.ceil() as usize + 2, (px * 1.45) as usize); let mut a = vec![0u8; w * h]; let mut s = self.scale.builder(font).size(px).hint(false).variations(&WEIGHT).build();
        for (id, x) in glyphs {
            let Some(i) = Render::new(&[Source::Outline]).format(Format::Alpha).render(&mut s, id) else { continue }; let iw = i.placement.width as i32; if iw == 0 { continue; }
            for (n, v) in i.data.iter().enumerate() { let (px_, py) = (x.round() as i32 + i.placement.left + n as i32 % iw, px as i32 - i.placement.top + n as i32 / iw);
                if px_ >= 0 && py >= 0 && (px_ as usize) < w && (py as usize) < h { let d = &mut a[py as usize * w + px_ as usize]; *d = (*d).max(*v); } }
        }
        Line { w, h, a, used: 0 }
    }
    pub fn width(&mut self, text: &str, size: f64, scale: f64) -> f64 { if text.is_empty() { 0.0 } else { (self.line(text, (size * scale) as f32).w as f64 - 2.0) / scale } }
}

/// 5 by 7 dots, one byte a row.
const DIGITS: [[u8; 7]; 11] = [[14,17,17,17,17,17,14],[4,12,4,4,4,4,14],[14,17,1,6,8,16,31],[14,17,1,6,1,17,14],[2,6,10,18,31,2,2],[31,16,30,1,1,17,14],[6,8,16,30,17,17,14],[31,1,2,4,8,8,8],[14,17,17,14,17,17,14],[14,17,17,15,1,2,12],[0,4,4,0,4,4,0]];

pub struct Canvas<'a> { pub bytes: &'a mut [u8], pub w: u32, pub h: u32, pub scale: f64 }
impl Canvas<'_> {
    fn map(&mut self) -> (PixmapMut<'_>, Transform) { let t = Transform::from_scale(self.scale as f32, self.scale as f32); (PixmapMut::from_bytes(self.bytes, self.w, self.h).unwrap(), t) }
    pub fn clear(&mut self) { self.bytes.fill(0); }
    /// A picture made for this screen, on whole dots so it stays sharp.
    pub fn picture(&mut self, p: &tiny_skia::Pixmap, x: f64, y: f64, a: f64) { let s = self.scale; let paint = tiny_skia::PixmapPaint { opacity: a.clamp(0.0, 1.0) as f32, ..Default::default() }; let (mut m, _) = self.map(); m.draw_pixmap((x * s).round() as i32, (y * s).round() as i32, p.as_ref(), &paint, Transform::identity(), None); }
    /// A rounded box whose corners flow into the sides, as on a phone.
    pub fn body(&mut self, x: f64, y: f64, w: f64, h: f64, r: f64, c: Rgb, a: f64) {
        if w <= 0.0 || h <= 0.0 { return; }
        let r = r.min(w / 2.0).min(h / 2.0).max(0.0); let q = r * 0.5523; let (x1, y1) = (x + w, y + h);
        let f = |v: f64| v as f32; let mut b = PathBuilder::new();
        b.move_to(f(x + r), f(y)); b.line_to(f(x1 - r), f(y)); b.cubic_to(f(x1 - r + q), f(y), f(x1), f(y + r - q), f(x1), f(y + r));
        b.line_to(f(x1), f(y1 - r)); b.cubic_to(f(x1), f(y1 - r + q), f(x1 - r + q), f(y1), f(x1 - r), f(y1));
        b.line_to(f(x + r), f(y1)); b.cubic_to(f(x + r - q), f(y1), f(x), f(y1 - r + q), f(x), f(y1 - r));
        b.line_to(f(x), f(y + r)); b.cubic_to(f(x), f(y + r - q), f(x + r - q), f(y), f(x + r), f(y)); b.close();
        self.fill(b, c, a);
    }
    pub fn fill(&mut self, b: PathBuilder, c: Rgb, a: f64) { let Some(path) = b.finish() else { return }; let mut p = Paint { anti_alias: true, ..Default::default() }; p.set_color(colour(c, a)); let (mut m, t) = self.map(); m.fill_path(&path, &p, FillRule::Winding, t, None); }
    pub fn dot(&mut self, x: f64, y: f64, r: f64, c: Rgb, a: f64) { if r > 0.0 { let mut b = PathBuilder::new(); b.push_circle(x as f32, y as f32, r as f32); self.fill(b, c, a); } }
    pub fn flat(&mut self, x: f64, y: f64, w: f64, h: f64, c: Rgb, a: f64) { let Some(r) = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) else { return }; let mut p = Paint { anti_alias: true, ..Default::default() }; p.set_color(colour(c, a)); let (mut m, t) = self.map(); m.fill_rect(r, &p, t, None); }
    /// Hours and minutes, figures `tall` high, from the top left. The colon has a colour of its own.
    #[allow(clippy::too_many_arguments)]
    pub fn figures(&mut self, f: &Figures, hour: u32, minute: u32, x: f64, y: f64, tall: f64, c: Rgb, colon: Rgb) {
        let (size, s) = (tall / f.tall as f64, self.scale); let mut at = x;
        for (n, d) in [hour / 10, hour % 10, 10, minute / 10, minute % 10].into_iter().enumerate() {
            if let Some(Some(p)) = f.shapes.get(d as usize) { let mut paint = Paint { anti_alias: true, ..Default::default() }; paint.set_color(colour(if n == 2 { colon } else { c }, 1.0)); let t = Transform::from_row((size * s) as f32, 0.0, 0.0, (size * s) as f32, (at * s) as f32, ((y + tall) * s) as f32); let (mut m, _) = self.map(); m.fill_path(p, &paint, FillRule::Winding, t, None); }
            at += size * if n == 2 { f.colon } else { f.wide } as f64;
        }
    }
    /// Hours and minutes in dots, `cell` apart. 27.2 cells wide, 7 high.
    pub fn time(&mut self, hour: u32, minute: u32, x: f64, y: f64, cell: f64, c: Rgb) {
        let mut b = PathBuilder::new(); let size = (cell * 0.88) as f32;
        for (n, d) in [hour / 10, hour % 10, 10, minute / 10, minute % 10].into_iter().enumerate() { for (ry, row) in DIGITS[d as usize].iter().enumerate() { for rx in 0..5 { if row >> (4 - rx) & 1 == 1 {
            // round each place to a real pixel once it has settled large enough to matter
            let (dx, dy) = (x + (n as f64 * 5.55 + rx as f64) * cell, y + ry as f64 * cell); if let Some(r) = Rect::from_xywh(dx as f32, dy as f32, size, size) { b.push_rect(r); }
        } } } }
        self.fill(b, c, 1.0);
    }
    /// `x`, `y` is the top left. Nothing is drawn past `clip` (left, top, right, bottom). Returns the width.
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, words: &mut Words, text: &str, x: f64, y: f64, size: f64, c: Rgb, a: f64, clip: [f64; 4]) -> f64 {
        if text.is_empty() || a <= 0.0 { return 0.0; }
        let s = self.scale; let (w, h) = (self.w as i32, self.h as i32); let l = words.line(text, (size * s) as f32); let (ox, oy) = ((x * s).round() as i32, (y * s).round() as i32);
        let (x0, y0) = (((clip[0] * s) as i32).max(0).max(ox), ((clip[1] * s) as i32).max(0).max(oy)); let (x1, y1) = (((clip[2] * s) as i32).min(w).min(ox + l.w as i32), ((clip[3] * s) as i32).min(h).min(oy + l.h as i32));
        let a = (a.min(1.0) * 256.0) as i32;
        for r in y0..y1 { for q in x0..x1 { let v = l.a[(r - oy) as usize * l.w + (q - ox) as usize] as i32 * a >> 8; if v > 0 {
            let o = (r * w + q) as usize * 4; for k in 0..3 { let d = self.bytes[o + k] as i32; self.bytes[o + k] = (d + (c[2 - k] as i32 - d) * v / 255) as u8; }
        } } }
        (l.w as f64 - 2.0) / s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn words_on_the_accent_can_be_read() { assert_eq!(on([0xd2, 0x79, 0x2c]), [0; 3]); assert_eq!(on([0x20, 0x20, 0x90]), [0xff; 3]); assert_eq!(on([0xff; 3]), [0; 3]); }
    #[test] fn every_time_is_equally_wide_and_drawn() {
        let mut w = Words::new(std::fs::read("share/fonts/InterVariable.ttf").unwrap()).unwrap(); let f = w.figures(); assert_eq!(f.shapes.iter().flatten().count(), 11); assert!((0.6..0.8).contains(&f.tall) && f.wide > f.colon);
        for (h, m) in [(11, 11), (20, 48)] { let mut b = vec![0u8; 200 * 60 * 4]; Canvas { bytes: &mut b, w: 200, h: 60, scale: 1.0 }.figures(&f, h, m, 10.0, 10.0, 32.0, [0xff; 3], [0xff; 3]); let rows: Vec<usize> = (0..60).filter(|y| b[y * 800..(y + 1) * 800].iter().any(|v| *v > 40)).collect(); assert!(rows[0] >= 9 && *rows.last().unwrap() <= 43, "{rows:?}"); }
    }
}
