//! Words and figures: from a font file to shapes and pixels.

use std::collections::HashMap;
use std::ops::Range;

use swash::{
    FontRef,
    scale::{Render, ScaleContext, Source, StrikeWith, image::Content},
    shape::{Direction, ShapeContext},
    text::{BidiClass, Category, Codepoint, Script, analyze, cluster::Boundary},
    zeno::{Command, Format, PathData},
};
use tiny_skia::{Path, PathBuilder};
use unicode_bidi::ParagraphBidiInfo;

use crate::font::{self, Found, Group, Spares};

/// One drawn piece of text: how much of each pixel it covers.
pub struct Line {
    pub w: usize,
    pub h: usize,
    pub alpha: Vec<u8>,
    /// Emoji, which have colours of their own.
    pub pictures: Vec<Picture>,
    /// The last picture that needed it.
    used: u32,
}
/// A coloured picture in a line of text. It may reach over the line's edges.
pub struct Picture {
    pub left: i32,
    pub top: i32,
    pub w: i32,
    /// Red, green, blue and how solid, for each pixel.
    pub points: Vec<u8>,
}
/// The font a letter comes from.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Face {
    Own,
    /// One of the system's.
    Spare(usize),
}
/// Letters after each other from the same font.
struct Piece {
    face: Face,
    script: Script,
    text: String,
}
struct Glyph {
    face: Face,
    id: u16,
    x: f32,
    /// Upwards from the line the letters stand on.
    y: f32,
}
/// After a letter: show it as an emoji.
const AS_EMOJI: char = '\u{fe0f}';

