//! Where everything is on the open panel, in points from its top left corner.
//!
//! ```text
//!   22:58                      82% battery   header
//!                        Wed 23 December
//!   [ Search                            ]    FIELD
//!   program   program   program   program    places: a list or a grid
//!   Apps   Sound   Wi-Fi   Bluetooth         tabs: one thing per page
//! ```
//!
//! On the page Sound the player is above the places. On all others a small one is in the header, between
//! the time and the date.

use crate::config::{Config, Shown};

/// Space between the panel's edge and what is inside it.
pub const GAP: f64 = 16.0;
/// Text starts and ends this far from the panel's edge.
pub const EDGE: f64 = 28.0;
/// Top and height of the search field.
pub const FIELD: (f64, f64) = (88.0, 46.0);
/// Where the programs begin.
const PLACES_TOP: f64 = 146.0;
/// Height of the tabs with the space around them, and of the tabs alone.
const FOOTER: f64 = 62.0;
const TABS: f64 = 46.0;
/// Between the tabs and the panel's lower edge.
const BELOW_TABS: f64 = 9.0;
/// Height of the names of the days, above the calendar.
const WEEK_NAMES: f64 = 24.0;
/// Room for a word at the right end of the search field.
const BESIDE_FIELD: f64 = 70.0;
/// How much wider the clock gets under the pointer, to show the date.
const DATE_WIDTH: f64 = 100.0;
/// Room around the panel for bounces.
const ROOM: (f64, f64) = (104.0, 80.0);
/// Size of the closed island while it shows a message: stretched, and as a card below the clock.
const STRETCHED: f64 = 280.0;
const CARD: (f64, f64) = (240.0, 44.0);
/// How much wider the clock gets for the battery beside the time.
const BATTERY: f64 = 92.0;
/// Room beside a bar for its symbol and its number.
const SYMBOL: f64 = 28.0;
const NUMBER: f64 = 40.0;
/// Where the message goes on the open panel: between the time and the date.
const BESIDE_TIME: f64 = 180.0;
const BESIDE_DATE: f64 = 120.0;
/// A bar shorter than this is of no use.
const SHORTEST: f64 = 60.0;

/// Room for one mark at the right end of the closed island, and what the first one needs more.
const MARK: f64 = 17.0;
const FIRST_MARK: f64 = 5.0;
/// Middle of the row under the time that says who listens and who watches.
const USERS: f64 = 72.0;
/// The time and the date go up this far to make room for that row.
const LIFT: f64 = 10.0;
/// More than this many do not fit beside each other.
pub const MOST_USERS: usize = 3;

/// Sides of the cover: beside the clock, and on the panel.
pub const COVER: [f64; 2] = [20.0, 56.0];
/// How much wider the closed island gets on each side for the cover and for the bars.
pub const MUSIC: f64 = 26.0;
/// How much room the player takes from the places, and the player's own height.
const PLAYER: f64 = 80.0;
pub const PLAYER_HEIGHT: f64 = 74.0;
/// Between the player's edge and its cover, all round.
const COVER_GAP: f64 = 10.0;
/// Width of one of the player's three buttons.
const BUTTON: f64 = 38.0;
/// Room for the minutes at both ends of the song's bar.
const MINUTES: f64 = 42.0;

/// The small player: its cover, its button, and the shortest words worth showing.
pub const SMALL_COVER: f64 = 32.0;
const SMALL_BUTTON: f64 = 36.0;
const SMALL_WORDS: f64 = 48.0;

/// Where the player is on the panel, in points from the panel's top left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Player {
    pub top: f64,
    /// The song's name begins and ends here. So do the minutes on both sides of the bar.
    pub text: (f64, f64),
    /// The song's bar begins and ends here. None: no room.
    pub song: Option<(f64, f64)>,
    /// Middle of the button "previous". The others are `BUTTON` further each.
    first: f64,
}

/// What can be touched on the player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Touch {
    Previous,
    Toggle,
    Next,
    /// The song's bar, at this part of it.
    Song(f64),
    /// The cover and the song's name: to the program that plays it.
    Program,
    /// The same on the small player: to the big one.
    Player,
}

