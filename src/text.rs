//! Words and figures: from a font file to shapes and pixels.

use std::collections::HashMap;

use swash::{
    FontRef,
    scale::{Render, ScaleContext, Source},
    shape::ShapeContext,
    zeno::{Command, Format, PathData},
};
use tiny_skia::{Path, PathBuilder};

/// One drawn piece of text: how much of each pixel it covers.
pub struct Line {
    pub w: usize,
    pub h: usize,
    pub alpha: Vec<u8>,
    /// The last picture that needed it.
    used: u32,
}
/// Words, drawn once and kept while they are in use.
pub struct Words {
    /// The font file.
    font: Vec<u8>,
    /// By text and size.
    kept: HashMap<(String, u32), Line>,
    /// Shortened names, by text, size, room and scale.
    short: HashMap<(String, u64, u64, u64), String>,
    /// Counts pictures.
    turn: u32,
    shape: ShapeContext,
    scale: ScaleContext,
}
/// The figures as shapes, so they grow with the panel without a jump. In parts of the font size, all figures equally wide.
pub struct Figures {
    /// 0 to 9, then the colon.
    pub shapes: Vec<Option<Path>>,
    /// Width of a figure, width of the colon, height of a figure.
    pub wide: f32,
    pub colon: f32,
    pub tall: f32,
}
impl Figures {
    /// Width of a time whose figures are `tall` high.
    pub fn width(&self, tall: f64) -> f64 {
        (self.wide * 4.0 + self.colon) as f64 / self.tall as f64 * tall
    }
}
/// How bold the words and the figures are, for fonts that can choose.
const WEIGHT: [(&str, f32); 1] = [("wght", 500.0)];
const FIGURE_WEIGHT: [(&str, f32); 1] = [("wght", 600.0)];
impl Words {
    /// None if this is not a font.
    pub fn new(font: Vec<u8>) -> Option<Self> {
        FontRef::from_index(&font, 0)?;
        Some(Words {
            font,
            kept: HashMap::new(),
            short: HashMap::new(),
            turn: 0,
            shape: ShapeContext::new(),
            scale: ScaleContext::new(),
        })
    }
    /// The time's figures, all in slots of the same width.
    pub fn figures(&mut self) -> Figures {
        let font = FontRef::from_index(&self.font, 0).unwrap();
        let (mut ids, mut wide, mut colon) = (vec![], 0.0f32, 0.0f32);
        let mut shaper =
            self.shape.builder(font).size(1.0).variations(&FIGURE_WEIGHT).features(&[("tnum", 1)]).build();
        shaper.add_str("0123456789:");
        shaper.shape_with(|c| {
            for g in c.glyphs {
                if ids.len() < 10 {
                    wide = wide.max(g.advance)
                } else {
                    colon = g.advance
                }
                ids.push((g.id, g.advance));
            }
        });
        let mut s = self.scale.builder(font).size(1000.0).hint(false).variations(&FIGURE_WEIGHT).build();
        let mut tall = 0.7;
        let mut shapes: Vec<Option<Path>> = vec![];
        for (n, (id, adv)) in ids.iter().enumerate() {
            let slot = if n < 10 { wide } else { *adv };
            let Some(o) = s.scale_outline(*id) else {
                shapes.push(None);
                continue;
            };
            let b = o.bounds();
            if n == 1 {
                tall = b.max.y / 1000.0;
            }
            let (dx, dy) =
                ((slot - adv) / 2.0, if n == 10 { tall / 2.0 - (b.min.y + b.max.y) / 2000.0 } else { 0.0 }); // the colon stands at half height
            let f = |p: swash::zeno::Point| (p.x / 1000.0 + dx, -(p.y / 1000.0 + dy));
            let mut pb = PathBuilder::new();
            for c in o.path().commands() {
                match c {
                    Command::MoveTo(p) => {
                        let p = f(p);
                        pb.move_to(p.0, p.1)
                    }
                    Command::LineTo(p) => {
                        let p = f(p);
                        pb.line_to(p.0, p.1)
                    }
                    Command::QuadTo(a, p) => {
                        let (a, p) = (f(a), f(p));
                        pb.quad_to(a.0, a.1, p.0, p.1)
                    }
                    Command::CurveTo(a, b, p) => {
                        let (a, b, p) = (f(a), f(b), f(p));
                        pb.cubic_to(a.0, a.1, b.0, b.1, p.0, p.1)
                    }
                    Command::Close => pb.close(),
                }
            }
            shapes.push(pb.finish());
        }
        Figures { shapes, wide, colon, tall }
    }
    /// Forget what the last few pictures did not need.
    pub fn sweep(&mut self) {
        self.turn += 1;
        let t = self.turn;
        self.kept.retain(|_, l| t - l.used < 3);
    }
    /// The text at this many pixels high, drawn now or earlier.
    pub fn line(&mut self, text: &str, px: f32) -> &Line {
        let key = (text.to_string(), (px * 64.0) as u32);
        let turn = self.turn;
        if !self.kept.contains_key(&key) {
            let l = self.make(text, px);
            self.kept.insert(key.clone(), l);
        }
        let l = self.kept.get_mut(&key).unwrap();
        l.used = turn;
        l
    }
    fn make(&mut self, text: &str, px: f32) -> Line {
        let font = FontRef::from_index(&self.font, 0).unwrap();
        let mut shaper = self.shape.builder(font).size(px).variations(&WEIGHT).build();
        shaper.add_str(text);
        let (mut glyphs, mut x) = (vec![], 0.0);
        shaper.shape_with(|c| {
            for g in c.glyphs {
                glyphs.push((g.id, x + g.x));
                x += g.advance;
            }
        });
        let (w, h) = (x.ceil() as usize + 2, (px * 1.45) as usize);
        let mut alpha = vec![0u8; w * h];
        let mut s = self.scale.builder(font).size(px).hint(false).variations(&WEIGHT).build();
        for (id, x) in glyphs {
            let Some(i) = Render::new(&[Source::Outline]).format(Format::Alpha).render(&mut s, id) else {
                continue;
            };
            let iw = i.placement.width as i32;
            if iw == 0 {
                continue;
            }
            for (n, v) in i.data.iter().enumerate() {
                let (px_, py) = (
                    x.round() as i32 + i.placement.left + n as i32 % iw,
                    px as i32 - i.placement.top + n as i32 / iw,
                );
                if px_ >= 0 && py >= 0 && (px_ as usize) < w && (py as usize) < h {
                    let d = &mut alpha[py as usize * w + px_ as usize];
                    *d = (*d).max(*v);
                }
            }
        }
        Line { w, h, alpha, used: 0 }
    }
    /// `text`, or as much of it as fits in `room` points with an ellipsis.
    pub fn shorten(&mut self, text: &str, size: f64, room: f64, scale: f64) -> String {
        let key = (text.to_string(), size.to_bits(), room.to_bits(), scale.to_bits());
        if let Some(short) = self.short.get(&key) {
            return short.clone();
        }
        if self.short.len() > 400 {
            self.short.clear();
        }
        let mut short = text.to_string();
        let mut letters: Vec<char> = text.chars().collect();
        while !letters.is_empty() && self.make(&short, (size * scale) as f32).w as f64 - 2.0 > room * scale {
            letters.pop();
            short = letters.iter().collect::<String>().trim_end().to_string() + "…";
        }
        self.short.insert(key, short.clone());
        short
    }
    /// Width in points.
    pub fn width(&mut self, text: &str, size: f64, scale: f64) -> f64 {
        if text.is_empty() { 0.0 } else { (self.line(text, (size * scale) as f32).w as f64 - 2.0) / scale }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::Canvas;
    #[test]
    fn long_names_end_in_an_ellipsis() {
        let mut w = Words::new(std::fs::read("share/fonts/InterVariable.ttf").unwrap()).unwrap();
        assert_eq!(w.shorten("Clock", 12.0, 80.0, 1.333), "Clock");
        let s = w.shorten("Google Play Store", 12.0, 80.0, 1.333);
        assert!(s.ends_with('…') && w.width(&s, 12.0, 1.333) <= 80.0, "{s}");
        assert_eq!(w.shorten("Clock", 12.0, 0.0, 1.0), "…");
    }
    #[test]
    fn every_time_is_equally_wide_and_drawn() {
        let mut w = Words::new(std::fs::read("share/fonts/InterVariable.ttf").unwrap()).unwrap();
        let f = w.figures();
        assert_eq!(f.shapes.iter().flatten().count(), 11);
        assert!((0.6..0.8).contains(&f.tall) && f.wide > f.colon);
        for (h, m) in [(11, 11), (20, 48)] {
            let mut b = vec![0u8; 200 * 60 * 4];
            Canvas { bytes: &mut b, w: 200, h: 60, scale: 1.0 }.figures(
                &f,
                (h, m),
                10.0,
                10.0,
                32.0,
                [0xff; 3],
                [0xff; 3],
            );
            let rows: Vec<usize> =
                (0..60).filter(|y| b[y * 800..(y + 1) * 800].iter().any(|v| *v > 40)).collect();
            assert!(rows[0] >= 9 && *rows.last().unwrap() <= 43, "{rows:?}");
        }
    }
}
