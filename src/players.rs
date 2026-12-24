//! Hears what music players are doing, and tells them what to do.
//!
//! Nearly every player and browser speaks MPRIS over D-Bus: it announces a new song, a pause or a
//! jump. A thread of its own sleeps until there is such news, then reads that player once. It never
//! waits for an answer, so a player that hangs holds up nothing. No helper program is started.
//! Learned from kumaUI, see THIRD-PARTY.md.

use std::collections::{BTreeMap, HashMap};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use rustbus::connection::Timeout;
use rustbus::message_builder::{HeaderFlags, MarshalledMessage};
use rustbus::params::{Base, Container, Param};
use rustbus::wire::ObjectPath;
use rustbus::{MessageBuilder, MessageType, RpcConn, standard_messages};

use crate::bus::keep_to_ourselves;
use crate::whose::{Whose, family};

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
/// The program behind the player.
const PROGRAM: &str = "org.mpris.MediaPlayer2";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// It only repeats another player, which would then be there twice.
const REPEATER: &str = "playerctld";

/// A new song is several announcements. Gather them for this long, then read once.
const BURST: Duration = Duration::from_millis(40);
/// Some players do not announce what a function did, so look after this long.
const AFTER_A_WISH: Duration = Duration::from_millis(400);
/// A player that has not answered by now is not well. Ask it again after the second number.
const PATIENCE: Duration = Duration::from_secs(3);
const SILENT: Duration = Duration::from_secs(30);
/// Players do not do at once what they are told, and report late. For this long after a wish their old
/// state is not believed, and a song without a title is taken for the gap between two songs.
const SETTLE: Duration = Duration::from_millis(1500);
/// A report this many seconds behind is only late; further back somebody really jumped.
const LATE: f64 = 1.5;
/// Jumping to the very end makes players skip the song.
const END: f64 = 1.0;
/// Without a bus, try again after this many seconds, then twice as long, up to the second number.
const AGAIN: (u64, u64) = (1, 30);

/// One player as it was read last.
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    /// Short name, for example `spotify`.
    pub name: String,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    /// The song's name inside the player, needed to jump in it.
    id: Option<String>,
    /// Seconds. None for a live stream.
    pub length: Option<f64>,
    /// Address of the cover: `file://` or `https://`.
    pub cover: Option<String>,
    pub can_next: bool,
    pub can_previous: bool,
    pub can_seek: bool,
    /// Where it was at `read`, in seconds, and how fast it goes.
    at: f64,
    read: Instant,
    rate: f64,
    pub program: Program,
}

/// The program that plays, as it describes itself. Asked once, when it appears.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Program {
    /// "Mozilla Firefox"
    pub name: String,
    /// The name of its desktop file.
    pub entry: String,
    /// It can come forward by itself.
    pub can_raise: bool,
    pub whose: Whose,
}

impl Player {
    /// Where the song is now, in seconds. Players only say so when asked, so this counts on by itself.
    pub fn position(&self, now: Instant) -> f64 {
        let since = if self.playing { now.duration_since(self.read).as_secs_f64() * self.rate } else { 0.0 };
        (self.at + since).clamp(0.0, self.length.unwrap_or(f64::MAX))
    }

    /// The same to look at. It was only asked where it is, and it is where it was thought to be.
    pub fn looks_like(&self, other: &Player, now: Instant) -> bool {
        let apart = (self.position(now) - other.position(now)).abs();
        // Everything but the moment it was read.
        let same = Player { at: other.at, read: other.read, ..self.clone() };
        same == *other && apart < 0.25
    }

    /// It is being sent there; show that until the player says so itself.
    pub fn jump(&mut self, to: f64) {
        (self.at, self.read) = (self.within(to), Instant::now());
    }

    fn within(&self, to: f64) -> f64 {
        to.clamp(0.0, self.length.map_or(f64::MAX, |length| (length - END).max(0.0)))
    }

    /// Show what it was told, before it has done it.
    fn expect(&mut self, wish: Wish) {
        let at = self.position(Instant::now());
        (self.at, self.read) = (at, Instant::now());
        match wish {
            Wish::Toggle => self.playing = !self.playing,
            Wish::Play => self.playing = true,
            Wish::Pause => self.playing = false,
            Wish::To(to) => self.jump(to),
            Wish::Next | Wish::Previous | Wish::Raise => {}
        }
    }