/// Half of a flag.
fn is_flag(c: char) -> bool {
    ('\u{1f1e6}'..='\u{1f1ff}').contains(&c)
}
/// Letters that only change others: joiners, choices between variants, and the names of some flags.
fn is_invisible(c: char) -> bool {
    matches!(c as u32, 0x200c | 0x200d | 0xfe00..=0xfe0f | 0xe0000..=0xe01ef)
}
/// Belongs to the letter before it, such as an accent or the colour of a skin.
fn joins(c: char) -> bool {
    let mark =
        matches!(c.category(), Category::NonspacingMark | Category::EnclosingMark | Category::SpacingMark);
    is_invisible(c) || mark || ('\u{1f3fb}'..='\u{1f3ff}').contains(&c)
}
/// The text without its last letter, with all that belongs to it: a family of four is one letter.
fn without_last(text: &str) -> &str {
    let mut left = text;
    while let Some(c) = left.chars().next_back() {
        left = &left[..left.len() - c.len_utf8()];
        let half = is_flag(c) && left.chars().rev().take_while(|c| is_flag(*c)).count() % 2 == 1;
        if !joins(c) && !left.ends_with('\u{200d}') && !half {
            break;
        }
    }
    left
}
/// The parts of the text from left to right, and which of them are read from right to left.
fn directions(text: &str) -> Vec<(Range<usize>, bool)> {
    let leftwards = |c: char| matches!(c.bidi_class(), BidiClass::R | BidiClass::AL);
    if !text.chars().any(leftwards) {
        return vec![(0..text.len(), false)];
    }
    let all = ParagraphBidiInfo::new(text, None);
    let (levels, parts) = all.visual_runs(0..text.len());
    parts.into_iter().map(|part| (part.clone(), levels[part.start].is_rtl())).collect()
}
/// The text in pieces that must not be cut when it is spread over lines. Not every language has spaces.
pub fn unbroken(text: &str) -> Vec<&str> {
    let (mut pieces, mut start) = (vec![], 0);
    for ((at, _), (_, boundary)) in text.char_indices().zip(analyze(text.chars())) {
        if at > start && matches!(boundary, Boundary::Line | Boundary::Mandatory) {
            pieces.push(&text[start..at]);
            start = at;
        }
    }
    pieces.push(&text[start..]);
    pieces
}
/// Words, drawn once and kept while they are in use.
pub struct Words {
    /// The font file.
    font: Vec<u8>,
    /// For the letters it lacks.
    spares: Spares,
    /// The user's, such as "de_DE.UTF-8".
    language: String,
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
            spares: Spares::default(),
            language: font::language(),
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
        let (glyphs, width) = self.set(text, px);
        let (w, h) = (width.ceil() as usize + 2, (px * 1.45) as usize);
        let (mut alpha, mut pictures) = (vec![0u8; w * h], vec![]);
        for Glyph { face, id, x, y } in glyphs {
            let font = match face {
                Face::Own => FontRef::from_index(&self.font, 0).unwrap(),
                Face::Spare(n) => self.spares.font(n),
            };
            let mut s = self.scale.builder(font).size(px).hint(false).variations(&WEIGHT).build();
            let sources: &[Source] = match face {
                Face::Own => &[Source::Outline],
                Face::Spare(_) => {
                    &[Source::ColorOutline(0), Source::ColorBitmap(StrikeWith::BestFit), Source::Outline]
                }
            };
            let Some(i) = Render::new(sources).format(Format::Alpha).render(&mut s, id) else {
                continue;
            };
            let iw = i.placement.width as i32;
            if iw == 0 {
                continue;
            }
            let (left, top) =
                (x.round() as i32 + i.placement.left, px as i32 - y.round() as i32 - i.placement.top);
            if i.content == Content::Color {
                pictures.push(Picture { left, top, w: iw, points: i.data });
                continue;
            }
            for (n, v) in i.data.iter().enumerate() {
                let (px_, py) = (left + n as i32 % iw, top + n as i32 / iw);
                if px_ >= 0 && py >= 0 && (px_ as usize) < w && (py as usize) < h {
                    let d = &mut alpha[py as usize * w + px_ as usize];
                    *d = (*d).max(*v);
                }
            }
        }
        Line { w, h, alpha, pictures, used: 0 }
    }
    /// Which glyph goes where, from left to right, and the width of all. In pixels.
    fn set(&mut self, text: &str, px: f32) -> (Vec<Glyph>, f32) {
        let (mut glyphs, mut x) = (vec![], 0.0);
        for (range, leftwards) in directions(text) {
            let mut pieces = self.pieces(text, range);
            if leftwards {
                pieces.reverse();
            }
            for piece in pieces {
                let font = match piece.face {
                    Face::Own => FontRef::from_index(&self.font, 0).unwrap(),
                    Face::Spare(n) => self.spares.font(n),
                };
                let mut shaper = self
                    .shape
                    .builder(font)
                    .size(px)
                    .script(piece.script)
                    .direction(if leftwards { Direction::RightToLeft } else { Direction::LeftToRight })
                    .variations(&WEIGHT)
                    .build();
                shaper.add_str(&piece.text);
                // A cluster is a letter with all its marks. It stays together when the order turns round.
                let mut clusters: Vec<Vec<(u16, f32, f32, f32)>> = vec![];
                shaper.shape_with(|c| {
                    clusters.push(c.glyphs.iter().map(|g| (g.id, g.x, g.y, g.advance)).collect());
                });
                if leftwards {
                    clusters.reverse();
                }
                for (id, dx, y, advance) in clusters.into_iter().flatten() {
                    glyphs.push(Glyph { face: piece.face, id, x: x + dx, y });
                    x += advance;
                }
            }
        }
        (glyphs, x)
    }
    /// This part of the text, cut where the font changes. Letters whose font is still coming are left out, and
    /// so are emoji that nobody has.
    fn pieces(&mut self, text: &str, range: Range<usize>) -> Vec<Piece> {
        let own = FontRef::from_index(&self.font, 0).unwrap().charmap();
        let mut region = None;
        let mut pieces: Vec<Piece> = vec![];
        // The font of the letter before.
        let mut last: Option<Face> = None;
        let part = &text[range];
        for (at, c) in part.char_indices() {
            let next = part[at + c.len_utf8()..].chars().next();
            let face = if joins(c) && at > 0 && last != Some(Face::Own) {
                last // also when that one is still coming
            } else if is_invisible(c) {
                None
            } else {
                let has = own.map(c) != 0;
                let emoji = next == Some(AS_EMOJI) || is_flag(c) || !has && c.is_extended_pictographic();
                let mut found = if emoji { self.spares.find(Group::Emoji, c) } else { Found::Nowhere };
                if matches!(found, Found::Nowhere) && !has {
                    let region = *region.get_or_insert_with(|| font::region(text, &self.language));
                    let of = |c| Group::of(c, region);
                    // What several scripts share, such as an Arabic comma, goes with the letters around it.
                    let shared = |group| matches!(group, Group::Script(Script::Common | Script::Inherited));
                    let around = || {
                        let (before, after) = part.split_at(at);
                        let foreign = |c: &char| !shared(of(*c)) && own.map(*c) == 0;
                        before.chars().rev().find(foreign).or_else(|| after.chars().find(foreign)).map(of)
                    };
                    let group = if shared(of(c)) { around().unwrap_or(of(c)) } else { of(c) };
                    found = self.spares.find(group, c);
                    if matches!(found, Found::Nowhere) && group != of(c) {
                        found = self.spares.find(of(c), c);
                    }
                }
                match found {
                    Found::Here(n) => Some(Face::Spare(n)),
                    Found::Coming => None,
                    Found::Nowhere => (has || !emoji).then_some(Face::Own),
                }
            };
            if c == AS_EMOJI {
                continue; // it has done its work, and fonts join their pictures without it
            }
            last = face;
            let Some(face) = face else { continue };
            match pieces.last_mut() {
                Some(piece) if piece.face == face => {
                    piece.text.push(c);
                    if face != Face::Own && piece.script == Script::Common {
                        piece.script = c.script(); // it began with something shared
                    }
                }
                _ => {
                    let script = if face == Face::Own { Script::Latin } else { c.script() };
                    pieces.push(Piece { face, script, text: c.into() });
                }
            }
        }
        pieces
    }
    /// Fonts are being looked for. Until then some letters are left out.
    pub fn are_coming(&self) -> bool {
        self.spares.are_coming()
    }
    /// Take in the fonts that were found. True if there is something new: then everything has to be drawn again.
    pub fn arrived(&mut self) -> bool {
        let any = self.spares.arrived();
        if any {
            self.kept.clear();
            self.short.clear();
        }
        any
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
        let (mut short, mut left) = (text.to_string(), text);
        while !left.is_empty() && self.set(&short, (size * scale) as f32).1.ceil() as f64 > room * scale {
            left = without_last(left);
            short = left.trim_end().to_string() + "…";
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
    fn words() -> Words {
        Words::new(std::fs::read("share/fonts/InterVariable.ttf").unwrap()).unwrap()
    }
    /// The glyphs of a text, after its fonts were found.
    fn set(w: &mut Words, text: &str) -> Vec<Glyph> {
        for _ in 0..500 {
            let glyphs = w.set(text, 20.0).0;
            if !w.are_coming() {
                return glyphs;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
            w.arrived();
        }
        panic!("no answer about {text}");
    }
    const NEEDS: &str = "needs the fonts that nix-shell brings";

    #[test]
    fn plain_text_asks_nobody() {
        let mut w = words();
        assert!(
            w.set("Zażółć → Привет, Ελλάδα “5 €” ©", 20.0).0.iter().all(|g| g.face == Face::Own && g.id != 0)
        );
        assert!(!w.are_coming());
    }
    #[test]
    fn a_missing_letter_is_left_out_until_its_font_is_there() {
        let mut w = words();
        assert_eq!(w.set("a日b", 20.0).0.len(), 2);
        assert!(w.are_coming());
        let glyphs = set(&mut w, "a日b");
        assert!(glyphs.len() == 3 && glyphs[1].face != Face::Own && glyphs[1].id != 0, "{NEEDS}");
    }
    #[test]
    fn emoji_are_pictures_and_one_family_is_one() {
        let mut w = words();
        for one in [
            "🎉",
            "❤\u{fe0f}",
            "👨\u{200d}👩\u{200d}👧\u{200d}👦",
            "👍🏽",
            "🇫🇷",
            "❤\u{fe0f}\u{200d}🔥",
            "1\u{fe0f}\u{20e3}",
        ] {
            let seen = set(&mut w, one).iter().filter(|g| g.face != Face::Own).count();
            assert_eq!(seen, 1, "{one}: {NEEDS}");
            let line = w.make(one, 20.0);
            assert!(line.pictures.len() == 1 && (20..32).contains(&line.pictures[0].w), "{one}");
        }
        // As a letter, not as a picture.
        assert!(set(&mut w, "1 © ™").iter().all(|g| g.face == Face::Own));
    }
    #[test]
    fn arabic_and_hebrew_run_from_right_to_left() {
        let mut w = words();
        let (first, both) = (set(&mut w, "א")[0].id, set(&mut w, "אב"));
        assert_eq!(both.iter().map(|g| g.id == first).collect::<Vec<_>>(), [false, true], "{NEEDS}");
        assert!(both[0].x < both[1].x);
        // English first, then the Hebrew word from its right end, then English.
        let mixed = set(&mut w, "a אב b");
        assert!(mixed[0].face == Face::Own && mixed[3].id == first && mixed[5].face == Face::Own);
        // Letters join: in the middle of a word this one looks different.
        let (alone, three) = (set(&mut w, "ب")[0].id, set(&mut w, "ببب"));
        assert!(three.iter().any(|g| g.id != alone));
        // Also when a comma comes first, which belongs to several scripts.
        let ids = |glyphs: &[Glyph]| glyphs.iter().map(|g| g.id).collect::<Vec<_>>();
        let after = set(&mut w, "،ببب");
        assert_eq!(ids(&after[..three.len()]), ids(&three));
        // This one stretches a word, so the letter after it is no longer the first.
        let stretched = set(&mut w, "ـببب");
        assert_ne!(ids(&stretched[..three.len()]), ids(&three));
        assert!(stretched.iter().chain(&after).all(|g| g.face == three[0].face));
    }
    #[test]
    fn letters_are_cut_whole() {
        assert_eq!(without_last("ab👨\u{200d}👩\u{200d}👧"), "ab");
        assert_eq!(without_last("🇫🇷🇩🇪"), "🇫🇷");
        assert_eq!(without_last("e\u{301}"), "");
        assert_eq!(without_last("👍🏽"), "");
        assert_eq!(without_last(""), "");
    }
    #[test]
    fn lines_break_between_words_and_between_japanese_letters() {
        assert_eq!(unbroken("one two"), ["one ", "two"]);
        assert!(unbroken("吾輩は猫である。名前").len() > 5);
        // A full stop never begins a line.
        assert!(unbroken("猫である。名前").iter().all(|p| !p.starts_with('。')));
    }
    #[test]
    fn long_names_end_in_an_ellipsis() {
        let mut w = words();
        assert_eq!(w.shorten("Clock", 12.0, 80.0, 1.333), "Clock");
        let s = w.shorten("Google Play Store", 12.0, 80.0, 1.333);
        assert!(s.ends_with('…') && w.width(&s, 12.0, 1.333) <= 80.0, "{s}");
        assert_eq!(w.shorten("Clock", 12.0, 0.0, 1.0), "…");
    }
    #[test]
    fn every_time_is_equally_wide_and_drawn() {
        let mut w = words();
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
