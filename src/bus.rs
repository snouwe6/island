//! Talking with the system's services over D-Bus, for `network.rs` and `bluetooth.rs`.
//!
//! Each has a thread of its own with its own connection. The thread sleeps until the service announces
//! something or the island wishes something; then it reads everything it shows with one question. The
//! island itself never waits: it reads what the thread wrote down last.

use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use std::{env, io, thread};

use rustbus::connection::Timeout;
use rustbus::message_builder::{DynamicHeader, HeaderFlags, MarshalledMessage};
use rustbus::params::message::Message;
use rustbus::params::{Base, Container, Param};
use rustbus::{MessageBuilder, MessageType, RpcConn, standard_messages};

use crate::players::quiet;

pub type Problem = Box<dyn std::error::Error>;

/// A service that has not answered by now is not well.
const PATIENCE: Duration = Duration::from_secs(5);
/// News comes in bursts. Gather it for this long, then read once.
const BURST: Duration = Duration::from_millis(250);
/// When a service that is there does not answer, or there is no bus, try again after this long, then
/// twice as long, up to the second one. A service that is not there is waited for instead.
const AGAIN: (Duration, Duration) = (Duration::from_millis(250), Duration::from_secs(60));

// ── Values ───────────────────────────────────────────────────────────────────────────────────────────

/// What services say, as far as the island uses it.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Text(String),
    Number(f64),
    Yes(bool),
    Bytes(Vec<u8>),
    Many(Vec<Value>),
    Map(Properties),
    Other,
}

pub type Properties = HashMap<String, Value>;
/// Everything a service has: path, then interface, then property.
pub type Objects = HashMap<String, HashMap<String, Properties>>;

pub fn value(param: &Param) -> Value {
    match param {
        Param::Base(Base::String(t) | Base::ObjectPath(t)) => Value::Text(t.clone()),
        Param::Base(Base::Boolean(yes)) => Value::Yes(*yes),
        Param::Base(Base::Double(bits)) => Value::Number(f64::from_bits(*bits)),
        Param::Base(Base::Byte(n)) => Value::Number(*n as f64),
        Param::Base(Base::Int16(n)) => Value::Number(*n as f64),
        Param::Base(Base::Uint16(n)) => Value::Number(*n as f64),
        Param::Base(Base::Int32(n)) => Value::Number(*n as f64),
        Param::Base(Base::Uint32(n)) => Value::Number(*n as f64),
        Param::Base(Base::Int64(n)) => Value::Number(*n as f64),
        Param::Base(Base::Uint64(n)) => Value::Number(*n as f64),
        Param::Container(Container::Variant(inside)) => value(&inside.value),
        Param::Container(Container::Struct(all)) => Value::Many(all.iter().map(value).collect()),
        Param::Container(Container::Array(array)) => {
            let byte = |p: &Param| if let Param::Base(Base::Byte(b)) = p { Some(*b) } else { None };
            match array.values.iter().map(byte).collect::<Option<Vec<u8>>>() {
                Some(bytes) if !bytes.is_empty() => Value::Bytes(bytes),
                _ => Value::Many(array.values.iter().map(value).collect()),
            }
        }
        Param::Container(Container::Dict(dict)) => {
            let pairs = dict.map.iter().filter_map(|(key, v)| match key {
                Base::String(key) | Base::ObjectPath(key) => Some((key.clone(), value(v))),
                _ => None,
            });
            Value::Map(pairs.collect())
        }
        _ => Value::Other,
    }
}

/// A property of an object. Services leave out what they like.
pub fn get<'a>(all: &'a Objects, path: &str, interface: &str, name: &str) -> Option<&'a Value> {
    all.get(path)?.get(interface)?.get(name)
}

impl Value {
    pub fn text(&self) -> Option<&str> {
        if let Value::Text(t) = self { Some(t) } else { None }
    }
    pub fn number(&self) -> Option<u32> {
        if let Value::Number(n) = self { Some(*n as u32) } else { None }
    }
    pub fn yes(&self) -> bool {
        *self == Value::Yes(true)
    }
    pub fn texts(&self) -> Vec<String> {
        let Value::Many(all) = self else { return vec![] };
        all.iter().filter_map(|v| v.text().map(String::from)).collect()
    }
}

// ── The connection ───────────────────────────────────────────────────────────────────────────────────

/// Programs the island starts, such as curl, must not get the connection too. rustbus leaves it open for them.
pub fn keep_to_ourselves(connection: RpcConn) -> RpcConn {
    // SAFETY: plain call on a file that is open.
    unsafe { libc::fcntl(connection.conn().as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) };
    connection
}

