//! A finger on the touchscreen.
//!
//! Lifting a finger that stayed in place is a click. That decides on lifting, not on touching, so you can
//! still slide away. A finger that moves takes along what is under it: the panel, the list, a bar, or the
//! song. Which one is decided once, when it is clear where it goes, and stays until it lifts.
//!
//! Only the first finger counts. A finger never hovers, so nothing may depend on that.

use crate::app::App;
use crate::layout::Touch as Part;
use crate::page::Page;
use crate::pull::{Pull, Verdict};

/// A finger is never quite still. Less than this, in points, is a tap.
const STILL: f64 = 10.0;
/// A flick carries the list on for as far as it would go in this many seconds.
const GLIDE: f64 = 0.35;
/// Past its ends the list goes along this much less.
const TOUGH: f64 = 0.35;

pub struct Touch {
    id: i32,
    /// Where it began and where it is, on the screen: the island's own corner moves while it opens.
    from: (f64, f64),
    at: (f64, f64),
    does: Does,
}

enum Does {
    /// Nothing yet, or a tap.
    Rest,
    /// Holds the bar of the volume, the brightness or the song.
    Hold,
    /// Pulls the panel open or pushes it shut.
    Pull(Pull),
    /// Moves the list, which began at this row.
    List(f64, Pull),
    /// Stopped a gliding list. Lifting must not start a program.
    Stop,
    /// Sideways: another song, or over the tabs another page.
    Side,
    /// Turns the calendar's months, in any direction.
    Month,
    /// Pushes the notification with this number back into the clock.
    Fold(u32),
    /// Pushes the notification with this number out of the list.
    Slide(u32),
    /// Went where there is nothing to do.
    Nothing,
}

/// Where a finger began.
#[derive(Clone, Copy, PartialEq, Debug)]
enum On {
    Closed,
    /// A notification.
    Card,
    /// A notification in the list.
    Message(u32),
    Programs,
    Player,
    Tabs,
    /// The days of the calendar.
    Month,
    /// Anywhere else on the open panel.
    Panel,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Way {
    Month,
    Pull,
    List,
    Side,
    Fold,
    Slide(u32),
    Nothing,
}

/// What a finger that began `on` this does when it goes `side`ways and `down`. None: it has not moved yet.
fn way(on: On, side: f64, down: f64) -> Option<Way> {
    if side.hypot(down) < STILL {
        return None;
    }
    let sideways = side.abs() > down.abs();
    Some(match on {
        On::Month => Way::Month,
        On::Closed | On::Player | On::Tabs if sideways => Way::Side,
        On::Message(id) if sideways => Way::Slide(id),
        On::Programs | On::Message(_) if !sideways => Way::List,
        On::Card if sideways || down < 0.0 => Way::Fold,
        On::Closed | On::Card if down > 0.0 => Way::Pull,
        On::Panel | On::Player | On::Tabs if !sideways && down < 0.0 => Way::Pull,
        _ => Way::Nothing,
    })
}

impl Touch {
    /// The notification with this number is under the finger and goes where it goes.
    pub fn is_folding(&self, id: u32) -> bool {
        matches!(self.does, Does::Fold(held) if held == id)
    }
}

impl App {
    pub fn finger_down(&mut self, id: i32, at: (f64, f64)) {
        if self.touch.is_some() {
            return;
        }
        self.input.pointer = at;
        // A new movement, however soon after two fingers or a wheel.
        (self.tab_swipe, self.month_swipe, self.input.wheel) = Default::default();
        let at = self.on_screen(at);
        let gliding = self.is_open() && self.motion.scroll.moving;
        self.touch = Some(Touch { id, from: at, at, does: if gliding { Does::Stop } else { Does::Rest } });
        if gliding {
            self.motion.scroll.hold(self.motion.scroll.value);
            return self.draw();
        }
        // Bars answer at once, under the finger.
        let on_song = matches!(self.player_at(self.pointer()), Some(Part::Song(_)));
        if self.press_level() || self.press_volume() || (on_song && self.press_player(self.pointer())) {
            self.finger_does(Does::Hold);
        } else {
            self.pointer_moves(); // the program under it is the chosen one
        }
        self.draw();
    }