/// Where the small player is, between the time and the date.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Small {
    /// Left edge and top.
    pub cover: (f64, f64),
    pub middle: f64,
    /// The words begin and end here. None: no room.
    pub words: Option<(f64, f64)>,
    /// Middle of the button.
    pub button: f64,
}

impl Small {
    pub fn touch(self, (x, y): (f64, f64)) -> Option<Touch> {
        let on_button = (x - self.button).abs() <= SMALL_BUTTON / 2.0;
        let on_rest = (self.cover.0 - 4.0..self.button).contains(&x);
        match (y - self.middle).abs() <= 20.0 {
            true if on_button => Some(Touch::Toggle),
            true if on_rest => Some(Touch::Player),
            _ => None,
        }
    }

    pub fn is_words(self, (x, y): (f64, f64)) -> bool {
        self.words.is_some_and(|(from, to)| (from - 4.0..to).contains(&x)) && (y - self.middle).abs() <= 20.0
    }
}

impl Player {
    /// Middle of the song's bar.
    pub fn bar(self) -> f64 {
        self.top + 58.0
    }
    /// Left edge and top of the cover.
    pub fn cover(self) -> (f64, f64) {
        (GAP + COVER_GAP, self.top + COVER_GAP)
    }
    /// Middle of each button, with what it does.
    pub fn buttons(self) -> [(Touch, f64); 3] {
        [
            (Touch::Previous, self.first),
            (Touch::Toggle, self.first + BUTTON),
            (Touch::Next, self.first + 2.0 * BUTTON),
        ]
    }
}

/// The bar of a message, in points from the island's top left corner. `middle` is its height's middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub x: f64,
    pub middle: f64,
    pub width: f64,
}

impl Bar {
    /// Left edge of the symbol.
    pub fn symbol(self) -> f64 {
        self.x - SYMBOL
    }
    /// Right edge of the number.
    pub fn number(self) -> f64 {
        self.x + self.width + NUMBER
    }
}

/// What is under the pointer while a message shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    Symbol,
    /// On the bar, at this level.
    Bar(f64),
    /// Beside them. A press here does nothing.
    Beside,
}

/// Places for programs: `columns` beside and `rows` below each other. A list has one column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Places {
    /// Where the first row begins.
    pub top: f64,
    pub columns: usize,
    pub rows: usize,
    pub width: f64,
    pub height: f64,
    /// Finger travel worth one row.
    pub scroll: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// The closed island.
    pub clock: (f64, f64),
    /// Its width under the pointer.
    pub hovered: f64,
    pub top: f64,
    pub panel: (f64, f64),
    pub corner: f64,
    /// The piece of screen it is drawn on: the panel and some room to bounce.
    pub sheet: (f64, f64),
    /// The closed island while it shows a message.
    pub message: (f64, f64),
    /// Its width when the message is beside the time.
    beside: f64,
    pub style: Shown,
    /// Only on the page Sound, where it always has its place: music that begins moves nothing.
    pub player: Option<Player>,
    /// The small one is wanted, on the pages without the big one.
    pub small: bool,
    /// How far the time and what is beside it have gone up on the panel.
    pub lift: f64,
    list: Places,
    grid: Places,
}

impl Layout {
    pub fn new(config: &Config) -> Layout {
        let (width, height) = (config.panel.width, config.panel.height);
        let (inside, tall) = (width - 2.0 * GAP, height - PLACES_TOP - FOOTER);
        let places = |columns: usize, height: f64, scroll: f64| Places {
            top: PLACES_TOP,
            columns,
            rows: (tall / height).floor().max(1.0) as usize,
            width: inside / columns as f64,
            height,
            scroll,
        };
        let clock = (config.clock.width, config.clock.height);
        Layout {
            clock,
            hovered: clock.0 + DATE_WIDTH,
            top: config.clock.top,
            panel: (width, height),
            corner: config.panel.corner,
            sheet: (width + ROOM.0, height + ROOM.1),
            player: None,
            small: false,
            lift: 0.0,
            message: match config.messages.style {
                Shown::Stretch => (STRETCHED.max(clock.0), clock.1),
                Shown::Card => (CARD.0.max(clock.0), clock.1 + CARD.1),
            },
            beside: match config.messages.style {
                Shown::Stretch => clock.0 + BATTERY,
                Shown::Card => CARD.0.max(clock.0),
            },
            style: config.messages.style,
            list: places(1, 40.0, 20.0),
            grid: places(config.apps.columns, 80.0, 40.0),
        }
    }

