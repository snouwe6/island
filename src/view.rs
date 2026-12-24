//! Draws the island: the clock, the panel it grows into, and what is on it.
//!
//! Nothing in here changes anything; it only looks at the state in [`View`]. To change how the island
//! looks, this is the file. Sizes come from `layout.rs`, colours from `theme.rs`.

use std::collections::HashMap;

use tiny_skia::Pixmap;

use crate::apps::App;
use crate::bars::{BARS, Levels};
use crate::calendar;
use crate::card::{self, Card, Part};
use crate::clock::Now;
use crate::config::{Shown, Week};
use crate::cover::Cover;
use crate::icons::{Icon, Icons};
use crate::layout::{Bar, COVER, EDGE, FIELD, GAP, Layout, MOST_USERS, MUSIC, PLAYER_HEIGHT, Touch};
use crate::message::{Kind, Tone};
use crate::motion::{Motion, music_room};
use crate::outputs::Look;
use crate::page::{Act, Page, Row, Sign};
use crate::paint::{Canvas, Clip, mix};
use crate::picker::Picker;
use crate::players::Player;
use crate::session::Action;
use crate::text::{Figures, Words};
use crate::theme::{Rgb, Theme, blend, text_on};
use crate::timer;
use crate::watched::{self, Use};

/// Everything there is to see.
pub struct View<'a> {
    pub motion: &'a Motion,
    pub layout: &'a Layout,
    pub theme: &'a Theme,
    pub picker: &'a Picker,
    pub icons: &'a Icons,
    pub now: &'a Now,
    /// None when the font could not be read; the clock then uses dots.
    pub figures: Option<&'a Figures>,
    /// Icons instead of a list.
    pub grid: bool,
    /// Rows instead of programs, on every page but the first.
    pub page: Page,
    pub rows: &'a [Row],
    /// The text of the search field, and what it says while it is empty.
    pub field: &'a str,
    pub hint: &'a str,
    /// One alone is not shown.
    pub tabs: &'a [Page],
    /// For the calendar: how its weeks begin, and the day it is.
    pub week: Week,
    pub today: i64,
    /// The words "Clear all" are there.
    pub clears: bool,
    pub tinted: bool,
    /// Settings of the same names.
    pub names: bool,
    pub icons_in_list: bool,
    /// Shown in the place of the tabs' names.
    pub trouble: Option<&'a str>,
    /// What is shown for a moment: how full it is, and how it should look.
    pub message: Option<(Kind, (f64, Tone))>,
    /// The notification that shows, or still folds away.
    pub card: Option<&'a Card>,
    /// What of it the pointer is on.
    pub pointed: Option<Part>,
    /// Something came that you could not see.
    pub dot: bool,
    /// The bell on its tab. None: notifications are switched off.
    pub bell: Option<Bell>,
    /// Pictures that came with notifications, at the size of an icon in a list.
    pub pictures: &'a HashMap<u32, Pixmap>,
    /// This notification is pushed this far aside.
    pub slide: Option<(u32, f64)>,
    pub music: Option<Song<'a>>,
    /// Who listens and who watches, and the marks for it.
    pub users: &'a [Use],
    pub marks: &'a [watched::Kind],
    /// What waits for a second press, or is being done: then the second is true.
    pub pressed: Option<(Action, bool)>,
    /// The timer that is over first: which part is left, how many seconds, whether it is held, its name.
    pub timer: Option<(f64, f64, bool, &'a str)>,
    /// It shows as a line under the resting clock.
    pub line: bool,
    /// What the sound comes out of.
    pub output: Look,
    /// The battery on the open panel. None: there is none, or it is not wanted.
    pub power: Option<(f64, Tone)>,
}

#[derive(Clone, Copy)]
pub struct Bell {
    /// Something new is in the list.
    pub new: bool,
    /// Do not disturb.
    pub quiet: bool,
}

/// The song that plays, or was paused.
pub struct Song<'a> {
    pub player: &'a Player,
    pub cover: Option<&'a Cover>,
    pub levels: Levels,
    /// How far it is, 0 to 1, and in seconds.
    pub progress: Option<(f64, f64)>,
    pub pressed: Option<Touch>,
    /// The pointer is where a click leads to the program that plays.
    pub pointed: bool,
}