/// The system's bus. `DBUS_SYSTEM_BUS_ADDRESS` names another one, for tests: rustbus does not look at it,
/// and a test must never switch the real radio.
pub fn system() -> Result<RpcConn, Problem> {
    let address = env::var("DBUS_SYSTEM_BUS_ADDRESS").ok().filter(|a| !a.is_empty());
    let Some(address) = address else {
        return Ok(keep_to_ourselves(RpcConn::system_conn(Timeout::Duration(PATIENCE))?));
    };
    let path = address.strip_prefix("unix:path=").ok_or("only unix:path= addresses are understood")?;
    let path = path.split(',').next().unwrap_or(path);
    if !std::path::Path::new(path).exists() {
        return Err(format!("there is no bus at {path}").into());
    }
    let address = nix::sys::socket::UnixAddr::new(path)?;
    Ok(keep_to_ourselves(RpcConn::connect_to_path(address, Timeout::Duration(PATIENCE))?))
}

pub struct Bus {
    pub connection: RpcConn,
    /// Questions for us, oldest first.
    questions: VecDeque<MarshalledMessage>,
    /// Its name on the bus, such as `org.bluez`.
    service: &'static str,
}

/// The service went away, came back, or another one took its place. What was asked of the old one is lost.
#[derive(Debug)]
struct Restarted;

impl std::fmt::Display for Restarted {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("the service was restarted or stopped")
    }
}

impl std::error::Error for Restarted {}

/// Why `Bus::wait` came back.
#[derive(Debug, PartialEq)]
pub enum Woken {
    /// The service announced something.
    News,
    /// The island wishes something.
    Bell,
    Time,
    /// The island is gone.
    Over,
}

impl Bus {
    pub fn connect(service: &'static str) -> Result<Bus, Problem> {
        let mut bus = Bus { connection: system()?, questions: VecDeque::new(), service };
        bus.listen(&format!(
            "type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0='{service}'"
        ))?;
        Ok(bus)
    }

    /// Hear signals that fit this rule.
    pub fn listen(&mut self, rule: &str) -> Result<(), Problem> {
        self.send(standard_messages::add_match(rule)).map(drop)
    }

    /// Hear this interface's properties change.
    pub fn listen_to(&mut self, interface: &str) -> Result<(), Problem> {
        let from = self.service;
        self.listen(&format!(
            "type='signal',sender='{from}',member='PropertiesChanged',arg0='{interface}',\
             interface='org.freedesktop.DBus.Properties'"
        ))
    }

    /// Hear objects come and go.
    pub fn listen_to_objects(&mut self) -> Result<(), Problem> {
        let from = self.service;
        self.listen(&format!("type='signal',sender='{from}',interface='org.freedesktop.DBus.ObjectManager'"))
    }

    /// A question for the service. It is not started for it: somebody may have stopped it on purpose.
    pub fn call(&self, path: &str, interface: &str, method: &str) -> MarshalledMessage {
        let mut message =
            MessageBuilder::new().call(method).with_interface(interface).on(path).at(self.service).build();
        HeaderFlags::NoAutoStart.set(&mut message.flags);
        message
    }

    /// Whether the service is on the bus.
    fn is_there(&mut self) -> Result<bool, Problem> {
        const BUS: &str = "org.freedesktop.DBus";
        let question = MessageBuilder::new().call("NameHasOwner").with_interface(BUS);
        let mut question = question.on("/org/freedesktop/DBus").at(BUS).build();
        question.body.push_param(self.service)?;
        Ok(first(self.ask(question)?).is_some_and(|yes| yes.yes()))
    }

    /// Send without waiting. Returns the number an answer will carry.
    pub fn send(&mut self, mut message: MarshalledMessage) -> Result<u32, Problem> {
        let sent = self.connection.send_message(&mut message)?;
        Ok(sent.write(Timeout::Duration(PATIENCE)).map_err(|(_, e)| e)?)
    }

    /// Ask and wait. An answer that is an error is one here too.
    pub fn ask(&mut self, message: MarshalledMessage) -> Result<MarshalledMessage, Problem> {
        self.ask_for(message, PATIENCE)
    }

    /// The same, for as long as this.
    pub fn ask_for(
        &mut self,
        message: MarshalledMessage,
        patience: Duration,
    ) -> Result<MarshalledMessage, Problem> {
        let number = self.send(message)?;
        settled(self.connection.wait_response(number, Timeout::Duration(patience))?)
    }

    /// A question somebody asked us.
    pub fn question(&mut self) -> Option<MarshalledMessage> {
        self.questions.pop_front().or_else(|| self.connection.try_get_call())
    }

