//! Timers. Typed in the search field ("tea 10 min"), a thin line under the resting clock, the time left on the
//! open panel, and a message when they are over.
//!
//! They count with the clock that goes on while the computer sleeps, and that nobody can set. So a timer
//! that ended meanwhile is said on waking. The list is kept until the computer restarts: a new island goes
//! on with it.

use std::env;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::app::App;
use crate::apps;
use crate::chime::{self, Ringing};
use crate::clock;
use crate::notice::Notice;
use crate::page::Page;

/// One that ended longer ago, while the computer slept, is only said: nobody waits for it any more.
const MISSED: f64 = 120.0;
const LONGEST: f64 = 24.0 * 3600.0;
/// So many at once.
const MOST: usize = 9;
/// Messages of other programs count up from 1, ours come from the other end.
const FIRST_ID: u32 = u32::MAX - 1000;

/// What Enter on a row does.
#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    Start(f64, String),
    /// Hold it, or go on.
    Toggle(u32),
    Stop(u32),
    /// Only the word was typed: the field waits for a time.
    Ask,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Timer {
    id: u32,
    name: String,
    length: f64,
    /// When it is over. While it is held: how much is left.
    ends: f64,
    held: bool,
}

impl Timer {
    fn left(&self, now: f64) -> f64 {
        (if self.held { self.ends } else { self.ends - now }).clamp(0.0, self.length)
    }

    /// "tea", or how long it was.
    fn called(&self) -> String {
        if self.name.is_empty() { spoken(self.length) } else { self.name.clone() }
    }

    fn save(&self) -> Value {
        json!({"name": self.name, "length": self.length, "ends": self.ends, "held": self.held})
    }

    fn load(value: &Value, id: u32) -> Option<Timer> {
        let number = |key: &str| value[key].as_f64().filter(|n| n.is_finite());
        let (length, ends) = (number("length")?, number("ends")?);
        let name = value["name"].as_str()?.to_string();
        (0.0..=LONGEST).contains(&length).then_some(Timer {
            id,
            name,
            length,
            ends,
            held: value["held"] == true,
        })
    }
}

/// Seconds since the computer started, those it slept included.
fn boottime() -> f64 {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: the call only writes to the variable it is given.
    unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut t) };
    t.tv_sec as f64 + t.tv_nsec as f64 / 1e9
}

/// "1 h 20 min", "5 min 30 s"
fn spoken(seconds: f64) -> String {
    let all = seconds.round() as u64;
    let parts = [(all / 3600, "h"), (all / 60 % 60, "min"), (all % 60, "s")];
    let said: Vec<String> = parts.iter().filter(|p| p.0 > 0).map(|(n, unit)| format!("{n} {unit}")).collect();
    said.join(" ")
}

