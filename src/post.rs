//! The notification server: hears what other programs want to tell you (`org.freedesktop.Notifications`,
//! specification 1.3), and tells them what became of it.
//!
//! A thread of its own sleeps until there is a message. What the messages mean for the island is in
//! `notice.rs`. The name on the bus can only have one owner. While another server has it, the bus keeps us
//! in line, and gives it to us when the other one goes: nobody has to ask again and again.
//!
//! Everything in a message was written by a stranger. Texts are cut, sizes are checked before memory is
//! taken, and answers go to the sender's address only, not to everybody on the bus.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::{fs, thread};

use tiny_skia::Pixmap;

use image::{ImageReader, Limits, RgbaImage, imageops};
use rustbus::connection::Timeout;
use rustbus::message_builder::{HeaderFlags, MarshalledMessage};
use rustbus::wire::marshal::traits::SignatureBuffer;
use rustbus::wire::unmarshal::traits::Variant;
use rustbus::wire::unmarshal::{UnmarshalContext, UnmarshalResult};
use rustbus::{MessageBuilder, RpcConn, Signature, Unmarshal, signature, standard_messages};

use crate::bus::{Problem, first, keep_to_ourselves, lock, refuse};
use crate::cover;
use crate::notice::{KEPT, Notice, Out, plain};
use crate::players::quiet;
use crate::whose::{Whose, family};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const BUS: &str = "org.freedesktop.DBus";
const PATIENCE: Duration = Duration::from_secs(5);
/// Without a bus, try again after this long.
const AGAIN: Duration = Duration::from_secs(10);
/// Letters that are kept of a program's name, a title, a text and a button.
const LETTERS: [usize; 4] = [80, 200, 600, 40];
/// A button's name goes back to the sender as it came, so one longer than this is left out instead of cut.
const KEY: usize = 200;
const BUTTONS: usize = 3;
/// Pictures are kept this large at most, on their longer side.
pub const SIDE: u32 = 96;
/// Larger ones are not read at all.
const LARGEST: (u32, u64) = (4096, 8 << 20);

/// A picture that came with a message: red, green, blue and alpha for every point.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub points: Vec<u8>,
}

impl Picture {
    /// Its middle as a square with round corners, for the screen. `side` is in pixels.
    pub fn fitted(&self, side: f64) -> Option<Pixmap> {
        let all = RgbaImage::from_raw(self.width, self.height, self.points.clone())?;
        cover::square(all, side.round() as u32)
    }
}

#[derive(Debug)]
pub enum Event {
    /// We are the notification server now, or are not any more.
    Ours(bool),
    Came(Box<Notice>, Option<Picture>),
    /// Its sender takes it back.
    Withdrawn(u32),
    /// The sender at this address is this process, with its parents.
    Is(String, Vec<i32>),
    /// The sender at this address left.
    Gone(String),
}

#[derive(Default)]
struct Shared {
    events: Vec<Event>,
    out: Vec<Out>,
}

/// The island's end. When it is dropped, the thread ends and the name is free.
pub struct Post {
    shared: Arc<Mutex<Shared>>,
    bell: UnixStream,
}

impl Post {
    pub fn start() -> std::io::Result<Post> {
        let (bell, theirs) = UnixStream::pair()?;
        bell.set_nonblocking(true)?;
        theirs.set_nonblocking(true)?;
        let shared = Arc::new(Mutex::new(Shared::default()));
        let desk = Desk { shared: shared.clone(), bell: theirs };
        thread::Builder::new().name("notifications".into()).spawn(move || {
            // Numbers go on after a broken connection, so none means two messages.
            let mut last = 0;
            loop {
                let ended = Server::connect(&desk, last).and_then(|mut server| {
                    let ended = server.serve();
                    last = server.last;
                    ended
                });
                let Err(problem) = ended else { return }; // the island is gone
                eprintln!("island: notifications: {problem}");
                desk.tell(Event::Ours(false));
                thread::sleep(AGAIN);
                if !quiet(&desk.bell) {
                    return;
                }
            }
        })?;
        Ok(Post { shared, bell })
    }

    pub fn fd(&self) -> RawFd {
        self.bell.as_raw_fd()
    }

    pub fn read(&self) -> Vec<Event> {
        quiet(&self.bell);
        std::mem::take(&mut lock(&self.shared).events)
    }

