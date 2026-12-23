//! Drawing on plain memory: shapes, the dotted time, and words.
use std::collections::HashMap;
use swash::{FontRef, scale::{Render, ScaleContext, Source}, shape::ShapeContext, zeno::Format};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, PixmapMut, Rect, Transform};

pub type Rgb = [u8; 3];
/// The screen wants blue first, so red and blue change places here and nowhere else.
fn colour(c: Rgb, a: f64) -> Color { Color::from_rgba(c[2] as f32 / 255.0, c[1] as f32 / 255.0, c[0] as f32 / 255.0, a.clamp(0.0, 1.0) as f32).unwrap() }
pub fn mix(a: f64, b: f64, t: f64) -> f64 { a + (b - a) * t }

pub struct Line { w: usize, h: usize, a: Vec<u8>, used: u32 }
/// Words, drawn once and kept while they are in use.
pub struct Words { font: &'static [u8], kept: HashMap<(String, u32), Line>, turn: u32, shape: ShapeContext, scale: ScaleContext }
impl Words {
    pub fn new(font: Vec<u8>) -> Option<Self> { let font: &'static [u8] = font.leak(); FontRef::from_index(font, 0)?; Some(Words { font, kept: HashMap::new(), turn: 0, shape: ShapeContext::new(), scale: ScaleContext::new() }) }
    /// Forget what the last few pictures did not need.
    pub fn sweep(&mut self) { self.turn += 1; let t = self.turn; self.kept.retain(|_, l| t - l.used < 3); }
    fn line(&mut self, text: &str, px: f32) -> &Line {
        let key = (text.to_string(), (px * 64.0) as u32); let turn = self.turn;
        if !self.kept.contains_key(&key) { let l = self.make(text, px); self.kept.insert(key.clone(), l); }
        let l = self.kept.get_mut(&key).unwrap(); l.used = turn; l
    }
    fn make(&mut self, text: &str, px: f32) -> Line {
        let font = FontRef::from_index(self.font, 0).unwrap(); let mut shaper = self.shape.builder(font).size(px).build(); shaper.add_str(text);
        let (mut glyphs, mut x) = (vec![], 0.0); shaper.shape_with(|c| for g in c.glyphs { glyphs.push((g.id, x + g.x)); x += g.advance; });
        let (w, h) = (x.ceil() as usize + 2, (px * 1.45) as usize); let mut a = vec![0u8; w * h]; let mut s = self.scale.builder(font).size(px).hint(false).build();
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
