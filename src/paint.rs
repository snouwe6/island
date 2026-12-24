//! Drawing on plain memory: shapes, pictures, the time and words.
//!
//! It knows nothing about the island. `view.rs` decides what is drawn where.

use std::f64::consts::PI;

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
    /// A square picture at any size, for while it moves. `x`, `y` is its top left.
    pub fn picture_sized(&mut self, p: &tiny_skia::Pixmap, x: f64, y: f64, side: f64, a: f64) {
        let quality = tiny_skia::FilterQuality::Bilinear;
        let paint =
            tiny_skia::PixmapPaint { opacity: a.clamp(0.0, 1.0) as f32, quality, ..Default::default() };
        let (s, size) = (self.scale, (side * self.scale / p.width() as f64) as f32);
        let place = Transform::from_row(size, 0.0, 0.0, size, (x * s) as f32, (y * s) as f32);
        let (mut m, _) = self.map();
        m.draw_pixmap(0, 0, p.as_ref(), &paint, place, None);
    }
    /// A shape with straight edges, its corners in points around `x`, `y`. Slightly rounded.
    pub fn corners(&mut self, x: f64, y: f64, size: f64, all: &[(f64, f64)], c: Rgb, a: f64) {
        let path = || {
            let mut b = PathBuilder::new();
            for (n, (dx, dy)) in all.iter().enumerate() {
                let (px, py) = ((x + dx * size) as f32, (y + dy * size) as f32);
                if n == 0 { b.move_to(px, py) } else { b.line_to(px, py) }
            }
            b.close();
            b
        };
        self.fill(path(), c, a);
    }
    /// Three waves over a dot, `size` wide. As many as `bright` are seen well.
    pub fn waves(&mut self, x: f64, middle: f64, size: f64, bright: usize, c: Rgb, a: f64) {
        let u = size / 16.0;
        let (x, foot) = (x + size / 2.0, middle + 5.0 * u);
        self.dot(x, foot, 1.5 * u, c, a);
        for n in 1..=3 {
            // A quarter of a circle, straight up.
            let r = (1.0 + 3.4 * n as f64) * u;
            let side = r * std::f64::consts::FRAC_1_SQRT_2;
            let mut b = PathBuilder::new();
            b.move_to((x - side) as f32, (foot - side) as f32);
            let top = foot - r * std::f64::consts::SQRT_2;
            b.quad_to(x as f32, top as f32, (x + side) as f32, (foot - side) as f32);
            self.line(b, 1.7 * u, c, if n <= bright { a } else { a * 0.28 });
        }
    }
    /// Bluetooth's sign.
    pub fn rune(&mut self, x: f64, middle: f64, size: f64, c: Rgb, a: f64) {
        let u = size / 16.0;
        let x = x + size / 2.0;
        let mut b = PathBuilder::new();
        let points = [(-3.6, -3.4), (3.6, 3.4), (0.0, 6.8), (0.0, -6.8), (3.6, -3.4), (-3.6, 3.4)];
        for (n, (dx, dy)) in points.into_iter().enumerate() {
            let (px, py) = ((x + dx * u) as f32, (middle + dy * u) as f32);
            if n == 0 { b.move_to(px, py) } else { b.line_to(px, py) }
        }
        self.line(b, 1.4 * u, c, a);
    }
    /// Points on a part of a circle, from one angle to another, for `line` and `fill`.
    fn arc(b: &mut PathBuilder, (x, y): (f64, f64), radius: f64, from: f64, to: f64) {
        for n in 0..=24 {
            let (up, side) = (from + (to - from) * n as f64 / 24.0).sin_cos();
            let (px, py) = ((x + side * radius) as f32, (y + up * radius) as f32);
            if b.is_empty() { b.move_to(px, py) } else { b.line_to(px, py) }
        }
    }
    /// A closed lock, `size` wide.
    pub fn lock(&mut self, x: f64, middle: f64, size: f64, c: Rgb, a: f64) {
        let u = size / 16.0;
        self.body(x + 2.4 * u, middle - 1.0 * u, 11.2 * u, 8.4 * u, 2.2 * u, c, a);
        let mut b = PathBuilder::new();
        b.move_to((x + 4.8 * u) as f32, (middle - 0.6 * u) as f32);
        Self::arc(&mut b, (x + 8.0 * u, middle - 4.0 * u), 3.2 * u, PI, 2.0 * PI);
        b.line_to((x + 11.2 * u) as f32, (middle - 0.6 * u) as f32);
        self.line(b, 1.6 * u, c, a);
    }
    /// A crescent moon: a circle that another one bites into.
    pub fn moon(&mut self, x: f64, middle: f64, size: f64, c: Rgb, a: f64) {
        let u = size / 16.0;
        let (moon, bite, apart, toward) = (6.6 * u, 5.4 * u, 4.4 * u, -PI / 4.0);
        // Half of what each circle has inside the other, as an angle.
        let half = |r: f64, other: f64| ((apart * apart + r * r - other * other) / (2.0 * apart * r)).acos();
        let (outer, inner) = (half(moon, bite), half(bite, moon));
        let centre = (x + 8.0 * u, middle);
        let bitten = (centre.0 + apart * toward.cos(), centre.1 + apart * toward.sin());
        let mut b = PathBuilder::new();
        Self::arc(&mut b, centre, moon, toward + outer, toward + 2.0 * PI - outer);
        Self::arc(&mut b, bitten, bite, toward + PI + inner, toward + PI - inner);
        self.fill(b, c, a);
    }
    /// Two triangles between two lines, around their middle.
    pub fn sandglass(&mut self, x: f64, y: f64, size: f64, c: Rgb, a: f64) {
        let u = size / 16.0;
        let lines: [&[(f64, f64)]; 3] = [
            &[(-5.0, -6.4), (5.0, -6.4)],
            &[(-5.0, 6.4), (5.0, 6.4)],
            &[(-3.8, -6.4), (-3.8, -3.8), (3.8, 3.8), (3.8, 6.4)],
        ];
        let mirrored: Vec<(f64, f64)> = lines[2].iter().map(|(dx, dy)| (-dx, *dy)).collect();
        for points in lines.into_iter().chain([mirrored.as_slice()]) {
            let mut b = PathBuilder::new();
            for (n, (dx, dy)) in points.iter().enumerate() {
                let (px, py) = ((x + dx * u) as f32, (y + dy * u) as f32);
                if n == 0 { b.move_to(px, py) } else { b.line_to(px, py) }
            }
            self.line(b, 1.5 * u, c, a);
        }
    }
    /// An arrow that leaves through a door.
    pub fn door(&mut self, x: f64, middle: f64, size: f64, c: Rgb, a: f64) {
        let u = size / 16.0;
        let lines: [&[(f64, f64)]; 3] = [
            &[(7.0, -6.2), (2.4, -6.2), (2.4, 6.2), (7.0, 6.2)],
            &[(6.6, 0.0), (14.0, 0.0)],
            &[(10.8, -3.2), (14.0, 0.0), (10.8, 3.2)],
        ];
        for points in lines {
            let mut b = PathBuilder::new();
            for (dx, dy) in points {
                let (px, py) = ((x + dx * u) as f32, (middle + dy * u) as f32);
                if b.is_empty() { b.move_to(px, py) } else { b.line_to(px, py) }
            }
            self.line(b, 1.6 * u, c, a);
        }
    }
    /// An arrow that goes round.
    pub fn turn(&mut self, x: f64, middle: f64, size: f64, c: Rgb, a: f64) {
        let u = size / 16.0;
        let (centre, radius) = ((x + 8.0 * u, middle), 5.8 * u);
        let mut b = PathBuilder::new();
        Self::arc(&mut b, centre, radius, 0.0, 1.72 * PI);
        self.line(b, 1.6 * u, c, a);
        // Its head stands where the circle ends.
        let mut b = PathBuilder::new();
        for (n, (dx, dy)) in [(13.2, -7.4), (13.2, -3.4), (9.2, -3.4)].into_iter().enumerate() {
            let (px, py) = ((x + dx * u) as f32, (middle + dy * u) as f32);
            if n == 0 { b.move_to(px, py) } else { b.line_to(px, py) }
        }
        self.line(b, 1.6 * u, c, a);
    }
    /// The sign on every power switch.
    pub fn power(&mut self, x: f64, middle: f64, size: f64, c: Rgb, a: f64) {
        let u = size / 16.0;
        let mut b = PathBuilder::new();
        Self::arc(&mut b, (x + 8.0 * u, middle + 0.8 * u), 5.8 * u, -0.28 * PI, 1.28 * PI);
        self.line(b, 1.6 * u, c, a);
        let mut b = PathBuilder::new();
        b.move_to((x + 8.0 * u) as f32, (middle - 6.8 * u) as f32);
        b.line_to((x + 8.0 * u) as f32, (middle - 0.6 * u) as f32);
        self.line(b, 1.6 * u, c, a);
    }
    /// Headphones, `size` wide.
    pub fn headphones(&mut self, x: f64, middle: f64, size: f64, c: Rgb, a: f64) {
        let u = size / 16.0;
        let at = |dx: f64, dy: f64| ((x + dx * u) as f32, (middle + dy * u) as f32);
        let mut b = PathBuilder::new();
        let (start, up, over, end) = (at(2.0, 2.0), at(2.0, -8.0), at(14.0, -8.0), at(14.0, 2.0));
        b.move_to(start.0, start.1);
        b.cubic_to(up.0, up.1, over.0, over.1, end.0, end.1);
        self.line(b, 1.6 * u, c, a);
        for left in [1.0, 11.0] {
            self.body(x + left * u, middle + 0.4 * u, 4.0 * u, 6.4 * u, 1.7 * u, c, a);
        }
    }
    /// A screen on its foot, `size` wide.
    pub fn screen(&mut self, x: f64, middle: f64, size: f64, c: Rgb, a: f64) {
        let u = size / 16.0;
        let at = |dx: f64, dy: f64| ((x + dx * u) as f32, (middle + dy * u) as f32);
        let mut b = PathBuilder::new();
        for (n, (dx, dy)) in
            [(1.4, -5.6), (14.6, -5.6), (14.6, 3.2), (1.4, 3.2), (1.4, -5.6)].into_iter().enumerate()
        {
            let (px, py) = at(dx, dy);
            if n == 0 { b.move_to(px, py) } else { b.line_to(px, py) }
        }
        let (from, to) = (at(5.0, 6.2), at(11.0, 6.2));
        b.move_to(from.0, from.1);
        b.line_to(to.0, to.1);
        self.line(b, 1.5 * u, c, a);
    }
    /// A microphone, `size` high, around its middle.
    pub fn microphone(&mut self, x: f64, middle: f64, size: f64, c: Rgb, a: f64) {
        let u = size / 16.0;
        self.body(x - 2.7 * u, middle - 7.5 * u, 5.4 * u, 9.6 * u, 2.7 * u, c, a);
        let at = |dx: f64, dy: f64| ((x + dx * u) as f32, (middle + dy * u) as f32);
        let mut b = PathBuilder::new();
        let (start, low, low_too, end) = (at(-5.2, -0.6), at(-5.2, 6.4), at(5.2, 6.4), at(5.2, -0.6));
        b.move_to(start.0, start.1);
        b.cubic_to(low.0, low.1, low_too.0, low_too.1, end.0, end.1);
        let (from, to) = (at(0.0, 4.8), at(0.0, 7.4));
        b.move_to(from.0, from.1);
        b.line_to(to.0, to.1);
        self.line(b, 1.5 * u, c, a);
    }
    /// A film camera, seen from the side.
    pub fn camera(&mut self, x: f64, middle: f64, size: f64, c: Rgb, a: f64) {
        let u = size / 16.0;
        self.body(x - 7.8 * u, middle - 5.0 * u, 10.4 * u, 10.0 * u, 2.6 * u, c, a);
        self.corners(x, middle, u, &[(3.8, -1.2), (7.8, -4.2), (7.8, 4.2), (3.8, 1.2)], c, a);
    }
    /// A screen with an arrow that leaves it.
    pub fn shared_screen(&mut self, x: f64, middle: f64, size: f64, c: Rgb, back: Rgb, a: f64) {
        let u = size / 16.0;
        self.body(x - 7.8 * u, middle - 6.0 * u, 15.6 * u, 12.0 * u, 2.8 * u, c, a);
        let arrow = [(-1.0, 3.6), (-1.0, 0.2), (-3.6, 0.2), (0.0, -3.8), (3.6, 0.2), (1.0, 0.2), (1.0, 3.6)];
        self.corners(x, middle, u, &arrow, back, a);
    }
    /// A bell, `size` high, around its middle. With a line through it while it must not ring.
    pub fn bell(&mut self, x: f64, middle: f64, size: f64, quiet: bool, c: Rgb, a: f64) {
        let u = size / 16.0;
        let at = |dx: f64, dy: f64| ((x + dx * u) as f32, (middle + dy * u) as f32);
        let mut b = PathBuilder::new();
        let go = |b: &mut PathBuilder, all: [(f64, f64); 3]| {
            let [p, q, r] = all.map(|(dx, dy)| at(dx, dy));
            b.cubic_to(p.0, p.1, q.0, q.1, r.0, r.1);
        };
        let start = at(-6.2, 4.0);
        b.move_to(start.0, start.1);
        go(&mut b, [(-4.2, 2.2), (-4.6, 0.0), (-4.4, -2.0)]);
        go(&mut b, [(-4.0, -5.4), (-2.0, -7.0), (0.0, -7.0)]);
        go(&mut b, [(2.0, -7.0), (4.0, -5.4), (4.4, -2.0)]);
        go(&mut b, [(4.6, 0.0), (4.2, 2.2), (6.2, 4.0)]);
        b.close();
        self.line(b, 1.5 * u, c, a);
        let mut clapper = PathBuilder::new();
        let (from, to) = (at(-1.6, 6.6), at(1.6, 6.6));
        clapper.move_to(from.0, from.1);
        clapper.line_to(to.0, to.1);
        self.line(clapper, 1.7 * u, c, a);
        if quiet {
            let mut line = PathBuilder::new();
            let (from, to) = (at(-6.5, -6.5), at(6.5, 6.5));
            line.move_to(from.0, from.1);
            line.line_to(to.0, to.1);
            self.line(line, 1.7 * u, c, a);
        }
    }
    /// Four rounded squares, for all programs.
    pub fn squares(&mut self, x: f64, middle: f64, size: f64, c: Rgb, a: f64) {
        let (side, gap) = (size * 0.38, size * 0.12);
        for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let from = |at: f64, way: f64| if way < 0.0 { at - gap / 2.0 - side } else { at + gap / 2.0 };
            self.body(from(x, dx), from(middle, dy), side, side, side * 0.3, c, a);
        }
    }
    /// A leaf of a calendar: a frame with its rings, a line below them and one day.
    pub fn leaf(&mut self, x: f64, middle: f64, size: f64, c: Rgb, a: f64) {
        let u = size / 16.0;
        let at = |dx: f64, dy: f64| ((x + dx * u) as f32, (middle + dy * u) as f32);
        let mut lines = PathBuilder::new();
        let corners = [(-6.4, -5.2), (6.4, -5.2), (6.4, 6.8), (-6.4, 6.8)];
        for (n, (dx, dy)) in corners.into_iter().enumerate() {
            let (px, py) = at(dx, dy);
            if n == 0 { lines.move_to(px, py) } else { lines.line_to(px, py) }
        }
        lines.close();
        for (from, to) in
            [((-6.4, -1.4), (6.4, -1.4)), ((-3.0, -7.4), (-3.0, -4.0)), ((3.0, -7.4), (3.0, -4.0))]
        {
            let (from, to) = (at(from.0, from.1), at(to.0, to.1));
            lines.move_to(from.0, from.1);
            lines.line_to(to.0, to.1);
        }
        self.line(lines, 1.5 * u, c, a);
        self.dot(x + 2.8 * u, middle + 3.0 * u, 1.5 * u, c, a);
    }
    /// An arrow without a tail, `half` its height; a negative one points to the left.
    pub fn arrow(&mut self, x: f64, middle: f64, half: f64, c: Rgb, a: f64) {
        let mut b = PathBuilder::new();
        b.move_to((x - half * 0.5) as f32, (middle - half.abs()) as f32);
        b.line_to((x + half * 0.5) as f32, middle as f32);
        b.line_to((x - half * 0.5) as f32, (middle + half.abs()) as f32);
        self.line(b, 1.8, c, a);
    }
    /// Two lines with a knob on each, for settings.
    pub fn sliders(&mut self, x: f64, middle: f64, size: f64, c: Rgb, a: f64) {
        let u = size / 16.0;
        for (dy, knob) in [(-3.6, 2.8), (3.6, -2.8)] {
            let y = middle + dy * u;
            // The line stops at the knob, which is a ring.
            for (from, to) in [(-7.0, knob - 2.6), (knob + 2.6, 7.0)] {
                self.body(x + from * u, y - 0.75 * u, (to - from) * u, 1.5 * u, 0.75 * u, c, a);
            }
            let mut ring = PathBuilder::new();
            ring.push_circle((x + knob * u) as f32, y as f32, (2.4 * u) as f32);
            self.line(ring, 1.5 * u, c, a);
        }
    }
    /// A plug on its cable.
    pub fn plug(&mut self, x: f64, middle: f64, size: f64, c: Rgb, a: f64) {
        let u = size / 16.0;
        self.body(x + 3.5 * u, middle - 2.0 * u, 9.0 * u, 5.5 * u, 1.5 * u, c, a);
        for dx in [5.4, 9.2] {
            self.flat(x + dx * u, middle - 5.5 * u, 1.5 * u, 3.5 * u, c, a);
        }
        self.flat(x + 7.2 * u, middle + 3.5 * u, 1.6 * u, 4.0 * u, c, a);
    }
    /// A note, for a song without a cover. `x`, `y` is the middle.
    pub fn note(&mut self, x: f64, y: f64, size: f64, c: Rgb, a: f64) {
        let u = size / 16.0;
        self.dot(x - 2.2 * u, y + 4.0 * u, 2.6 * u, c, a);
        let mut b = PathBuilder::new();
        for (n, (dx, dy)) in [(-0.4, 4.0), (-0.4, -5.5), (4.2, -3.6)].into_iter().enumerate() {
            let (px, py) = ((x + dx * u) as f32, (y + dy * u) as f32);
            if n == 0 { b.move_to(px, py) } else { b.line_to(px, py) }
        }
        self.line(b, 1.6 * u, c, a);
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
    fn line(&mut self, b: PathBuilder, thick: f64, c: Rgb, a: f64) {
        let Some(path) = b.finish() else { return };
        let mut p = Paint { anti_alias: true, ..Default::default() };
        p.set_color(colour(c, a));
        let stroke = tiny_skia::Stroke {
            width: thick as f32,
            line_cap: tiny_skia::LineCap::Round,
            ..Default::default()
        };
        let (mut m, t) = self.map();
        m.stroke_path(&path, &p, &stroke, t, None);
    }
    /// A loudspeaker, `size` wide and high. `level` 0 to 1 is how many waves come out; None is a cross.
    pub fn speaker(&mut self, x: f64, middle: f64, size: f64, level: Option<f64>, c: Rgb, a: f64) {
        let u = size / 16.0;
        let at = |dx: f64, dy: f64| ((x + dx * u) as f32, (middle + dy * u) as f32);
        let mut b = PathBuilder::new();
        for (n, (dx, dy)) in [(0.5, -2.5), (3.0, -2.5), (7.0, -6.0), (7.0, 6.0), (3.0, 2.5), (0.5, 2.5)]
            .into_iter()
            .enumerate()
        {
            let (px, py) = at(dx, dy);
            if n == 0 { b.move_to(px, py) } else { b.line_to(px, py) }
        }
        b.close();
        self.fill(b, c, a);
        let mut b = PathBuilder::new();
        match level {
            None => {
                for (from, to) in [((10.0, -2.5), (15.0, 2.5)), ((10.0, 2.5), (15.0, -2.5))] {
                    let (from, to) = (at(from.0, from.1), at(to.0, to.1));
                    b.move_to(from.0, from.1);
                    b.line_to(to.0, to.1);
                }
            }
            Some(level) => {
                for (from, reach) in [(0.0, 2.4), (0.5, 5.0)] {
                    if level > from {
                        let (start, bend, end) = (
                            at(7.5 + reach * 0.75, -reach),
                            at(9.0 + reach * 1.45, 0.0),
                            at(7.5 + reach * 0.75, reach),
                        );
                        b.move_to(start.0, start.1);
                        b.quad_to(bend.0, bend.1, end.0, end.1);
                    }
                }
            }
        }
        self.line(b, 1.5 * u, c, a);
    }
    /// A sun, `size` wide and high. Its rays grow with `level`, 0 to 1.
    pub fn sun(&mut self, x: f64, middle: f64, size: f64, level: f64, c: Rgb, a: f64) {
        let u = size / 16.0;
        let centre = x + size / 2.0;
        self.dot(centre, middle, 3.3 * u, c, a);
        let mut b = PathBuilder::new();
        let reach = 5.6 + 1.9 * level.clamp(0.0, 1.0);
        for n in 0..8 {
            let (side, up) = (n as f64 * std::f64::consts::FRAC_PI_4).sin_cos();
            b.move_to((centre + side * 5.4 * u) as f32, (middle + up * 5.4 * u) as f32);
            b.line_to((centre + side * reach * u) as f32, (middle + up * reach * u) as f32);
        }
        self.line(b, 1.5 * u, c, a);
    }
    /// A battery, 24 wide: `full` from 0 to 1 in `inside`, with a bolt on it while it is plugged in.
    #[allow(clippy::too_many_arguments)]
    pub fn battery(
        &mut self,
        x: f64,
        middle: f64,
        full: f64,
        bolt: bool,
        line: Rgb,
        inside: Rgb,
        back: Rgb,
        a: f64,
    ) {
        let (wide, tall, edge) = (21.5, 11.0, 1.2);
        self.body(x, middle - tall / 2.0, wide, tall, 3.6, line, a);
        self.body(x + edge, middle - tall / 2.0 + edge, wide - 2.0 * edge, tall - 2.0 * edge, 2.6, back, a);
        self.body(x + wide + 1.0, middle - 2.0, 1.5, 4.0, 0.75, line, a);
        let room = wide - 4.0 * edge;
        if full > 0.0 {
            let width = (full.min(1.0) * room).max(1.5); // a little is still seen
            self.body(
                x + 2.0 * edge,
                middle - tall / 2.0 + 2.0 * edge,
                width,
                tall - 4.0 * edge,
                1.5,
                inside,
                a,
            );
        }
        if bolt {
            let shape = || {
                let mut b = PathBuilder::new();
                let corners = [(1.0, -4.6), (-2.9, 0.7), (-0.4, 0.7), (-1.0, 4.6), (2.9, -0.7), (0.4, -0.7)];
                for (n, (dx, dy)) in corners.into_iter().enumerate() {
                    let (px, py) = ((x + wide / 2.0 + dx) as f32, (middle + dy) as f32);
                    if n == 0 { b.move_to(px, py) } else { b.line_to(px, py) }
                }
                b.close();
                b
            };
            self.line(shape(), 2.0, back, a); // so it stands free of what is behind it
            self.fill(shape(), line, a);
        }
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
        for p in &l.pictures {
            for (n, point) in p.points.as_chunks::<4>().0.iter().enumerate() {
                let (q, r) = (ox + p.left + n as i32 % p.w, oy + p.top + n as i32 / p.w);
                let solid = (point[3] as i32 * a) >> 8;
                if solid > 0 && (x0..x1).contains(&q) && (y0..y1).contains(&r) {
                    let o = (r * w + q) as usize * 4;
                    for k in 0..3 {
                        let d = self.bytes[o + k] as i32;
                        self.bytes[o + k] = (d + (point[2 - k] as i32 - d) * solid / 255) as u8;
                    }
                }
            }
        }
        (l.w as f64 - 2.0) / s
    }
}
