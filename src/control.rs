//! Every function of the island has a name. Keys, scripts and Umbriel call them with `island msg NAME`.
//!
//! To add one: a line in `FUNCTIONS` and a branch in `App::call`. A test checks that both agree.

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::process::exit;
use std::time::Duration;
use std::{env, fs};

use serde_json::json;

use crate::app::App;
use crate::config::Place;
use crate::message::{Kind, Tone};
use crate::music::Way;
use crate::page::Page;

pub const FUNCTIONS: &[(&str, &str)] = &[
    ("open", "open the panel, ready to type"),
    ("close", "back to a clock"),
    ("toggle", "open or close"),
    ("type", "open and search for this"),
    ("apps", "show programs as: icons, list, or nothing to change"),
    ("tint", "colour the icons like the wallpaper: on, off, or nothing to change"),
    ("look", "the clock's figures: clean or dots"),
    ("place", "where the clock stays: follow, visit, top, or nothing for the next one"),
    ("sit", "short for place: on is follow, off is top"),
    ("volume", "up, down, mute or a number; up and down take a number too; nothing says how loud it is"),
    ("output", "where the sound comes out: a NAME or next; nothing lists them"),
    ("brightness", "up, down or a number, like volume"),
    ("battery", "show how full it is, and whether the charger is in"),
    (
        "music",
        "toggle, play, pause, next, previous, jump SECONDS (or +10, -10), open (its program); nothing says what plays",
    ),
    (
        "notifications",
        "open (the list), clear, close (the one that shows), press NUMBER BUTTON, quiet on, off or MINUTES; nothing says how many there are",
    ),
    (
        "watched",
        "say which programs use the microphone or a camera, or see the screen; go NAME: to its window",
    ),
    ("page", "open the panel with: programs, wifi, bluetooth, sound or messages"),
    ("wifi", "on, off, look, join NAME, password (it asks for it), leave; nothing says how it is"),
    ("bluetooth", "on, off, look, connect NAME, disconnect NAME, yes, no; nothing says how it is"),
    ("timer", "a time and a name, like 10 min tea; or stop, pause, resume, with a name if there are several"),
    ("session", "lock, sleep, hibernate, logout, restart or shutdown, without asking twice"),
    ("reload", "read the settings and colours again, and look at the battery"),
    ("state", "say how it is, for scripts"),
    ("touch", "pretend a finger on the touchscreen, for tests: d X Y SECONDS, m X Y SECONDS, u SECONDS, c"),
    ("finger", "pretend a swipe, for tests: b FINGERS, u DX DY SECONDS, e CANCELLED SECONDS"),
    ("help", "this list"),
    ("quit", "stop"),
];

/// "on" and "off" in this function's own words. Nothing means the other way round.
fn switch(text: &str, now: bool, on: &str, off: &str) -> Result<bool, String> {
    match text {
        "" => Ok(!now),
        t if t == on => Ok(true),
        t if t == off => Ok(false),
        _ => Err(format!("takes {on}, {off} or nothing")),
    }
}

impl App {
    /// Do what one line says. Returns the answer.
    pub fn call(&mut self, line: &str) -> String {
        match self.try_call(line.trim()) {
            Ok(answer) => answer,
            Err(problem) => format!("error: {problem}"),
        }
    }

