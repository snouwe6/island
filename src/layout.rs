//! Where everything is on the open panel, in points from its top left corner.
//!
//! ```text
//!   22:58                      82% battery   header
//!                        Wed 23 December
//!   [ Search                            ]    FIELD
//!   program   program   program   program    places: a list or a grid
//!   cover   song   ◀ ▶ ▶                    player, while there is music
//!   Esc to go back   Place   Tint   Icons    footer
//! ```

use crate::config::{Config, Shown};

/// Space between the panel's edge and what is inside it.
pub const GAP: f64 = 16.0;
/// Text starts and ends this far from the panel's edge.
pub const EDGE: f64 = 28.0;
/// Top and height of the search field.
pub const FIELD: (f64, f64) = (88.0, 46.0);
/// Where the programs begin.
const PLACES_TOP: f64 = 146.0;
/// Height of the footer below them.
const FOOTER: f64 = 50.0;
/// How much wider the clock gets under the pointer, to show the date.
const DATE_WIDTH: f64 = 100.0;
/// Room around the panel for bounces.
const ROOM: (f64, f64) = (104.0, 80.0);
/// Width of a word that can be clicked in the footer.
const SWITCH: f64 = 56.0;
/// The one that says where the island stays is longer.
const PLACE_SWITCH: f64 = 124.0;
/// From the start of one word for a page to the next, at the left.
pub const PAGE: f64 = 56.0;
/// The third word stands here, as the second one is long.
pub const SOUND: f64 = 130.0;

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
/// How much higher the panel gets for the player, and the player's own height.
const PLAYER: f64 = 84.0;
pub const PLAYER_HEIGHT: f64 = 76.0;
/// Between the player's edge and its cover, all round.
const COVER_GAP: f64 = 10.0;
/// Width of one of the player's three buttons.
const BUTTON: f64 = 38.0;
/// Room for the minutes at both ends of the song's bar.
const MINUTES: f64 = 42.0;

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
    pub columns: usize,
    pub rows: usize,
    pub width: f64,
    pub height: f64,
    /// Finger travel worth one row.
    pub scroll: f64,
}

