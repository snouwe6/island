//! Where everything is on the open panel, in points from its top left corner.
//!
//! ```text
//!   22:58                      Wednesday     header
//!                            23 December
//!   [ Search                            ]    FIELD
//!   program   program   program   program    places: a list or a grid
//!   Esc to go back   Place   Tint   Icons    footer
//! ```

use crate::config::Config;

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
            sheet: (width + ROOM.0, height + ROOM.1),
            list: places(1, 40.0, 20.0),
            grid: places(config.apps.columns, 80.0, 40.0),
        }
    }

    pub fn places(&self, icons: bool) -> Places {
        if icons { self.grid } else { self.list }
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
        };
        self.panel.0 - EDGE - before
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
    fn footer_words_are_apart() {
        let l = Layout::new(&Config::default());
        assert_eq!(l.switch_at((480.0, 408.0)), Some(Switch::View));
        assert_eq!(l.switch_at((420.0, 408.0)), Some(Switch::Tint));
        assert_eq!(l.switch_at((340.0, 408.0)), Some(Switch::Place));
        assert_eq!((l.switch_at((100.0, 408.0)), l.switch_at((480.0, 300.0))), (None, None));
    }
}