    fn try_call(&mut self, line: &str) -> Result<String, String> {
        let (name, rest) = line.split_once(' ').unwrap_or((line, ""));
        if self.lost && ["open", "toggle", "type", "page"].contains(&name) {
            return Err("there is no screen to open on".into());
        }
        if ["open", "toggle", "type", "page"].contains(&name) {
            self.come_here();
        }
        match name {
            "open" => self.show(true, None),
            "close" => self.show(false, None),
            "toggle" => self.show(!self.is_open(), None),
            "type" => {
                self.show(true, None);
                self.search(rest.into());
            }
            "apps" => self.set_view(switch(rest, self.grid, "icons", "list")?),
            "tint" => self.set_tint(switch(rest, self.tinted, "on", "off")?),
            "look" => self.dots = switch(rest, self.dots, "dots", "clean")?,
            "place" => {
                let place = if rest.is_empty() { Some(self.place.next()) } else { Place::named(rest) };
                self.set_place(place.ok_or("takes follow, visit, top or nothing")?);
            }
            "sit" => {
                let sit = switch(rest, self.place == Place::Follow, "on", "off")?;
                self.set_place(if sit { Place::Follow } else { Place::Top });
            }
            "volume" => return self.call_level(Kind::Volume, rest),
            "brightness" => return self.call_level(Kind::Brightness, rest),
            "output" => return self.call_output(rest),
            "battery" => return self.call_battery(),
            "music" => return self.call_music(rest),
            "notifications" => return self.call_notices(rest),
            "page" => {
                let names = Page::ALL.map(|p| p.names().0);
                let page = Page::ALL.into_iter().find(|p| p.names().0 == rest);
                let page = page.ok_or_else(|| format!("takes one of {}", names.join(", ")))?;
                self.show(true, None);
                self.turn_to(page);
            }
            "wifi" => return self.call_wifi(rest),
            "bluetooth" => return self.call_bluetooth(rest),
            "reload" => {
                if let Some(battery) = &self.battery {
                    battery.look();
                }
                self.reload_config();
                self.reload_theme();
            }
            "finger" => self.finger(rest),
            "touch" => self.pretend_touch(rest),
            "watched" => return self.call_watched(rest),
            "session" => return self.call_session(rest),
            "timer" => return self.call_timer(rest),
            "state" => return Ok(self.state()),
            "help" => {
                let lines: Vec<String> = FUNCTIONS.iter().map(|(n, what)| format!("{n:10} {what}")).collect();
                return Ok(lines.join("\n"));
            }
            "quit" => self.quit = true,
            _ => return Err(format!("no function called {name:?}; try: island msg help")),
        }
        self.draw();
        Ok("ok".into())
    }

    /// The same words `fingers.rs` uses for real swipes. Anything odd is ignored.
    pub fn finger(&mut self, line: &str) {
        let numbers = line.split(' ').skip(1).filter_map(|n| n.parse().ok());
        let numbers: Vec<f64> = numbers.filter(|n: &f64| n.is_finite()).collect();
        match (line.as_bytes().first(), &numbers[..]) {
            (Some(b'b'), [fingers]) => self.swipe_begins(*fingers as u32),
            (Some(b'u'), [side, down, time]) => self.swipe_moves(*side, *down, *time),
            (Some(b'e'), [cancelled, time]) => self.swipe_ends(*cancelled == 1.0, *time),
            _ => {}
        }
    }

    /// A finger at a place on the screen. Anything odd is ignored.
    fn pretend_touch(&mut self, line: &str) {
        let numbers = line.split(' ').skip(1).filter_map(|n| n.parse().ok());
        let numbers: Vec<f64> = numbers.filter(|n: &f64| n.is_finite()).collect();
        let corner = self.on_screen((0.0, 0.0));
        let here = |x: f64, y: f64| (x - corner.0, y - corner.1);
        match (line.as_bytes().first(), &numbers[..]) {
            (Some(b'd'), [x, y, _]) => self.finger_down(0, here(*x, *y)),
            (Some(b'm'), [x, y, time]) => self.finger_moves(0, here(*x, *y), *time),
            (Some(b'u'), [time]) => self.finger_up(0, *time),
            (Some(b'c'), _) => self.finger_cancelled(),
            _ => {}
        }
    }