    /// Put the player above the places, or take it away. The panel itself never changes. A very low
    /// panel has only room for the list.
    pub fn show_player(&mut self, yes: bool) {
        let room = self.panel.1 - PLACES_TOP - FOOTER - PLAYER;
        self.player = (yes && room >= self.list.height).then(|| self.big_player());
    }

    /// Where the big player goes, whether it shows or not.
    pub fn big_player(&self) -> Player {
        let left = GAP + 2.0 * COVER_GAP + COVER[1];
        let right = self.panel.0 - GAP - 8.0 - 3.0 * BUTTON;
        let song = (left + MINUTES, right - MINUTES);
        Player {
            top: PLACES_TOP,
            text: (left, right - 6.0),
            song: (song.1 - song.0 >= SHORTEST).then_some((song.0, song.1 - 6.0)),
            first: right + BUTTON / 2.0,
        }
    }

    /// Left edge, top and side of the cover: at the small player, 0, at the big one, 1, or on its way.
    pub fn cover(&self, big: f64, timer: bool) -> Option<((f64, f64), f64)> {
        if self.player.is_none() && self.small_player(timer).is_none() {
            return None;
        }
        let to = (self.big_player().cover(), COVER[1]);
        let from = self.small_place().map_or(to, |small| (small.cover, SMALL_COVER));
        let on = |from: f64, to: f64| from + (to - from) * big.clamp(0.0, 1.0);
        Some(((on(from.0.0, to.0.0), on(from.0.1, to.0.1)), on(from.1, to.1)))
    }

    /// The small player, if it is wanted. A timer needs the words' place: without words, the timer goes first.
    pub fn small_player(&self, timer: bool) -> Option<Small> {
        self.small_place().filter(|small| self.small && (small.words.is_some() || !timer))
    }

    /// Where the small one goes, whether it shows or not. None: a narrow panel has no room. What matters
    /// least goes first: the words.
    pub fn small_place(&self) -> Option<Small> {
        let (from, to, middle) = self.header_middle();
        let words = (from + SMALL_COVER + 9.0, to - SMALL_BUTTON - 2.0);
        let fits = to - from >= SMALL_COVER + SMALL_BUTTON;
        fits.then(|| Small {
            cover: (from, middle - SMALL_COVER / 2.0),
            middle,
            words: (words.1 - words.0 >= SMALL_WORDS).then_some(words),
            button: to - SMALL_BUTTON / 2.0,
        })
    }

    pub fn is_player(&self, (x, y): (f64, f64)) -> bool {
        let inside = (GAP..self.panel.0 - GAP).contains(&x);
        self.player.is_some_and(|p| inside && (p.top..p.top + PLAYER_HEIGHT).contains(&y))
    }

    /// The part of the song at this distance from the panel's left edge.
    pub fn along_song(&self, x: f64) -> f64 {
        let song = self.player.and_then(|p| p.song);
        song.map_or(0.0, |(from, to)| ((x - from) / (to - from)).clamp(0.0, 1.0))
    }

    /// What of the player is at this point.
    pub fn touch(&self, (x, y): (f64, f64)) -> Option<Touch> {
        let player = self.player.filter(|_| self.is_player((x, y)))?;
        if let Some((touch, _)) = player.buttons().into_iter().find(|b| (x - b.1).abs() <= BUTTON / 2.0) {
            return Some(touch);
        }
        if let Some((from, to)) = player.song
            && (y - player.bar()).abs() <= 11.0
            && (from - 6.0..=to + 6.0).contains(&x)
        {
            return Some(Touch::Song(self.along_song(x)));
        }
        // Not between the bar and the name: a finger that misses the bar must not leave the panel.
        let on_cover = x < player.text.0;
        let on_name = x < player.text.1 && y < player.bar() - 14.0;
        (on_cover || on_name).then_some(Touch::Program)
    }

    pub fn places(&self, icons: bool) -> Places {
        match (icons, self.player) {
            (true, _) => self.grid,
            (false, None) => self.list,
            (false, Some(_)) => {
                let all = self.list.rows as f64 * self.list.height;
                let rows = ((all - PLAYER) / self.list.height).floor().max(1.0) as usize;
                Places { top: PLACES_TOP + PLAYER, rows, ..self.list }
            }
        }
    }