    /// Let the senders know.
    pub fn answer(&self, out: Vec<Out>) {
        if !out.is_empty() {
            lock(&self.shared).out.extend(out);
            let _ = (&self.bell).write(&[1]);
        }
    }
}

/// The thread's end.
struct Desk {
    shared: Arc<Mutex<Shared>>,
    bell: UnixStream,
}

impl Desk {
    fn tell(&self, event: Event) {
        lock(&self.shared).events.push(event);
        let _ = (&self.bell).write(&[1]);
    }
}

/// Whose number it is.
struct Owner {
    sender: String,
    program: String,
    /// Still on the bus.
    here: bool,
}

struct Server<'a> {
    connection: RpcConn,
    desk: &'a Desk,
    /// The number given last.
    last: u32,
    owners: BTreeMap<u32, Owner>,
    /// Senders we hear leaving.
    watched: HashSet<String>,
    /// Questions which process a sender is.
    asked: HashMap<u32, String>,
}

impl<'a> Server<'a> {
    fn connect(desk: &'a Desk, last: u32) -> Result<Server<'a>, Problem> {
        let connection = keep_to_ourselves(RpcConn::session_conn(Timeout::Duration(PATIENCE))?);
        let (owners, watched, asked) = Default::default();
        let mut server = Server { connection, desk, last, owners, watched, asked };
        server.say(standard_messages::request_name(NAME, 0))?; // 0: wait in line
        Ok(server)
    }

    fn send(&mut self, mut message: MarshalledMessage) -> Result<u32, Problem> {
        let sent = self.connection.send_message(&mut message)?;
        Ok(sent.write(Timeout::Duration(PATIENCE)).map_err(|(_, e)| e)?)
    }

    /// Send something whose answer does not matter. Answers nobody reads would pile up.
    fn say(&mut self, mut message: MarshalledMessage) -> Result<(), Problem> {
        HeaderFlags::NoReplyExpected.set(&mut message.flags);
        self.send(message).map(drop)
    }

    /// Pass everything on, both ways. Ends well when the island is gone.
    fn serve(&mut self) -> Result<(), Problem> {
        loop {
            let out = std::mem::take(&mut lock(&self.desk.shared).out);
            for out in out {
                self.answer(out)?;
            }
            while let Some(signal) = self.connection.try_get_signal() {
                self.hear(signal)?;
            }
            let answered: Vec<u32> = self.asked.keys().copied().collect();
            for number in answered {
                if let Some(answer) = self.connection.try_get_response(number) {
                    let sender = self.asked.remove(&number).unwrap_or_default();
                    match first(answer).and_then(|v| v.number()) {
                        Some(process) => self.desk.tell(Event::Is(sender, family(process as i32))),
                        None => self.gone(sender)?,
                    }
                }
            }
            while let Some(call) = self.connection.try_get_call() {
                self.take(call)?;
            }
            let wait = |fd: RawFd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
            let mut both = [wait(self.connection.conn().as_raw_fd()), wait(self.desk.bell.as_raw_fd())];
            // SAFETY: a list of two that outlives the call.
            unsafe { libc::poll(both.as_mut_ptr(), 2, -1) };
            if both[1].revents != 0 && !quiet(&self.desk.bell) {
                return Ok(());
            }
            if both[0].revents != 0 {
                self.connection.refill_once(Timeout::Duration(PATIENCE))?;
            }
        }
    }

    /// Tell a sender how its message ended, or which button was pressed.
    fn answer(&mut self, out: Out) -> Result<(), Problem> {
        let id = match out {
            Out::Closed(id, _) | Out::Pressed(id, _) => id,
        };
        let Some(owner) = self.owners.get(&id).filter(|o| o.here) else { return Ok(()) };
        let signal =
            |member: &str| MessageBuilder::new().signal(NAME, member, PATH).to(&owner.sender).build();
        let message = match out {
            Out::Closed(id, why) => {
                let mut message = signal("NotificationClosed");
                message.body.push_param2(id, why)?;
                self.owners.remove(&id);
                message
            }
            Out::Pressed(id, key) => {
                let mut message = signal("ActionInvoked");
                message.body.push_param2(id, key.as_str())?;
                message
            }
        };
        self.say(message)
    }

    /// The bus itself says something.
    fn hear(&mut self, signal: MarshalledMessage) -> Result<(), Problem> {
        if signal.dynheader.sender.as_deref() != Some(BUS) {
            return Ok(());
        }
        let member = signal.dynheader.member.clone().unwrap_or_default();
        let name: &str = signal.body.parser().get()?;
        match member.as_str() {
            "NameAcquired" if name == NAME => self.desk.tell(Event::Ours(true)),
            "NameLost" if name == NAME => self.desk.tell(Event::Ours(false)),
            // We only listen for names that end.
            "NameOwnerChanged" => self.gone(name.to_string())?,
            _ => {}
        }
        Ok(())
    }

    fn leaving(sender: &str) -> String {
        format!("type='signal',sender='{BUS}',member='NameOwnerChanged',arg0='{sender}',arg2=''")
    }

    /// Hear when this sender leaves, and learn which process it is.
    fn watch(&mut self, sender: &str) -> Result<(), Problem> {
        if !self.watched.insert(sender.into()) {
            return Ok(());
        }
        self.say(standard_messages::add_match(&Self::leaving(sender)))?;
        // Most leave at once, maybe before we listened. Then this has no answer but an error.
        let mut question = MessageBuilder::new()
            .call("GetConnectionUnixProcessID")
            .with_interface(BUS)
            .on("/org/freedesktop/DBus")
            .at(BUS)
            .build();
        question.body.push_param(sender)?;
        let number = self.send(question)?;
        self.asked.insert(number, sender.into());
        Ok(())
    }

    fn gone(&mut self, sender: String) -> Result<(), Problem> {
        if !self.watched.remove(&sender) {
            return Ok(());
        }
        self.owners.values_mut().filter(|o| o.sender == sender).for_each(|o| o.here = false);
        self.say(standard_messages::remove_match(&Self::leaving(&sender)))?;
        self.desk.tell(Event::Gone(sender));
        Ok(())
    }

    /// A program asks something of us.
    fn take(&mut self, call: MarshalledMessage) -> Result<(), Problem> {
        let header = &call.dynheader;
        let mut answer = header.make_response();
        match (header.interface.as_deref(), header.member.as_deref().unwrap_or_default()) {
            (Some(NAME) | None, "Notify") => match self.notify(&call) {
                Some(id) => answer.body.push_param(id)?,
                None => {
                    return refuse(&mut self.connection, header, "org.freedesktop.DBus.Error.InvalidArgs");
                }
            },
            (Some(NAME) | None, "CloseNotification") => {
                let id: Option<u32> = call.body.parser().get().ok();
                let own =
                    |id: &u32| self.owners.get(id).is_some_and(|o| Some(&o.sender) == header.sender.as_ref());
                let Some(id) = id.filter(own) else {
                    return refuse(&mut self.connection, header, "org.freedesktop.DBus.Error.InvalidArgs");
                };
                self.desk.tell(Event::Withdrawn(id));
            }
            (Some(NAME) | None, "GetCapabilities") => {
                answer.body.push_param(vec!["actions", "body", "icon-static", "persistence"])?;
            }
            (Some(NAME) | None, "GetServerInformation") => {
                answer.body.push_param4("island", "island", env!("CARGO_PKG_VERSION"), "1.3")?;
            }
            (Some("org.freedesktop.DBus.Peer"), "Ping") => {}
            (Some("org.freedesktop.DBus.Introspectable"), "Introspect") => answer.body.push_param(ABOUT)?,
            _ => return refuse(&mut self.connection, header, "org.freedesktop.DBus.Error.UnknownMethod"),
        }
        self.say(answer)
    }

    /// Read a message and pass it on. Returns its number. None: that was no message.
    fn notify(&mut self, call: &MarshalledMessage) -> Option<u32> {
        let sender = call.dynheader.sender.clone()?;
        let mut parts = call.body.parser();
        let (program, replaces, icon, title, body) = parts.get5::<&str, u32, &str, &str, &str>().ok()?;
        let (actions, hints, expire) = parts.get3::<Vec<&str>, HashMap<&str, Variant>, i32>().ok()?;

        let text = |name: &str| hints.get(name).and_then(|v| v.get::<&str>().ok()).unwrap_or("");
        let yes = |name: &str| hints.get(name).and_then(|v| v.get::<bool>().ok()).unwrap_or(false);
        let program = plain(program, LETTERS[0]);
        let id = self.number(replaces, &sender, &program);
        self.watch(&sender).ok()?;

        // Chromium deletes its picture right after sending, so it is read now.
        let packed = ["image-data", "image_data", "icon_data"].into_iter().find_map(|n| hints.get(n));
        let paths = [text("image-path"), text("image_path"), icon];
        let picture = packed
            .and_then(|v| v.get::<Packed>().ok())
            .and_then(unpack)
            .or_else(|| paths.into_iter().filter_map(path_of).find_map(open));

        let entry = plain(text("desktop-entry"), LETTERS[1]);
        let named =
            |name: &str| (!name.is_empty() && path_of(name).is_none()).then(|| plain(name, LETTERS[1]));
        let (pairs, _) = actions.as_chunks::<2>();
        let buttons = pairs.iter().filter(|a| a[0] != "default" && a[0].len() <= KEY);
        let buttons = buttons.map(|a| (a[0].to_string(), plain(a[1], LETTERS[3])));
        let notice = Notice {
            id,
            at: crate::clock::seconds(),
            icon: named(icon).or_else(|| named(&entry)).unwrap_or_default(),
            title: plain(title, LETTERS[1]),
            body: plain(body, LETTERS[2]),
            buttons: buttons.filter(|b| !b.1.is_empty()).take(BUTTONS).collect(),
            clickable: pairs.iter().any(|a| a[0] == "default"),
            urgent: hints.get("urgency").and_then(|v| v.get::<u8>().ok()) == Some(2),
            expire,
            transient: yes("transient"),
            resident: yes("resident"),
            alive: true,
            whose: Whose { processes: vec![], names: vec![entry, program.clone()] },
            listed_only: false,
            program,
            sender,
        };
        self.desk.tell(Event::Came(Box::new(notice), picture));
        Some(id)
    }

    /// The number of a message: the old one for a new version of it, else a new one.
    fn number(&mut self, replaces: u32, sender: &str, program: &str) -> u32 {
        // Scripts send every version with a new notify-send. Theirs may go on with what a gone one left.
        let may = |o: &Owner| o.sender == sender || (!o.here && o.program == program);
        let id = match self.owners.get(&replaces).is_some_and(may) {
            true => replaces,
            false => {
                self.last = self.last.checked_add(1).unwrap_or(1);
                self.last
            }
        };
        self.owners.insert(id, Owner { sender: sender.into(), program: program.into(), here: true });
        while self.owners.len() > 2 * KEPT {
            self.owners.pop_first();
        }
        id
    }
}

/// For programs that look before they ask.
const ABOUT: &str = r#"<node><interface name="org.freedesktop.Notifications">
<method name="Notify"><arg type="s"/><arg type="u"/><arg type="s"/><arg type="s"/><arg type="s"/><arg type="as"/>
<arg type="a{sv}"/><arg type="i"/><arg type="u" direction="out"/></method>
<method name="CloseNotification"><arg type="u"/></method>
<method name="GetCapabilities"><arg type="as" direction="out"/></method>
<method name="GetServerInformation"><arg type="s" direction="out"/><arg type="s" direction="out"/>
<arg type="s" direction="out"/><arg type="s" direction="out"/></method>
<signal name="NotificationClosed"><arg type="u"/><arg type="u"/></signal>
<signal name="ActionInvoked"><arg type="u"/><arg type="s"/></signal>
</interface></node>"#;

// ── Pictures ─────────────────────────────────────────────────────────────────────────────────────────

/// A picture as it lies in the message. The points stay there until they are made smaller: as single
/// values of the bus they would take thirty times as much memory.
struct Packed<'a> {
    width: i32,
    height: i32,
    /// Bytes from one row to the next.
    row: i32,
    /// Bytes for one point: 4 with alpha, else 3.
    point: i32,
    bytes: &'a [u8],
}

