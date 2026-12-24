//! Volume, brightness and battery on the island: hearing about changes, showing them, and changing the
//! first two with functions, a click, a drag or two fingers.

use crate::app::App;
use crate::battery::{News, news};
use crate::layout::Spot;
use crate::message::{Kind, Tone};
use crate::page::{Act, Page};
use crate::picker::steps;
use crate::sound::Loudness;

/// A headset that has just connected gets its own volume a moment later. Nobody changed anything.
const SETTLING: f64 = 1.5;
/// Points of finger travel for one percent. A notch of a mouse wheel is 15 points.
const PERCENT: f64 = 3.0;

fn percent(level: f64) -> i64 {
    (level * 100.0).round() as i64
}

/// The level these words ask for: "up", "down 1", "40", "40%". `now` and the answer are 1 at 100%.
fn wanted(words: &str, now: f64, step: f64) -> Result<f64, String> {
    let mut words = words.split_whitespace();
    let (first, second) = (words.next().unwrap_or(""), words.next());
    let number = |text: &str| -> Result<f64, String> {
        let number: Option<f64> = text.trim_end_matches('%').parse().ok();
        number.filter(|n| n.is_finite() && *n >= 0.0).ok_or("takes up, down or a number".into())
    };
    let step = second.map_or(Ok(step), number)?;
    let now = percent(now) as f64;
    let wanted = match first {
        // Another program may have gone above 100. Up does not jump back down from there.
        "up" => (now + step).min(now.max(100.0)),
        "down" => now - step,
        _ => number(first)?.min(100.0),
    };
    Ok(wanted.max(0.0) / 100.0)
}

/// Did somebody change the volume of the output in use?
fn is_change(before: Option<&Loudness>, after: &Loudness) -> bool {
    before.is_some_and(|b| {
        b.output == after.output && (percent(b.level), b.muted) != (percent(after.level), after.muted)
    })
}

impl App {
    /// How full it is, and how it should look.
    pub fn level(&self, kind: Kind) -> Option<(f64, Tone)> {
        match kind {
            Kind::Volume => {
                self.loudness.as_ref().map(|l| (l.level, if l.muted { Tone::Muted } else { Tone::Plain }))
            }
            Kind::Brightness => self.light.map(|l| (l, Tone::Plain)),
            Kind::Battery => self.power.map(|p| {
                let low = self.config.messages.low.iter().any(|level| p.percent <= *level);
                let tone = match (p.plugged, low) {
                    (true, _) => Tone::Plugged,
                    (false, true) => Tone::Low,
                    (false, false) => Tone::Plain,
                };
                (p.percent as f64 / 100.0, tone)
            }),
        }
    }

    /// The sound server had something to say.
    pub fn hear(&mut self) {
        let Some(news) = self.sound.as_ref().and_then(|s| s.read()) else { return };
        let now = self.now();
        let outputs = self.sound.as_ref().map(|s| s.outputs()).unwrap_or_default();
        if outputs != self.sound_outputs {
            self.sound_outputs = outputs;
            if self.page == Page::Sound {
                self.refresh_page();
            }
        }
        let row = self.level(Kind::Volume);
        let before = std::mem::replace(&mut self.loudness, news);
        if self.page == Page::Sound && self.level(Kind::Volume) != row {
            self.refresh_page();
        }
        let Some(after) = &self.loudness else { return };
        if before.as_ref().is_none_or(|b| b.output != after.output) {
            self.sound_settles = now + SETTLING;
        } else if is_change(before.as_ref(), after) && now >= self.sound_settles {
            self.show_level(Kind::Volume, before.map(|b| b.level), false);
        }
    }

    /// The backlight changed.
    pub fn see(&mut self) {
        let Some(after) = self.brightness.as_ref().and_then(|b| b.read()) else { return };
        let before = self.light.replace(after);
        if before.is_some_and(|b| percent(b) != percent(after)) {
            self.show_level(Kind::Brightness, before, false);
        }
    }

    /// The charger came or went, or the battery got emptier.
    pub fn feel(&mut self) {
        let after = self.battery.as_ref().and_then(|b| b.read());
        let before = std::mem::replace(&mut self.power, after);
        let Some(after) = after else { return };
        let settings = &self.config.messages;
        match news(before, after, &settings.low, &mut self.warned) {
            None => {}
            Some(News::Power) => self.show_level(Kind::Battery, None, false),
            Some(low) => {
                self.show_for(Kind::Battery, None, low == News::Critical, settings.low_seconds);
            }
        }
    }