/// "4:12", "1:05:00". Rounded up: the full time is seen first, and 0:00 only at the end.
pub fn figures(left: f64) -> String {
    let all = left.ceil() as u64;
    let (h, m, s) = (all / 3600, all / 60 % 60, all % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// Seconds in one of this unit. The beginning of the word is enough, so the row stays while it is typed.
fn unit(word: &str) -> Option<f64> {
    let is = |names: &[&str]| !word.is_empty() && names.iter().any(|n| n.starts_with(word));
    match () {
        _ if is(&["minutes", "mins"]) => Some(60.0),
        _ if is(&["hours", "hrs"]) => Some(3600.0),
        _ if is(&["seconds", "secs"]) => Some(1.0),
        _ => None,
    }
}

fn number(word: &str) -> Option<f64> {
    let plain = word.chars().all(|c| c.is_ascii_digit() || c == '.') && word.len() < 7;
    word.parse().ok().filter(|_| plain)
}

/// "10min", "1h20m", "5:30", "1:05:00"
fn piece(word: &str) -> Option<f64> {
    if word.contains(':') {
        let parts: Option<Vec<f64>> = word.split(':').map(number).collect();
        let parts = parts.filter(|p| p.len() < 4 && p[1..].iter().all(|n| *n < 60.0))?;
        return Some(parts.iter().fold(0.0, |all, n| all * 60.0 + n));
    }
    let (mut all, mut rest) = (0.0, word);
    while !rest.is_empty() {
        let digits = rest.find(|c: char| c.is_alphabetic())?;
        let letters = rest[digits..].find(|c: char| !c.is_alphabetic()).unwrap_or(rest.len() - digits);
        all += number(&rest[..digits])? * unit(&rest[digits..digits + letters])?;
        rest = &rest[digits + letters..];
    }
    (!word.is_empty()).then_some(all)
}

/// How long, and what for. None if these words are not about a time.
pub fn read(words: &str) -> Option<(f64, String)> {
    let (mut all, mut found, mut asked, mut bare) = (0.0, false, false, None);
    let mut name: Vec<&str> = vec![];
    let mut words = words.split_whitespace().peekable();
    while let Some(word) = words.next() {
        let small = word.to_lowercase();
        if small == "timer" && !asked {
            asked = true;
        } else if let Some(seconds) = piece(&small) {
            (all, found) = (all + seconds, true);
        } else if let Some(n) = number(&small) {
            if let Some(one) = words.peek().and_then(|next| unit(&next.to_lowercase())) {
                words.next();
                (all, found) = (all + n * one, true);
            } else if bare.is_none() {
                bare = Some(n);
            } else {
                name.push(word);
            }
        } else if small != "for" || !name.is_empty() {
            name.push(word);
        }
    }
    // Only after the word "timer" a number alone means minutes: "7" may be the beginning of 7-Zip.
    if !found {
        all = bare.filter(|_| asked)? * 60.0;
    }
    (1.0..=LONGEST).contains(&all).then(|| (all, name.join(" ")))
}

/// All that run, and what wakes the island when one is over.
pub struct Timers {
    list: Vec<Timer>,
    alarm: Option<OwnedFd>,
    file: PathBuf,
    next_id: u32,
}

impl Timers {
    /// With those that an earlier island left behind.
    pub fn new() -> Timers {
        let folder = env::var("XDG_RUNTIME_DIR").map_or_else(|_| env::temp_dir(), PathBuf::from);
        // SAFETY: a new descriptor that nobody else owns, or -1.
        let alarm = unsafe {
            let fd = libc::timerfd_create(libc::CLOCK_BOOTTIME, libc::TFD_NONBLOCK | libc::TFD_CLOEXEC);
            (fd >= 0).then(|| OwnedFd::from_raw_fd(fd))
        };
        let mut timers =
            Timers { list: vec![], alarm, file: folder.join("island-timers.json"), next_id: FIRST_ID };
        let text = std::fs::read_to_string(&timers.file).unwrap_or_default();
        let saved: Vec<Value> = serde_json::from_str(&text).unwrap_or_default();
        for value in saved.iter().take(MOST) {
            timers.next_id += 1;
            timers.list.extend(Timer::load(value, timers.next_id));
        }
        timers.set_alarm();
        timers
    }

    pub fn fd(&self) -> RawFd {
        self.alarm.as_ref().map_or(-1, |a| a.as_raw_fd())
    }

    /// The one that is over first. Those that are held come last.
    fn nearest(&self) -> Option<&Timer> {
        let now = boottime();
        let order = |t: &&Timer| (t.held, (t.left(now) * 1000.0) as u64);
        self.list.iter().min_by_key(order)
    }

    /// What there is to see of it: which part is left, how many seconds, whether it is held, its name.
    pub fn seen(&self) -> Option<(f64, f64, bool, &str)> {
        let timer = self.nearest()?;
        let left = timer.left(boottime());
        Some((left / timer.length, left, timer.held, &timer.name))
    }

    pub fn state(&self) -> Value {
        let now = boottime();
        self.list
            .iter()
            .map(|t| json!({"name": t.name, "length": t.length, "left": t.left(now), "paused": t.held}))
            .collect()
    }

    /// Something changed: keep it, and be woken for the next end.
    fn changed(&mut self) {
        let all: Value = self.list.iter().map(Timer::save).collect();
        let new = self.file.with_extension("new");
        let saved = std::fs::write(&new, all.to_string()).and_then(|()| std::fs::rename(&new, &self.file));
        if let Err(e) = saved {
            eprintln!("island: timers cannot be kept: {e}");
        }
        self.set_alarm();
    }

    fn set_alarm(&self) {
        let ends = self.list.iter().filter(|t| !t.held).map(|t| t.ends).fold(f64::MAX, f64::min);
        // Zero is no alarm. One in the past rings at once.
        let ends = if ends == f64::MAX { 0.0 } else { ends.max(0.001) };
        let at = libc::timespec { tv_sec: ends as i64, tv_nsec: (ends.fract() * 1e9) as i64 };
        let never = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        let alarm = libc::itimerspec { it_interval: never, it_value: at };
        // SAFETY: reads one variable that outlives the call.
        unsafe { libc::timerfd_settime(self.fd(), libc::TFD_TIMER_ABSTIME, &alarm, std::ptr::null_mut()) };
    }

    fn start(&mut self, length: f64, name: String) -> Result<(), String> {
        if self.list.len() >= MOST {
            return Err(format!("{MOST} timers run already"));
        }
        self.next_id += 1;
        self.list.push(Timer { id: self.next_id, name, length, ends: boottime() + length, held: false });
        self.changed();
        Ok(())
    }

    fn hold(&mut self, id: u32, held: bool) {
        let now = boottime();
        if let Some(timer) = self.list.iter_mut().find(|t| t.id == id && t.held != held) {
            timer.ends = if held { timer.left(now) } else { now + timer.ends };
            timer.held = held;
            self.changed();
        }
    }

    fn stop(&mut self, id: u32) {
        self.list.retain(|t| t.id != id);
        self.changed();
    }

    /// Take out those that are over.
    fn over(&mut self) -> Vec<Timer> {
        let now = boottime();
        let (over, on): (Vec<_>, Vec<_>) = self.list.drain(..).partition(|t| !t.held && t.ends <= now);
        self.list = on;
        if !over.is_empty() {
            self.changed();
        }
        over
    }

    /// The rows for what is typed.
    fn rows(&self, query: &str) -> Vec<apps::App> {
        let row = |name: String, wish| apps::App { name, timer: Some(wish), ..Default::default() };
        if let Some((seconds, name)) = read(query) {
            let what = if name.is_empty() { String::new() } else { format!(": {name}") };
            return vec![row(format!("Start {}{what}", spoken(seconds)), Wish::Start(seconds, name))];
        }
        let typed = query.trim().to_lowercase();
        if typed.len() < 2 || !"timer".starts_with(&typed) {
            return vec![];
        }
        let mut rows = vec![];
        for timer in &self.list {
            let first = if timer.held { "Go on with" } else { "Pause" };
            rows.push(row(format!("{first} {}", timer.called()), Wish::Toggle(timer.id)));
            rows.push(row(format!("Stop {}", timer.called()), Wish::Stop(timer.id)));
        }
        if rows.is_empty() {
            rows.push(row("Timer".into(), Wish::Ask));
        }
        rows
    }
}

impl App {
    /// The rows about timers for what is in the field. Everything else stays as it is. They stand among the
    /// programs: a search in another page is for what that page has.
    pub fn offer_timers(&mut self) {
        let rows = match self.page {
            Page::Programs => self.timers.rows(&self.picker.query),
            _ => vec![],
        };
        self.picker.apps.retain(|a| a.timer.is_none());
        self.picker.apps.extend(rows);
    }

    pub fn press_timer(&mut self, wish: Wish) {
        let done = match wish {
            Wish::Start(seconds, name) => self.timers.start(seconds, name).map(|()| self.show(false, None)),
            Wish::Ask => return self.search("timer ".into()),
            Wish::Toggle(id) => {
                let held = self.timers.list.iter().any(|t| t.id == id && t.held);
                self.timers.hold(id, !held);
                Ok(())
            }
            Wish::Stop(id) => {
                self.timers.stop(id);
                Ok(())
            }
        };
        self.renew_timers();
        self.trouble = done.err();
        self.draw();
    }

    /// The list is open and other timers run than before.
    fn renew_timers(&mut self) {
        if self.is_open() && self.picker.apps.iter().any(|a| a.timer.is_some()) {
            let chosen = self.picker.chosen;
            self.offer_timers();
            self.picker.search();
            self.picker.choose(chosen as isize);
            self.place_highlight();
        }
    }

    /// The alarm rang.
    pub fn hear_timers(&mut self) {
        let mut rung = [0u8; 8];
        // SAFETY: reads at most as many bytes as there is room for.
        unsafe { libc::read(self.timers.fd(), rung.as_mut_ptr().cast(), rung.len()) };
        let over = self.timers.over();
        if over.is_empty() {
            return;
        }
        let now = boottime();
        let ring: Vec<u32> = over.iter().filter(|t| now - t.ends < MISSED).map(|t| t.id).collect();
        for timer in over {
            let (title, body) = match timer.name.is_empty() {
                true => (format!("{} are over", spoken(timer.length)), String::new()),
                false => (timer.name.clone(), format!("{} are over", spoken(timer.length))),
            };
            self.say(Notice {
                id: timer.id,
                at: clock::seconds(),
                program: "Timer".into(),
                title,
                body,
                urgent: true, // it stays until it was seen
                ..Default::default()
            });
        }
        if self.timers_ring && !ring.is_empty() {
            self.ring(ring, chime::TIMES);
        }
        self.renew_timers();
        self.draw();
    }

    fn ring(&mut self, mut ids: Vec<u32>, times: u32) {
        ids.extend(self.ringing.take().into_iter().flat_map(|r| r.ids));
        let started = Ringing::start(ids, self.config.timer.sound.file().as_deref(), times);
        self.ringing = started.map_err(|e| eprintln!("island: the timer cannot ring: {e}")).ok();
    }

    /// The message has been put away or read, or the panel is open: somebody is there.
    pub fn stop_ringing_when_seen(&mut self) {
        let awaited = |r: &Ringing| r.ids.iter().any(|id| self.notices.stage.awaits(*id));
        if self.ringing.as_ref().is_some_and(|r| !awaited(r)) {
            self.ringing = None;
        }
    }

    /// Switched on it is heard once, so you know what to listen for.
    pub fn set_timer_sound(&mut self, on: bool) {
        (self.timers_ring, self.remembered.silent_timers) = (on, !on);
        self.remembered.save();
        self.ringing = None;
        if on {
            self.ring(vec![], 1);
        }
    }

    /// Draw when there is something new to see: every second on the open panel, else when the line is a
    /// pixel shorter. Returns when to look again.
    pub fn timer_alarm(&mut self, now: f64) -> f64 {
        let Some((part, left, held, _)) = self.timers.seen().filter(|_| !self.is_hidden()) else {
            self.timer_drawn = None;
            return f64::MAX;
        };
        let length = left / part.max(1e-9);
        let step = match () {
            _ if self.motion.open.value > 0.5 => 1.0,
            _ if !self.config.timer.line => {
                self.timer_drawn = None;
                return f64::MAX;
            }
            _ => (length / (self.layout.timer_line() * self.main.scale)).max(0.25),
        };
        let place = ((left / step).ceil() as u64, held);
        if self.timer_drawn.replace(place).is_some_and(|before| before != place) {
            self.draw();
        }
        if held { f64::MAX } else { now + (left - (place.0 as f64 - 1.0) * step).max(0.0) + 0.005 }
    }

    pub fn call_timer(&mut self, words: &str) -> Result<String, String> {
        let (first, name) = words.trim().split_once(' ').unwrap_or((words.trim(), ""));
        if !matches!(first, "stop" | "pause" | "resume") {
            let (seconds, name) = read(&format!("timer {words}")).ok_or("takes a time, like: 10 min tea")?;
            self.timers.start(seconds, name)?;
            self.draw();
            return Ok("ok".into());
        }
        let called = |t: &&Timer| t.called().to_lowercase() == name.trim().to_lowercase();
        let one = if name.is_empty() { self.timers.nearest() } else { self.timers.list.iter().find(called) };
        let id = one.map(|t| t.id).ok_or("there is no such timer")?;
        match first {
            "stop" => self.timers.stop(id),
            _ => self.timers.hold(id, first == "pause"),
        }
        self.renew_timers();
        self.draw();
        Ok("ok".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_read_as_people_write_them() {
        let good = |words: &str, seconds: f64, name: &str| {
            assert_eq!(read(words), Some((seconds, name.to_string())), "{words}");
        };
        good("10 min", 600.0, "");
        good("10m", 600.0, "");
        good("10 minu", 600.0, "");
        good("1h 20m", 4800.0, "");
        good("1h20m", 4800.0, "");
        good("1.5 hours", 5400.0, "");
        good("90s", 90.0, "");
        good("5:30", 330.0, "");
        good("1:05:00", 3900.0, "");
        good("timer 10", 600.0, "");
        good("Timer for 3 min green Tea", 180.0, "green Tea");
        good("tea 4 min", 240.0, "tea");
        good("24h", 86400.0, "");
    }

    #[test]
    fn other_words_are_left_alone() {
        for words in [
            "", "7", "7zip", "firefox", "timer", "0 min", "25 h", "min", "5:99", "1:2:3:4", "nan min", "::",
            "10 é", "é5m",
        ] {
            assert_eq!(read(words), None, "{words}");
        }
    }

    #[test]
    fn the_full_time_is_seen_first_and_zero_last() {
        assert_eq!([600.0, 599.2, 0.1, 0.0].map(figures), ["10:00", "10:00", "0:01", "0:00"]);
        assert_eq!(figures(3900.0), "1:05:00");
        assert_eq!((spoken(4800.0), spoken(330.0)), ("1 h 20 min".into(), "5 min 30 s".into()));
    }

    #[test]
    fn a_held_timer_keeps_what_is_left() {
        let timer = Timer { id: 1, name: String::new(), length: 60.0, ends: 100.0, held: false };
        assert_eq!((timer.left(70.0), timer.left(200.0), timer.left(0.0)), (30.0, 0.0, 60.0));
        assert_eq!(Timer { ends: 30.0, held: true, ..timer.clone() }.left(5000.0), 30.0);
        assert_eq!(Timer::load(&timer.save(), 1), Some(timer));
        assert_eq!(Timer::load(&json!({"name": "x", "length": -4, "ends": 1}), 1), None);
    }
}
