//! Screens come and go: a cable is pulled, a lid shut, a monitor switched off.
//!
//! A piece of screen dies with the screen it is on, and the compositor says so. The island then moves to
//! another one. Without any it waits, closed and asleep, and still hears messages, until there is one again.

use wayland_client::protocol::wl_output::WlOutput;

use crate::app::{App, MAIN};
use crate::sheet::Sheet;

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
        let (width, height) = self.layout.sheet;
        self.main = Sheet::new(&self.tools, &self.qh, MAIN, "island", width, height, self.main.scale);
        self.main.surface.commit();
        self.lost = false;
        self.settle_anew();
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