    /// Put right what players get wrong in a report about the song they were already playing.
    /// `jumped` is where the player itself said it jumped to.
    fn after(mut self, before: &Player, jumped: Option<f64>) -> Player {
        if !self.is_same_song(before) {
            return self;
        }
        // Firefox forgets the length after a jump, and some take the cover away for a moment.
        self.length = self.length.or(before.length);
        self.cover = self.cover.or_else(|| before.cover.clone());
        let expected = before.position(self.read);
        let behind = expected - self.at;
        // Firefox says 0 after a jump. At its end, a song that repeats really is at 0.
        let ending = self.length.is_some_and(|length| length - expected < 3.0);
        if let Some(to) = jumped {
            self.at = to;
        } else if behind > 0.0 && before.playing && (behind <= LATE || self.at == 0.0) && !ending {
            self.at = expected;
        }
        self
    }

    pub fn is_same_song(&self, other: &Player) -> bool {
        (&self.name, &self.title, &self.artist, &self.id)
            == (&other.name, &other.title, &other.artist, &other.id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wish {
    Toggle,
    Play,
    Pause,
    Next,
    Previous,
    /// To this many seconds from the start.
    To(f64),
    /// Come forward.
    Raise,
}

#[derive(Default)]
struct Shared {
    now: Option<Player>,
    wishes: Vec<Wish>,
    ignore: Vec<String>,
    look: bool,
}

pub struct Players {
    shared: Arc<Mutex<Shared>>,
    /// One byte means "look": from the thread to the island, and the other way round.
    bell: UnixStream,
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(|broken| broken.into_inner())
}

/// Forget the bell's bytes. False when nobody holds the other end any more.
pub fn quiet(mut bell: &UnixStream) -> bool {
    let mut bytes = [0; 64];
    loop {
        match bell.read(&mut bytes) {
            Ok(0) => return false,
            Ok(_) => {}
            Err(e) => return e.kind() == ErrorKind::WouldBlock || e.kind() == ErrorKind::Interrupted,
        }
    }
}

impl Players {
    pub fn start(ignore: &[String]) -> std::io::Result<Players> {
        let (bell, theirs) = UnixStream::pair()?;
        bell.set_nonblocking(true)?;
        theirs.set_nonblocking(true)?;
        let shared = Arc::new(Mutex::new(Shared { ignore: ignore.to_vec(), ..Shared::default() }));
        let for_thread = shared.clone();
        thread::Builder::new().name("players".into()).spawn(move || listen(&for_thread, &theirs))?;
        Ok(Players { shared, bell })
    }

    pub fn fd(&self) -> RawFd {
        self.bell.as_raw_fd()
    }

    /// The player to show: the one that started playing last.
    pub fn read(&self) -> Option<Player> {
        quiet(&self.bell);
        lock(&self.shared).now.clone()
    }

    pub fn ask(&self, wish: Wish) {
        lock(&self.shared).wishes.push(wish);
        self.ring();
    }

    /// Ask the players how it is now; the answer comes like any other news.
    pub fn look(&self) {
        lock(&self.shared).look = true;
        self.ring();
    }

    /// Names of players to leave out.
    pub fn ignore(&self, names: &[String]) {
        lock(&self.shared).ignore = names.to_vec();
        self.look();
    }

    fn ring(&self) {
        let _ = (&self.bell).write(&[1]);
    }
}

type Problem = Box<dyn std::error::Error>;

/// The thread: stay on the bus for as long as the island runs.
fn listen(shared: &Mutex<Shared>, bell: &UnixStream) {
    let mut pause = AGAIN.0;
    loop {
        if let Ok(mut bus) = Bus::connect() {
            pause = AGAIN.0;
            if bus.serve(shared, bell).is_ok() {
                return; // the island is gone
            }
        }
        if lock(shared).now.take().is_some() {
            let _ = (&*bell).write(&[1]);
        }
        thread::sleep(Duration::from_secs(pause));
        if !quiet(bell) {
            return;
        }
        pause = (pause * 2).min(AGAIN.1);
    }
}

/// What the thread knows of one player.
#[derive(Default)]
struct Known {
    player: Option<Player>,
    /// Its real address on the bus, which its announcements carry.
    owner: String,
    /// When it started playing, on a counter. 0 is not since we have been listening.
    started: u64,
    /// Read it at this moment.
    due: Option<Instant>,
    /// Where it said it jumped to, until it is read.
    jumped: Option<f64>,
    /// It was told something, and gets until then to do it.
    settles: Option<Instant>,
    /// The song's title is gone since then.
    untitled: Option<Instant>,
    /// The number of the question it has not answered yet, and when it was asked.
    asked: Option<(u32, Instant)>,
    program: Program,
    /// The numbers of the questions about the program: what it is, and its process.
    asked_program: Option<[u32; 2]>,
}

impl Known {
    /// It answered. Believe it, or wait a moment and ask again.
    fn learn(&mut self, new: Player) {
        let now = new.read;
        let jumped = self.jumped.take();
        let Some(before) = &self.player else {
            self.player = Some(new);
            return;
        };
        if new.title.is_empty() && !before.title.is_empty() {
            let until = *self.untitled.get_or_insert(now) + SETTLE;
            if now < until {
                self.due = Some(until);
                return;
            }
        }
        self.untitled = None;
        let new = new.after(before, jumped);
        if let Some(until) = self.settles.filter(|until| now < *until && new.is_same_song(before)) {
            let apart = (new.position(now) - before.position(now)).abs();
            if new.playing != before.playing || apart > LATE {
                self.due = Some(until);
                return;
            }
        }
        self.settles = None;
        self.player = Some(new);
    }
}

struct Bus {
    connection: RpcConn,
    all: BTreeMap<String, Known>,
    counter: u64,
    /// The number of the question who is there.
    listing: u32,
}

impl Bus {
    fn connect() -> Result<Bus, Problem> {
        let connection = keep_to_ourselves(RpcConn::session_conn(Timeout::Duration(PATIENCE))?);
        let mut bus = Bus { connection, all: BTreeMap::new(), counter: 0, listing: 0 };
        // Listen before asking who is there, so nobody slips in between.
        for rule in [
            "type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',\
             arg0namespace='org.mpris.MediaPlayer2'"
                .to_string(),
            format!("type='signal',path='{PATH}',interface='{PROPERTIES}',member='PropertiesChanged'"),
            format!("type='signal',path='{PATH}',interface='{PLAYER}',member='Seeked'"),
        ] {
            bus.send(standard_messages::add_match(&rule))?;
        }
        bus.listing = bus.send(standard_messages::list_names())?;
        Ok(bus)
    }

    /// Send without waiting. Returns the number an answer will carry.
    fn send(&mut self, mut message: MarshalledMessage) -> Result<u32, Problem> {
        // Asking a player that has just closed must not start it again.
        HeaderFlags::NoAutoStart.set(&mut message.flags);
        let sent = self.connection.send_message(&mut message)?;
        Ok(sent.write(Timeout::Duration(PATIENCE)).map_err(|(_, e)| e)?)
    }

    /// Pass everything on, both ways. Ends well when the island is gone.
    fn serve(&mut self, shared: &Mutex<Shared>, bell: &UnixStream) -> Result<(), Problem> {
        loop {
            let (wishes, look, ignore) = {
                let mut shared = lock(shared);
                (std::mem::take(&mut shared.wishes), std::mem::take(&mut shared.look), shared.ignore.clone())
            };
            for wish in wishes {
                if let Some(name) = choose(&self.all, &ignore) {
                    self.act(&name, wish)?;
                }
            }
            let now = Instant::now();
            if look {
                self.all.values_mut().for_each(|k| k.due = Some(now));
            }
            self.ask_those_due(now)?;

            let chosen = choose(&self.all, &ignore).and_then(|name| {
                let known = &self.all[&name];
                known.player.clone().map(|player| Player { program: known.program.clone(), ..player })
            });
            {
                let mut shared = lock(shared);
                if shared.now != chosen {
                    shared.now = chosen;
                    let _ = (&*bell).write(&[1]);
                }
            }

            let next = self.all.values().flat_map(|k| [k.due, k.asked.map(|(_, at)| at + PATIENCE)]);
            let timeout = next.flatten().min().map_or(-1, |at| {
                at.saturating_duration_since(Instant::now()).as_millis() as i32 + 1 // not just too early
            });
            let wait = |fd: RawFd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
            let mut both = [wait(self.connection.conn().as_raw_fd()), wait(bell.as_raw_fd())];
            // SAFETY: a list of two that outlives the call.
            unsafe { libc::poll(both.as_mut_ptr(), 2, timeout) };
            if both[0].revents != 0 {
                let patience = Timeout::Duration(PATIENCE);
                let message = self.connection.conn_mut().recv.get_next_message(patience)?;
                self.take(message)?;
            }
            if both[1].revents != 0 && !quiet(bell) {
                return Ok(());
            }
        }
    }

    fn ask_those_due(&mut self, now: Instant) -> Result<(), Problem> {
        for known in self.all.values_mut() {
            if known.asked.is_some_and(|(_, at)| now >= at + PATIENCE) {
                (known.asked, known.due) = (None, Some(now + SILENT));
            }
        }
        let due = |k: &Known| k.asked.is_none() && k.due.is_some_and(|at| at <= now);
        let names: Vec<String> = self.all.iter().filter(|(_, k)| due(k)).map(|(n, _)| n.clone()).collect();
        for name in names {
            if self.all[&name].asked_program.is_none() {
                let mut about = call(&name, PROPERTIES, "GetAll");
                about.body.push_param(PROGRAM)?;
                let mut process = MessageBuilder::new()
                    .call("GetConnectionUnixProcessID")
                    .with_interface("org.freedesktop.DBus")
                    .on("/org/freedesktop/DBus")
                    .at("org.freedesktop.DBus")
                    .build();
                process.body.push_param(name.as_str())?;
                let numbers = [self.send(about)?, self.send(process)?];
                self.all.entry(name.clone()).and_modify(|k| k.asked_program = Some(numbers));
            }
            let mut question = call(&name, PROPERTIES, "GetAll");
            question.body.push_param(PLAYER)?;
            let number = self.send(question)?;
            if let Some(known) = self.all.get_mut(&name) {
                (known.asked, known.due) = (Some((number, now)), None);
            }
        }
        Ok(())
    }

    /// Something came over the bus.
    fn take(&mut self, message: MarshalledMessage) -> Result<(), Problem> {
        let header = message.dynheader.clone();
        let kind = message.typ;
        let Ok(message) = message.unmarshall_all() else { return Ok(()) };
        let body: Vec<Value> = message.params.iter().map(value).collect();
        let soon = Instant::now() + BURST;
        if kind == MessageType::Signal {
            if header.member.as_deref() == Some("NameOwnerChanged") {
                if let [Value::Text(name), _, Value::Text(owner)] = &body[..] {
                    if owner.is_empty() { _ = self.all.remove(name) } else { self.add(name, owner) }
                }
            } else if let Some(known) =
                self.all.values_mut().find(|k| Some(&k.owner) == header.sender.as_ref())
            {
                known.due = Some(known.due.map_or(soon, |due| due.min(soon)));
                if let (Some("Seeked"), [Value::Number(to)]) = (header.member.as_deref(), &body[..]) {
                    known.jumped = Some(to.max(0.0) / 1e6);
                    known.settles = None;
                }
            }
            return Ok(());
        }
        let Some(number) = header.response_serial else { return Ok(()) };
        if number == self.listing {
            if let [Value::List(names)] = &body[..] {
                names.iter().for_each(|name| self.add(name, ""));
            }
        } else if let Some((name, known, [about, _])) = self
            .all
            .iter_mut()
            .find_map(|(name, k)| k.asked_program.filter(|a| a.contains(&number)).map(|a| (name, k, a)))
        {
            match &body[..] {
                [Value::Map(all)] if number == about => describe(&mut known.program, name, all),
                [Value::Number(process)] => known.program.whose.processes = family(*process as i32),
                _ => {}
            }
        } else if let Some((name, known)) =
            self.all.iter_mut().find(|(_, k)| k.asked.is_some_and(|(asked, _)| asked == number))
        {
            known.asked = None;
            known.owner = header.sender.unwrap_or_default();
            if let [Value::Map(all)] = &body[..] {
                let was_playing = known.player.as_ref().is_some_and(|p| p.playing);
                known.learn(player(name, all));
                if !was_playing && known.player.as_ref().is_some_and(|p| p.playing) {
                    self.counter += 1;
                    known.started = self.counter;
                }
            }
        }
        Ok(())
    }

    fn add(&mut self, name: &str, owner: &str) {
        if name.strip_prefix(PREFIX).is_some_and(|short| short != REPEATER) {
            // The same player may have another address now, with the same song.
            let known = Known { owner: owner.into(), due: Some(Instant::now()), ..Known::default() };
            self.all.insert(name.into(), known);
        }
    }

    fn act(&mut self, name: &str, wish: Wish) -> Result<(), Problem> {
        let Some(known) = self.all.get_mut(name) else { return Ok(()) };
        known.due = Some(Instant::now() + AFTER_A_WISH);
        let Some(player) = &mut known.player else { return Ok(()) };
        if wish == Wish::Raise {
            let mut message = call(name, PROGRAM, "Raise");
            HeaderFlags::NoReplyExpected.set(&mut message.flags);
            return self.send(message).map(|_| ());
        }
        let was_at = player.position(Instant::now());
        player.expect(wish);
        if !matches!(wish, Wish::Next | Wish::Previous) {
            known.settles = Some(Instant::now() + SETTLE);
        }
        let method = match wish {
            Wish::Toggle => "PlayPause",
            Wish::Play => "Play",
            Wish::Pause => "Pause",
            Wish::Next => "Next",
            Wish::Previous => "Previous",
            Wish::To(_) if player.id.is_some() => "SetPosition",
            Wish::To(_) => "Seek",
            Wish::Raise => return Ok(()), // above
        };
        let mut message = call(name, PLAYER, method);
        HeaderFlags::NoReplyExpected.set(&mut message.flags);
        if let Wish::To(to) = wish {
            let to = player.within(to);
            match &player.id {
                Some(id) => message.body.push_param2(ObjectPath::new(id.as_str())?, micro(to))?,
                None => message.body.push_param(micro(to - was_at))?,
            }
        }
        self.send(message)?;
        Ok(())
    }
}

fn micro(seconds: f64) -> i64 {
    (seconds * 1e6) as i64
}

fn call(name: &str, interface: &str, method: &str) -> MarshalledMessage {
    MessageBuilder::new().call(method).with_interface(interface).on(PATH).at(name).build()
}

/// `spotify`, or `firefox` for `org.mpris.MediaPlayer2.firefox.instance_1_42`.
fn short(name: &str) -> &str {
    let name = name.strip_prefix(PREFIX).unwrap_or(name);
    name.split(".instance").next().unwrap_or(name)
}

/// The player to show: one that plays goes first, then the one that started last.
fn choose(all: &BTreeMap<String, Known>, ignore: &[String]) -> Option<String> {
    let wanted = all.iter().filter(|(name, _)| !ignore.iter().any(|i| i.eq_ignore_ascii_case(short(name))));
    // A browser with nothing to play is there too, without a title.
    let able = wanted.filter_map(|(name, k)| Some((name, k, k.player.as_ref()?)));
    able.filter(|(_, _, p)| p.playing || !p.title.is_empty())
        .max_by_key(|(_, k, p)| (p.playing, k.started))
        .map(|(name, ..)| name.clone())
}

/// D-Bus values, as far as players use them.
#[derive(Debug, PartialEq)]
enum Value {
    Text(String),
    Number(f64),
    Yes(bool),
    List(Vec<String>),
    Map(HashMap<String, Value>),
    Other,
}

fn value(param: &Param) -> Value {
    match param {
        Param::Base(Base::String(t) | Base::ObjectPath(t)) => Value::Text(t.clone()),
        Param::Base(Base::Boolean(yes)) => Value::Yes(*yes),
        Param::Base(Base::Double(bits)) => Value::Number(f64::from_bits(*bits)),
        Param::Base(Base::Int64(n)) => Value::Number(*n as f64),
        Param::Base(Base::Uint64(n)) => Value::Number(*n as f64),
        Param::Base(Base::Int32(n)) => Value::Number(*n as f64),
        Param::Base(Base::Uint32(n)) => Value::Number(*n as f64),
        Param::Container(Container::Variant(inside)) => value(&inside.value),
        Param::Container(Container::Array(array)) => {
            let texts = array.values.iter().map(value);
            Value::List(texts.filter_map(|v| if let Value::Text(t) = v { Some(t) } else { None }).collect())
        }
        Param::Container(Container::Dict(dict)) => {
            let pairs = dict.map.iter().filter_map(|(key, v)| match key {
                Base::String(key) => Some((key.clone(), value(v))),
                _ => None,
            });
            Value::Map(pairs.collect())
        }
        _ => Value::Other,
    }
}

/// A player from its properties. Players leave out what they like, so everything may be missing.
fn player(name: &str, all: &HashMap<String, Value>) -> Player {
    let nothing = HashMap::new();
    let song = match all.get("Metadata") {
        Some(Value::Map(song)) => song,
        _ => &nothing,
    };
    let text = |key: &str| match song.get(key) {
        Some(Value::Text(t)) => t.trim().to_string(),
        Some(Value::List(all)) => all.join(", "),
        _ => String::new(),
    };
    let number = |from: &HashMap<String, Value>, key: &str| match from.get(key) {
        Some(Value::Number(n)) if n.is_finite() => Some(*n),
        _ => None,
    };
    let yes = |key: &str| all.get(key) == Some(&Value::Yes(true));
    let id = text("mpris:trackid");
    Player {
        name: short(name).into(),
        playing: all.get("PlaybackStatus") == Some(&Value::Text("Playing".into())),
        title: text("xesam:title"),
        artist: text("xesam:artist"),
        // The last one is the agreed word for "no song".
        id: Some(id).filter(|id| ObjectPath::new(id.as_str()).is_ok() && !id.ends_with("/NoTrack")),
        length: number(song, "mpris:length").map(|n| n / 1e6).filter(|n| (0.001..1e7).contains(n)),
        cover: Some(text("mpris:artUrl")).filter(|url| !url.is_empty()),
        can_next: yes("CanGoNext"),
        can_previous: yes("CanGoPrevious"),
        can_seek: yes("CanSeek"),
        at: number(all, "Position").unwrap_or(0.0) / 1e6,
        read: Instant::now(),
        rate: number(all, "Rate").filter(|rate| *rate > 0.0).unwrap_or(1.0),
        program: Program::default(),
    }
}

/// What a program says about itself. Its process is known already, or comes later.
fn describe(program: &mut Program, bus_name: &str, all: &HashMap<String, Value>) {
    let text = |key: &str| match all.get(key) {
        Some(Value::Text(t)) => t.trim().to_string(),
        _ => String::new(),
    };
    program.name = text("Identity");
    program.entry = text("DesktopEntry");
    program.can_raise = all.get("CanRaise") == Some(&Value::Yes(true));
    program.whose.names = vec![program.entry.clone(), program.name.clone(), short(bus_name).into()];
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(t: &str) -> Value {
        Value::Text(t.into())
    }

    fn known(status: &str, title: &str, started: u64) -> Known {
        let song = HashMap::from([("xesam:title".to_string(), text(title))]);
        let all = HashMap::from([
            ("PlaybackStatus".to_string(), text(status)),
            ("Metadata".to_string(), Value::Map(song)),
        ]);
        Known { player: Some(player("x", &all)), started, ..Known::default() }
    }

    #[test]
    fn being_where_it_was_thought_to_be_is_no_news() {
        let now = Instant::now() + Duration::from_secs(20); // after both were read
        let before = known("Playing", "one", 1).player.unwrap();
        let later =
            Player { at: before.at + 5.0, read: before.read + Duration::from_secs(5), ..before.clone() };
        assert!(later.looks_like(&before, now));
        let jumped = Player { at: before.at + 9.0, ..later.clone() };
        assert!(!jumped.looks_like(&before, now));
        assert!(!Player { playing: false, ..later.clone() }.looks_like(&before, now));
        assert!(!Player { title: "two".into(), ..later }.looks_like(&before, now));
    }

    #[test]
    fn the_one_that_started_last_is_shown() {
        let name = |short: &str| format!("{PREFIX}{short}");
        let mut all = BTreeMap::from([
            (name("a"), known("Playing", "one", 1)),
            (name("b"), known("Playing", "two", 2)),
            (name("c.instance7"), known("Paused", "three", 3)),
            (name("d"), known("Stopped", "", 0)),
            (name("e"), Known::default()),
        ]);
        assert_eq!(choose(&all, &[]), Some(name("b")));
        assert_eq!(choose(&all, &["B".into()]), Some(name("a")));
        all.retain(|n, _| *n != name("a") && *n != name("b"));
        assert_eq!(choose(&all, &[]), Some(name("c.instance7")), "paused is better than nothing");
        assert_eq!(choose(&all, &["c".into()]), None);
    }

    fn song(at: f64, playing: bool, read: Instant) -> Player {
        let mut p = known(if playing { "Playing" } else { "Paused" }, "one", 1).player.unwrap();
        (p.at, p.read, p.length) = (at, read, Some(200.0));
        p
    }

    #[test]
    fn wrong_reports_about_the_same_song_are_put_right() {
        let start = Instant::now();
        let later = start + Duration::from_secs(10);
        let before = song(50.0, true, start);
        let read = |at: f64| song(at, true, later);
        assert_eq!(read(59.0).after(&before, None).at, 60.0, "only late: the time never ticks back");
        assert_eq!(read(20.0).after(&before, None).at, 20.0, "jumped back in the player itself");
        assert_eq!(read(90.0).after(&before, None).at, 90.0);
        assert_eq!(read(0.0).after(&before, None).at, 60.0, "Firefox says 0 after a jump");
        assert_eq!(read(0.0).after(&before, Some(120.0)).at, 120.0, "but it announces the place");
        assert_eq!(read(0.0).after(&song(189.0, true, start), None).at, 0.0, "the song repeats");
        let forgetful = Player { length: None, cover: None, ..read(61.0) };
        let before = Player { cover: Some("file:///a".into()), ..before };
        let after = forgetful.after(&before, None);
        assert_eq!((after.length, after.cover), (Some(200.0), before.cover.clone()));
        let next = Player { title: "two".into(), length: None, cover: None, ..read(0.0) };
        let after = next.after(&before, None);
        assert_eq!((after.at, after.length, after.cover), (0.0, None, None), "another song starts clean");
    }

    #[test]
    fn a_wish_shows_at_once_and_old_news_does_not_undo_it() {
        let now = Instant::now();
        let mut k = Known { player: Some(song(50.0, true, now)), ..Known::default() };
        k.player.as_mut().unwrap().expect(Wish::Pause);
        k.settles = Some(now + SETTLE);
        k.learn(song(50.4, true, now + Duration::from_millis(400)));
        assert!(!k.player.as_ref().unwrap().playing, "it has not done it yet");
        assert!(k.due.is_some(), "so it is asked again");
        k.learn(song(52.0, true, now + SETTLE * 2));
        assert!(k.player.as_ref().unwrap().playing, "it never did it: show how it is");

        k.player.as_mut().unwrap().expect(Wish::To(500.0));
        assert_eq!(k.player.as_ref().unwrap().at, 199.0, "never the very end");
    }

    #[test]
    fn a_song_without_a_title_is_the_gap_between_two() {
        let now = Instant::now();
        let mut k = Known { player: Some(song(199.0, true, now)), ..Known::default() };
        let gap = |after: Duration| Player { title: String::new(), ..song(0.0, false, now + after) };
        k.learn(gap(Duration::from_millis(100)));
        assert_eq!(k.player.as_ref().unwrap().title, "one");
        k.learn(gap(Duration::from_millis(1700)));
        assert_eq!(k.player.as_ref().unwrap().title, "", "it stays away: nothing plays");
    }

    #[test]
    fn odd_players_are_read() {
        let song = HashMap::from([
            ("mpris:trackid".to_string(), text("not a path")),
            ("mpris:length".to_string(), Value::Number(90e6)),
            ("xesam:artist".to_string(), Value::List(vec!["A".into(), "B".into()])),
        ]);
        let all = HashMap::from([
            ("Metadata".to_string(), Value::Map(song)),
            ("Rate".to_string(), Value::Number(0.0)),
            ("PlaybackStatus".to_string(), text("Playing")),
            ("Position".to_string(), Value::Number(89.5e6)),
        ]);
        let p = player("org.mpris.MediaPlayer2.vlc", &all);
        assert_eq!((p.name.as_str(), p.artist.as_str(), p.length, &p.id), ("vlc", "A, B", Some(90.0), &None));
        assert_eq!(p.position(p.read), 89.5);
        assert_eq!(p.position(p.read + Duration::from_secs(5)), 90.0, "never past the end");
        let empty = player("x", &HashMap::new());
        assert!(!empty.playing && !empty.can_seek && empty.length.is_none());
        assert_eq!(empty.position(empty.read + Duration::from_secs(5)), 0.0);
    }
}
