//! Lock, sleep, hibernate, log out, restart and shut down. They are found among the programs, by typing.
//!
//! All but logging out are logind's work, asked over the system bus. Each question has a short thread of its
//! own, so the island never waits, and nothing stays connected between two of them.
//!
//! Locking needs care: logind only passes the wish on, and says yes even when nobody listens. So the island
//! looks whether the screen really became locked, and says so when it did not. (Learned from mandara.)

use std::io::{self, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use std::{env, thread};

use crate::app::App;
use crate::apps;
use crate::bus::{Bus, Problem, Value, first};
use crate::page::Page;
use crate::players::quiet;
use crate::umbriel;

const NAME: &str = "org.freedesktop.login1";
const PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const SESSION: &str = "org.freedesktop.login1.Session";
/// The screen has to be locked by then.
const LOCKED_IN: Duration = Duration::from_secs(2);
/// The system may ask for a password first. Somebody has to type it.
const DECIDE: Duration = Duration::from_secs(120);
/// The second press counts this many seconds after the first, and until this many. Earlier is a double click.
const AGAIN: (f64, f64) = (0.3, 4.0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Lock,
    Sleep,
    Hibernate,
    LogOut,
    Restart,
    ShutDown,
}

use Action::*;

impl Action {
    const ALL: [Action; 6] = [Lock, Sleep, Hibernate, LogOut, Restart, ShutDown];

    pub fn name(self) -> &'static str {
        match self {
            Lock => "Lock",
            Sleep => "Sleep",
            Hibernate => "Hibernate",
            LogOut => "Log out",
            Restart => "Restart",
            ShutDown => "Shut down",
        }
    }

    /// Other words to find it by, in small letters.
    fn words(self) -> &'static str {
        match self {
            Lock => "screen",
            Sleep => "suspend",
            Hibernate => "sleep suspend",
            LogOut => "logout exit quit leave",
            Restart => "reboot",
            ShutDown => "shutdown poweroff power off turn off halt",
        }
    }

    /// What logind calls it.
    fn method(self) -> Option<&'static str> {
        match self {
            Lock | LogOut => None,
            Sleep => Some("Suspend"),
            Hibernate => Some("Hibernate"),
            Restart => Some("Reboot"),
            ShutDown => Some("PowerOff"),
        }
    }

    /// Open work would be lost.
    fn is_final(self) -> bool {
        matches!(self, LogOut | Restart | ShutDown)
    }

    fn sleeps(self) -> bool {
        matches!(self, Sleep | Hibernate)
    }

    /// In the list of programs.
    fn entry(self) -> apps::App {
        apps::App {
            name: self.name().into(),
            words: self.words().into(),
            action: Some(self),
            ..Default::default()
        }
    }
}

/// A program that asked the computer to wait.
#[derive(Clone, Debug, PartialEq)]
struct Block {
    /// "sleep", "shutdown", and others that do not matter here.
    what: Vec<String>,
    /// "Backup is in the way: copying your files"
    who: String,
}

impl Block {
    /// From what logind lists: what, who, why, how strictly, and two numbers. Most only want to be told.
    fn read(entry: &Value) -> Option<Block> {
        let all = entry.texts();
        let [what, who, why, mode] = all.as_slice() else { return None };
        mode.starts_with("block").then(|| Block {
            what: what.split(':').map(String::from).collect(),
            who: if why.is_empty() {
                format!("{who} is in the way")
            } else {
                format!("{who} is in the way: {why}")
            },
        })
    }

    fn stops(&self, action: Action) -> bool {
        let what = match action {
            Restart | ShutDown => "shutdown",
            Sleep | Hibernate => "sleep",
            Lock | LogOut => return false,
        };
        self.what.iter().any(|w| w == what)
    }
}

enum Answer {
    Can(Vec<Action>, Vec<Block>),
    Done,
    /// The screen stays open, and why.
    NotLocked(Action, String),
    Failed(Action, String),
}