const PACKED: &str = "(iiibiiay)";

impl Signature for Packed<'_> {
    fn signature() -> signature::Type {
        signature::Type::parse_description(PACKED).unwrap().remove(0) // it is a fixed text
    }
    fn alignment() -> usize {
        8
    }
    fn sig_str(text: &mut SignatureBuffer) {
        text.push_str(PACKED);
    }
    fn has_sig(text: &str) -> bool {
        text == PACKED
    }
}

impl<'buf, 'fds> Unmarshal<'buf, 'fds> for Packed<'buf> {
    fn unmarshal(from: &mut UnmarshalContext<'fds, 'buf>) -> UnmarshalResult<Self> {
        let start = from.offset;
        let (_, (width, height, row, _alpha)) = <(i32, i32, i32, bool)>::unmarshal(from)?;
        from.align_to(4)?;
        let (_, _bits) = i32::unmarshal(from)?;
        let (_, point) = i32::unmarshal(from)?;
        let (_, bytes) = <&[u8]>::unmarshal(from)?;
        Ok((from.offset - start, Packed { width, height, row, point, bytes }))
    }
}

fn unpack(p: Packed) -> Option<Picture> {
    let side = |n: i32| u32::try_from(n).ok().filter(|n| (1..=LARGEST.0).contains(n));
    let (width, height) = (side(p.width)?, side(p.height)?);
    let point = usize::try_from(p.point).ok().filter(|n| [3, 4].contains(n))?;
    let row = usize::try_from(p.row).ok().filter(|row| *row >= width as usize * point)?;
    // The last row may end with its last point.
    let needed = row.checked_mul(height as usize - 1)?.checked_add(width as usize * point)?;
    if p.bytes.len() < needed {
        return None;
    }
    let all = RgbaImage::from_fn(width, height, |x, y| {
        let at = y as usize * row + x as usize * point;
        let b = &p.bytes[at..at + point];
        image::Rgba([b[0], b[1], b[2], b.get(3).copied().unwrap_or(255)])
    });
    Some(smaller(all))
}

