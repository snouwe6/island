//! Everything on the island that moves. One spring each, so all of it can change course halfway.

use crate::config::{self, Config, Shown};
use crate::layout::Layout;
use crate::spring::{Feel, Spring};

/// The feels from the settings, ready to use.
#[derive(Clone, Copy)]
pub struct Feels {
    pub open: Feel,
    pub close: Feel,
    pub highlight: Feel,
    pub level: Feel,
}

impl Feels {
    pub fn new(m: &config::Motion) -> Feels {
        Feels {
            open: m.feel(m.open),
            close: m.feel(m.close),
            highlight: m.feel(m.highlight),
            level: m.feel(m.level),
        }
    }
}

pub struct Motion {
    /// 0 is the clock, 1 is the panel.
    pub open: Spring,
    /// Middle and top of the island on the screen.
    pub x: Spring,
    pub y: Spring,
    /// Width of the clock; it grows under the pointer.
    pub width: Spring,
    /// A window falls out of the island or comes home: it swells for a moment.
    pub swell: Spring,
    /// The highlight, in places.
    pub column: Spring,
    pub row: Spring,
    /// The highlight gets a little bigger with every hop.
    pub pop: Spring,
    /// The typing line, in points from where the text starts.
    pub caret: Spring,
    /// The row the programs are drawn from, with fractions while a finger moves them.
    pub scroll: Spring,
    /// New results come up from below: how far they still have to go.
    pub rise: Spring,
    /// 0 is only the clock, 1 shows a message such as the volume.
    pub message: Spring,
    /// 0 gives the message the clock's place, 1 puts it beside the time, as the battery is.
    pub beside: Spring,
    /// 0 is only the clock, 1 shows a notification. Fingers push it back towards 0.
    pub notice: Spring,
    /// That notification's height.
    pub tall: Spring,
    /// How full its bar is.
    pub level: Spring,
    /// 0 is only the clock, 1 has room for a cover and bars beside it.
    pub music: Spring,
    /// How many marks have room at the right end: who listens, who watches.
    pub marks: Spring,
    /// The cover's size: a new one springs to 1.
    pub cover: Spring,
    /// The pressed button of the player gives way.
    pub press: Spring,
    /// The light behind the open tab, in tabs.
    pub tab: Spring,
    /// The cover on the panel is at the small player, 0, or at the big one, 1.
    pub player: Spring,
}

impl Motion {
    pub fn new(config: &Config, layout: &Layout) -> Motion {
        // The second number is how near is near enough to stop.
        Motion {
            open: Spring::new(0.0, 0.0008),
            x: Spring::new(720.0, 0.2),
            y: Spring::new(config.clock.top, 0.2),
            width: Spring::new(layout.clock.0, 0.2),
            swell: Spring::new(0.0, 0.2),
            column: Spring::new(0.0, 0.002),
            row: Spring::new(0.0, 0.002),
            pop: Spring::new(0.0, 0.05),
            caret: Spring::new(0.0, 0.1),
            scroll: Spring::new(0.0, 0.004),
            rise: Spring::new(0.0, 0.1),
            message: Spring::new(0.0, 0.002),
            beside: Spring::new(0.0, 0.002),
            notice: Spring::new(0.0, 0.002),
            tall: Spring::new(0.0, 0.2),
            level: Spring::new(0.0, 0.001),
            music: Spring::new(0.0, 0.002),
            marks: Spring::new(0.0, 0.01),
            cover: Spring::new(1.0, 0.004),
            press: Spring::new(0.0, 0.004),
            tab: Spring::new(0.0, 0.002),
            player: Spring::new(0.0, 0.002),
        }
    }

    // A new spring has to be added to both lists below; `all` keeps them the same length.
    fn all(&self) -> [&Spring; 22] {
        [
            &self.open,
            &self.x,
            &self.y,
            &self.width,
            &self.swell,
            &self.column,
            &self.row,
            &self.pop,
            &self.caret,
            &self.scroll,
            &self.rise,
            &self.message,
            &self.beside,
            &self.notice,
            &self.tall,
            &self.level,
            &self.music,
            &self.marks,
            &self.cover,
            &self.press,
            &self.tab,
            &self.player,
        ]
    }

    pub fn tick(&mut self, now: f64) {
        let all: [&mut Spring; 22] = [
            &mut self.open,
            &mut self.x,
            &mut self.y,
            &mut self.width,
            &mut self.swell,
            &mut self.column,
            &mut self.row,
            &mut self.pop,
            &mut self.caret,
            &mut self.scroll,
            &mut self.rise,
            &mut self.message,
            &mut self.beside,
            &mut self.notice,
            &mut self.tall,
            &mut self.level,
            &mut self.music,
            &mut self.marks,
            &mut self.cover,
            &mut self.press,
            &mut self.tab,
            &mut self.player,
        ];
        all.into_iter().for_each(|s| s.tick(now));
    }

    pub fn is_moving(&self) -> bool {
        self.all().iter().any(|s| s.moving)
    }

    /// Send the highlight to a place. It starts at most half a place away, so it never trails behind.
    pub fn highlight(&mut self, (column, row): (f64, f64), feel: Feel, now: f64) {
        if (column, row) != (self.column.target, self.row.target) {
            self.column.hop(column, 0.5, feel, now);
            self.row.hop(row, 0.5, feel, now);
            self.pop.kick(70.0, feel, now);
        }
    }

    /// There is nothing further that way: the highlight knocks against the end and comes back.
    pub fn knock(&mut self, direction: f64, feel: Feel, now: f64) {
        self.row.kick(direction * 6.0, feel, now);
        self.pop.kick(40.0, feel, now);
    }
}

/// How much room music has beside the time, 0 to 1. A bar in the clock's place takes it back, and so
/// does a notification.
pub fn music_room(m: &Motion, style: Shown) -> f64 {
    let taken = match style {
        Shown::Stretch => m.message.value.clamp(0.0, 1.0) * (1.0 - m.beside.value.clamp(0.0, 1.0)),
        Shown::Card => 0.0,
    };
    m.music.value.max(0.0) * (1.0 - taken) * (1.0 - m.notice.value.clamp(0.0, 1.0))
}