/// The first press of something that asks twice.
#[derive(Clone, Copy, Debug)]
struct Armed {
    action: Action,
    at: f64,
    /// Locking was tried. It is known that the screen stays open.
    open: bool,
}

pub struct Session {
    answers: (Sender<Answer>, Receiver<Answer>),
    bell: UnixStream,
    theirs: UnixStream,
    can: Vec<Action>,
    blocks: Vec<Block>,
    armed: Option<Armed>,
    /// Asked for, and not answered yet.
    doing: Option<Action>,
}

impl Session {
    pub fn new() -> io::Result<Session> {
        let (bell, theirs) = UnixStream::pair()?;
        bell.set_nonblocking(true)?;
        Ok(Session {
            answers: channel(),
            bell,
            theirs,
            can: vec![LogOut],
            blocks: vec![],
            armed: None,
            doing: None,
        })
    }

    pub fn fd(&self) -> RawFd {
        self.bell.as_raw_fd()
    }

    /// Ask with a thread of its own. The answer rings the bell.
    fn ask(&self, question: impl FnOnce() -> Answer + Send + 'static) -> Result<(), String> {
        let (sender, bell) = (self.answers.0.clone(), self.theirs.try_clone());
        let mut bell = bell.map_err(|e| e.to_string())?;
        let thread = thread::Builder::new().name("session".into());
        let started = thread.spawn(move || {
            let _ = sender.send(question());
            let _ = bell.write(&[1]);
        });
        started.map(drop).map_err(|e| e.to_string())
    }

    /// The one that waits for a second press, or for an answer: then the second is true.
    pub fn pressed(&self) -> Option<(Action, bool)> {
        self.doing.map(|a| (a, true)).or(self.armed.map(|a| (a.action, false)))
    }
}

/// What this computer can do and who is in the way.
fn look() -> Answer {
    let look = || -> Result<(Vec<Action>, Vec<Block>), Problem> {
        let mut bus = Bus::connect(NAME)?;
        let mut can = vec![];
        for action in Action::ALL {
            let allowed = match action.method() {
                None => true,
                Some(method) => {
                    let answer = bus.ask(bus.call(PATH, MANAGER, &format!("Can{method}")))?;
                    // The others are ways to say: yes, but.
                    !matches!(first(answer).as_ref().and_then(|v| v.text()), None | Some("na" | "no"))
                }
            };
            if allowed {
                can.push(action);
            }
        }
        let list = first(bus.ask(bus.call(PATH, MANAGER, "ListInhibitors"))?);
        let Some(Value::Many(list)) = list else { return Ok((can, vec![])) };
        Ok((can, list.iter().filter_map(Block::read).collect()))
    };
    // Without logind there is still Umbriel to ask.
    let (can, blocks) = look().unwrap_or((vec![LogOut], vec![]));
    Answer::Can(can, blocks)
}

/// The path of the session that this island belongs to.
fn our_session(bus: &mut Bus) -> String {
    let mut named = || {
        let number = env::var("XDG_SESSION_ID").ok()?;
        let mut question = bus.call(PATH, MANAGER, "GetSession");
        question.body.push_param(number).ok()?;
        first(bus.ask(question).ok()?)?.text().map(String::from)
    };
    named().unwrap_or_else(|| format!("{PATH}/session/auto"))
}