    /// The function `battery`: show it, and say how it is.
    pub fn call_battery(&mut self) -> Result<String, String> {
        let power = self.power.ok_or("there is no battery")?;
        self.show_level(Kind::Battery, None, true);
        Ok(format!("{}{}", power.percent, if power.plugged { " plugged in" } else { "" }))
    }

    /// Let the bar move from `before` to where it is now, and show it for a moment.
    fn show_level(&mut self, kind: Kind, before: Option<f64>, on_top: bool) {
        self.show_for(kind, before, on_top, self.config.messages.seconds);
    }

    fn show_for(&mut self, kind: Kind, before: Option<f64>, on_top: bool, seconds: f64) {
        if kind == Kind::Volume && self.volume_row().is_some() {
            return self.refresh_page(); // it is in sight already
        }
        let (Some((level, _)), true) = (self.level(kind), self.config.messages.shows(kind)) else { return };
        let now = self.now();
        let beside = if kind == Kind::Battery { 1.0 } else { 0.0 };
        if self.motion.message.value < 0.1 {
            self.motion.beside.hold(beside);
        } else {
            self.motion.beside.go(beside, self.feels.close, now);
        }
        if self.messages.last() != Some(kind) || self.motion.message.value < 0.1 {
            self.motion.level.hold(before.unwrap_or(level));
        }
        self.motion.level.go(level, self.feels.level, now);
        self.messages.show(kind, on_top, now + seconds);
        self.motion.message.go(1.0, self.feels.open, now);
        self.draw();
    }

    /// Its time is over, or it was switched off.
    pub fn end_message(&mut self) {
        let now = self.now();
        self.motion.message.go(0.0, self.feels.close, now);
        if let Some(trouble) = self.brightness.as_ref().and_then(|b| b.trouble()) {
            self.trouble = Some(trouble);
            self.light = self.brightness.as_ref().and_then(|b| b.read()); // what it really is
        }
        self.draw();
    }

    /// Set a level and show it at once, without waiting for the answer.
    fn set_level(&mut self, kind: Kind, level: f64) {
        let before = self.level(kind).map(|l| l.0);
        match kind {
            Kind::Volume => {
                let (Some(sound), Some(now)) = (&self.sound, &mut self.loudness) else { return };
                if now.muted && level > now.level {
                    sound.mute(false); // louder means that you want to hear something
                    now.muted = false;
                }
                sound.set(level);
                now.level = level;
            }
            Kind::Brightness => {
                let Some(brightness) = &mut self.brightness else { return };
                self.light = Some(brightness.set(level));
            }
            Kind::Battery => return,
        }
        self.show_level(kind, before, true);
    }

    pub fn mute(&mut self) {
        let (Some(sound), Some(now)) = (&self.sound, &mut self.loudness) else { return };
        now.muted = !now.muted;
        sound.mute(now.muted);
        let level = now.level;
        self.show_level(Kind::Volume, Some(level), true);
    }

    /// The functions `volume` and `brightness`. Without words they only say how it is.
    pub fn call_level(&mut self, kind: Kind, words: &str) -> Result<String, String> {
        let missing = match kind {
            Kind::Volume => "there is no sound output",
            Kind::Brightness => "this screen's brightness cannot be set",
            Kind::Battery => "there is no battery",
        };
        let (now, _) = self.level(kind).ok_or(missing)?;
        match words.trim() {
            "" => self.show_level(kind, Some(now), true),
            "mute" if kind == Kind::Volume => self.mute(),
            words => self.set_level(kind, wanted(words, now, self.config.messages.step)?),
        }
        let (level, tone) = self.level(kind).ok_or(missing)?;
        Ok(format!("{}{}", percent(level), if tone == Tone::Muted { " muted" } else { "" }))
    }

    /// The pointer pressed. True when that was for the bar.
    pub fn press_level(&mut self) -> bool {
        // The battery has nothing to press; there, a click opens the panel as always.
        let shown = self.messages.shown().filter(|kind| *kind != Kind::Battery);
        let Some(kind) = shown.filter(|_| self.motion.message.value > 0.6) else {
            return false;
        };
        match self.layout.spot(self.on_island(), self.shape.width, self.is_open()) {
            Some(Spot::Bar(level)) => {
                (self.dragged, self.dragged_on_row) = (Some(kind), false);
                self.drag_to(kind, level);
            }
            Some(Spot::Symbol) if kind == Kind::Volume => self.mute(),
            Some(_) => {}
            None => return false,
        }
        true
    }