/// The island's outline at this moment, on its sheet.
#[derive(Clone, Copy)]
pub struct Shape {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Shape {
    /// The part of it that the marks leave to everything else.
    pub fn without_marks(self, m: &Motion) -> Shape {
        let room = Layout::marks_room(m.marks.value) * (1.0 - m.open.value.clamp(0.0, 1.0));
        Shape { width: self.width - room, ..self }
    }
}

/// Size of an icon in the list and in the grid.
pub fn icon_size(grid: bool, names: bool) -> f64 {
    match (grid, names) {
        (false, _) => 24.0,
        (true, true) => 40.0,
        (true, false) => 46.0,
    }
}

pub fn draw(c: &mut Canvas, words: Option<&mut Words>, v: &View, s: Shape) {
    let open = v.motion.open.value;
    let k = open.clamp(0.0, 1.0);

    // The body: a hairline with the background inside it.
    let notice = v.motion.notice.value.clamp(0.0, 1.0);
    let corner = mix(mix(v.layout.clock.1 / 2.0, card::CORNER, notice), v.layout.corner, k);
    c.body(s.x, s.y, s.width, s.height, corner, v.theme.line, 1.0);
    c.body(s.x + 1.0, s.y + 1.0, s.width - 2.0, s.height - 2.0, corner - 1.0, v.theme.background, 1.0);
    // The marks have their own end of the island, so nothing below can ever cover them.
    marks(c, v, s, k);
    let s = s.without_marks(v.motion);

    // How far the clock has widened under the pointer, 0 to 1.
    let message = v.motion.message.value.clamp(0.0, 1.0);
    let beside = v.motion.beside.value.clamp(0.0, 1.0);
    let stretch = (v.layout.message_width(v.motion.beside.value) - v.motion.width.value)
        * v.motion.message.value.max(0.0)
        * (1.0 - k);
    // The cover and the bars take a piece at each end. All the rest happens between them.
    let room = MUSIC * music_room(v.motion, v.layout.style) * (1.0 - k);
    let whole = s;
    let s = Shape { x: s.x + room, width: s.width - 2.0 * room, ..s };
    // Without what a notification adds to it.
    let own = if notice < 0.9 { (s.width - card::WIDTH * notice) / (1.0 - notice) } else { v.layout.clock.0 };
    let widened =
        ((own - stretch - v.layout.clock.0) / (v.layout.hovered - v.layout.clock.0)).clamp(0.0, 1.0);
    // A bar in the clock's place: the time makes room for it. On the panel both fit.
    // The battery goes beside the time, where the date is under the pointer.
    let (faded, aside) = match v.layout.style {
        Shown::Stretch => {
            let taken = (message * 2.5).min(1.0) * (1.0 - k * 5.0).clamp(0.0, 1.0);
            (taken * (1.0 - beside), taken * beside)
        }
        Shown::Card => (0.0, 0.0),
    };
    // A notification takes the clock's place in every style.
    let faded = faded.max((notice * 2.5).min(1.0) * (1.0 - k * 5.0).clamp(0.0, 1.0));
    if faded < 1.0 {
        clock(c, v, s, k, widened.max(aside), faded);
    }

    if v.dot {
        // Beside the figures, where the closed clock is empty.
        let alpha = (1.0 - faded) * (1.0 - k * 5.0).clamp(0.0, 1.0);
        c.dot(s.x + v.layout.clock.0 - 9.0, s.y + v.layout.clock.1 / 2.0, 2.5, v.theme.accent, alpha);
    }

    if let Some((part, _, held, _)) = v.timer.filter(|_| v.line) {
        // On the lower edge of the clock. It gets shorter from both ends, so it never looks off centre.
        // Gone before anything pushes the clock aside.
        let moved = (5.0 * k.max(notice).max(message)).min(1.0);
        let alpha = (1.0 - moved) * (1.0 - widened);
        let (width, middle) = (v.layout.timer_line() * part, s.x + v.layout.clock.0 / 2.0);
        let ink = if held { v.theme.dim } else { v.theme.accent };
        if alpha > 0.0 {
            c.body(middle - width / 2.0, s.y + v.layout.clock.1 - 5.0, width.max(2.0), 2.0, 1.0, ink, alpha);
        }
    }

    let Some(words) = words else { return music(c, v, whole, k) };
    let clip =
        Clip { left: s.x + 6.0, top: s.y + 2.0, right: s.x + s.width - 6.0, bottom: s.y + s.height - 2.0 };

    let date =
        ((widened - 0.45) / 0.55).clamp(0.0, 1.0) * (1.0 - k * 5.0).clamp(0.0, 1.0) * (1.0 - faded - aside);
    if date > 0.0 && open < 0.2 {
        let y = s.y + (v.layout.clock.1 - 18.0) / 2.0;
        c.text(words, &v.now.date, s.x + v.layout.clock.0 - 2.0, y, 13.0, v.theme.dim, date, clip);
    }

    if let Some(message_now) = v.message
        && message > 0.0
    {
        let closed = ((message - 0.45) / 0.45).clamp(0.0, 1.0) * (1.0 - k * 5.0).clamp(0.0, 1.0);
        let opened = message * ((open - 0.6) / 0.4).clamp(0.0, 1.0);
        // While one kind makes room for another, it is only seen in its own place.
        let is_battery = message_now.0 == Kind::Battery;
        let closed = match v.layout.style {
            Shown::Stretch => closed * if is_battery { beside } else { 1.0 - beside },
            Shown::Card => closed,
        };
        for (alpha, is_open) in [(closed, false), (opened, true)] {
            // On the panel the battery has a place of its own, which has just changed.
            let twice = is_open && is_battery && v.power.is_some();
            if alpha <= 0.0 || twice {
                continue;
            }
            if is_battery {
                battery(c, words, v, message_now.1, is_open, s, alpha, clip);
            } else if let Some(bar) = v.layout.bar(s.width, is_open) {
                level(c, words, v, message_now, bar, s, alpha, clip);
            }
        }
    }

    let s = whole;
    if let Some(card) = v.card {
        let alpha = ((notice - 0.3) / 0.4).clamp(0.0, 1.0) * (1.0 - k * 5.0).clamp(0.0, 1.0);
        if alpha > 0.0 {
            card.draw(c, words, v, s, alpha);
        }
    }
    // What is on the panel appears once there is room for it.
    let alpha = ((open - 0.3) / 0.5).clamp(0.0, 1.0);
    if alpha > 0.0 {
        Panel { c, words, v, x: s.x, y: s.y, right: s.x + s.width, alpha, clip }.draw();
    }
    // Last, because the cover lies on the player.
    music(c, v, whole, k);
}

/// One mark, `size` high, around its middle. Shapes and colours differ, for those who see few colours.
fn mark(c: &mut Canvas, theme: &Theme, kind: watched::Kind, (x, y): (f64, f64), size: f64, alpha: f64) {
    let ink = theme.marks[kind as usize];
    match kind {
        watched::Kind::Microphone => c.microphone(x, y, size, ink, alpha),
        watched::Kind::Camera => c.camera(x, y, size, ink, alpha),
        watched::Kind::Screen => c.shared_screen(x, y, size, ink, theme.background, alpha),
    }
}

/// The marks travel from the end of the clock to the names on the panel, and never fade.
fn marks(c: &mut Canvas, v: &View, s: Shape, k: f64) {
    let bar = s.height.min(v.layout.clock.1 + v.motion.swell.value.max(0.0));
    // Beside a notification they stand on its first line.
    let notice = v.motion.notice.value.clamp(0.0, 1.0);
    let middle = v.card.map_or(bar / 2.0, |card| mix(bar / 2.0, card.first_line(), notice));
    for (place, kind) in v.marks.iter().enumerate() {
        let from = (s.x + s.width - Layout::mark(place, v.marks.len()), s.y + middle);
        let (left, middle, _) = v.layout.user(place);
        let to = (s.x + left + 7.0, s.y + middle);
        mark(c, v.theme, *kind, (mix(from.0, to.0, k), mix(from.1, to.1, k)), mix(12.0, 14.0, k), 1.0);
    }
}

/// Over a fullscreen window: the marks alone, as small as can be.
pub fn only_marks(c: &mut Canvas, theme: &Theme, kinds: &[watched::Kind], s: Shape) {
    if kinds.is_empty() {
        return;
    }
    let (width, height) = (Layout::marks_room(kinds.len() as f64) + 4.0, 20.0);
    let left = s.x + (s.width - width) / 2.0;
    c.body(left, s.y, width, height, height / 2.0, theme.background, 1.0);
    for (place, kind) in kinds.iter().enumerate() {
        let x = left + width - Layout::mark(place, kinds.len()) + 4.0;
        mark(c, theme, *kind, (x, s.y + height / 2.0), 12.0, 1.0);
    }
}

/// 3:07, or 1:02:09.
fn minutes(seconds: f64) -> String {
    let all = seconds.max(0.0) as u64;
    let (hours, minutes, seconds) = (all / 3600, all / 60 % 60, all % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

/// The cover and the bars. Like the time, the cover is one thing that travels: from beside the clock to
/// the player on the panel.
fn music(c: &mut Canvas, v: &View, s: Shape, k: f64) {
    let Some(song) = &v.music else { return };
    let shown = music_room(v.motion, v.layout.style).min(1.0);
    let bar = s.height.min(v.layout.clock.1 + v.motion.swell.value.max(0.0));
    let closed = ((shown - 0.4) / 0.6).clamp(0.0, 1.0);
    // Bars leave at once; there is something better to see on the panel.
    let beside = closed * (1.0 - k * 5.0).clamp(0.0, 1.0);
    if beside > 0.0 {
        let area = bars_box(s.x + s.width, s.y + bar / 2.0);
        bars(c, v.theme, area, song.levels, beside);
    }
    let on_panel = v.layout.cover(v.motion.player.value, v.timer.is_some());
    // A message takes the small player's place for a moment.
    let covered = if v.layout.small { v.motion.message.value.clamp(0.0, 1.0) * k } else { 0.0 };
    // Without a place to go to, it fades; without one to come from, it appears on the panel.
    let alpha = match on_panel {
        Some(_) => mix(closed, 1.0, ((k - 0.3) / 0.5).clamp(0.0, 1.0)),
        None => beside,
    } * (1.0 - covered);
    if alpha <= 0.0 {
        return;
    }
    let side = on_panel.map_or(COVER[0], |(_, side)| mix(COVER[0], side, k));
    let from = (s.x + (MUSIC - COVER[0]) / 2.0 + 4.0, s.y + (bar - COVER[0]) / 2.0);
    let (x, y) = match on_panel {
        Some(((x, y), _)) => (mix(from.0, s.x + x, k), mix(from.1, s.y + y, k)),
        None => from,
    };
    let grown = v.motion.cover.value.clamp(0.0, 1.2);
    let (x, y, size) = (x + side * (1.0 - grown) / 2.0, y + side * (1.0 - grown) / 2.0, side * grown);
    match song.cover {
        Some(cover) if size == COVER[0] => c.picture(&cover.small, x, y, alpha),
        Some(cover) if size == COVER[1] => c.picture(&cover.large, x, y, alpha),
        Some(cover) => c.picture_sized(&cover.large, x, y, size, alpha),
        None => {
            let tile = blend(v.theme.field, v.theme.ink, 0.08);
            c.body(x, y, size, size, size * 0.24, tile, alpha);
            c.note(x + size / 2.0, y + size / 2.0, size * 0.62, v.theme.dim, alpha);
        }
    }
}

const BAR: (f64, f64) = (2.5, 4.5);
/// Shortest and longest.
const BAR_HEIGHT: (f64, f64) = (3.0, 15.0);

/// A bar's height in steps of real pixels, so a change too small to see is no change.
pub fn in_pixels(level: f64, scale: f64) -> f64 {
    let steps = (BAR_HEIGHT.1 - BAR_HEIGHT.0) * scale;
    (level * steps).round() / steps
}

/// The box around the bars, beside the island's right edge.
fn bars_box(right: f64, middle: f64) -> (f64, f64, f64, f64) {
    let width = BAR.1 * (BARS - 1) as f64 + BAR.0;
    (right - 11.0 - width, middle - BAR_HEIGHT.1 / 2.0, width, BAR_HEIGHT.1)
}

/// Where the bars are on the resting island. None while something else has their place.
pub fn bars_area(layout: &Layout, motion: &Motion, s: Shape) -> Option<(f64, f64, f64, f64)> {
    let seen = motion.open.value <= 0.0 && music_room(motion, layout.style) >= 1.0;
    seen.then(|| bars_box(s.x + s.width, s.y + layout.clock.1 / 2.0))
}

/// Paints all of `area`, so it can be drawn again on its own.
pub fn bars(c: &mut Canvas, theme: &Theme, area: (f64, f64, f64, f64), levels: Levels, alpha: f64) {
    let (x, y, width, height) = area;
    c.flat(x - 0.5, y - 0.5, width + 1.0, height + 1.0, theme.background, 1.0);
    for (n, level) in levels.into_iter().enumerate() {
        let tall = mix(BAR_HEIGHT.0, BAR_HEIGHT.1, level.clamp(0.0, 1.0));
        let left = x + n as f64 * BAR.1;
        c.body(left, y + (height - tall) / 2.0, BAR.0, tall, BAR.0 / 2.0, theme.accent, alpha);
    }
}

/// The time only ever travels and grows: from the middle of the clock to the top left of the panel.
fn clock(c: &mut Canvas, v: &View, s: Shape, k: f64, widened: f64, faded: f64) {
    let (ink, accent) = (v.theme.ink, v.theme.accent);
    let fade = |colour: Rgb| if faded > 0.0 { blend(colour, v.theme.background, faded) } else { colour };
    // It stays along the top while the panel grows below it.
    let bar = s.height.min(v.layout.clock.1 + v.motion.swell.value.max(0.0));
    let (hour, minute) = (v.now.hour, v.now.minute);
    let place = |width: f64, height: f64| {
        let closed = mix((s.width - width) / 2.0, 16.0, widened);
        (s.x + mix(closed, EDGE, k), s.y + mix((bar - height) / 2.0, 30.0 - v.layout.lift, k))
    };
    match v.figures {
        Some(figures) => {
            let height = mix(11.5, 34.0, k);
            let (x, y) = place(figures.width(height), height);
            c.figures(figures, (hour, minute), x, y, height, fade(ink), fade(accent));
        }
        None => {
            let dot = mix(2.6, 5.4, k);
            let (x, y) = place(27.2 * dot, 7.0 * dot);
            c.dots(hour, minute, x, y, dot, fade(ink));
        }
    }
}

/// A program's icon, or the first letter of its name. `place` is its left, top and side.
#[allow(clippy::too_many_arguments)]
pub fn symbol(
    c: &mut Canvas,
    words: &mut Words,
    v: &View,
    (icon, name): (&str, &str),
    (x, y, size): (f64, f64, f64),
    tinted: bool,
    alpha: f64,
    clip: Clip,
) {
    let found = if icon.is_empty() { Icon::Missing } else { v.icons.get(icon, size, tinted) };
    match found {
        Icon::Ready(picture) => c.picture(picture, x, y, alpha),
        Icon::Coming => {}
        Icon::Missing => {
            c.body(x, y, size, size, size * 0.27, v.theme.field, alpha);
            let letter: String = name.chars().take(1).flat_map(char::to_uppercase).collect();
            let height = size * 0.46;
            let width = words.width(&letter, height, c.scale);
            let top = y + (size - height * 1.45) / 2.0;
            let ink = text_on(v.theme.field);
            c.text(words, &letter, x + (size - width) / 2.0, top, height, ink, alpha, clip);
        }
    }
}

/// Volume or brightness: a symbol, a bar and a number.
#[allow(clippy::too_many_arguments)]
fn level(
    c: &mut Canvas,
    words: &mut Words,
    v: &View,
    (kind, (level, tone)): (Kind, (f64, Tone)),
    bar: Bar,
    s: Shape,
    alpha: f64,
    clip: Clip,
) {
    const THICK: f64 = 6.0;
    let theme = v.theme;
    let silent = tone == Tone::Muted;
    let (x, middle) = (s.x + bar.x, s.y + bar.middle);
    let symbol = s.x + bar.symbol();
    let ink = if silent { theme.dim } else { theme.ink };
    match kind {
        // Silence has only one sign, whatever it comes out of.
        Kind::Volume if v.output == Look::Headphones && !silent => {
            c.headphones(symbol, middle, 16.0, ink, alpha)
        }
        Kind::Volume => c.speaker(symbol, middle, 16.0, (!silent).then_some(level), ink, alpha),
        Kind::Brightness => c.sun(symbol, middle, 16.0, level, ink, alpha),
        Kind::Battery => {} // has no bar, see `battery`
    }
    c.body(x, middle - THICK / 2.0, bar.width, THICK, THICK / 2.0, theme.field, alpha);
    // Never thinner than it is round, so a little is still seen.
    let full = v.motion.level.value.clamp(0.0, 1.0);
    if full > 0.0 {
        let width = (full * bar.width).max(THICK);
        let colour = if silent { blend(theme.dim, theme.background, 0.5) } else { theme.accent };
        c.body(x, middle - THICK / 2.0, width, THICK, THICK / 2.0, colour, alpha);
    }
    let number = format!("{:.0}", level * 100.0);
    let width = words.width(&number, 13.0, c.scale);
    c.text(words, &number, s.x + bar.number() - width, middle - 9.0, 13.0, ink, alpha, clip);
}

/// Width of the battery's symbol.
const SYMBOL: f64 = 24.0;

/// The battery: a symbol and a number, beside the time. On a card and on the panel there is room for words.
#[allow(clippy::too_many_arguments)]
fn battery(
    c: &mut Canvas,
    words: &mut Words,
    v: &View,
    (full, tone): (f64, Tone),
    is_open: bool,
    s: Shape,
    alpha: f64,
    clip: Clip,
) {
    let theme = v.theme;
    let (inside, ink, say) = match tone {
        Tone::Low => (theme.alarm, theme.alarm, "Battery low"),
        Tone::Plugged => (theme.accent, theme.ink, "Plugged in"),
        _ => (theme.ink, theme.ink, "On battery"),
    };
    let number = format!("{:.0}%", full * 100.0);
    let width = words.width(&number, 13.0, c.scale);
    let mut alpha = alpha;
    let (symbol, right, middle) = if v.layout.style == Shown::Stretch && !is_open {
        let right = s.x + s.width - GAP;
        let symbol = right - width - 6.0 - SYMBOL;
        // Not before it is clear of the time.
        alpha *= ((symbol - s.x - v.layout.clock.0 + 8.0) / 12.0).clamp(0.0, 1.0);
        (symbol, right, s.y + v.layout.clock.1 / 2.0)
    } else {
        let Some(bar) = v.layout.bar(s.width, is_open) else { return };
        let symbol = s.x + bar.symbol();
        c.text(words, say, symbol + SYMBOL + 10.0, s.y + bar.middle - 9.0, 13.0, ink, alpha, clip);
        (symbol, s.x + bar.number(), s.y + bar.middle)
    };
    c.battery(symbol, middle, full, tone == Tone::Plugged, ink, inside, theme.background, alpha);
    c.text(words, &number, right - width, middle - 9.0, 13.0, ink, alpha, clip);
}

/// The open panel. `x`, `y` is its top left corner, `right` its right edge at this moment.
struct Panel<'a, 'b> {
    c: &'a mut Canvas<'b>,
    words: &'a mut Words,
    v: &'a View<'a>,
    x: f64,
    y: f64,
    right: f64,
    alpha: f64,
    clip: Clip,
}

impl Panel<'_, '_> {
    fn draw(&mut self) {
        self.header();
        self.timer();
        self.small_player();
        self.highlight();
        if self.v.page == Page::Calendar {
            self.month();
        } else if self.v.grid {
            self.grid();
        } else {
            self.list();
        }
        self.users();
        self.field(); // after the programs, which go under it when a finger moves them
        if self.v.picker.found.is_empty() && !self.v.picker.query.is_empty() {
            let (_, y) = self.v.picker.places.corner(0.0, 0.0);
            self.text("Nothing by that name", EDGE, y + 9.0, 15.0, self.v.theme.dim);
        }
        self.player();
        self.tabs();
    }

    /// Text at a place on the panel.
    fn text(&mut self, text: &str, x: f64, y: f64, size: f64, colour: Rgb) {
        self.c.text(self.words, text, self.x + x, self.y + y, size, colour, self.alpha, self.clip);
    }

    /// Text that ends `from_right` before the right edge.
    fn text_right(&mut self, text: &str, from_right: f64, y: f64, size: f64, colour: Rgb) {
        let x = self.right - from_right - self.words.width(text, size, self.c.scale) - self.x;
        self.text(text, x, y, size, colour);
    }

    /// While the panel grows, only what fits is drawn.
    fn fits(&self, right: f64, bottom: f64) -> bool {
        self.x + right <= self.right && self.y + bottom <= self.clip.bottom
    }

    fn header(&mut self) {
        let (now, theme) = (self.v.now, self.v.theme);
        let (first, second) = (27.0 - self.v.layout.lift, 47.0 - self.v.layout.lift);
        let Some((full, tone)) = self.v.power else {
            self.text_right(now.day, EDGE, first, 15.0, theme.ink);
            return self.text_right(&now.date, EDGE, second, 13.0, theme.dim);
        };
        let (inside, ink) = match tone {
            Tone::Low => (theme.alarm, theme.alarm),
            Tone::Plugged => (theme.accent, theme.ink),
            _ => (theme.ink, theme.ink),
        };
        let number = format!("{:.0}%", full * 100.0);
        self.text_right(&number, EDGE + SYMBOL + 6.0, first, 13.0, ink);
        let (x, middle) = (self.right - EDGE - SYMBOL, self.y + first + 9.0);
        let bolt = tone == Tone::Plugged;
        self.c.battery(x, middle, full, bolt, ink, inside, theme.background, self.alpha);
        self.text_right(&now.short_date(), EDGE, second, 13.0, theme.dim);
    }

    /// The names beside the marks. One program can use several things, and several programs the same.
    fn users(&mut self) {
        let users = self.v.users;
        for (place, user) in users.iter().take(MOST_USERS).enumerate() {
            let (left, middle, width) = self.v.layout.user(place);
            if place >= self.v.marks.len() {
                let at = (self.x + left + 7.0, self.y + middle);
                mark(self.c, self.v.theme, user.kind, at, 14.0, self.alpha);
            }
            let more = users.len() - MOST_USERS.min(users.len());
            let more = if more > 0 && place == MOST_USERS - 1 { format!(" +{more}") } else { String::new() };
            let room = width - 34.0 - self.words.width(&more, 13.0, self.c.scale);
            let name = self.words.shorten(&user.name, 13.0, room, self.c.scale);
            self.text(&format!("{name}{more}"), left + 20.0, middle - 9.0, 13.0, self.v.theme.ink);
        }
    }

    /// How much is left of the timer that is over first, and what it is for.
    fn timer(&mut self) {
        let Some((_, left, held, name)) = self.v.timer else { return };
        if self.v.music.is_some() && self.v.layout.small_player(true).is_some() {
            return; // the song leaves a line for it
        }
        let (from, to, middle) = self.v.layout.header_middle();
        let alpha = self.alpha;
        self.alpha *= 1.0 - self.v.motion.message.value.clamp(0.0, 1.0); // a message has the same place
        let (figures, theme) = (timer::figures(left), self.v.theme);
        self.text(&figures, from, middle - 9.5, 15.0, if held { theme.dim } else { theme.accent });
        // As wide as the longest figures of this length, so the name stands still.
        let steady: String = figures.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect();
        let start = from + self.words.width(&steady, 15.0, self.c.scale) + 9.0;
        let name = if held && name.is_empty() { "paused" } else { name };
        let name = self.words.shorten(name, 13.0, to - start, self.c.scale);
        self.text(&name, start, middle - 8.0, 13.0, theme.dim);
        self.alpha = alpha;
    }

    fn field(&mut self) {
        let (top, height) = FIELD;
        let theme = self.v.theme;
        if self.fits(0.0, top + height) {
            let width = self.right - self.x - 2.0 * GAP;
            self.c.body(
                self.x + GAP,
                self.y + top,
                width,
                height,
                self.inner_corner(),
                theme.field,
                self.alpha,
            );
        }
        if self.v.page == Page::Calendar {
            return self.chosen_day();
        }
        let query = self.v.field;
        if query.is_empty() {
            let room = self.right - self.x - 2.0 * EDGE - 6.0;
            let hint = self.words.shorten(self.v.hint, 16.0, room, self.c.scale);
            self.text(&hint, EDGE + 6.0, top + 12.0, 16.0, theme.dim);
        } else {
            self.text(query, EDGE, top + 12.0, 16.0, theme.ink);
        }
        self.beside_field();
        let caret = EDGE + self.v.motion.caret.value.max(0.0);
        if self.fits(caret + EDGE, top + 34.0) {
            self.c.flat(self.x + caret, self.y + top + 13.0, 2.0, 20.0, theme.accent, self.alpha);
        }
    }

    /// Corners inside the panel follow its own corner, so the gap between them is even all round.
    fn inner_corner(&self) -> f64 {
        (self.v.layout.corner - GAP).max(6.0)
    }

    /// The accent behind the chosen program.
    fn highlight(&mut self) {
        let (motion, places) = (self.v.motion, self.v.picker.places);
        let row = motion.row.value + self.moved();
        let ((x, y), seen) = (places.corner(motion.column.value, row), self.in_sight(row));
        if self.v.picker.found.is_empty() || !self.fits(GAP, y + places.height * seen) {
            return;
        }
        let grow = motion.pop.value.clamp(-3.0, 3.0);
        let (x, width, height) = if self.v.page == Page::Calendar {
            let width = places.width.min(DAY);
            (x + (places.width - width) / 2.0, width, places.height - 2.0)
        } else if self.v.grid {
            // As wide as the names below the icons need, or a square around the icon alone.
            let side =
                if self.v.names { places.width - 6.0 } else { (places.width - 6.0).min(places.height - 6.0) };
            (x + (places.width - side) / 2.0, side, places.height - 6.0)
        } else {
            (x, self.right - self.x - 2.0 * GAP, places.height - 2.0)
        };
        if !self.fits(x + width, 0.0) {
            return;
        }
        let corner = self.inner_corner() + grow;
        let (x, y) = (self.x + x - grow, self.y + y - grow);
        let (width, height) = (width + 2.0 * grow, height + 2.0 * grow);
        self.c.body(x, y, width, height, corner, self.v.theme.accent, self.alpha * seen);
    }

    /// Is the highlight at this place? Halfway, it belongs to the nearest one.
    /// Under the highlight. `row` counts from the top of what is drawn, as in `Picker::around`.
    fn is_chosen(&self, column: usize, row: f64) -> bool {
        let m = self.v.motion;
        (column as f64 - m.column.value).abs() < 0.5 && (row - m.row.value - self.moved()).abs() < 0.5
    }

    /// How many rows the programs still are from where they belong, while a finger moves them.
    fn moved(&self) -> f64 {
        self.v.picker.first_row() as f64 - self.v.motion.scroll.value
    }

    /// Rows fade in and out at both ends. 0 is out of sight.
    fn in_sight(&self, row: f64) -> f64 {
        (row + 1.0).min(self.v.picker.places.rows as f64 - row).clamp(0.0, 1.0)
    }

    fn list(&mut self) {
        let v = self.v;
        let rise = v.motion.rise.value;
        let whole = self.alpha;
        for (n, _, row, app) in v.picker.around(v.motion.scroll.value) {
            let (_, y) = v.picker.places.corner(0.0, row);
            self.alpha = whole * self.in_sight(row);
            if self.alpha <= 0.0 || !self.fits(0.0, y + v.picker.places.height * self.in_sight(row)) {
                continue;
            }
            let chosen = self.is_chosen(0, row);
            let colour = if chosen { v.theme.on_accent } else { v.theme.ink };
            let mut x = EDGE;
            if v.page != Page::Programs {
                if let Some(entry) = v.picker.found.get(n).and_then(|n| v.rows.get(*n)) {
                    self.row(entry, y + rise, chosen);
                }
                continue;
            }
            if v.icons_in_list {
                let size = icon_size(false, false);
                self.entry_icon(app, x - 2.0, y + 7.0 + rise, size, chosen);
                x += size + 10.0;
            }
            let end = self.press(app).or(chosen.then(|| "Enter".into())).unwrap_or_default();
            let taken = if end.is_empty() { 0.0 } else { self.words.width(&end, 12.0, self.c.scale) + 14.0 };
            let room = v.layout.panel.0 - EDGE - x - taken;
            let name = self.words.shorten(&app.name, 15.0, room, self.c.scale);
            self.text(&name, x, y + 9.0 + rise, 15.0, colour);
            if !end.is_empty() {
                self.text_right(&end, EDGE, y + 11.0, 12.0, colour);
            }
        }
        self.alpha = whole;
    }

    /// One row of a page: its sign, its name, and at the end how it is.
    fn row(&mut self, row: &Row, y: f64, chosen: bool) {
        let whole = (self.x, self.right, self.alpha);
        if let (Sign::Message(id, ..), Some((pushed, far))) = (&row.sign, self.v.slide)
            && *id == pushed
        {
            (self.x, self.right) = (self.x + far, self.right + far);
            self.alpha *= (1.0 - far.abs() / 260.0).clamp(0.0, 1.0);
        }
        self.whole_row(row, y, chosen);
        (self.x, self.right, self.alpha) = whole;
    }

    fn whole_row(&mut self, row: &Row, y: f64, chosen: bool) {
        let theme = self.v.theme;
        // Some rows only say something.
        let says = row.sign == Sign::Nothing && row.act == Act::Nothing;
        let ink = match chosen {
            true => theme.on_accent,
            false => {
                if says {
                    theme.dim
                } else {
                    theme.ink
                }
            }
        };
        let sign = match () {
            _ if chosen => theme.on_accent,
            _ if row.bright => theme.accent,
            _ => theme.dim,
        };
        let (left, middle) = (self.x + EDGE, self.y + y + 19.0);
        match &row.sign {
            Sign::Wifi(strength) => {
                // None at all is a radio that is off.
                let waves = (*strength as usize).div_ceil(34);
                self.c.waves(left, middle, 18.0, waves, sign, self.alpha);
            }
            Sign::Bluetooth => self.c.rune(left, middle, 18.0, sign, self.alpha),
            Sign::Output(Look::Speaker) => self.c.speaker(left, middle, 18.0, Some(1.0), sign, self.alpha),
            Sign::Output(Look::Headphones) => self.c.headphones(left, middle, 18.0, sign, self.alpha),
            Sign::Output(Look::Screen) => self.c.screen(left, middle, 18.0, sign, self.alpha),
            Sign::Volume(percent, muted) => {
                let (level, back) =
                    (*percent as f64 / 100.0, if chosen { theme.accent } else { theme.background });
                self.c.speaker(left, middle, 18.0, (!muted).then_some(level), sign, self.alpha);
                let (from, to) = self.v.layout.row_bar();
                if self.fits(to, 0.0) {
                    const THICK: f64 = 6.0;
                    let (x, top) = (self.x + from, middle - THICK / 2.0);
                    self.c.body(x, top, to - from, THICK, THICK / 2.0, blend(back, ink, 0.25), self.alpha);
                    let full = match (muted, chosen) {
                        (true, _) => blend(back, ink, 0.5),
                        (false, true) => ink,
                        (false, false) => theme.accent,
                    };
                    let width = (level.min(1.0) * (to - from)).max(THICK);
                    if *percent > 0 {
                        self.c.body(x, top, width, THICK, THICK / 2.0, full, self.alpha);
                    }
                }
            }
            Sign::Cable => self.c.plug(left, middle, 18.0, sign, self.alpha),
            Sign::Bell(rings) => self.c.bell(left + 9.0, middle, 17.0, !rings, sign, self.alpha),
            Sign::Message(id, icon, program) => match self.v.pictures.get(id) {
                Some(picture) => self.c.picture(picture, left - 2.0, middle - 12.0, self.alpha),
                None => self.icon(icon, program, EDGE - 2.0, y + 7.0, icon_size(false, false), chosen),
            },
            Sign::Nothing => {}
        }
        let width = self.words.width(&row.detail, 13.0, self.c.scale);
        let detail = if chosen { theme.on_accent } else { theme.dim };
        self.text_right(&row.detail, EDGE, y + 10.0, 13.0, detail);
        let x = if row.sign == Sign::Nothing { EDGE } else { EDGE + 30.0 };
        let room = self.v.layout.panel.0 - x - EDGE - width - 16.0;
        let name = card::shorten(self.words, &row.name, 15.0, room, self.c.scale);
        self.text(&name, x, y + 9.0, 15.0, ink);
        let from = self.words.width(&name, 15.0, self.c.scale) + 10.0;
        if !row.more.is_empty() && room - from > 40.0 {
            let more = card::shorten(self.words, &row.more, 13.0, room - from, self.c.scale);
            self.text(&more, x + from, y + 11.0, 13.0, detail);
        }
    }

    /// In the field: which day is chosen, and the arrows for another month. Nothing is typed here.
    fn chosen_day(&mut self) {
        let (layout, theme) = (self.v.layout, self.v.theme);
        let [back, on] = layout.month_arrows();
        let says = self.words.shorten(self.v.hint, 15.0, back - 16.0 - EDGE, self.c.scale);
        self.text(&says, EDGE, FIELD.0 + 13.0, 15.0, theme.ink);
        let middle = self.y + FIELD.0 + FIELD.1 / 2.0;
        for (x, way) in [(back, -1.0), (on, 1.0)] {
            if self.fits(x + 16.0, FIELD.0 + FIELD.1) {
                self.c.arrow(self.x + x, middle, 5.0 * way, theme.dim, self.alpha);
            }
        }
    }

    /// The calendar: the names of the days, and six weeks.
    fn month(&mut self) {
        let (v, theme) = (self.v, self.v.theme);
        let places = v.picker.places;
        let centred = |panel: &mut Self, text: &str, column: f64, y: f64, size: f64, colour: Rgb| {
            let middle = places.corner(column, 0.0).0 + places.width / 2.0;
            let left = middle - panel.words.width(text, size, panel.c.scale) / 2.0;
            panel.text(text, left, y, size, colour);
        };
        for (n, name) in calendar::week_names(v.week).iter().enumerate() {
            centred(self, name, n as f64, places.top - 19.0, 12.0, theme.dim);
        }
        for (n, row) in v.rows.iter().enumerate() {
            let (column, line) = (n % places.columns, (n / places.columns) as f64);
            let (x, y) = places.corner(column as f64, line);
            if !self.fits(x + places.width, y + places.height) {
                continue;
            }
            let chosen = self.is_chosen(column, line);
            let is_today = row.act == Act::Day(v.today);
            if is_today && !chosen {
                // A ring, so it is still seen when another day is chosen.
                let (width, height) = (places.width.min(DAY), places.height - 2.0);
                let (left, top) = (self.x + x + (places.width - width) / 2.0, self.y + y);
                let corner = self.inner_corner();
                self.c.body(left, top, width, height, corner, theme.accent, self.alpha);
                let (w, h) = (width - 3.0, height - 3.0);
                self.c.body(left + 1.5, top + 1.5, w, h, corner - 1.5, theme.background, self.alpha);
            }
            let ink = match (chosen, row.bright) {
                (true, _) => theme.on_accent,
                (false, true) => theme.ink,
                (false, false) => blend(theme.background, theme.dim, 0.7),
            };
            centred(self, &row.name, column as f64, y + places.height / 2.0 - 11.0, 15.0, ink);
        }
    }

    fn grid(&mut self) {
        let v = self.v;
        let places = v.picker.places;
        let size = icon_size(true, v.names);
        let whole = self.alpha;
        for (_, column, row, app) in v.picker.around(v.motion.scroll.value) {
            let (x, y) = places.corner(column as f64, row);
            self.alpha = whole * self.in_sight(row);
            if self.alpha <= 0.0 || !self.fits(x + places.width, y + places.height * self.in_sight(row)) {
                continue;
            }
            let chosen = self.is_chosen(column, row);
            let y = y + v.motion.rise.value;
            let top = if v.names { 8.0 } else { (places.height - 6.0 - size) / 2.0 };
            self.entry_icon(app, x + (places.width - size) / 2.0, y + top, size, chosen);
            if v.names {
                let colour = if chosen { v.theme.on_accent } else { v.theme.ink };
                // There is no room for more under an icon.
                let name = if self.press(app).is_some() { "Again?" } else { &app.name };
                let name = self.words.shorten(name, 12.0, places.width - 16.0, self.c.scale);
                let width = self.words.width(&name, 12.0, self.c.scale);
                self.text(&name, x + (places.width - width) / 2.0, y + 52.0, 12.0, colour);
            }
        }
        self.alpha = whole;
    }

    /// What a row says at its end after the first press, or while it is being done.
    fn press(&self, app: &App) -> Option<String> {
        let (_, busy) = self.v.pressed.filter(|p| app.action == Some(p.0))?;
        Some(if busy { "One moment".into() } else { format!("Again to {}", app.name.to_lowercase()) })
    }

    /// A program's icon, or the sign of something the computer does itself.
    fn entry_icon(&mut self, app: &App, x: f64, y: f64, size: f64, chosen: bool) {
        if app.timer.is_some() {
            let ink = if chosen { self.v.theme.on_accent } else { self.v.theme.ink };
            return self.c.sandglass(
                self.x + x + size / 2.0,
                self.y + y + size / 2.0,
                size * 0.72,
                ink,
                self.alpha,
            );
        }
        let Some(action) = app.action else {
            return self.icon(app.icon.as_str(), &app.name, x, y, size, chosen);
        };
        let ink = if chosen { self.v.theme.on_accent } else { self.v.theme.ink };
        let sign = size * 0.72; // as heavy as the icons beside it
        let (left, middle) = (self.x + x + (size - sign) / 2.0, self.y + y + size / 2.0);
        match action {
            Action::Lock => self.c.lock(left, middle, sign, ink, self.alpha),
            Action::Sleep | Action::Hibernate => self.c.moon(left, middle, sign, ink, self.alpha),
            Action::LogOut => self.c.door(left, middle, sign, ink, self.alpha),
            Action::Restart => self.c.turn(left, middle, sign, ink, self.alpha),
            Action::ShutDown => self.c.power(left, middle, sign, ink, self.alpha),
        }
    }

    /// A program's icon. Tinted ones show their own colours while chosen: on the accent, a tint of the
    /// same accent would disappear.
    fn icon(&mut self, icon: &str, name: &str, x: f64, y: f64, size: f64, chosen: bool) {
        let place = (self.x + x, self.y + y, size);
        let tinted = self.v.tinted && !chosen;
        symbol(self.c, self.words, self.v, (icon, name), place, tinted, self.alpha, self.clip);
    }

    /// Beside the clock on every other page: the song, by whom, and a button. Its cover comes from `music`.
    fn small_player(&mut self) {
        let (Some(place), Some(song)) = (self.v.layout.small_player(self.v.timer.is_some()), &self.v.music)
        else {
            return;
        };
        let (theme, alpha, player) = (self.v.theme, self.alpha, song.player);
        self.alpha *= 1.0 - self.v.motion.message.value.clamp(0.0, 1.0); // a message has the same place
        // The words come when the cover is nearly there.
        self.alpha *= (1.0 - 2.5 * self.v.motion.player.value).clamp(0.0, 1.0);
        if let Some((from, to)) = place.words {
            // A timer needs a line more than the artist does.
            let (lower, colour) = match self.v.timer {
                Some((_, left, held, name)) => {
                    let name = if name.is_empty() { "timer" } else { name };
                    (format!("{} {name}", timer::figures(left)), if held { theme.dim } else { theme.accent })
                }
                None => (player.artist.clone(), theme.dim),
            };
            let title = self.words.shorten(&player.title, 13.0, to - from, self.c.scale);
            let ink = if song.pointed { theme.accent } else { theme.ink };
            if lower.is_empty() {
                self.text(&title, from, place.middle - 8.5, 13.0, ink);
            } else {
                let lower = self.words.shorten(&lower, 12.0, to - from, self.c.scale);
                self.text(&title, from, place.middle - 17.0, 13.0, ink);
                self.text(&lower, from, place.middle + 1.0, 12.0, colour);
            }
        }
        if self.fits(place.button + 10.0, 0.0) {
            self.toggle((place.button, place.middle), 0.9);
        }
        self.alpha = alpha;
    }

    /// The button that pauses and plays, around its middle. It gives way when it is pressed.
    fn toggle(&mut self, (x, y): (f64, f64), size: f64) {
        let Some(song) = &self.v.music else { return };
        let given = if song.pressed == Some(Touch::Toggle) { self.v.motion.press.value } else { 0.0 };
        let (x, y, size) = (self.x + x, self.y + y, size * (1.0 + given).clamp(0.6, 1.3));
        let (ink, alpha) = (self.v.theme.ink, self.alpha);
        if !song.player.playing {
            return self.c.corners(x, y, size, &[(-5.0, -8.5), (9.0, 0.0), (-5.0, 8.5)], ink, alpha);
        }
        for side in [-6.0, 1.5] {
            let (w, h) = (4.5 * size, 16.0 * size);
            self.c.body(x + side * size, y - h / 2.0, w, h, 1.4, ink, alpha);
        }
    }

    /// The song, how far it is, and three buttons. Its cover comes from the clock, see `music`.
    fn player(&mut self) {
        let Some(place) = self.v.layout.player else { return };
        let theme = self.v.theme;
        let top = place.top;
        if !self.fits(0.0, top + PLAYER_HEIGHT) {
            return;
        }
        let width = self.right - self.x - 2.0 * GAP;
        let (corner, alpha) = (self.inner_corner(), self.alpha);
        self.c.body(self.x + GAP, self.y + top, width, PLAYER_HEIGHT, corner, theme.field, alpha);
        let (left, right) = place.text;
        let Some(song) = &self.v.music else {
            let (x, y) = place.cover();
            let middle = (self.x + x + COVER[1] / 2.0, self.y + y + COVER[1] / 2.0);
            self.c.note(middle.0, middle.1, COVER[1] * 0.4, theme.dim, alpha);
            return self.text("Nothing plays", left, top + 28.0, 15.0, theme.dim);
        };
        let player = song.player;
        let program = if player.program.name.is_empty() { &player.name } else { &player.program.name };
        let go = format!("Go to {program}");
        let (lower, colour) = match song.pointed {
            true => (&go, theme.accent),
            false if player.artist.is_empty() => (program, theme.dim),
            false => (&player.artist, theme.dim),
        };
        let title = self.words.shorten(&player.title, 15.0, right - left, self.c.scale);
        let lower = self.words.shorten(lower, 13.0, right - left, self.c.scale);
        self.text(&title, left, top + 8.0, 15.0, theme.ink);
        self.text(&lower, left, top + 28.0, 13.0, colour);

        let middle = place.bar();
        match (place.song, song.progress, player.length) {
            (Some((from, to)), Some((part, seconds)), Some(length)) => {
                const THICK: f64 = 4.0;
                self.text(&minutes(seconds), left, middle - 8.5, 12.0, theme.dim);
                let whole = minutes(length);
                let start = right - self.words.width(&whole, 12.0, self.c.scale);
                self.text(&whole, start, middle - 8.5, 12.0, theme.dim);
                let (x, y) = (self.x + from, self.y + middle - THICK / 2.0);
                let back = blend(theme.field, theme.ink, 0.18);
                self.c.body(x, y, to - from, THICK, THICK / 2.0, back, alpha);
                let full = (part * (to - from)).max(THICK);
                self.c.body(x, y, full, THICK, THICK / 2.0, theme.accent, alpha);
            }
            // A live stream, or a player that does not say how long it is: only the time gone by.
            (Some(_), _, None) => {
                let gone = minutes(player.position(std::time::Instant::now()));
                self.text(&gone, left, middle - 8.5, 12.0, theme.dim);
            }
            _ => {}
        }

        let y = self.y + top + PLAYER_HEIGHT / 2.0;
        for (touch, x) in place.buttons() {
            let able = match touch {
                Touch::Previous => player.can_previous,
                Touch::Next => player.can_next,
                _ => true,
            };
            let ink = if able { theme.ink } else { blend(theme.field, theme.dim, 0.5) };
            let given = if song.pressed == Some(touch) { self.v.motion.press.value } else { 0.0 };
            let (x, size) = (self.x + x, (1.0 + given).clamp(0.6, 1.3));
            if !self.fits(x - self.x + 12.0, 0.0) {
                continue;
            }
            match touch {
                Touch::Toggle => self.toggle((x - self.x, y - self.y), 1.0),
                _ => {
                    let way = if touch == Touch::Next { size } else { -size };
                    let mirrored = |all: [(f64, f64); 3]| all.map(|(dx, dy)| (dx * way, dy * size));
                    self.c.corners(x, y, 1.0, &mirrored([(-7.0, -5.5), (0.0, 0.0), (-7.0, 5.5)]), ink, alpha);
                    self.c.corners(x, y, 1.0, &mirrored([(0.0, -5.5), (7.0, 0.0), (0.0, 5.5)]), ink, alpha);
                }
            }
        }
    }

    /// At the right end of the field: what a second Enter does, the name of an icon that shows none, or the
    /// words that clear the messages.
    fn beside_field(&mut self) {
        let v = self.v;
        let app = v.picker.chosen_app().filter(|_| v.grid && !v.names);
        let again = app.and_then(|app| self.press(app));
        let (text, colour) = match app {
            _ if v.clears => ("Clear all".to_string(), v.theme.dim),
            Some(app) => (again.unwrap_or(app.name.clone()), v.theme.ink),
            None => return,
        };
        let typed = self.words.width(v.field, 16.0, self.c.scale);
        let room = v.layout.panel.0 - 2.0 * EDGE - typed.max(70.0) - 24.0;
        if room > 40.0 {
            let text = self.words.shorten(&text, 13.0, room, self.c.scale);
            self.text_right(&text, EDGE, FIELD.0 + 14.0, 13.0, colour);
        }
    }

    /// One sign and one name for each page. They hang on the panel's lower edge and come down with it.
    fn tabs(&mut self) {
        let v = self.v;
        let up = v.layout.panel.1 - (self.clip.bottom + 2.0 - self.y);
        let whole = self.alpha;
        // Not over the programs, which they pass while the panel grows.
        self.alpha *= ((v.motion.open.value - 0.75) / 0.25).clamp(0.0, 1.0);
        if self.alpha > 0.0 && v.tabs.len() > 1 {
            let count = v.tabs.len();
            if v.tabs.contains(&v.page) {
                let (x, y, width, height) = v.layout.tab(v.motion.tab.value, count);
                let corner = self.inner_corner();
                self.c.body(self.x + x, self.y + y - up, width, height, corner, v.theme.field, self.alpha);
            }
            // All names or none: a row with gaps looks broken.
            let (_, _, width, _) = v.layout.tab(0.0, count);
            let widest = |words: &mut Words, scale| {
                v.tabs.iter().map(|p| words.width(p.names().1, NAME, scale)).fold(0.0, f64::max)
            };
            let names = v.trouble.is_none() && widest(self.words, self.c.scale) <= width - 4.0;
            for (n, page) in v.tabs.iter().enumerate() {
                let (x, y, width, height) = v.layout.tab(n as f64, count);
                let (middle, y) = (x + width / 2.0, y - up);
                let open = *page == v.page;
                let ink = if open { v.theme.accent } else { v.theme.dim };
                let row = if names || v.trouble.is_some() { 15.0 } else { height / 2.0 };
                self.tab_sign(*page, self.x + middle, self.y + y + row, ink);
                if names {
                    let name = page.names().1;
                    let left = middle - self.words.width(name, NAME, self.c.scale) / 2.0;
                    let ink = if open { v.theme.ink } else { v.theme.dim };
                    self.text(name, left, y + 25.0, NAME, ink);
                }
            }
        }
        if let Some(trouble) = v.trouble {
            let (_, y, _, height) = v.layout.tab(0.0, 1);
            let y = y - up + if v.tabs.len() > 1 { 26.0 } else { height / 2.0 - 8.0 };
            let trouble = self.words.shorten(trouble, 12.0, v.layout.panel.0 - 2.0 * EDGE, self.c.scale);
            self.text(&trouble, EDGE, y, 12.0, v.theme.alarm);
        }
        self.alpha = whole;
    }

    /// The sign of a page around this place of the screen.
    fn tab_sign(&mut self, page: Page, x: f64, middle: f64, ink: Rgb) {
        const SIZE: f64 = 17.0;
        let (left, alpha) = (x - SIZE / 2.0, self.alpha);
        match page {
            Page::Programs => self.c.squares(x, middle, SIZE, ink, alpha),
            Page::Sound => self.c.speaker(left, middle, SIZE, Some(1.0), ink, alpha),
            Page::Network => self.c.waves(left, middle, SIZE, 3, ink, alpha),
            Page::Bluetooth => self.c.rune(left, middle, SIZE, ink, alpha),
            Page::Messages => {
                let bell = self.v.bell;
                self.c.bell(x, middle, SIZE - 1.0, bell.is_some_and(|b| b.quiet), ink, alpha);
                if bell.is_some_and(|b| b.new) {
                    let behind =
                        if self.v.page == page { self.v.theme.field } else { self.v.theme.background };
                    self.c.dot(x + 6.0, middle - 6.0, 4.5, behind, alpha);
                    self.c.dot(x + 6.0, middle - 6.0, 3.0, self.v.theme.accent, alpha);
                }
            }
            Page::Calendar => self.c.leaf(x, middle, SIZE, ink, alpha),
            Page::Settings => self.c.sliders(x, middle, SIZE, ink, alpha),
        }
    }
}

/// Width of the light behind a day.
const DAY: f64 = 46.0;
/// Size of the names on the tabs.
const NAME: f64 = 12.0;