    fn state(&mut self) -> String {
        let now = self.now();
        self.motion.tick(now);
        let found: Vec<&str> = self.picker.shown().take(5).map(|a| a.name.as_str()).collect();
        json!({
            "open": self.motion.open.value,
            "x": self.motion.x.value,
            "y": self.motion.y.value,
            "screen": self.here,
            "hidden": self.is_hidden(),
            "place": self.place.names().0,
            "keyboard": self.input.focused,
            "page": format!("{:?}", self.page).to_lowercase(),
            "tabs": self.tabs().iter().map(|p| format!("{p:?}").to_lowercase()).collect::<Vec<_>>(),
            "day": self.day_for_scripts(),
            "says": self.day_for_scripts().map(|_| self.day_in_words()),
            // Never a password.
            "query": if self.asking.is_some() { "" } else { &self.picker.query },
            "asking": self.asking.as_ref().map(|a| &a.name),
            "found": found,
            "chosen": self.picker.chosen,
            "grid": self.grid,
            "tint": self.tinted,
            "accent": self.theme.accent,
            "pictures": !self.icons_are_coming(),
            "width": (self.shape.width + self.marks_width()).round(),
            "height": self.shape.height.round(),
            "message": self.messages.shown().map(Kind::name),
            "volume": self.level(Kind::Volume).map(|l| (l.0 * 100.0).round()),
            "muted": self.level(Kind::Volume).map(|l| l.1 == Tone::Muted),
            "brightness": self.level(Kind::Brightness).map(|l| (l.0 * 100.0).round()),
            "battery": self.power.map(|p| p.percent),
            "plugged": self.power.map(|p| p.plugged),
            "music": self.music.player.as_ref().map(|p| json!({
                "player": p.name,
                "playing": p.playing,
                "title": p.title,
                "artist": p.artist,
                "position": p.position(std::time::Instant::now()),
                "length": p.length,
                "shown": self.shown_player(),
                "window": match self.way_to_player() { Some(Way::Window(id)) => Some(id), _ => None },
            })),
            "cover": self.music.covers.as_ref().is_some_and(|c| c.now.is_some()),
            "bars": self.music.is_listening().then_some(self.music.levels),
            // The kinds, not the programs: scripts may write this down.
            "watched": self.users.iter().map(|u| u.kind.name()).collect::<Vec<_>>(),
            "notifications": self.notices_state(),
            "timers": self.timers.state(),
            "drawn": self.frames.drawn,
            "frames": self.frames.shown,
            "late": self.frames.late,
            "trouble": self.trouble,
            // Waits for a second press.
            "armed": self.session.pressed().filter(|p| !p.1).map(|p| p.0.name()),
        })
        .to_string()
    }
}

/// `$ISLAND_SOCKET`, or one for every screen session.
pub fn socket() -> String {
    env::var("ISLAND_SOCKET").unwrap_or_else(|_| {
        let part = |name: &str| env::var(name).unwrap_or_default();
        format!("{}/island-{}.sock", part("XDG_RUNTIME_DIR"), part("WAYLAND_DISPLAY"))
    })
}

pub fn listen() -> std::io::Result<UnixListener> {
    let _ = fs::remove_file(socket()); // left behind by a crash; main has checked that nobody answers
    let listener = UnixListener::bind(socket())?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

/// `island msg …`: pass the words to the running island and print its answer.
pub fn message(words: &[String]) -> ! {
    let mut line = words.join(" ");
    // Not as a word of the command: everybody on the computer can read those.
    if line == "wifi password" {
        let mut password = String::new();
        let _ = std::io::stdin().read_line(&mut password);
        line = format!("{line} {}", password.trim_end_matches(['\n', '\r']));
    }
    let ask = || -> std::io::Result<String> {
        let mut stream = UnixStream::connect(socket())?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        stream.write_all(format!("{line}\n").as_bytes())?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer)?;
        Ok(answer)
    };
    match ask() {
        Ok(answer) => {
            println!("{answer}");
            exit(if answer.starts_with("error:") { 2 } else { 0 })
        }
        Err(e) => {
            eprintln!("the island is not running ({e})");
            exit(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_know_their_words() {
        assert_eq!(switch("icons", false, "icons", "list"), Ok(true));
        assert_eq!(switch("", true, "on", "off"), Ok(false));
        assert!(switch("maybe", true, "on", "off").is_err());
    }

    #[test]
    fn every_function_in_the_list_exists() {
        let code = include_str!("control.rs");
        for (name, _) in FUNCTIONS {
            assert!(code.contains(&format!("            \"{name}\" => ")), "{name}");
        }
    }
}