    /// The volume's own row on the page Sound, among those found.
    fn volume_row(&self) -> Option<usize> {
        let is_it = |n: &usize| self.rows.get(*n).is_some_and(|row| row.act == Act::Mute);
        self.picker.found.iter().position(is_it).filter(|_| self.is_open() && self.page == Page::Sound)
    }

    /// Left and Right belong to the volume while its row is the chosen one.
    pub fn volume_is_chosen(&self) -> bool {
        self.volume_row() == Some(self.picker.chosen)
    }

    /// The pointer pressed the bar on that row. True when that was for it.
    pub fn press_volume(&mut self) -> bool {
        let (from, to) = self.layout.row_bar();
        let x = self.pointer().0;
        let on_bar = (from - 8.0..=to + 8.0).contains(&x);
        if !on_bar || self.volume_row().is_none() || self.pointed_app() != self.volume_row() {
            return false;
        }
        (self.dragged, self.dragged_on_row) = (Some(Kind::Volume), true);
        self.drag_to(Kind::Volume, self.layout.along_row(x));
        true
    }

    /// The pointer or a finger is busy with the bar. One that only rests there does not count, or the
    /// bar would never leave.
    pub fn keep_message(&mut self) {
        self.messages.keep(self.now() + self.config.messages.seconds);
    }

    /// The pointer moved. True while it holds the bar.
    pub fn drag_level(&mut self) -> bool {
        self.keep_message();
        let Some(kind) = self.dragged else { return false };
        let level = match self.dragged_on_row {
            true => self.layout.along_row(self.pointer().0),
            false => self.layout.along(self.on_island().0, self.shape.width, self.is_open()),
        };
        self.drag_to(kind, level);
        true
    }

    /// Exactly under the finger.
    fn drag_to(&mut self, kind: Kind, level: f64) {
        let level = (level * 100.0).round() / 100.0;
        if self.level(kind).is_some_and(|l| percent(l.0) != percent(level)) {
            self.set_level(kind, level);
            self.motion.level.hold(level);
            self.draw();
        }
    }

    /// Two fingers over the closed island: up is more.
    pub fn scroll_level(&mut self, by: f64) {
        let kind = self.messages.shown().filter(|k| *k != Kind::Battery).unwrap_or(Kind::Volume);
        let more = steps(&mut self.scrolled, by, PERCENT) as f64;
        let Some((level, _)) = self.level(kind).filter(|_| more != 0.0) else { return };
        let level = percent(level) as f64;
        self.set_level(kind, (level + more).clamp(0.0, level.max(100.0)) / 100.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_become_levels() {
        let ask = |words: &str, now: f64| wanted(words, now, 5.0).map(percent);
        assert_eq!(ask("up", 0.302), Ok(35));
        assert_eq!(ask("up 1", 0.30), Ok(31));
        assert_eq!(ask("down", 0.03), Ok(0));
        assert_eq!(ask("40", 0.9), Ok(40));
        assert_eq!(ask("40%", 0.9), Ok(40));
        assert_eq!(ask("150", 0.9), Ok(100));
        assert_eq!((ask("up", 0.98), ask("up", 1.3), ask("down", 1.3)), (Ok(100), Ok(130), Ok(125)));
        for nonsense in ["loud", "nan", "inf", "-5", "up x", "up -3", "%"] {
            assert!(ask(nonsense, 0.5).is_err(), "{nonsense}");
        }
    }

    #[test]
    fn only_somebody_turning_the_knob_is_a_change() {
        let at = |level: f64, muted: bool, output: &str| Loudness {
            level,
            muted,
            output: std::ffi::CString::new(output).unwrap(),
        };
        let before = at(0.5, false, "speaker");
        assert!(is_change(Some(&before), &at(0.6, false, "speaker")));
        assert!(is_change(Some(&before), &at(0.5, true, "speaker")));
        assert!(!is_change(Some(&before), &at(0.501, false, "speaker")));
        assert!(!is_change(Some(&before), &at(0.9, false, "headphones")));
        assert!(!is_change(None, &before));
    }
}
