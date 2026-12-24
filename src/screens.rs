//! Screens come and go: a cable is pulled, a lid shut, a monitor switched off.
//!
//! A piece of screen dies with the screen it is on, and the compositor says so. The island then moves to
//! another one. Without any it waits, closed and asleep, and still hears messages, until there is one again.
//!
//! With several it is on the one in use, or on the one in the settings. A piece of screen cannot change
//! screens, so the island leaves over the top edge, gets a new piece, and comes in from the top there.

use wayland_client::protocol::wl_output::WlOutput;

use crate::app::{App, MAIN};
use crate::config::USED;
use crate::sheet::Sheet;

/// Seconds another screen has to be in use. Whoever is only passing through does not drag the island along.
const STAY: f64 = 0.2;
/// Longer than this it is never on its way out.
const LONGEST: f64 = 0.4;

/// Another screen is the right one now.
pub struct Leaving {
    to: String,
    since: f64,
    /// It is moving out already.
    going: bool,
}

/// A screen, as the compositor gives it.
pub struct Monitor {
    /// The compositor's number for it. The same screen gets another one when it comes back.
    pub number: u32,
    pub output: WlOutput,
    pub name: String,
}

impl App {
    /// The island's piece of screen is gone. Forget what was going on there and look for another.
    pub fn lose_screen(&mut self) {
        let was_seen = self.main.ready;
        (self.main.ready, self.main.waiting) = (false, false);
        self.lost = true;
        self.let_go_of_everything();
        self.stop_falling();
        if self.is_open() {
            self.show(false, None);
        }
        self.motion.open.hold(0.0); // nobody sees it close
        self.input.forget_surface();
        self.here.clear();
        // One that was never seen went the same way at once. Trying again now would only go on like that:
        // the next news about screens is the time for it.
        if was_seen {
            self.look_for_screen();
        }
    }

    /// Something about the screens is different. Without a place, take one: the compositor chooses it.
    pub fn look_for_screen(&mut self) {
        if !self.lost || self.monitors.is_empty() {
            return;
        }
        self.take_place(None);
        self.lost = false;
    }

    /// A new piece of screen, on this one or where the compositor likes.
    fn take_place(&mut self, on: Option<&WlOutput>) {
        self.leaving = None;
        let size = self.layout.sheet;
        self.main = Sheet::new(&self.tools, &self.qh, (MAIN, "island"), on, size, self.main.scale);
        self.main.surface.commit();
        self.settle_anew();
    }

    /// Where it should be: the screen in the settings if it is there, else the one in use. None: it is there.
    fn wanted_screen(&self) -> Option<&Monitor> {
        let named = |name: &str| self.monitors.iter().find(|m| m.name == name);
        let chosen = Some(self.config.behaviour.screen.as_str()).filter(|name| *name != USED).and_then(named);
        let wanted = chosen.or_else(|| named(self.umbriel.screen_in_use.as_deref()?))?;
        (wanted.name != self.here && !self.lost).then_some(wanted)
    }

    pub fn is_going(&self) -> bool {
        self.leaving.as_ref().is_some_and(|l| l.going)
    }

    /// Somebody reads it, holds it, or has it open: not now.
    fn is_busy(&self) -> bool {
        let shows = self.messages.shown().is_some() || self.notices.stage.shown().is_some();
        self.is_open() || self.motion.open.moving || shows || self.is_held() || self.input.is_over()
    }

    /// Just over the top edge, where nobody sees it.
    fn above(&self) -> f64 {
        -self.layout.clock.1 - 8.0
    }

    /// Go along to the screen in use. Returns when to look again.
    pub fn screen_alarm(&mut self, now: f64) -> f64 {
        let to = self.wanted_screen().map(|m| m.name.clone()).filter(|_| !self.is_busy());
        let Some(to) = to else {
            self.stay();
            return f64::MAX;
        };
        // Nobody sees it, or nothing should move: no way out and in.
        let unseen = self.frames.drawn == 0 || self.is_hidden();
        let still = self.config.motion.reduce;
        let gone = self.motion.y.value < -self.layout.clock.1 - 1.0;
        let leaving = self.leaving.get_or_insert(Leaving { to: to.clone(), since: now, going: false });
        if leaving.to != to && !leaving.going {
            leaving.since = now;
        }
        leaving.to = to;
        let (since, going) = (leaving.since, leaving.going);
        if !unseen && now < since + STAY {
            return since + STAY;
        }
        if unseen || still || (going && (gone || now > since + STAY + LONGEST)) {
            self.change_screen(!still);
            return f64::MAX;
        }
        if !going {
            leaving.going = true;
            self.motion.y.go(self.above(), self.feels.close, now);
            self.draw();
        }
        since + STAY + LONGEST
    }

    /// It was on its way out and turns round. Has to come before opening: an open one does not move.
    pub fn stay(&mut self) {
        if self.leaving.take().is_some_and(|l| l.going) {
            self.move_to_seat();
            self.draw();
        }
    }

    /// Someone wants it open by a key or a swipe: be where they are, at once. An open one stays.
    pub fn come_here(&mut self) {
        if !self.is_open() && self.wanted_screen().is_some() {
            self.motion.open.hold(0.0);
            self.change_screen(false);
        }
        self.stay();
    }

    /// To the right screen. `arrives`: it comes in from above, else it is simply there.
    fn change_screen(&mut self, arrives: bool) {
        let Some((name, output)) = self.wanted_screen().map(|m| (m.name.clone(), m.output.clone())) else {
            return;
        };
        self.let_go_of_everything();
        self.stop_falling();
        self.input.forget_surface();
        self.motion.width.hold(self.layout.clock.0); // the pointer is not on this one
        self.here = name;
        self.take_place(Some(&output));
        self.move_to_seat();
        if arrives {
            let (now, seat) = (self.now(), self.motion.y.target);
            self.motion.y.hold(self.above());
            self.motion.y.go(seat, self.feels.open, now);
        }
    }

    /// It has appeared on this screen.
    pub fn is_on(&mut self, name: String) {
        if self.here != name {
            self.here = name;
            self.settle_anew();
            self.move_to_seat();
            self.draw();
        }
    }

    /// Umbriel says the screens are different: perhaps this one has another size now.
    pub fn screens_changed(&mut self) {
        self.look_for_screen();
        let now = self.umbriel.screens.iter().find(|s| s.name == self.here);
        if now.is_some_and(|s| *s != self.screen) {
            self.settle_anew();
            self.move_to_seat();
            self.draw();
        }
    }
}
