//! One notification as it looks on the island: a picture, a title, a text, and buttons.
//!
//! A [`Card`] is made once, when the message comes on, with its texts cut and its places worked out. It keeps
//! all it needs, because it is still drawn while it folds back into the clock and is long forgotten elsewhere.
//! All measures are in points from the card's top left corner.

use image::RgbaImage;
use tiny_skia::Pixmap;

use crate::cover;
use crate::notice::Notice;
use crate::paint::{Canvas, Clip};
use crate::post::Picture;
use crate::text::Words;
use crate::theme::text_on;
use crate::view::{Shape, View, symbol};

pub const WIDTH: f64 = 360.0;
pub const CORNER: f64 = 22.0;
/// Side of the picture.
pub const SIDE: f64 = 40.0;
/// Around everything.
const PAD: f64 = 14.0;
const TEXT: f64 = PAD + SIDE + 12.0;
/// Sizes and lines of title and text.
const TITLE: (f64, f64) = (15.0, 22.0);
const BODY: (f64, f64) = (13.0, 18.0);
const LINES: usize = 2;
/// The program's name and the number of others.
const SMALL: f64 = 12.0;
const NAME: f64 = 90.0;
/// Width of the place at the right where a click puts it away.
const CROSS: f64 = 36.0;
const BUTTON: f64 = 36.0;
const BETWEEN: f64 = 8.0;
/// More letters than this never fit into a line. Measuring them would take long.
const MOST: usize = 120;

/// What of a card is under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Cross,
    /// A button, counted from the left.
    Button(usize),
    /// Anywhere else.
    Body,
}

pub struct Card {
    pub id: u32,
    pub urgent: bool,
    /// How many others wait.
    pub waiting: usize,
    /// When it came on. See `TOO_NEW` in `notices.rs`.
    pub since: f64,
    pub height: f64,
    pub icon: String,
    /// What each button says.
    pub buttons: Vec<String>,
    program: String,
    picture: Option<Pixmap>,
    title: String,
    lines: Vec<String>,
    /// At the right of the title.
    aside: String,
}

impl Card {
    pub fn new(
        words: &mut Words,
        notice: &Notice,
        picture: Option<&Picture>,
        waiting: usize,
        since: f64,
        scale: f64,
    ) -> Card {
        let program = drawable(&notice.program);
        let mut title = drawable(&notice.title);
        if title.is_empty() {
            title = program.clone();
        }
        let named = title.to_lowercase().contains(&program.to_lowercase());
        let mut aside = if named { String::new() } else { words.shorten(&program, SMALL, NAME, scale) };
        if waiting > 0 {
            aside = format!("{aside}  +{waiting}").trim_start().to_string();
        }
        let aside_room = words.width(&aside, SMALL, scale) + if aside.is_empty() { 0.0 } else { BETWEEN };
        let title = shorten(words, &title, TITLE.0, WIDTH - CROSS - TEXT - aside_room, scale);
        let lines = wrap(words, &drawable(&notice.body), BODY.0, WIDTH - PAD - TEXT, LINES, scale);
        let mut card = Card {
            id: notice.id,
            urgent: notice.urgent,
            waiting,
            since,
            height: 0.0,
            icon: notice.icon.clone(),
            buttons: vec![],
            program: if program.is_empty() { title.clone() } else { program },
            picture: picture.and_then(|p| {
                let all = RgbaImage::from_raw(p.width, p.height, p.points.clone())?;
                cover::square(all, (SIDE * scale).round() as u32)
            }),
            title,
            lines,
            aside,
        };
        let count = if notice.alive { notice.buttons.len() } else { 0 };
        let width = card.button_width(count);
        card.buttons = notice.buttons[..count]
            .iter()
            .map(|(_, label)| shorten(words, &drawable(label), BODY.0, width - 2.0 * BETWEEN, scale))
            .collect();
        card.height = 2.0 * PAD + card.inside() + if count > 0 { BUTTON + PAD - 4.0 } else { 0.0 };
        card
    }

    /// Height of title and text.
    fn text_height(&self) -> f64 {
        TITLE.1 + BODY.1 * self.lines.len() as f64
    }

    fn inside(&self) -> f64 {
        self.text_height().max(SIDE)
    }

    /// The text is in the middle of the picture's height, or the other way round.
    fn title_top(&self) -> f64 {
        PAD + (self.inside() - self.text_height()) / 2.0
    }

