//! Draws the island: the clock, the panel it grows into, and what is on it.
//!
//! Nothing in here changes anything; it only looks at the state in [`View`]. To change how the island
//! looks, this is the file. Sizes come from `layout.rs`, colours from `theme.rs`.

use crate::clock::Now;
use crate::config::{Place, Shown};
use crate::icons::{Icon, Icons};
use crate::layout::{Bar, EDGE, FIELD, GAP, Layout, Switch};
use crate::message::{Kind, Tone};
use crate::motion::Motion;
use crate::paint::{Canvas, Clip, mix};
use crate::picker::Picker;
use crate::text::{Figures, Words};
use crate::theme::{Rgb, Theme, blend, text_on};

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
    pub tinted: bool,
    pub place: Place,
    /// Settings of the same names.
    pub names: bool,
    pub icons_in_list: bool,
    /// Shown in the footer.
    pub trouble: Option<&'a str>,
    /// What is shown for a moment: how full it is, and how it should look.
    pub message: Option<(Kind, (f64, Tone))>,
}

/// The island's outline at this moment, on its sheet.
#[derive(Clone, Copy)]
pub struct Shape {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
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
    let corner = mix(v.layout.clock.1 / 2.0, v.layout.corner, k);
    c.body(s.x, s.y, s.width, s.height, corner, v.theme.line, 1.0);
    c.body(s.x + 1.0, s.y + 1.0, s.width - 2.0, s.height - 2.0, corner - 1.0, v.theme.background, 1.0);

    // How far the clock has widened under the pointer, 0 to 1.
    let message = v.motion.message.value.clamp(0.0, 1.0);
    let beside = v.motion.beside.value.clamp(0.0, 1.0);
    let stretch = (v.layout.message_width(v.motion.beside.value) - v.motion.width.value)
        * v.motion.message.value.max(0.0)
        * (1.0 - k);
    let widened =
        ((s.width - stretch - v.layout.clock.0) / (v.layout.hovered - v.layout.clock.0)).clamp(0.0, 1.0);
    // A bar in the clock's place: the time makes room for it. On the panel both fit.
    // The battery goes beside the time, where the date is under the pointer.
    let (faded, aside) = match v.layout.style {
        Shown::Stretch => {
            let taken = (message * 2.5).min(1.0) * (1.0 - k * 5.0).clamp(0.0, 1.0);
            (taken * (1.0 - beside), taken * beside)
        }
        Shown::Card => (0.0, 0.0),
    };
    if faded < 1.0 {
        clock(c, v, s, k, widened.max(aside), faded);
    }