/// The words in the footer that change something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Switch {
    View,
    Tint,
    /// Where the closed island stays.
    Place,
    /// These open a page; on a page both are the way back.
    Network,
    Bluetooth,
    Sound,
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
    /// None: no music, or it is not wanted there.
    pub player: Option<Player>,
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
            sheet: (width + ROOM.0, height + ROOM.1 + if config.music.panel { PLAYER } else { 0.0 }),
            player: None,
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

    /// Make room on the panel for the player, or take it back. It goes below the programs, so
    /// everything else stays where it was.
    pub fn show_player(&mut self, yes: bool) {
        if yes == self.player.is_some() {
            return;
        }
        self.panel.1 += if yes { PLAYER } else { -PLAYER };
        self.player = yes.then(|| {
            let left = GAP + 2.0 * COVER_GAP + COVER[1];
            let right = self.panel.0 - GAP - 8.0 - 3.0 * BUTTON;
            let song = (left + MINUTES, right - MINUTES);
            Player {
                top: self.panel.1 - FOOTER - PLAYER + 4.0,
                text: (left, right - 6.0),
                song: (song.1 - song.0 >= SHORTEST).then_some((song.0, song.1 - 6.0)),
                first: right + BUTTON / 2.0,
            }
        });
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
        if icons { self.grid } else { self.list }
    }

    /// Width of the closed island with a message in the clock's place (0), beside the time (1), or on
    /// its way from one to the other.
    pub fn message_width(&self, beside: f64) -> f64 {
        self.message.0 + (self.beside - self.message.0) * beside
    }

    /// Where a message's bar goes on an island this wide. None when a narrow panel has no room.
    pub fn bar(&self, width: f64, open: bool) -> Option<Bar> {
        let (left, right, middle) = match (open, self.style) {
            (true, _) => (BESIDE_TIME, self.panel.0 - EDGE - BESIDE_DATE, 47.0 - self.lift),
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

    /// Middle of the bell on the panel: between the message's bar and the battery, above the date.
    pub fn bell(&self) -> (f64, f64) {
        (self.panel.0 - EDGE - 98.0, 36.0 - self.lift)
    }

    pub fn is_bell(&self, (x, y): (f64, f64)) -> bool {
        let (middle, height) = self.bell();
        (x - middle).abs() <= 18.0 && (y - height).abs() <= 18.0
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

    /// Where the time left begins and ends on the panel, and its middle.
    pub fn timer(&self) -> (f64, f64, f64) {
        (BESIDE_TIME, self.panel.0 - EDGE - BESIDE_DATE, 47.0 - self.lift)
    }

    pub fn is_timer(&self, (x, y): (f64, f64)) -> bool {
        let (left, right, middle) = self.timer();
        (left - 8.0..right).contains(&x) && (y - middle).abs() < 16.0
    }

    /// Which of so many names is at this point.
    pub fn user_at(&self, (x, y): (f64, f64), users: usize) -> Option<usize> {
        (0..users.min(MOST_USERS)).find(|place| {
            let (left, middle, width) = self.user(*place);
            (left - 6.0..left + width - 6.0).contains(&x) && (y - middle).abs() <= 13.0
        })
    }

    /// Top of the footer's text.
    pub fn footer(&self) -> f64 {
        self.panel.1 - 34.0
    }

    pub fn is_field(&self, (x, y): (f64, f64)) -> bool {
        (GAP..self.panel.0 - GAP).contains(&x) && (FIELD.0..FIELD.0 + FIELD.1).contains(&y)
    }

    /// The footer word at this point.
    pub fn switch_at(&self, (x, y): (f64, f64)) -> Option<Switch> {
        if !(self.footer() - 10.0..self.footer() + 26.0).contains(&y) {
            return None;
        }
        let from_left = x - (EDGE - 10.0);
        if (0.0..PAGE).contains(&from_left) {
            return Some(Switch::Network);
        } else if (PAGE..2.0 * PAGE + 24.0).contains(&from_left) {
            return Some(Switch::Bluetooth);
        } else if (2.0 * PAGE + 24.0..SOUND + SWITCH).contains(&from_left) && self.has_sound_word() {
            return Some(Switch::Sound);
        }
        let from_right = self.panel.0 - EDGE + 10.0 - x;
        if (0.0..SWITCH).contains(&from_right) {
            Some(Switch::View)
        } else if (SWITCH..2.0 * SWITCH).contains(&from_right) {
            Some(Switch::Tint)
        } else if (2.0 * SWITCH..2.0 * SWITCH + PLACE_SWITCH).contains(&from_right) {
            Some(Switch::Place)
        } else {
            None
        }
    }

    /// Right end of a footer word.
    pub fn switch_end(&self, switch: Switch) -> f64 {
        let before = match switch {
            Switch::View => 0.0,
            Switch::Tint => SWITCH,
            Switch::Place => 2.0 * SWITCH,
            // They stand at the left.
            Switch::Network | Switch::Bluetooth | Switch::Sound => return EDGE,
        };
        self.panel.0 - EDGE - before
    }

    /// A narrow panel has no room for the third word at the left.
    pub fn has_sound_word(&self) -> bool {
        self.footer_room(Switch::Place) > SOUND + 40.0
    }

    /// Room for the text at the left of the footer, beside the last word.
    pub fn footer_room(&self, last: Switch) -> f64 {
        let word = if last == Switch::Place { PLACE_SWITCH } else { SWITCH - 16.0 };
        self.switch_end(last) - word - EDGE
    }
}

impl Places {
    /// Top left of a place. Both may be fractions while the highlight is on its way.
    pub fn corner(&self, column: f64, row: f64) -> (f64, f64) {
        (GAP + column * self.width, PLACES_TOP + row * self.height)
    }

    /// The place at this point, counted from the first one shown.
    pub fn at(&self, (x, y): (f64, f64)) -> Option<usize> {
        let (column, row) = (((x - GAP) / self.width).floor(), ((y - PLACES_TOP) / self.height).floor());
        let inside = (0.0..self.columns as f64).contains(&column) && (0.0..self.rows as f64).contains(&row);
        inside.then_some(row as usize * self.columns + column as usize)
    }

    pub fn is_below_top(&self, y: f64) -> bool {
        y >= PLACES_TOP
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
        for (width, height, columns) in [(320.0, 280.0, 1), (520.0, 436.0, 5), (1400.0, 1000.0, 16)] {
            let mut config = Config::default();
            (config.panel.width, config.panel.height, config.apps.columns) = (width, height, columns);
            let l = Layout::new(&config);
            for p in [l.places(false), l.places(true)] {
                for n in 0..p.columns * p.rows {
                    let (x, y) = p.corner((n % p.columns) as f64, (n / p.columns) as f64);
                    assert_eq!(p.at((x + p.width / 2.0, y + p.height / 2.0)), Some(n));
                    assert!(y + p.height <= l.footer());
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
    fn the_player_goes_below_and_moves_nothing() {
        let before = Layout::new(&Config::default());
        let mut l = before.clone();
        l.show_player(true);
        l.show_player(true);
        assert_eq!(
            (l.panel.1, l.sheet, l.places(true)),
            (before.panel.1 + 84.0, before.sheet, before.places(true))
        );
        let p = l.player.unwrap();
        let lowest = before.places(false).corner(0.0, 6.0).1;
        assert!(p.top >= lowest && p.top + PLAYER_HEIGHT < l.footer(), "{} {}", p.top, l.footer());
        for (touch, x) in p.buttons() {
            assert_eq!(l.touch((x, p.top + 38.0)), Some(touch));
        }
        let (from, to) = p.song.unwrap();
        assert_eq!(l.touch(((from + to) / 2.0, p.bar())), Some(Touch::Song(0.5)));
        let to_program = [(60.0, 20.0), (60.0, 60.0), (from + 9.0, 10.0)];
        assert!(to_program.iter().all(|(x, y)| l.touch((*x, p.top + y)) == Some(Touch::Program)));
        assert_eq!((l.touch((from + 9.0, p.top + 46.0)), l.touch((from - 20.0, p.bar()))), (None, None));
        assert!(l.switch_at((480.0, l.footer() + 6.0)).is_some());
        l.show_player(false);
        assert_eq!((l.panel, l.touch((400.0, p.top + 38.0))), (before.panel, None));
        // The narrowest panel has no room for the song's bar.
        let mut config = Config::default();
        config.panel.width = 320.0;
        let mut l = Layout::new(&config);
        assert!(!l.has_sound_word() && l.switch_at((175.0, l.footer())) != Some(Switch::Sound));
        l.show_player(true);
        let p = l.player.unwrap();
        assert!(p.song.is_none() && p.text.0 < p.text.1);
    }

    #[test]
    fn footer_words_are_apart() {
        let l = Layout::new(&Config::default());
        assert_eq!(l.switch_at((40.0, 408.0)), Some(Switch::Network));
        assert_eq!(l.switch_at((110.0, 408.0)), Some(Switch::Bluetooth));
        assert_eq!(l.switch_at((480.0, 408.0)), Some(Switch::View));
        assert_eq!(l.switch_at((420.0, 408.0)), Some(Switch::Tint));
        assert_eq!(l.switch_at((340.0, 408.0)), Some(Switch::Place));
        assert_eq!(l.switch_at((175.0, 408.0)), Some(Switch::Sound));
        assert_eq!((l.switch_at((235.0, 408.0)), l.switch_at((480.0, 300.0))), (None, None));
    }
}