    fn button_width(&self, count: usize) -> f64 {
        (WIDTH - 2.0 * PAD - BETWEEN * (count.max(1) - 1) as f64) / count.max(1) as f64
    }

    /// Left edge of a button, and the top of all of them.
    fn button(&self, n: usize) -> (f64, f64) {
        let width = self.button_width(self.buttons.len());
        (PAD + n as f64 * (width + BETWEEN), self.height - PAD - BUTTON + 4.0)
    }

    pub fn at(&self, (x, y): (f64, f64)) -> Option<Part> {
        if !(0.0..WIDTH).contains(&x) || !(0.0..self.height).contains(&y) {
            return None;
        }
        if x >= WIDTH - CROSS && y < self.title_top() + TITLE.1 + BETWEEN {
            return Some(Part::Cross);
        }
        let width = self.button_width(self.buttons.len());
        let on = |n: &usize| {
            let (left, top) = self.button(*n);
            y >= top - BETWEEN / 2.0 && (left - BETWEEN / 2.0..left + width + BETWEEN / 2.0).contains(&x)
        };
        (0..self.buttons.len()).find(on).map(Part::Button).or(Some(Part::Body))
    }

    /// Draw it on an island of this shape, which may still be growing. The picture keeps to the left edge and
    /// the cross to the right one, so all of it folds together and nothing is ever outside.
    pub fn draw(&self, c: &mut Canvas, words: &mut Words, v: &View, s: Shape, alpha: f64) {
        let theme = v.theme;
        // On an island that is not high enough yet, it moves up.
        let top = s.y + ((s.height - SIDE) / 2.0 - PAD).min(0.0);
        let clip = Clip {
            left: s.x + 6.0,
            top: s.y + 2.0,
            right: s.x + s.width - 6.0,
            bottom: s.y + s.height - 2.0,
        };

        let (x, y) = (s.x + PAD, top + PAD);
        match &self.picture {
            Some(picture) if picture.width() == (SIDE * c.scale).round() as u32 => {
                c.picture(picture, x, y, alpha)
            }
            Some(picture) => c.picture_sized(picture, x, y, SIDE, alpha), // moved to another screen
            None => symbol(c, words, v, (&self.icon, &self.program), (x, y, SIDE), v.tinted, alpha, clip),
        }
        if self.urgent {
            // A sign as well as a colour: not everybody sees red.
            let (x, y) = (x + SIDE - 3.0, y + SIDE - 3.0);
            c.dot(x, y, 10.0, theme.background, alpha);
            c.dot(x, y, 8.0, theme.alarm, alpha);
            let width = words.width("!", 13.0, c.scale);
            c.text(words, "!", x - width / 2.0, y - 9.5, 13.0, theme.background, alpha, clip);
        }

        let text = s.x + TEXT;
        let mut line = top + self.title_top();
        let cross = s.x + s.width - CROSS;
        let aside = cross - words.width(&self.aside, SMALL, c.scale);
        c.text(words, &self.aside, aside, line + 2.5, SMALL, theme.dim, alpha, Clip { left: text, ..clip });
        let ink = if self.urgent { theme.alarm } else { theme.ink };
        let before_aside = Clip { right: aside - BETWEEN / 2.0, ..clip };
        c.text(words, &self.title, text, line, TITLE.0, ink, alpha, before_aside);
        let ink = if v.pointed == Some(Part::Cross) { theme.ink } else { theme.dim };
        let width = words.width("×", 18.0, c.scale);
        c.text(words, "×", cross + (CROSS - width) / 2.0, line - 3.0, 18.0, ink, alpha, clip);
        line += TITLE.1;
        for text_line in &self.lines {
            c.text(words, text_line, text, line, BODY.0, theme.dim, alpha, clip);
            line += BODY.1;
        }

        let part = (s.width - 2.0 * PAD) / (WIDTH - 2.0 * PAD);
        let width = self.button_width(self.buttons.len()) * part;
        for (n, label) in self.buttons.iter().enumerate() {
            let (x, y) = self.button(n);
            let (x, y) = (s.x + PAD + (x - PAD) * part, top + y);
            // They come once there is room below them.
            let alpha = alpha * ((clip.bottom - y - BUTTON) / 8.0).clamp(0.0, 1.0);
            let pointed = v.pointed == Some(Part::Button(n));
            let (back, ink) =
                if pointed { (theme.accent, text_on(theme.accent)) } else { (theme.field, theme.ink) };
            c.body(x, y, width, BUTTON, 12.0, back, alpha);
            let wide = words.width(label, BODY.0, c.scale);
            c.text(words, label, x + (width - wide) / 2.0, y + 8.5, BODY.0, ink, alpha, clip);
        }
    }
}

