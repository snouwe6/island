//! Hears from PipeWire which programs get pictures: of the screen, or from a camera.
//!
//! PipeWire calls everything that makes or takes pictures a node, and a link joins two of them. A program
//! watches while its node is linked to a source and runs: a paused call keeps the link but does not run.
//! That rule was learned from Atoll, see THIRD-PARTY.md.
//!
//! This is the small part of the protocol needed for it, written after
//! <https://docs.pipewire.org/page_native_protocol.html>. A message is a head of 16 bytes and one value; a
//! value is its size, its kind, and its bytes, filled up to a multiple of 8.

use std::collections::HashMap;
use std::env;
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::time::Duration;

/// A value of the protocol. Kinds the island has no use for are `Other`.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Id(u32),
    Int(i32),
    Long(i64),
    Text(String),
    Group(Vec<Value>),
    Other,
}

use Value::{Group, Id, Int, Long, Text};

/// Groups inside groups, at most. The messages we read need three.
const DEEPEST: usize = 8;
/// A longer message means that something is broken.
const LONGEST: usize = 1 << 20;
/// PipeWire is stuck if it takes nothing for this long.
const PATIENCE: Duration = Duration::from_secs(2);

/// The objects every client begins with, and the one we ask for.
const CORE: u32 = 0;
const CLIENT: u32 = 1;
const REGISTRY: u32 = 2;
/// The version of the protocol, of the registry and of nodes that we speak.
const VERSION: i32 = 3;
/// `PW_NODE_STATE_RUNNING`.
const RUNNING: u32 = 3;
/// What a message about a node brings: its state, its facts.
const NEW_STATE: i64 = 1 << 2;
const NEW_FACTS: i64 = 1 << 3;

impl Value {
    fn text(words: &str) -> Value {
        Text(words.into())
    }

    fn write(&self, to: &mut Vec<u8>) {
        let (kind, body): (u32, Vec<u8>) = match self {
            Id(n) => (3, n.to_ne_bytes().into()),
            Int(n) => (4, n.to_ne_bytes().into()),
            Long(n) => (5, n.to_ne_bytes().into()),
            Text(words) => (8, [words.as_bytes(), &[0]].concat()),
            Group(parts) => {
                let mut body = vec![];
                parts.iter().for_each(|part| part.write(&mut body));
                (14, body)
            }
            Value::Other => (1, vec![]),
        };
        to.extend((body.len() as u32).to_ne_bytes());
        to.extend(kind.to_ne_bytes());
        to.extend(&body);
        to.resize(to.len().next_multiple_of(8), 0);
    }

    /// The value at the start of these bytes, and what follows it. None: that is not a value.
    fn read(from: &[u8], deep: usize) -> Option<(Value, &[u8])> {
        let (size, kind) = (word(from, 0)? as usize, word(from, 4)?);
        let body = from.get(8..8usize.checked_add(size)?)?;
        let value = match kind {
            3 => Id(word(body, 0)?),
            4 => Int(word(body, 0)? as i32),
            5 => Long(i64::from_ne_bytes(body.get(..8)?.try_into().ok()?)),
            8 => Text(String::from_utf8_lossy(body.strip_suffix(&[0])?).into_owned()),
            14 if deep < DEEPEST => {
                let (mut parts, mut rest) = (vec![], body);
                while !rest.is_empty() {
                    let (part, after) = Value::read(rest, deep + 1)?;
                    parts.push(part);
                    rest = after;
                }
                Group(parts)
            }
            _ => Value::Other,
        };
        // The last value may do without the bytes that fill it up.
        Some((value, from.get((8 + size).next_multiple_of(8)..).unwrap_or_default()))
    }
}

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_ne_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

type Facts = HashMap<String, String>;