    pub fn finger_moves(&mut self, id: i32, at: (f64, f64), time: f64) {
        let on_screen = self.on_screen(at);
        let open = self.motion.open.value;
        let on = self.finger_is_on();
        let Some(touch) = self.touch.as_mut().filter(|t| t.id == id) else { return };
        let moved = (on_screen.0 - touch.at.0, on_screen.1 - touch.at.1);
        touch.at = on_screen;
        if let Does::Rest | Does::Stop = touch.does {
            let Some(way) = way(on, on_screen.0 - touch.from.0, on_screen.1 - touch.from.1) else { return };
            let card = on == On::Card;
            touch.does = match way {
                // Fingers take the panel along over the whole way from closed to open.
                Way::Pull => Does::Pull(Pull::scroll(open, self.config.behaviour.swipe_distance)),
                Way::List => {
                    Does::List(self.motion.scroll.value, Pull::scroll(0.0, self.picker.places.height))
                }
                Way::Side => Does::Side,
                Way::Month => Does::Month,
                Way::Fold => Does::Fold(self.notices.stage.shown().map_or(0, |n| n.id)),
                Way::Slide(id) => Does::Slide(id),
                Way::Nothing => Does::Nothing,
            };
            if card && way == Way::Pull {
                self.turn_to(Page::Messages); // more of what is under the finger
            }
        }
        let Some(touch) = &mut self.touch else { return };
        match &mut touch.does {
            Does::Rest | Does::Stop | Does::Nothing => {}
            Does::Hold => {
                self.input.pointer = at;
                self.pointer_moves();
            }
            Does::Pull(pull) => {
                if let Verdict::Ours(open) = pull.add(time, 0.0, moved.1, open) {
                    self.pull_open(open);
                }
            }
            Does::List(from, pull) => {
                if let Verdict::Ours(rows) = pull.add(time, 0.0, moved.1, 0.0) {
                    let to = *from - rows;
                    self.move_list(to);
                }
            }
            Does::Side => self.scroll_sideways(-moved.0),
            Does::Month => self.swipe_month(-moved.0 - moved.1),
            Does::Fold(id) => {
                let id = *id;
                let far = (on_screen.0 - touch.from.0).hypot(on_screen.1 - touch.from.1);
                self.fold_card(id, far);
            }
            Does::Slide(id) => {
                self.notices.slide = Some((*id, on_screen.0 - touch.from.0));
                self.draw();
            }
        }
    }

    pub fn finger_up(&mut self, id: i32, time: f64) {
        let Some(touch) = self.touch.take_if(|t| t.id == id) else { return };
        match touch.does {
            Does::Rest => {
                self.click();
                self.release();
            }
            Does::Hold => self.release(),
            Does::Pull(pull) => self.let_go(&pull, time, false),
            Does::List(_, pull) => self.glide(-pull.speed(time)),
            Does::Stop => self.glide(0.0),
            Does::Fold(id) => self.let_go_of_card(id),
            Does::Slide(_) => self.let_go_of_row(),
            Does::Side | Does::Month | Does::Nothing => {}
        }
    }

    /// The list is here now, in rows, exactly under the finger.
    fn move_list(&mut self, to: f64) {
        let last = self.picker.last_first_row() as f64;
        let inside = to.clamp(0.0, last);
        self.motion.scroll.hold(inside + (to - inside) * TOUGH);
        self.show_from(inside);
        self.draw();
    }

    /// The finger let go of the list: it goes on for a while, and stops at a whole row.
    fn glide(&mut self, speed: f64) {
        let now = self.now();
        let to = (self.motion.scroll.value + speed * GLIDE).clamp(0.0, self.picker.last_first_row() as f64);
        self.show_from(to);
        self.motion.scroll.speed = speed;
        self.motion.scroll.go(self.picker.first_row() as f64, self.feels.open, now);
        self.motion.scroll.moving = true;
        self.draw();
    }

    fn show_from(&mut self, row: f64) {
        self.picker.show_from(row.round() as usize);
        let (column, row) = self.picker.position();
        self.motion.column.hold(column);
        self.motion.row.hold(row);
    }

    /// The compositor took the finger for something of its own. As if it had never been there.
    pub fn finger_cancelled(&mut self) {
        let Some(touch) = self.touch.take() else { return };
        match touch.does {
            Does::Pull(pull) => self.let_go(&pull, 0.0, true),
            Does::Hold => self.forget_held(),
            Does::List(..) | Does::Stop => self.glide(0.0),
            Does::Slide(_) => {
                self.notices.slide = None;
                self.draw();
            }
            _ => {}
        }
    }

    fn finger_does(&mut self, does: Does) {
        if let Some(touch) = &mut self.touch {
            touch.does = does;
        }
    }

    fn finger_is_on(&self) -> On {
        let at = self.pointer();
        if self.has_card() {
            On::Card
        } else if !self.is_open() {
            On::Closed
        } else if self.tab_at(at).is_some() {
            On::Tabs
        } else if self.layout.is_player(at) {
            On::Player
        } else if let Some(id) = self.pointed_message() {
            On::Message(id)
        } else if self.page == Page::Calendar && self.picker.places.is_below_top(at.1) {
            On::Month
        } else if self.picker.places.at(at).is_some() {
            On::Programs
        } else {
            On::Panel
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finger_does_one_thing() {
        assert_eq!(way(On::Closed, 5.0, 8.0), None, "a tap is never quite still");
        for (on, side, down, does) in [
            (On::Closed, 3.0, 20.0, Way::Pull),
            (On::Closed, 3.0, -20.0, Way::Nothing),
            (On::Closed, -20.0, 5.0, Way::Side),
            (On::Card, 3.0, 20.0, Way::Pull),
            (On::Card, 3.0, -20.0, Way::Fold),
            (On::Card, -20.0, 5.0, Way::Fold),
            (On::Message(7), 20.0, 3.0, Way::Slide(7)),
            (On::Message(7), 3.0, 20.0, Way::List),
            (On::Programs, 0.0, -20.0, Way::List),
            (On::Programs, 0.0, 20.0, Way::List),
            (On::Programs, 20.0, 0.0, Way::Nothing),
            (On::Player, 20.0, 3.0, Way::Side),
            (On::Player, 3.0, -20.0, Way::Pull),
            (On::Panel, 3.0, -20.0, Way::Pull),
            (On::Panel, 3.0, 20.0, Way::Nothing),
        ] {
            assert_eq!(way(on, side, down), Some(does), "{on:?} {side} {down}");
        }
    }
}