    /// Width of the closed island with a message in the clock's place (0), beside the time (1), or on
    /// its way from one to the other.
    pub fn message_width(&self, beside: f64) -> f64 {
        self.message.0 + (self.beside - self.message.0) * beside
    }

    /// Where a message's bar goes on an island this wide. None when a narrow panel has no room.
    pub fn bar(&self, width: f64, open: bool) -> Option<Bar> {
        let (left, right, middle) = match (open, self.style) {
            (true, _) => self.header_middle(),
            (false, Shown::Stretch) => (GAP, width - GAP, self.clock.1 / 2.0),
            (false, Shown::Card) => (GAP, width - GAP, self.clock.1 + CARD.1 / 2.0 - 4.0),
        };
        let bar = Bar { x: left + SYMBOL, middle, width: right - left - SYMBOL - NUMBER };
        (bar.width >= SHORTEST).then_some(bar)
    }

    /// The level at this distance from the island's left edge.
    pub fn along(&self, x: f64, width: f64, open: bool) -> f64 {
        self.bar(width, open).map_or(0.0, |bar| ((x - bar.x) / bar.width).clamp(0.0, 1.0))
    }

    /// What a press here means while a message shows. None: it is not for the message.
    pub fn spot(&self, (x, y): (f64, f64), width: f64, open: bool) -> Option<Spot> {
        let bar = self.bar(width, open)?;
        let near = if open { 16.0 } else { self.message.1 / 2.0 };
        // On a card the clock is still a clock.
        if (y - bar.middle).abs() > near || (!open && self.style == Shown::Card && y < self.clock.1) {
            return None;
        }
        // The ends are easy to hit, so 0 and 100 are too.
        Some(match x {
            x if x < bar.symbol() - GAP || x > bar.number() + GAP => return None,
            x if x < bar.x - 6.0 => Spot::Symbol,
            x if x <= bar.x + bar.width + 6.0 => Spot::Bar(self.along(x, width, open)),
            _ => Spot::Beside,
        })
    }

    /// How much of the closed island's right end belongs to so many marks. Nothing else is drawn there.
    pub fn marks_room(marks: f64) -> f64 {
        let marks = marks.max(0.0);
        marks * MARK + marks.min(1.0) * FIRST_MARK
    }

    /// Middle of the mark at this place, from the island's right end. The last one is the outermost.
    pub fn mark(place: usize, marks: usize) -> f64 {
        MARK * (marks - place) as f64
    }

    /// Room for those names, as much as so many marks need.
    pub fn make_room_for(&mut self, marks: f64) {
        self.lift = LIFT * marks.clamp(0.0, 1.0);
    }

    /// Left edge, middle and width of the name at this place.
    pub fn user(&self, place: usize) -> (f64, f64, f64) {
        let width = (self.panel.0 - 2.0 * EDGE) / MOST_USERS as f64;
        (EDGE + place as f64 * width, USERS, width)
    }

    /// How long the line of a timer that has just begun is, under the resting clock.
    pub fn timer_line(&self) -> f64 {
        self.clock.0 - self.clock.1
    }

    /// Between the time and the date: where it begins and ends, and its middle. For a message, the small
    /// player, or the time left of a timer.
    pub fn header_middle(&self) -> (f64, f64, f64) {
        (BESIDE_TIME, self.panel.0 - EDGE - BESIDE_DATE, 47.0 - self.lift)
    }

    /// The time left is here, when no song is beside it.
    pub fn is_timer(&self, (x, y): (f64, f64)) -> bool {
        let (left, right, middle) = self.header_middle();
        (left - 8.0..right).contains(&x) && (y - middle).abs() < 16.0
    }

    /// Which of so many names is at this point.
    pub fn user_at(&self, (x, y): (f64, f64), users: usize) -> Option<usize> {
        (0..users.min(MOST_USERS)).find(|place| {
            let (left, middle, width) = self.user(*place);
            (left - 6.0..left + width - 6.0).contains(&x) && (y - middle).abs() <= 13.0
        })
    }