fn smaller(all: RgbaImage) -> Picture {
    let (width, height) = all.dimensions();
    let longer = width.max(height);
    let all = if longer > SIDE {
        let part = |n: u32| (n * SIDE / longer).max(1);
        imageops::thumbnail(&all, part(width), part(height))
    } else {
        all
    };
    Picture { width: all.width(), height: all.height(), points: all.into_raw() }
}

/// The file this names, if it is not the name of an icon.
fn path_of(name: &str) -> Option<PathBuf> {
    let Some(address) = name.strip_prefix("file://") else {
        return name.starts_with('/').then(|| name.into());
    };
    let mut path = vec![];
    let mut bytes = address.bytes();
    while let Some(b) = bytes.next() {
        let code = |b: Option<u8>| (b? as char).to_digit(16);
        let letter = match b {
            b'%' => (code(bytes.next())? * 16 + code(bytes.next())?) as u8,
            _ => b,
        };
        path.push(letter);
    }
    String::from_utf8(path).ok().filter(|p| p.starts_with('/')).map(PathBuf::from)
}

fn open(path: PathBuf) -> Option<Picture> {
    // Opening a pipe would wait for ever.
    fs::metadata(&path).ok().filter(|m| m.is_file() && m.len() <= LARGEST.1)?;
    let mut reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let mut limits = Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(LARGEST.0), Some(LARGEST.0));
    reader.limits(limits);
    Some(smaller(reader.decode().ok()?.into_rgba8()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_of_files() {
        let path = |name| path_of(name).map(|p| p.to_string_lossy().to_string());
        assert_eq!(path("file:///a%20b/%C3%A4.png").as_deref(), Some("/a b/ä.png"));
        assert_eq!(path("/x.png").as_deref(), Some("/x.png"));
        for name in ["firefox", "", "file://elsewhere/x", "file:///%", "file:///%zz", "file:///%ff"] {
            assert_eq!(path(name), None, "{name}");
        }
    }

    #[test]
    fn pictures_with_odd_sizes() {
        let bytes = [9; 100];
        let picture = |width, height, row, point| {
            unpack(Packed { width, height, row, point, bytes: &bytes })
                .map(|p| (p.width, p.height, p.points.len()))
        };
        assert_eq!(picture(5, 5, 20, 4), Some((5, 5, 100)));
        assert_eq!(picture(5, 6, 16, 3), Some((5, 6, 120)), "rows with a gap, but not after the last one");
        for (w, h, row, point) in [
            (5, 6, 20, 4),
            (5, 5, 19, 4),
            (5, 5, 0, 4),
            (0, 5, 20, 4),
            (-5, 5, 20, 4),
            (5, 5, 20, 1),
            (i32::MAX, i32::MAX, i32::MAX, 4),
        ] {
            assert_eq!(picture(w, h, row, point), None, "{w} {h} {row} {point}");
        }
    }

    #[test]
    fn large_ones_get_smaller_and_keep_their_shape() {
        let p = smaller(RgbaImage::from_pixel(400, 100, image::Rgba([1, 2, 3, 255])));
        assert_eq!((p.width, p.height, &p.points[..4]), (96, 24, &[1, 2, 3, 255][..]));
    }
}