    /// Say no to a question, with the name of an error.
    pub fn refuse(&mut self, question: &DynamicHeader, name: &str) -> Result<(), Problem> {
        refuse(&mut self.connection, question, name)
    }

    /// Yes, or thank you.
    pub fn accept(&mut self, question: &DynamicHeader) -> Result<(), Problem> {
        self.send(question.make_response()).map(drop)
    }

    pub fn set(&mut self, path: &str, interface: &str, name: &str, yes: bool) -> Result<(), Problem> {
        let mut message = self.call(path, "org.freedesktop.DBus.Properties", "Set");
        message.body.push_param2(interface, name)?;
        message.body.push_variant(yes)?;
        self.ask(message).map(drop)
    }

    /// Everything the service has.
    pub fn objects(&mut self, path: &str) -> Result<Objects, Problem> {
        let question = self.call(path, "org.freedesktop.DBus.ObjectManager", "GetManagedObjects");
        let answer = self.ask(question)?.unmarshall_all()?;
        let mut all = Objects::new();
        if let Some(Value::Map(objects)) = answer.params.first().map(value) {
            for (path, interfaces) in objects {
                let Value::Map(interfaces) = interfaces else { continue };
                let interfaces = interfaces.into_iter().map(|(name, properties)| {
                    (name, if let Value::Map(p) = properties { p } else { Properties::new() })
                });
                all.insert(path, interfaces.collect());
            }
        }
        Ok(all)
    }

    /// Sleep until there is a reason not to. News is gathered: a burst wakes once.
    pub fn wait(&mut self, bell: &UnixStream, until: Option<Instant>) -> Result<Woken, Problem> {
        let mut news: Option<Instant> = None;
        loop {
            // What came while an answer was awaited counts too: the socket will not wake us for it.
            if let Some(question) = self.connection.try_get_call() {
                self.questions.push_back(question);
                return Ok(Woken::News);
            }
            while let Some(signal) = self.connection.try_get_signal() {
                if signal.dynheader.member.as_deref() == Some("NameOwnerChanged") {
                    return Err(Restarted.into());
                }
                news = news.or(Some(Instant::now() + BURST));
            }
            let end = [until, news].into_iter().flatten().min();
            let left = end.map(|at| at.saturating_duration_since(Instant::now()));
            if left.is_some_and(|left| left.is_zero()) {
                return Ok(if news.is_some() { Woken::News } else { Woken::Time });
            }
            let left = left.map_or(-1, |left| left.as_millis() as i32 + 1);
            let wait = |fd: RawFd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
            let mut both = [wait(self.connection.conn().as_raw_fd()), wait(bell.as_raw_fd())];
            // SAFETY: a list of two that outlives the call.
            unsafe { libc::poll(both.as_mut_ptr(), 2, left) };
            if both[1].revents != 0 {
                return Ok(if quiet(bell) { Woken::Bell } else { Woken::Over });
            }
            if both[0].revents != 0 {
                let kind = self.connection.refill_once(Timeout::Duration(PATIENCE))?;
                if kind != MessageType::Signal {
                    return Ok(Woken::News); // an answer or a question for us
                }
            }
        }
    }
}

/// Say no to a question, with the name of an error.
pub fn refuse(connection: &mut RpcConn, question: &DynamicHeader, name: &str) -> Result<(), Problem> {
    let (Some(to), Some(number)) = (&question.sender, question.serial) else { return Ok(()) };
    let serial = connection.alloc_serial();
    let bytes = error_bytes(serial, number, to, name);
    // Everything before it has been written completely, so this goes in between two messages.
    let fd = connection.conn().as_raw_fd();
    // SAFETY: the bytes outlive the call.
    let sent = unsafe { libc::send(fd, bytes.as_ptr().cast(), bytes.len(), libc::MSG_NOSIGNAL) };
    if sent == bytes.len() as isize { Ok(()) } else { Err(io::Error::last_os_error().into()) }
}

/// The bytes of an error, as the D-Bus specification lays them out. rustbus 0.19 cannot send one: it makes
/// an ordinary answer of it, which the other side takes for a yes, and it leaves out the error's name.
fn error_bytes(serial: u32, question: u32, to: &str, name: &str) -> Vec<u8> {
    let mut fields: Vec<u8> = vec![];
    let mut field = |code: u8, kind: u8, value: &[u8]| {
        fields.resize(fields.len().next_multiple_of(8), 0);
        fields.extend([code, 1, kind, 0]);
        fields.extend(value);
    };
    let text = |t: &str| [&(t.len() as u32).to_le_bytes(), t.as_bytes(), &[0]].concat();
    field(5, b'u', &question.to_le_bytes());
    field(6, b's', &text(to));
    field(4, b's', &text(name));
    // Little endian, an error, no answer expected, version 1, and an empty body.
    let mut all = vec![b'l', 3, 1, 1, 0, 0, 0, 0];
    all.extend(serial.to_le_bytes());
    all.extend((fields.len() as u32).to_le_bytes());
    all.extend(&fields);
    all.resize(all.len().next_multiple_of(8), 0);
    all
}