    let Some(words) = words else { return };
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
            if alpha <= 0.0 {
                continue;
            }
            if is_battery {
                battery(c, words, v, message_now.1, is_open, s, alpha, clip);
            } else if let Some(bar) = v.layout.bar(s.width, is_open) {
                level(c, words, v, message_now, bar, s, alpha, clip);
            }
        }
    }

    // What is on the panel appears once there is room for it.
    let alpha = ((open - 0.3) / 0.5).clamp(0.0, 1.0);
    if alpha > 0.0 {
        Panel { c, words, v, x: s.x, y: s.y, right: s.x + s.width, alpha, clip }.draw();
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
        (s.x + mix(closed, EDGE, k), s.y + mix((bar - height) / 2.0, 30.0, k))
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
    const SYMBOL: f64 = 24.0;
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
        self.field();
        self.highlight();
        if self.v.grid {
            self.grid();
        } else {
            self.list();
        }
        if self.v.picker.found.is_empty() && !self.v.picker.query.is_empty() {
            let (_, y) = self.v.picker.places.corner(0.0, 0.0);
            self.text("Nothing by that name", EDGE, y + 9.0, 15.0, self.v.theme.dim);
        }
        self.footer();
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
        self.text_right(now.day, EDGE, 27.0, 15.0, theme.ink);
        self.text_right(&now.date, EDGE, 47.0, 13.0, theme.dim);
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
        let query = &self.v.picker.query;
        if query.is_empty() {
            self.text("Search", EDGE + 6.0, top + 12.0, 16.0, theme.dim);
        } else {
            self.text(query, EDGE, top + 12.0, 16.0, theme.ink);
        }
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
        let (x, y) = places.corner(motion.column.value, motion.row.value);
        if self.v.picker.found.is_empty() || !self.fits(GAP, y + places.height) {
            return;
        }
        let grow = motion.pop.value.clamp(-3.0, 3.0);
        let (x, width, height) = if self.v.grid {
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
        self.c.body(x, y, width, height, corner, self.v.theme.accent, self.alpha);
    }

    /// Is the highlight at this place? Halfway, it belongs to the nearest one.
    fn is_chosen(&self, column: usize, row: usize) -> bool {
        let m = self.v.motion;
        (column as f64 - m.column.value).abs() < 0.5 && (row as f64 - m.row.value).abs() < 0.5
    }

    fn list(&mut self) {
        let v = self.v;
        let rise = v.motion.rise.value;
        for (_, row, app) in v.picker.shown() {
            let (_, y) = v.picker.places.corner(0.0, row as f64);
            if !self.fits(0.0, y + v.picker.places.height) {
                break;
            }
            let chosen = self.is_chosen(0, row);
            let colour = if chosen { v.theme.on_accent } else { v.theme.ink };
            let mut x = EDGE;
            if v.icons_in_list {
                let size = icon_size(false, false);
                self.icon(app.icon.as_str(), &app.name, x - 2.0, y + 7.0 + rise, size, chosen);
                x += size + 10.0;
            }
            let room = v.layout.panel.0 - EDGE - x - if chosen { 48.0 } else { 0.0 };
            let name = self.words.shorten(&app.name, 15.0, room, self.c.scale);
            self.text(&name, x, y + 9.0 + rise, 15.0, colour);
            if chosen {
                self.text_right("Enter", EDGE, y + 11.0, 12.0, colour);
            }
        }
    }

    fn grid(&mut self) {
        let v = self.v;
        let places = v.picker.places;
        let size = icon_size(true, v.names);
        for (column, row, app) in v.picker.shown() {
            let (x, y) = places.corner(column as f64, row as f64);
            if !self.fits(x + places.width, y + places.height) {
                continue;
            }
            let chosen = self.is_chosen(column, row);
            let y = y + v.motion.rise.value;
            let top = if v.names { 8.0 } else { (places.height - 6.0 - size) / 2.0 };
            self.icon(app.icon.as_str(), &app.name, x + (places.width - size) / 2.0, y + top, size, chosen);
            if v.names {
                let colour = if chosen { v.theme.on_accent } else { v.theme.ink };
                let name = self.words.shorten(&app.name, 12.0, places.width - 16.0, self.c.scale);
                let width = self.words.width(&name, 12.0, self.c.scale);
                self.text(&name, x + (places.width - width) / 2.0, y + 52.0, 12.0, colour);
            }
        }
    }

    /// A program's icon. Tinted ones show their own colours while chosen: on the accent, a tint of the
    /// same accent would disappear.
    fn icon(&mut self, icon: &str, name: &str, x: f64, y: f64, size: f64, chosen: bool) {
        let (sx, sy) = (self.x + x, self.y + y);
        match self.v.icons.get(icon, size, self.v.tinted && !chosen) {
            Icon::Ready(picture) => self.c.picture(picture, sx, sy, self.alpha),
            Icon::Coming => {}
            Icon::Missing => {
                let theme = self.v.theme;
                self.c.body(sx, sy, size, size, size * 0.27, theme.field, self.alpha);
                let letter: String = name.chars().take(1).flat_map(char::to_uppercase).collect();
                let height = size * 0.46;
                let width = self.words.width(&letter, height, self.c.scale);
                let top = y + (size - height * 1.45) / 2.0;
                self.text(&letter, x + (size - width) / 2.0, top, height, text_on(theme.field));
            }
        }
    }

    fn footer(&mut self) {
        let v = self.v;
        let y = v.layout.footer();
        let from_right = |s: Switch| v.layout.panel.0 - v.layout.switch_end(s);
        self.text_right(
            if v.grid { "List" } else { "Icons" },
            from_right(Switch::View),
            y,
            12.0,
            v.theme.dim,
        );
        if v.grid || v.icons_in_list {
            // Brighter while the tint is on.
            let colour = if v.tinted { v.theme.ink } else { v.theme.dim };
            self.text_right("Tint", from_right(Switch::Tint), y, 12.0, colour);
        }
        // A message about trouble needs the room more.
        let mut last = Switch::Tint;
        if v.trouble.is_none() {
            last = Switch::Place;
            self.text_right(v.place.names().1, from_right(last), y, 12.0, v.theme.dim);
        }
        let room = v.layout.footer_room(last);
        if room < 40.0 {
            return; // a very narrow panel
        }
        let (text, colour) = match (v.trouble, v.picker.chosen_app()) {
            (Some(trouble), _) => (trouble, v.theme.alarm),
            // Without names under the icons, the chosen one's name is here.
            (None, Some(app)) if v.grid && !v.names => (app.name.as_str(), v.theme.ink),
            _ => ("Esc to go back", v.theme.dim),
        };
        let text = self.words.shorten(text, 12.0, room, self.c.scale);
        self.text(&text, EDGE, y, 12.0, colour);
    }
}