/// Facts come as their number, then name and value in turn.
fn facts(value: &Value) -> Facts {
    let Group(parts) = value else { return Facts::new() };
    let pairs = parts.get(1..).unwrap_or_default().as_chunks::<2>().0.iter();
    pairs
        .filter_map(|pair| match pair {
            [Text(name), Text(value)] => Some((name.clone(), value.clone())),
            _ => None,
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Node,
    Link,
    Device,
    Client,
}

#[derive(Debug)]
struct Thing {
    kind: Kind,
    facts: Facts,
    runs: bool,
}

impl Thing {
    fn fact(&self, name: &str) -> &str {
        self.facts.get(name).map_or("", String::as_str)
    }
    fn number(&self, name: &str) -> Option<u32> {
        self.fact(name).parse().ok()
    }
    fn takes_pictures(&self) -> bool {
        // "Stream/Input/Unknown" is one that does not say beforehand which kind of picture it wants. What
        // counts in the end is that it is linked to a source of pictures.
        let class = self.fact("media.class").strip_prefix("Stream/Input/");
        self.kind == Kind::Node && class.is_some_and(|kind| kind != "Audio")
    }
}

/// A program that gets pictures.
#[derive(Clone, Debug, PartialEq)]
pub struct Viewer {
    pub name: String,
    pub process: Option<i32>,
    /// From a camera. Otherwise it is the screen.
    pub camera: bool,
}

/// Everything PipeWire told us of, by its number there.
#[derive(Default, Debug)]
struct Things(HashMap<u32, Thing>);

impl Things {
    fn is_camera(&self, source: &Thing) -> bool {
        let real = |thing: &Thing| matches!(thing.fact("device.api"), "v4l2" | "libcamera");
        let device = source.number("device.id").and_then(|id| self.0.get(&id));
        real(source) || device.is_some_and(real) || source.fact("media.role") == "Camera"
    }

    fn viewer(&self, link: &Thing) -> Option<Viewer> {
        let node = |end: &str| self.0.get(&link.number(end)?).filter(|t| t.kind == Kind::Node);
        let (source, taker) = (node("link.output.node")?, node("link.input.node")?);
        // A screen that is shared is a source, or a program that puts pictures out. Both have "Video" in them.
        let pictures = matches!(source.fact("media.class"), "Video/Source" | "Stream/Output/Video");
        if !(pictures && taker.takes_pictures() && taker.runs) {
            return None;
        }
        let client = taker.number("client.id").and_then(|id| self.0.get(&id));
        let names = ["application.name", "application.process.binary", "node.description", "node.name"];
        let known = names.iter().map(|name| taker.fact(name)).find(|name| !name.is_empty());
        let process = taker.number("application.process.id");
        let process = process.or(client.and_then(|c| c.number("pipewire.sec.pid")));
        Some(Viewer {
            name: known.unwrap_or("A program").into(),
            process: process.map(|id| id as i32),
            camera: self.is_camera(source),
        })
    }

    fn viewers(&self) -> Vec<Viewer> {
        let mut links: Vec<_> = self.0.iter().filter(|(_, t)| t.kind == Kind::Link).collect();
        links.sort_by_key(|(number, _)| **number);
        links.into_iter().filter_map(|(_, link)| self.viewer(link)).collect()
    }
}

/// A connection with PipeWire.
pub struct PipeWire {
    stream: UnixStream,
    sent: u32,
    /// The start of a message that has not arrived completely.
    rest: Vec<u8>,
    things: Things,
    /// Our number for a node we listen to, and PipeWire's.
    heard: HashMap<u32, u32>,
    /// Our numbers must follow each other without a gap, so those given back are used first.
    free: Vec<u32>,
    next: u32,
}

impl PipeWire {
    pub fn connect() -> std::io::Result<PipeWire> {
        let folder = ["PIPEWIRE_RUNTIME_DIR", "XDG_RUNTIME_DIR"].into_iter().find_map(env::var_os);
        let folder = folder.ok_or(ErrorKind::NotFound)?;
        let stream = UnixStream::connect(std::path::Path::new(&folder).join("pipewire-0"))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        let mut line = PipeWire {
            stream,
            sent: 0,
            rest: vec![],
            things: Things::default(),
            heard: HashMap::new(),
            free: vec![],
            next: REGISTRY + 1,
        };
        line.send(CORE, 1, &[Int(VERSION)])?; // hello
        let name = Group(vec![Int(1), Value::text("application.name"), Value::text("island")]);
        line.send(CLIENT, 2, &[name])?;
        line.send(CORE, 5, &[Int(VERSION), Int(REGISTRY as i32)])?; // tell me what there is, from now on
        Ok(line)
    }

    pub fn fd(&self) -> RawFd {
        self.stream.as_raw_fd()
    }

    pub fn viewers(&self) -> Vec<Viewer> {
        self.things.viewers()
    }

    fn send(&mut self, to: u32, what: u32, words: &[Value]) -> std::io::Result<()> {
        let mut body = vec![];
        Group(words.into()).write(&mut body);
        let head = [to, what << 24 | body.len() as u32, self.sent, 0];
        self.sent = self.sent.wrapping_add(1);
        let head: Vec<u8> = head.iter().flat_map(|n| n.to_ne_bytes()).collect();
        self.stream.write_all(&[head, body].concat())
    }

    /// Take in what has arrived. Call it when there is something to read: it waits otherwise.
    pub fn read(&mut self) -> std::io::Result<()> {
        // Files that come along with a message are closed by the system, as we do not ask for them.
        let mut bytes = [0; 16384];
        let size = self.stream.read(&mut bytes)?;
        if size == 0 {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        self.rest.extend(&bytes[..size]);
        while let (Some(to), Some(what)) = (word(&self.rest, 0), word(&self.rest, 4)) {
            let size = 16 + (what & 0xff_ffff) as usize;
            if size > LONGEST {
                return Err(ErrorKind::InvalidData.into());
            }
            if self.rest.len() < size {
                break;
            }
            let message: Vec<u8> = self.rest.drain(..size).collect();
            if let Some((Group(words), _)) = Value::read(&message[16..], 0) {
                self.take(to, what >> 24, &words)?;
            }
        }
        Ok(())
    }

    fn take(&mut self, to: u32, what: u32, words: &[Value]) -> std::io::Result<()> {
        match (to, what, words) {
            // Are you there?
            (CORE, 2, [Int(id), Int(number), ..]) => return self.send(CORE, 3, &[Int(*id), Int(*number)]),
            (CORE, 4, [Int(ours), ..]) => {
                if self.heard.remove(&(*ours as u32)).is_some() {
                    self.free.push(*ours as u32);
                }
            }
            (REGISTRY, 0, [Int(number), _, Text(kind), _, about, ..]) => {
                let short = kind.rsplit(':').next().unwrap_or("");
                let kind = match short {
                    "Node" => Kind::Node,
                    "Link" => Kind::Link,
                    "Device" => Kind::Device,
                    "Client" => Kind::Client,
                    _ => return Ok(()),
                };
                let thing = Thing { kind, facts: facts(about), runs: false };
                let listen = thing.takes_pictures();
                self.things.0.insert(*number as u32, thing);
                if listen {
                    return self.listen_to(*number as u32);
                }
            }
            (REGISTRY, 1, [Int(number), ..]) => _ = self.things.0.remove(&(*number as u32)),
            (ours, 0, [_, _, _, Long(new), _, _, Id(state), _, about, ..]) => {
                let thing = self.heard.get(&ours).and_then(|number| self.things.0.get_mut(number));
                if let Some(thing) = thing {
                    if new & NEW_STATE != 0 {
                        thing.runs = *state == RUNNING;
                    }
                    if new & NEW_FACTS != 0 {
                        thing.facts.extend(facts(about));
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// The registry does not say whether a node runs. The node itself does.
    fn listen_to(&mut self, number: u32) -> std::io::Result<()> {
        let ours = self.free.pop().unwrap_or_else(|| {
            self.next += 1;
            self.next - 1
        });
        self.heard.insert(ours, number);
        let kind = Value::text("PipeWire:Interface:Node");
        self.send(REGISTRY, 1, &[Int(number as i32), kind, Int(VERSION), Int(ours as i32)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(value: &Value) -> Vec<u8> {
        let mut all = vec![];
        value.write(&mut all);
        all
    }

    #[test]
    fn values_there_and_back() {
        let all = Group(vec![Int(-5), Id(3), Long(1 << 40), Value::text("Größe"), Group(vec![]), Int(7)]);
        assert_eq!(Value::read(&bytes(&all), 0), Some((all, &[][..])));
        assert_eq!(bytes(&Value::text("abc")), b"\x04\0\0\0\x08\0\0\0abc\0\0\0\0\0");
    }

    #[test]
    fn broken_messages_are_no_values() {
        let whole = bytes(&Group(vec![Int(1), Value::text("name")]));
        for end in 0..whole.len() {
            let _ = Value::read(&whole[..end], 0); // must not fall over
        }
        assert_eq!(Value::read(&whole[..12], 0), None);
        assert_eq!(Value::read(&[0xff; 40], 0), None, "a size that lies");
        let mut nested = Int(1);
        for _ in 0..1000 {
            nested = Group(vec![nested]);
        }
        assert!(Value::read(&bytes(&nested), 0).is_some(), "too deep is cut off, not followed");
    }

    fn thing(kind: Kind, about: &[(&str, &str)]) -> Thing {
        let facts = about.iter().map(|(name, value)| (name.to_string(), value.to_string())).collect();
        Thing { kind, facts, runs: true }
    }

    fn who(source: &[(&str, &str)], taker: &[(&str, &str)]) -> Vec<Viewer> {
        Things(HashMap::from([
            (1, thing(Kind::Node, source)),
            (2, thing(Kind::Node, taker)),
            (3, thing(Kind::Link, &[("link.output.node", "1"), ("link.input.node", "2")])),
            (4, thing(Kind::Device, &[("device.api", "v4l2")])),
            (5, thing(Kind::Client, &[("pipewire.sec.pid", "77")])),
        ]))
        .viewers()
    }

    #[test]
    fn cameras_and_screens() {
        let call = [("media.class", "Stream/Input/Video"), ("node.name", "call"), ("client.id", "5")];
        let is_camera = |source: &[(&str, &str)]| who(source, &call).first().map(|v| v.camera);
        let screen = ("media.class", "Video/Source");
        assert_eq!(is_camera(&[screen]), Some(false));
        assert_eq!(is_camera(&[("media.class", "Stream/Output/Video")]), Some(false), "as KDE does it");
        assert_eq!(is_camera(&[screen, ("device.id", "4")]), Some(true));
        assert_eq!(is_camera(&[screen, ("media.role", "Camera")]), Some(true), "one made by a program");
        assert_eq!(is_camera(&[("media.class", "Audio/Source")]), None);
        let viewer = Viewer { name: "call".into(), process: Some(77), camera: false };
        assert_eq!(who(&[screen], &call), [viewer]);
        assert_eq!(who(&[screen], &[("media.class", "Stream/Input/Unknown")]).len(), 1, "GStreamer");
        assert!(who(&[screen], &[("media.class", "Stream/Input/Audio")]).is_empty());
        assert!(who(&[screen], &[("media.class", "Audio/Sink")]).is_empty());
    }
}