/// An answer that is an error becomes one, with the service's own words.
pub fn settled(answer: MarshalledMessage) -> Result<MarshalledMessage, Problem> {
    if answer.typ != MessageType::Error {
        return Ok(answer);
    }
    let name = answer.dynheader.error_name.clone().unwrap_or_default();
    let words = answer.unmarshall_all().ok().and_then(|a| Some(value(a.params.first()?).text()?.to_string()));
    Err(words.filter(|w| !w.is_empty()).unwrap_or(name).into())
}

/// The first thing an answer says.
pub fn first(answer: MarshalledMessage) -> Option<Value> {
    let answer: Message = answer.unmarshall_all().ok()?;
    answer.params.first().map(value)
}

// ── The thread and the island ────────────────────────────────────────────────────────────────────────

/// What the thread wrote down last, and what the island wishes.
pub struct Shared<State, Wish> {
    pub now: State,
    pub wishes: Vec<Wish>,
    /// The last wish that is still meant when the service has been away.
    lasting: Option<Wish>,
}

/// Something the island asks of a service.
pub trait Lasting {
    /// Whether it describes how things should be from now on. The others are for this moment: nobody wants
    /// Bluetooth switched off by a press from an hour ago.
    fn lasts(&self) -> bool {
        false
    }
}

pub fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(|broken| broken.into_inner())
}

/// The island's end of a service.
pub struct Line<State, Wish> {
    shared: Arc<Mutex<Shared<State, Wish>>>,
    bell: UnixStream,
}

/// The thread's end.
pub struct Desk<State, Wish> {
    shared: Arc<Mutex<Shared<State, Wish>>>,
    pub bell: UnixStream,
}

impl<State: Clone + Default + PartialEq + Send + 'static, Wish: Lasting + Clone + Send + 'static>
    Line<State, Wish>
{
    /// `serve` runs for as long as the service is there, and is started again when it ends with a problem.
    pub fn start(
        name: &str,
        service: &'static str,
        mut serve: impl FnMut(&Desk<State, Wish>) -> Result<(), Problem> + Send + 'static,
    ) -> io::Result<Line<State, Wish>> {
        let (bell, theirs) = UnixStream::pair()?;
        bell.set_nonblocking(true)?;
        theirs.set_nonblocking(true)?;
        let shared = Arc::new(Mutex::new(Shared { now: State::default(), wishes: vec![], lasting: None }));
        let desk = Desk { shared: shared.clone(), bell: theirs };
        let called = name.to_string();
        thread::Builder::new().name(name.into()).spawn(move || {
            let mut pause = AGAIN.0;
            loop {
                let started = Instant::now();
                let Err(problem) = serve(&desk) else { return }; // the island is gone
                if !quiet(&desk.bell) {
                    return;
                }
                // Said once, not at every attempt while the service is not there.
                if pause == AGAIN.0 {
                    eprintln!("island: {called}: {problem}");
                }
                desk.say(State::default());
                if started.elapsed() > AGAIN.1 {
                    pause = AGAIN.0; // it was well for a while
                }
                match wait_for(service, &desk) {
                    Ok(Waited::Over) => return,
                    Ok(Waited::Yes) => pause = AGAIN.0,
                    Ok(Waited::No) if problem.is::<Restarted>() => pause = AGAIN.0,
                    // It is there and not well, or there is no bus.
                    Ok(Waited::No) | Err(_) => {
                        thread::sleep(pause);
                        pause = (pause * 2).min(AGAIN.1);
                    }
                }
                desk.start_over();
            }
        })?;
        Ok(Line { shared, bell })
    }

    pub fn fd(&self) -> RawFd {
        self.bell.as_raw_fd()
    }

    pub fn read(&self) -> State {
        quiet(&self.bell);
        lock(&self.shared).now.clone()
    }

    pub fn ask(&self, wish: Wish) {
        lock(&self.shared).wishes.push(wish);
        let _ = (&self.bell).write(&[1]);
    }
}

/// Whether the service had to be waited for.
enum Waited {
    Yes,
    No,
    /// The island is gone.
    Over,
}