/// Without the small pictures among letters. Our font has none, and would draw empty boxes.
fn drawable(text: &str) -> String {
    let is_picture = |c: char| matches!(c as u32, 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0xFE00..=0xFE0F | 0x200D | 0x20E3 | 0xE0000..=0xE007F);
    let kept: String = text.chars().filter(|c| !is_picture(*c)).collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn shorten(words: &mut Words, text: &str, size: f64, room: f64, scale: f64) -> String {
    let some: String = text.chars().take(MOST).collect();
    words.shorten(&some, size, room, scale)
}

/// The text in at most `most` lines. What does not fit ends in an ellipsis.
fn wrap(words: &mut Words, text: &str, size: f64, room: f64, most: usize, scale: f64) -> Vec<String> {
    let mut lines: Vec<String> = vec![];
    let mut rest = text;
    while !rest.is_empty() {
        if lines.len() + 1 == most {
            lines.push(shorten(words, rest, size, room, scale));
            break;
        }
        // Word by word, as long as there is room.
        let (mut end, mut width) = (0, 0.0);
        for word in rest.split_inclusive(' ') {
            width += words.width(word.trim_end(), size, scale);
            if width > room {
                break;
            }
            end += word.len();
            width += size * 0.3;
        }
        if end == 0 {
            // One endless word, such as an address.
            lines.push(shorten(words, rest, size, room, scale));
            break;
        }
        lines.push(rest[..end].trim_end().to_string());
        rest = &rest[end..];
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words() -> Words {
        Words::new(std::fs::read("share/fonts/InterVariable.ttf").unwrap()).unwrap()
    }

    fn card(buttons: &[&str], body: &str) -> Card {
        let buttons = buttons.iter().map(|b| (b.to_string(), b.to_string())).collect();
        let notice =
            Notice { buttons, body: body.into(), title: "T".into(), alive: true, ..Default::default() };
        Card::new(&mut words(), &notice, None, 0, 0.0, 1.0)
    }

    #[test]
    fn texts_break_between_words_and_fit() {
        let mut w = words();
        let text =
            "And a text that goes on and on, over two lines at least, and then it has to end somewhere";
        let lines = wrap(&mut w, text, 13.0, 280.0, 2, 1.333);
        assert_eq!(lines.len(), 2);
        assert!(text.starts_with(&lines[0]) && lines[1].ends_with('…'), "{lines:?}");
        assert!(lines.iter().all(|l| w.width(l, 13.0, 1.333) <= 282.0), "{lines:?}");
        assert_eq!(wrap(&mut w, "short", 13.0, 280.0, 2, 1.0), ["short"]);
        assert!(wrap(&mut w, "", 13.0, 280.0, 2, 1.0).is_empty());
        let endless = wrap(&mut w, &"x".repeat(600), 13.0, 280.0, 2, 1.0);
        assert!(endless.len() == 1 && endless[0].ends_with('…'), "{endless:?}");
    }

    #[test]
    fn every_place_does_one_thing() {
        let two = card(&["Yes", "No"], "text");
        assert_eq!(two.at((350.0, 10.0)), Some(Part::Cross));
        assert_eq!(two.at((100.0, 20.0)), Some(Part::Body));
        let title_only = card(&[], "");
        assert_eq!(
            title_only.at((345.0, title_only.height / 2.0 + 10.0)),
            Some(Part::Cross),
            "beside the title"
        );
        assert_eq!(two.at((90.0, two.height - 30.0)), Some(Part::Button(0)));
        assert_eq!(two.at((270.0, two.height - 30.0)), Some(Part::Button(1)));
        assert_eq!(two.at((-1.0, 20.0)), None);
        let none = card(&[], "text");
        assert!(none.height < two.height);
        assert_eq!(none.at((90.0, none.height - 5.0)), Some(Part::Body));
    }

    #[test]
    fn small_pictures_are_left_out() {
        assert_eq!(drawable("🎉 Party ❤\u{fe0f} tonight"), "Party tonight");
        assert_eq!(drawable("äöü → é"), "äöü → é");
    }
}