/// Have the screen locked, and see that it is.
fn lock(bus: &mut Bus) -> Result<(), Problem> {
    let session = our_session(bus);
    bus.ask(bus.call(&session, SESSION, "Lock"))?;
    let until = Instant::now() + LOCKED_IN;
    loop {
        let mut question = bus.call(&session, "org.freedesktop.DBus.Properties", "Get");
        question.body.push_param2(SESSION, "LockedHint")?;
        if first(bus.ask(question)?).is_some_and(|v| v.yes()) {
            return Ok(());
        }
        if Instant::now() > until {
            return Err("nothing answered".into());
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn go(action: Action, lock_first: bool) -> Answer {
    let mut bus = match Bus::connect(NAME) {
        Ok(bus) => bus,
        Err(e) if action == Lock || lock_first => return Answer::NotLocked(action, e.to_string()),
        Err(e) => return Answer::Failed(action, e.to_string()),
    };
    if (action == Lock || lock_first)
        && let Err(e) = lock(&mut bus)
    {
        return Answer::NotLocked(action, e.to_string());
    }
    let Some(method) = action.method() else { return Answer::Done };
    let mut question = bus.call(PATH, MANAGER, method);
    // True: the system may ask for a password. It never goes over a program that is in the way.
    let asked = question.body.push_param(true).map_err(Problem::from);
    match asked.and_then(|()| bus.ask_for(question, DECIDE)) {
        Ok(_) => Answer::Done,
        Err(e) => Answer::Failed(action, e.to_string()),
    }
}

impl App {
    /// All programs, and after them what the computer itself can do.
    pub fn everything(&self) -> Vec<apps::App> {
        let mut all = apps::all();
        all.extend(self.actions());
        all
    }

    fn actions(&self) -> Vec<apps::App> {
        let can = if self.config.session.actions { self.session.can.as_slice() } else { &[] };
        can.iter().map(|action| action.entry()).collect()
    }

    /// The panel opens: see what is possible now.
    pub fn look_at_session(&mut self) {
        if self.config.session.actions {
            let _ = self.session.ask(look); // what was known before stays
        }
    }

    /// Enter, a click or a tap on one of them. What ends your work, or is in somebody's way, asks twice.
    pub fn press_action(&mut self, action: Action) {
        let now = self.now();
        // A held key says it once.
        if self.input.repeats || self.session.doing.is_some() {
            return;
        }
        let block = self.session.blocks.iter().find(|b| b.stops(action)).map(|b| b.who.clone());
        match self.session.armed.filter(|a| a.action == action) {
            Some(armed) if now - armed.at < AGAIN.0 => {}
            Some(armed) => self.do_action(action, armed.open),
            None if action.is_final() || block.is_some() => {
                self.session.armed = Some(Armed { action, at: now, open: false });
                self.trouble = block;
            }
            None => self.do_action(action, false),
        }
    }

    /// `open`: sleep although the screen is not locked.
    fn do_action(&mut self, action: Action, open: bool) {
        (self.session.armed, self.trouble) = (None, None);
        if action == LogOut {
            match umbriel::log_out() {
                Ok(()) => self.show(false, None),
                Err(e) => self.trouble = Some(format!("Umbriel would not log out: {e}")),
            }
            return;
        }
        let lock_first = action.sleeps() && self.config.session.lock_before_sleep && !open;
        match self.session.ask(move || go(action, lock_first)) {
            Ok(()) => self.session.doing = Some(action),
            Err(e) => self.trouble = Some(format!("{}: {e}", action.name())),
        }
    }

    /// Something else was meant. True if there was a first press.
    pub fn forget_press(&mut self) -> bool {
        let was = self.session.armed.take().is_some();
        if was {
            self.trouble = None;
        }
        was
    }

    /// Forget the first press in time. Returns when to look again.
    pub fn session_alarm(&mut self, now: f64) -> f64 {
        let Some(armed) = self.session.armed else { return f64::MAX };
        let until = armed.at + AGAIN.1;
        if now < until {
            return until;
        }
        self.forget_press();
        self.draw();
        f64::MAX
    }

    /// An answer has come.
    pub fn hear_session(&mut self) {
        quiet(&self.session.bell);
        while let Ok(answer) = self.session.answers.1.try_recv() {
            match answer {
                Answer::Can(can, blocks) => {
                    self.session.blocks = blocks;
                    if self.session.can != can {
                        self.session.can = can;
                        self.renew_actions();
                    }
                }
                Answer::Done => {
                    self.session.doing = None;
                    if self.is_open() {
                        self.show(false, None);
                    }
                }
                Answer::NotLocked(action, why) => {
                    self.session.doing = None;
                    self.say_trouble(format!("The screen is NOT locked: {why}"));
                    if action.sleeps() {
                        self.session.armed = Some(Armed { action, at: self.now(), open: true });
                    }
                }
                Answer::Failed(action, why) => {
                    self.session.doing = None;
                    self.say_trouble(format!("{}: {why}", action.name()));
                }
            }
        }
        self.draw();
    }

    /// Say it on the open panel, even when nobody has it open: a key of the user's own asked for this.
    fn say_trouble(&mut self, words: String) {
        if !self.is_open() {
            self.come_here();
            self.show(true, None);
        }
        self.trouble = Some(words);
    }

    /// The list is open and something became possible or impossible. The chosen one stays chosen.
    fn renew_actions(&mut self) {
        if self.page != Page::Programs || self.picker.apps.is_empty() {
            return;
        }
        let chosen = self.picker.chosen_app().map(|a| (a.name.clone(), a.action));
        let (hidden, actions) = (&self.config.apps.hidden, self.actions());
        self.picker.apps.retain(|a| a.action.is_none());
        self.picker.apps.extend(actions.into_iter().filter(|a| !hidden.contains(&a.name)));
        let same = self.picker.apps.iter().position(|a| Some((a.name.clone(), a.action)) == chosen);
        let query = self.picker.query.clone();
        self.picker.replaced(&query, same);
        self.place_highlight();
    }

    /// The function `session`. Who writes it means it, so nothing is asked twice.
    pub fn call_session(&mut self, words: &str) -> Result<String, String> {
        let action = match words.trim() {
            "lock" => Lock,
            "sleep" => Sleep,
            "hibernate" => Hibernate,
            "logout" => LogOut,
            "restart" => Restart,
            "shutdown" => ShutDown,
            _ => return Err("takes lock, sleep, hibernate, logout, restart or shutdown".into()),
        };
        if self.session.doing.is_some() {
            return Err("the one before is not done yet".into());
        }
        self.do_action(action, false);
        self.trouble.clone().map_or(Ok("ok".into()), Err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(words: &str) -> Value {
        Value::Text(words.into())
    }

    #[test]
    fn only_a_real_block_is_in_the_way() {
        let entry = |what: &str, why: &str, mode: &str| {
            let numbers = [Value::Number(1000.0), Value::Number(7.0)];
            Value::Many(
                [text(what), text("Backup"), text(why), text(mode)].into_iter().chain(numbers).collect(),
            )
        };
        let block = Block::read(&entry("shutdown:sleep", "not finished", "block")).unwrap();
        assert_eq!(block.who, "Backup is in the way: not finished");
        assert!(block.stops(Restart) && block.stops(ShutDown) && block.stops(Sleep));
        assert!(!block.stops(Lock) && !block.stops(LogOut));
        assert_eq!(Block::read(&entry("sleep", "", "delay")), None, "it only wants to be told");
        // A shell that handles the power key itself.
        let keys = Block::read(&entry("handle-power-key:handle-lid-switch", "", "block")).unwrap();
        assert!(!Action::ALL.into_iter().any(|a| keys.stops(a)));
        assert_eq!(keys.who, "Backup is in the way");
        assert_eq!(Block::read(&Value::Other), None);
    }

    #[test]
    fn programs_come_before_actions_that_fit_as_well() {
        let mut all = vec![apps::App { name: "Reader".into(), ..Default::default() }];
        all.extend(Action::ALL.map(Action::entry));
        let names = |query| -> Vec<&str> {
            apps::find(&all, query).into_iter().map(|i| all[i].name.as_str()).collect()
        };
        assert_eq!(names("re"), ["Reader", "Restart", "Lock"]);
        // "Log out" is not what an "o" is meant for: a program with it anywhere comes first.
        assert_eq!(names("d"), ["Reader", "Sleep", "Hibernate", "Shut down"]);
        assert_eq!(names("down"), ["Shut down"]);
        assert_eq!(names("power off"), ["Shut down"]);
        assert_eq!(names("sleep"), ["Sleep", "Hibernate"]);
    }
}