    /// Left edge, top, width and height of a tab, counted from the first one. All are equally wide, so
    /// nothing moves when another one is chosen.
    pub fn tab(&self, place: f64, count: usize) -> (f64, f64, f64, f64) {
        let width = (self.panel.0 - 2.0 * GAP) / count.max(1) as f64;
        (GAP + place * width, self.panel.1 - BELOW_TABS - TABS, width, TABS)
    }

    /// The tab at this point. The space around them belongs to them too.
    pub fn tab_at(&self, (x, y): (f64, f64), count: usize) -> Option<usize> {
        let (_, top, width, height) = self.tab(0.0, count);
        let place = ((x - GAP) / width).floor();
        let inside = (top - 2.0..top + height + BELOW_TABS).contains(&y);
        (inside && (0.0..count as f64).contains(&place)).then_some(place as usize)
    }

    /// The bar on a row begins and ends here, between its name and its number.
    pub fn row_bar(&self) -> (f64, f64) {
        (EDGE + 100.0, self.panel.0 - EDGE - 48.0)
    }

    /// The level at this distance from the panel's left edge.
    pub fn along_row(&self, x: f64) -> f64 {
        let (from, to) = self.row_bar();
        ((x - from) / (to - from)).clamp(0.0, 1.0)
    }

    /// The days of the calendar: seven beside each other, six weeks, below the names of the days.
    pub fn month(&self) -> Places {
        Places {
            top: PLACES_TOP + WEEK_NAMES,
            columns: 7,
            rows: 6,
            width: (self.panel.0 - 2.0 * GAP) / 7.0,
            height: (self.panel.1 - PLACES_TOP - FOOTER - WEEK_NAMES) / 6.0,
            scroll: 40.0,
        }
    }

    /// Middle of the arrows for the month before and the next one, in the field.
    pub fn month_arrows(&self) -> [f64; 2] {
        [self.panel.0 - EDGE - 40.0, self.panel.0 - EDGE - 8.0]
    }

    /// -1 for the one that goes back, 1 for the other.
    pub fn month_arrow_at(&self, (x, y): (f64, f64)) -> Option<isize> {
        let [back, on] = self.month_arrows();
        let near = |middle: f64| self.is_field((x, y)) && (x - middle).abs() <= 16.0;
        if near(back) { Some(-1) } else { near(on).then_some(1) }
    }

    /// The day and the date, at the right of the time.
    pub fn is_date(&self, (x, y): (f64, f64)) -> bool {
        (self.panel.0 - EDGE - BESIDE_DATE..self.panel.0 - GAP).contains(&x)
            && (18.0..FIELD.0 - 8.0).contains(&y)
    }

    /// The words at the right end of the search field.
    pub fn is_beside_field(&self, (x, y): (f64, f64)) -> bool {
        self.is_field((x, y)) && x >= self.panel.0 - EDGE - BESIDE_FIELD
    }

    pub fn is_field(&self, (x, y): (f64, f64)) -> bool {
        (GAP..self.panel.0 - GAP).contains(&x) && (FIELD.0..FIELD.0 + FIELD.1).contains(&y)
    }
}

impl Places {
    /// Top left of a place. Both may be fractions while the highlight is on its way.
    pub fn corner(&self, column: f64, row: f64) -> (f64, f64) {
        (GAP + column * self.width, self.top + row * self.height)
    }

    /// The place at this point, counted from the first one shown.
    pub fn at(&self, (x, y): (f64, f64)) -> Option<usize> {
        let (column, row) = (((x - GAP) / self.width).floor(), ((y - self.top) / self.height).floor());
        let inside = (0.0..self.columns as f64).contains(&column) && (0.0..self.rows as f64).contains(&row);
        inside.then_some(row as usize * self.columns + column as usize)
    }

