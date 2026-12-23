//! Something the island says for a moment, such as the new volume. There is only ever one: what
//! happened last is what you want to see.
//!
//! To add a kind: a line in [`Kind`], and how it looks in `view.rs`.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Volume,
    Brightness,
    Battery,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Volume => "volume",
            Kind::Brightness => "brightness",
            Kind::Battery => "battery",
        }
    }
}

/// How what is shown should look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tone {
    Plain,
    Muted,
    /// The battery, with the charger in.
    Plugged,
    /// The battery is low.
    Low,
}

#[derive(Default)]
pub struct Messages {
    shown: Option<Kind>,
    until: f64,
    /// It may show over a fullscreen window: the user's own doing, or a battery that is nearly empty.
    on_top: bool,
    /// Still needed to draw it while it leaves.
    last: Option<Kind>,
}

impl Messages {
    /// Show it from now on. The same kind again only stays longer.
    pub fn show(&mut self, kind: Kind, on_top: bool, until: f64) {
        (self.shown, self.last, self.on_top, self.until) = (Some(kind), Some(kind), on_top, until);
    }

    /// Somebody is busy with it: keep it at least until then.
    pub fn keep(&mut self, until: f64) {
        self.until = self.until.max(until);
    }

    /// Is its time over? Then it is gone after this.
    pub fn expires(&mut self, now: f64) -> bool {
        let over = self.shown.is_some() && now >= self.until;
        if over {
            self.shown = None;
        }
        over
    }

    /// When to look again.
    pub fn next(&self) -> f64 {
        if self.shown.is_some() { self.until } else { f64::MAX }
    }

    pub fn shown(&self) -> Option<Kind> {
        self.shown
    }

    pub fn last(&self) -> Option<Kind> {
        self.last
    }

    /// May, or might, the last one show over a fullscreen window?
    pub fn is_on_top(&self) -> bool {
        self.on_top
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_is_shown_and_leaves_in_time() {
        let mut m = Messages::default();
        assert_eq!((m.shown(), m.expires(9.0), m.next()), (None, false, f64::MAX));
        m.show(Kind::Volume, false, 2.0);
        m.show(Kind::Brightness, true, 3.0);
        assert_eq!((m.shown(), m.is_on_top(), m.next()), (Some(Kind::Brightness), true, 3.0));
        assert!(!m.expires(2.9));
        assert!(m.expires(3.0));
        assert_eq!((m.shown(), m.last(), m.is_on_top()), (None, Some(Kind::Brightness), true));
        assert!(!m.expires(4.0), "only once");
    }

    #[test]
    fn busy_fingers_keep_it() {
        let mut m = Messages::default();
        m.show(Kind::Volume, true, 2.0);
        m.keep(5.0);
        m.keep(4.0);
        assert!(!m.expires(4.5));
        assert!(m.expires(5.0));
    }
}