/// Sleep until the service is on the bus.
fn wait_for<State, Wish>(service: &'static str, desk: &Desk<State, Wish>) -> Result<Waited, Problem> {
    // It hears about names from here on, so nothing falls between the question and the waiting.
    let mut bus = Bus::connect(service)?;
    let mut waited = Waited::No;
    while !bus.is_there()? {
        waited = Waited::Yes;
        loop {
            match bus.wait(&desk.bell, None) {
                Ok(Woken::Over) => return Ok(Waited::Over),
                Ok(_) => {} // a wish: `start_over` decides about it
                Err(problem) if problem.is::<Restarted>() => break,
                Err(problem) => return Err(problem),
            }
        }
    }
    Ok(waited)
}

impl<State: PartialEq, Wish: Lasting + Clone> Desk<State, Wish> {
    pub fn wishes(&self) -> Vec<Wish> {
        let mut shared = lock(&self.shared);
        let wishes = std::mem::take(&mut shared.wishes);
        if let Some(last) = wishes.iter().rfind(|w| w.lasts()) {
            shared.lasting = Some(last.clone());
        }
        wishes
    }

    /// The service is new and knows nothing: only what lasts is wished again.
    fn start_over(&self) {
        self.wishes();
        let mut shared = lock(&self.shared);
        let lasting = shared.lasting.clone();
        // One that came this very moment stays behind it.
        shared.wishes.splice(0..0, lasting);
    }

    /// How it is now. The island only hears about it when something changed.
    pub fn say(&self, now: State) {
        let mut shared = lock(&self.shared);
        if shared.now != now {
            shared.now = now;
            let _ = (&self.bell).write(&[1]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Lasting for u32 {}

    #[test]
    fn a_thread_tells_only_what_changed() {
        let line: Line<u32, u32> = Line::start("test", "test.nobody", |desk| {
            let mut sum = 0;
            loop {
                for n in desk.wishes() {
                    sum += n;
                    desk.say(sum / 10); // most wishes change nothing
                }
                let mut polled = libc::pollfd { fd: desk.bell.as_raw_fd(), events: libc::POLLIN, revents: 0 };
                // SAFETY: one entry that outlives the call.
                unsafe { libc::poll(&mut polled, 1, -1) };
                if !quiet(&desk.bell) {
                    return Ok(());
                }
            }
        })
        .unwrap();
        let rings = |line: &Line<u32, u32>| {
            let mut polled = libc::pollfd { fd: line.fd(), events: libc::POLLIN, revents: 0 };
            // SAFETY: as above.
            unsafe { libc::poll(&mut polled, 1, 200) > 0 }
        };
        line.ask(4);
        assert!(!rings(&line));
        line.ask(8);
        assert!(rings(&line));
        assert_eq!(line.read(), 1);
        assert!(!rings(&line), "read once, quiet again");
    }

    /// Read back by the library that cannot write it.
    #[test]
    fn a_no_is_an_error_with_a_name() {
        use rustbus::wire::unmarshal::{unmarshal_dynamic_header, unmarshal_header};
        for to in [":1.4", ":1.12345"] {
            let bytes = error_bytes(9, 77, to, "org.bluez.Error.Rejected");
            assert_eq!(bytes.len() % 8, 0);
            let (used, header) = unmarshal_header(&bytes, 0).unwrap();
            let (_, fields) = unmarshal_dynamic_header(&header, &bytes, used).unwrap();
            assert_eq!((header.typ, header.serial, header.body_len), (MessageType::Error, 9, 0));
            assert_eq!(fields.response_serial, Some(77));
            assert_eq!(fields.destination.as_deref(), Some(to));
            assert_eq!(fields.error_name.as_deref(), Some("org.bluez.Error.Rejected"));
        }
    }

    #[test]
    fn nested_answers_become_plain_values() {
        let bytes = Param::Container(Container::Array(rustbus::params::Array {
            element_sig: rustbus::signature::Type::Base(rustbus::signature::Base::Byte),
            values: vec![Param::Base(Base::Byte(72)), Param::Base(Base::Byte(105))],
        }));
        assert_eq!(value(&bytes), Value::Bytes(b"Hi".to_vec()));
        let pair = Param::Container(Container::Struct(vec![
            Param::Base(Base::Uint32(120)),
            Param::Base(Base::Uint32(7)),
        ]));
        assert_eq!(value(&pair), Value::Many(vec![Value::Number(120.0), Value::Number(7.0)]));
        assert_eq!(Value::Many(vec![Value::Text("/a".into()), Value::Other]).texts(), ["/a"]);
    }
}