    pub fn is_below_top(&self, y: f64) -> bool {
        y >= self.top
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_found_under_the_pointer() {
        let l = Layout::new(&Config::default());
        let (list, grid) = (l.places(false), l.places(true));
        assert_eq!((list.columns, list.rows, grid.columns, grid.rows), (1, 6, 5, 3));
        assert_eq!(list.at((260.0, 147.0)), Some(0));
        assert_eq!(list.at((260.0, 207.0)), Some(1));
        assert_eq!(grid.at((17.0, 147.0)), Some(0));
        assert_eq!(grid.at((503.0, 385.0)), Some(14));
        for p in [(260.0, 145.0), (4.0, 147.0), (506.0, 147.0), (260.0, 387.0), (f64::NAN, f64::NAN)] {
            assert_eq!((list.at(p), grid.at(p)), (None, None), "{p:?}");
        }
    }

    #[test]
    fn every_place_finds_itself_in_every_size() {
        for (width, height, columns) in [(320.0, 288.0, 1), (520.0, 448.0, 5), (1400.0, 1000.0, 16)] {
            let mut config = Config::default();
            (config.panel.width, config.panel.height, config.apps.columns) = (width, height, columns);
            let l = Layout::new(&config);
            for p in [l.places(false), l.places(true)] {
                for n in 0..p.columns * p.rows {
                    let (x, y) = p.corner((n % p.columns) as f64, (n / p.columns) as f64);
                    assert_eq!(p.at((x + p.width / 2.0, y + p.height / 2.0)), Some(n));
                    assert!(y + p.height <= l.tab(0.0, 1).1);
                }
            }
        }
    }

    #[test]
    fn a_press_finds_the_bar() {
        let mut config = Config::default();
        let l = Layout::new(&config);
        let bar = l.bar(280.0, false).unwrap();
        assert_eq!(l.spot((bar.x + bar.width / 2.0, 16.0), 280.0, false), Some(Spot::Bar(0.5)));
        assert_eq!(l.spot((bar.x - 5.0, 1.0), 280.0, false), Some(Spot::Bar(0.0)));
        assert_eq!(l.spot((20.0, 16.0), 280.0, false), Some(Spot::Symbol));
        assert_eq!(l.spot((270.0, 16.0), 280.0, false), Some(Spot::Beside));
        // On the panel only the bar itself; the rest of the header is not for it.
        assert_eq!(l.spot((40.0, 47.0), 520.0, true), None);
        assert_eq!(l.spot((250.0, 100.0), 520.0, true), None);
        assert!(matches!(l.spot((250.0, 47.0), 520.0, true), Some(Spot::Bar(_))));
        // The time on the panel is 34 high and just over 130 wide.
        assert!(l.bar(520.0, true).unwrap().symbol() > EDGE + 140.0, "it would lie on the time");
        config.messages.style = Shown::Card;
        let l = Layout::new(&config);
        assert_eq!(l.spot((120.0, 10.0), 240.0, false), None);
        assert!(matches!(l.spot((120.0, 50.0), 240.0, false), Some(Spot::Bar(_))));
        config.panel.width = 320.0;
        assert_eq!(Layout::new(&config).bar(320.0, true), None);
    }

    #[test]
    fn the_player_stands_above_the_places_and_the_panel_stays() {
        let before = Layout::new(&Config::default());
        let mut l = before.clone();
        l.show_player(true);
        l.show_player(true);
        assert_eq!((l.panel, l.sheet, l.places(true)), (before.panel, before.sheet, before.places(true)));
        let (p, places) = (l.player.unwrap(), l.places(false));
        assert_eq!((places.rows, before.places(false).rows), (4, 6));
        assert!(p.top + PLAYER_HEIGHT < places.corner(0.0, 0.0).1);
        assert_eq!((places.at((260.0, p.top + 20.0)), places.at((260.0, places.top + 1.0))), (None, Some(0)));
        for (touch, x) in p.buttons() {
            assert_eq!(l.touch((x, p.top + 38.0)), Some(touch));
        }
        let (from, to) = p.song.unwrap();
        assert_eq!(l.touch(((from + to) / 2.0, p.bar())), Some(Touch::Song(0.5)));
        let to_program = [(60.0, 20.0), (60.0, 60.0), (from + 9.0, 10.0)];
        assert!(to_program.iter().all(|(x, y)| l.touch((*x, p.top + y)) == Some(Touch::Program)));
        assert_eq!((l.touch((from + 9.0, p.top + 46.0)), l.touch((from - 20.0, p.bar()))), (None, None));
        l.show_player(false);
        assert_eq!(l, before);
        // The narrowest panel has no room for the song's bar.
        let mut config = Config::default();
        config.panel.width = 320.0;
        let mut l = Layout::new(&config);
        l.show_player(true);
        let p = l.player.unwrap();
        assert!(p.song.is_none() && p.text.0 < p.text.1);
    }

    #[test]
    fn a_low_panel_keeps_its_rows_and_leaves_out_the_player() {
        for height in 288..=1000 {
            let mut config = Config::default();
            config.panel.height = height as f64;
            let mut l = Layout::new(&config);
            l.show_player(true);
            let (places, tabs) = (l.places(false), l.tab(0.0, 1).1);
            assert!(places.corner(0.0, places.rows as f64).1 <= tabs, "{height}");
            assert_eq!(l.player.is_some(), height >= 328, "{height}");
        }
    }

    #[test]
    fn the_small_player_fits_between_the_time_and_the_date() {
        let mut l = Layout::new(&Config::default());
        assert_eq!(l.small_player(false), None, "not asked for");
        l.small = true;
        for lift in [0.0, 1.0] {
            l.make_room_for(lift);
            let p = l.small_player(false).unwrap();
            let words = p.words.unwrap();
            let end = l.panel.0 - EDGE - BESIDE_DATE;
            assert!(p.cover.0 >= BESIDE_TIME && p.button + SMALL_BUTTON / 2.0 <= end);
            assert!(p.cover.0 + SMALL_COVER < words.0 && words.1 <= p.button - SMALL_BUTTON / 2.0);
            assert!(p.cover.1 >= 12.0 && p.cover.1 + SMALL_COVER < FIELD.0, "above the field");
            assert_eq!(p.touch((p.button, p.middle)), Some(Touch::Toggle));
            assert_eq!(p.touch((words.0 + 5.0, p.middle + 15.0)), Some(Touch::Player));
            assert_eq!(p.touch((p.cover.0 + 1.0, p.middle)), Some(Touch::Player));
            assert_eq!(p.touch((p.button, p.middle + 21.0)), None);
            assert_eq!(p.touch((end + 1.0, p.middle)), None, "that is the date");
        }
    }

    #[test]
    fn the_cover_goes_from_one_player_to_the_other() {
        let mut l = Layout::new(&Config::default());
        assert_eq!(l.cover(0.0, false), None, "no player, no place");
        l.small = true;
        let small = l.cover(0.0, false).unwrap();
        assert_eq!(small, (l.small_place().unwrap().cover, SMALL_COVER));
        let going_down = |l: &Layout| [0.0, 0.5, 1.0].map(|big| l.cover(big, false).unwrap());
        let up = going_down(&l);
        (l.small, _) = (false, l.show_player(true));
        assert_eq!(going_down(&l), up, "the same way there and back");
        assert_eq!(up[2], (l.player.unwrap().cover(), COVER[1]));
        let ((x, y), side) = up[1];
        assert!(x < small.0.0 && y > small.0.1 && side > SMALL_COVER && side < COVER[1]);
        // A spring that swings too far must not push it over the words.
        assert_eq!((l.cover(-0.1, false), l.cover(1.1, false)), (Some(up[0]), Some(up[2])));
    }

    #[test]
    fn a_narrow_panel_leaves_out_the_words_first() {
        let on = |width: f64| {
            let mut config = Config::default();
            config.panel.width = width;
            let mut l = Layout::new(&config);
            l.small = true;
            l.small_player(false)
        };
        assert!(on(520.0).unwrap().words.is_some());
        assert!(on(420.0).unwrap().words.is_none());
        assert_eq!(on(380.0), None);
    }

    #[test]
    fn tabs_are_equal_and_below_everything() {
        let l = Layout::new(&Config::default());
        for count in 1..=7 {
            for n in 0..count {
                let (x, y, width, height) = l.tab(n as f64, count);
                assert_eq!(l.tab_at((x + width / 2.0, y + height / 2.0), count), Some(n));
            }
        }
        let (_, top, ..) = l.tab(0.0, 6);
        let places = l.places(false);
        assert!(places.corner(0.0, places.rows as f64).1 < top - 2.0);
        // The panel's lowest edge is easy to hit; its sides and the list are not tabs.
        assert_eq!(l.tab_at((30.0, l.panel.1 - 1.0), 6), Some(0));
        for p in [(4.0, top + 9.0), (516.0, top + 9.0), (100.0, top - 9.0), (f64::NAN, top + 9.0)] {
            assert_eq!(l.tab_at(p, 6), None, "{p:?}");
        }
    }
}
