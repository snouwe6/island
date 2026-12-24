//! Hears and sets the volume of the output in use.
//!
//! It speaks the PulseAudio protocol, which PipeWire understands too, on a thread of its own: the
//! thread sleeps until the server or the island has something to say. No helper program is started.
//! How to listen was learned from kumaUI and Mandara, see THIRD-PARTY.md.

use std::ffi::CString;
use std::io::{Cursor, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use std::{env, fs, thread};

use pulseaudio::protocol::{self, ChannelVolume, Command, SinkInfo, SubscriptionMask, Volume};

use crate::chime::Wave;
use crate::outputs::{Output, worth_showing};

/// The server's name for the output in use, whichever that is.
const IN_USE: &std::ffi::CStr = c"@DEFAULT_SINK@";
/// A server that says nothing for this long is not well.
const PATIENCE: Duration = Duration::from_secs(5);
/// Without a server, try again after this many seconds, then twice as long, up to the second number.
const AGAIN: (u64, u64) = (1, 30);
/// Answers are far smaller. A longer one means that something is broken.
const LONGEST: u32 = 1 << 20;

/// How loud it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Loudness {
    /// 1 is 100%. Other programs can set more.
    pub level: f64,
    pub muted: bool,
    /// Which output this is.
    pub output: CString,
}

#[derive(Clone, Copy)]
enum Want {
    Level(f64),
    Mute(bool),
}

/// What the island and the thread share.
#[derive(Default)]
struct Shared {
    now: Option<Loudness>,
    outputs: Vec<Output>,
    /// An output to use from now on, and a socket of it.
    output: Option<(CString, Option<CString>)>,
    level: Option<f64>,
    mute: Option<bool>,
    /// How many times the island wanted something, and how many of those are done.
    asked: u64,
    done: u64,
}

pub struct Sound {
    shared: Arc<Mutex<Shared>>,
    /// One byte means "look": from the thread to the island, and the other way round.
    bell: UnixStream,
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(|broken| broken.into_inner())
}

/// Forget the bell's bytes; how many there were says nothing.
fn quiet(mut bell: &UnixStream) {
    let mut bytes = [0; 64];
    while matches!(bell.read(&mut bytes), Ok(1..)) {}
}

impl Sound {
    pub fn start() -> std::io::Result<Sound> {
        let (bell, theirs) = UnixStream::pair()?;
        bell.set_nonblocking(true)?;
        theirs.set_nonblocking(true)?;
        let shared = Arc::new(Mutex::new(Shared::default()));
        let for_thread = shared.clone();
        thread::Builder::new().name("sound".into()).spawn(move || listen(&for_thread, &theirs))?;
        Ok(Sound { shared, bell })
    }

    pub fn fd(&self) -> RawFd {
        self.bell.as_raw_fd()
    }

    /// The newest that was heard. Nothing while a wish of ours is on its way: that news is old.
    /// The inner `None` means there is no sound server.
    pub fn read(&self) -> Option<Option<Loudness>> {
        quiet(&self.bell);
        let shared = lock(&self.shared);
        (shared.asked == shared.done).then(|| shared.now.clone())
    }

    pub fn set(&self, level: f64) {
        self.want(Want::Level(level));
    }

    pub fn mute(&self, yes: bool) {
        self.want(Want::Mute(yes));
    }

    /// Where the sound can come out.
    pub fn outputs(&self) -> Vec<Output> {
        lock(&self.shared).outputs.clone()
    }

    /// Whatever plays moves there too: the server sees to that.
    pub fn use_output(&self, id: CString, port: Option<CString>) {
        let mut shared = lock(&self.shared);
        shared.output = Some((id, port));
        // Loudness is not asked for: the bar has to show what the new output has.
        shared.asked += 1;
        let _ = (&self.bell).write(&[1]);
    }

    /// Only the newest wish counts: a Bluetooth headset would play them all, one after the other.
    fn want(&self, want: Want) {
        let mut shared = lock(&self.shared);
        match want {
            Want::Level(level) => shared.level = Some(level),
            Want::Mute(yes) => shared.mute = Some(yes),
        }
        shared.asked += 1;
        let _ = (&self.bell).write(&[1]);
    }
}

type Problem = Box<dyn std::error::Error>;

/// The thread: stay connected for as long as the island runs.
fn listen(shared: &Mutex<Shared>, bell: &UnixStream) {
    let mut pause = AGAIN.0;
    loop {
        if let Ok(mut server) = Server::connect() {
            pause = AGAIN.0;
            let _ = server.serve(shared, bell); // ends when the server does
        }
        {
            let mut shared = lock(shared);
            (shared.now, shared.outputs, shared.output) = (None, vec![], None);
            (shared.level, shared.mute, shared.done) = (None, None, shared.asked);
        }
        if (&*bell).write(&[1]).is_err_and(|e| e.kind() != std::io::ErrorKind::WouldBlock) {
            return; // the island is gone
        }
        thread::sleep(Duration::from_secs(pause));
        pause = (pause * 2).min(AGAIN.1);
    }
}

/// One connection with the sound server.
pub struct Server {
    stream: UnixStream,
    version: u16,
    number: u32,
    /// It said that something changed since we last looked.
    changed: bool,
}

impl Server {
    pub fn connect() -> Result<Server, Problem> {
        let path = pulseaudio::socket_path_from_env().ok_or("no sound server")?;
        let stream = UnixStream::connect(path)?;
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        let mut server = Server { stream, version: protocol::MAX_VERSION, number: 0, changed: false };
        let me = protocol::AuthParams {
            version: protocol::MAX_VERSION,
            supports_shm: false,
            supports_memfd: false,
            cookie: cookie(),
        };
        let packet = server.ask(&Command::Auth(me))?;
        let (_, answer) = protocol::read_reply_message::<protocol::AuthReply>(
            &mut Cursor::new(packet),
            protocol::MAX_VERSION,
        )?;
        server.version = answer.version.min(protocol::MAX_VERSION);
        let mut about = protocol::Props::new();
        about.set(protocol::Prop::ApplicationName, c"island");
        server.ask(&Command::SetClientName(about))?;
        Ok(server)
    }

    /// Send a command and wait for the packet that answers it. News in between is noted.
    fn ask(&mut self, command: &Command) -> Result<Vec<u8>, Problem> {
        self.number += 1;
        let mut packet = vec![];
        protocol::write_command_message(&mut packet, self.number, command, self.version)?;
        self.stream.write_all(&packet)?;
        loop {
            let packet = self.read()?;
            if number(&packet) == Some(self.number) {
                return Ok(packet);
            }
            self.changed = true;
        }
    }

    pub fn fd(&self) -> RawFd {
        self.stream.as_raw_fd()
    }

    /// From now on, say when a program begins or ends recording.
    pub fn follow_recordings(&mut self) -> Result<(), Problem> {
        self.tell(&Command::Subscribe(SubscriptionMask::SOURCE_OUTPUT))
    }

    /// Take in one piece of news. Call it when there is something to read: it waits otherwise.
    pub fn hear(&mut self) -> Result<(), Problem> {
        self.read().map(drop)
    }

    /// The programs that listen to a microphone now, with their processes. Not those that record what the
    /// speakers play, only measure how loud it is, or have paused.
    pub fn recordings(&mut self) -> Result<Vec<(String, Option<i32>)>, Problem> {
        let packet = self.ask(&Command::GetSourceInfoList)?;
        let (_, sources) =
            protocol::read_reply_message::<protocol::SourceInfoList>(&mut Cursor::new(packet), self.version)?;
        let packet = self.ask(&Command::GetSourceOutputInfoList)?;
        let (_, all) = protocol::read_reply_message::<protocol::SourceOutputInfoList>(
            &mut Cursor::new(packet),
            self.version,
        )?;
        let speakers =
            |index: u32| sources.iter().any(|s| s.index == index && s.monitor_of_sink_index.is_some());
        let listens = all.iter().filter(|r| {
            let measures = r.resample_method.as_deref() == Some(c"peaks")
                || fact(&r.props, c"resample.peaks").as_deref() == Some("true");
            !(r.corked || measures || speakers(r.source_index))
        });
        Ok(listens
            .map(|r| {
                let names = [c"application.name", c"application.process.binary"];
                let name = names.iter().find_map(|name| fact(&r.props, name));
                let process = fact(&r.props, c"application.process.id").and_then(|id| id.parse().ok());
                (name.unwrap_or_else(|| r.name.to_string_lossy().into_owned()), process)
            })
            .collect())
    }

    /// Send a command that is answered with yes or no.
    fn tell(&mut self, command: &Command) -> Result<(), Problem> {
        let packet = self.ask(command)?;
        protocol::read_ack_message(&mut Cursor::new(packet))?;
        Ok(())
    }

    fn read(&mut self) -> Result<Vec<u8>, Problem> {
        let mut packet = vec![0; protocol::DESCRIPTOR_SIZE];
        self.stream.read_exact(&mut packet)?;
        let length = protocol::read_descriptor(&mut Cursor::new(&packet))?.length;
        if length > LONGEST {
            return Err("the sound server sent something odd".into());
        }
        packet.resize(protocol::DESCRIPTOR_SIZE + length as usize, 0);
        self.stream.read_exact(&mut packet[protocol::DESCRIPTOR_SIZE..])?;
        Ok(packet)
    }

    /// Hear what an output plays, from now on, as one channel of 16 bits. `piece` is how many samples
    /// to send at once. Returns the number its sound will carry; read it with `sound`.
    pub fn record(&mut self, output: &CString, rate: u32, piece: u32) -> Result<u32, Problem> {
        let mut about = protocol::Props::new();
        about.set(protocol::Prop::MediaName, c"Moving bars");
        let wish = protocol::RecordStreamParams {
            sample_spec: protocol::SampleSpec {
                format: protocol::SampleFormat::S16Le,
                channels: 1,
                sample_rate: rate,
            },
            channel_map: protocol::ChannelMap::mono(),
            // Every output has a source of this name that repeats what it plays.
            source_name: Some(CString::new([output.as_bytes(), b".monitor"].concat())?),
            buffer_attr: protocol::stream::BufferAttr {
                max_length: u32::MAX,
                fragment_size: piece * 2,
                ..Default::default()
            },
            flags: protocol::stream::StreamFlags { adjust_latency: true, ..Default::default() },
            props: about,
            ..Default::default()
        };
        let packet = self.ask(&Command::CreateRecordStream(wish))?;
        let (_, made) = protocol::read_reply_message::<protocol::CreateRecordStreamReply>(
            &mut Cursor::new(packet),
            self.version,
        )?;
        Ok(made.channel)
    }

    /// The next piece of a recording. None: nothing for a while, or it was something else.
    pub fn sound(&mut self, channel: u32) -> Result<Option<Vec<u8>>, Problem> {
        let mut packet = match self.read() {
            Ok(packet) => packet,
            Err(e) => {
                let late = e.downcast_ref::<std::io::Error>().map(std::io::Error::kind);
                return match late {
                    Some(std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Ok(None),
                    _ => Err(e),
                };
            }
        };
        let about = protocol::read_descriptor(&mut Cursor::new(&packet))?;
        Ok((about.channel == channel).then(|| packet.split_off(protocol::DESCRIPTOR_SIZE)))
    }

    /// Begin to play. Returns the number to `write` the sound with.
    pub fn play(&mut self, wave: &Wave) -> Result<u32, Problem> {
        let mut about = protocol::Props::new();
        about.set(protocol::Prop::MediaName, c"Timer");
        // As loud as the other sounds of the system, if somebody has set that.
        about.set(protocol::Prop::MediaRole, c"event");
        let wish = protocol::PlaybackStreamParams {
            sample_spec: protocol::SampleSpec {
                format: protocol::SampleFormat::S16Le,
                channels: wave.channels,
                sample_rate: wave.rate,
            },
            channel_map: match wave.channels {
                1 => protocol::ChannelMap::mono(),
                _ => protocol::ChannelMap::stereo(),
            },
            buffer_attr: protocol::stream::BufferAttr {
                max_length: u32::MAX,
                target_length: wave.samples.len() as u32,
                // It plays as soon as there is something, also after a silence.
                pre_buffering: 1,
                minimum_request_length: u32::MAX,
                ..Default::default()
            },
            props: about,
            ..Default::default()
        };
        let packet = self.ask(&Command::CreatePlaybackStream(wish))?;
        let (_, made) = protocol::read_reply_message::<protocol::CreatePlaybackStreamReply>(
            &mut Cursor::new(packet),
            self.version,
        )?;
        Ok(made.channel)
    }

    pub fn write(&mut self, stream: u32, samples: &[u8]) -> Result<(), Problem> {
        // No server takes pieces of any size.
        for piece in samples.chunks(1 << 16) {
            let mut packet = vec![];
            protocol::write_memblock(&mut packet, stream, piece, 0)?;
            self.stream.write_all(&packet)?;
        }
        Ok(())
    }

    /// The output in use. None while there is none.
    fn output(&mut self) -> Result<Option<SinkInfo>, Problem> {
        let which = protocol::GetSinkInfo { index: None, name: Some(IN_USE.into()) };
        let packet = self.ask(&Command::GetSinkInfo(which))?;
        match protocol::read_reply_message::<SinkInfo>(&mut Cursor::new(packet), self.version) {
            Ok((_, output)) => Ok(Some(output)),
            Err(protocol::ProtocolError::ServerError(_)) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn all_outputs(&mut self) -> Result<Vec<SinkInfo>, Problem> {
        let packet = self.ask(&Command::GetSinkInfoList)?;
        let (_, all) =
            protocol::read_reply_message::<protocol::SinkInfoList>(&mut Cursor::new(packet), self.version)?;
        Ok(all)
    }

    /// Pass everything on, both ways, until the server is gone.
    fn serve(&mut self, shared: &Mutex<Shared>, bell: &UnixStream) -> Result<(), Problem> {
        // How the channels were divided when there was last something to hear.
        let mut balance: Option<(CString, ChannelVolume)> = None;
        self.tell(&Command::Subscribe(SubscriptionMask::SINK | SubscriptionMask::SERVER))?;
        self.changed = true;
        loop {
            let (level, mute, chosen, asked) = {
                let mut shared = lock(shared);
                (shared.level.take(), shared.mute.take(), shared.output.take(), shared.asked)
            };
            if let Some((id, port)) = chosen {
                self.do_it(&Command::SetDefaultSink(id.clone()))?;
                if let Some(port) = port {
                    let port = protocol::SetPortParams { index: None, name: Some(id), port_name: port };
                    self.do_it(&Command::SetSinkPort(port))?;
                }
            }
            if let Some(level) = level
                && let Some(output) = self.output()?
            {
                let divided = match &balance {
                    Some((name, channels)) if *name == output.name => channels,
                    _ => &output.cvolume,
                };
                let volume = at_level(divided, level);
                self.do_it(&Command::SetSinkVolume(protocol::SetDeviceVolumeParams {
                    device_index: None,
                    device_name: Some(output.name),
                    volume,
                }))?;
            }
            if let Some(mute) = mute {
                self.do_it(&Command::SetSinkMute(protocol::SetDeviceMuteParams {
                    device_index: None,
                    device_name: Some(IN_USE.into()),
                    mute,
                }))?;
            }
            if self.changed || asked != lock(shared).done {
                self.changed = false;
                let output = self.output()?;
                if let Some(o) = output.as_ref().filter(|o| loudest(&o.cvolume) > 0) {
                    balance = Some((o.name.clone(), o.cvolume));
                }
                let outputs = worth_showing(&self.all_outputs()?, output.as_ref().map(|o| &*o.name));
                let mut shared = lock(shared);
                shared.outputs = outputs;
                shared.now = output.map(|o| Loudness {
                    level: loudest(&o.cvolume) as f64 / Volume::NORM.as_u32() as f64,
                    muted: o.muted,
                    output: o.name,
                });
                shared.done = asked;
                let _ = (&*bell).write(&[1]);
            }
            if self.changed || lock(shared).asked != asked {
                continue;
            }

            let wait = |fd: RawFd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
            let mut both = [wait(self.stream.as_raw_fd()), wait(bell.as_raw_fd())];
            // SAFETY: a list of two that outlives the call.
            unsafe { libc::poll(both.as_mut_ptr(), 2, -1) };
            if both[0].revents != 0 {
                self.read()?; // we only asked to hear about outputs, so whatever it says is a reason to look
                self.changed = true;
            }
            if both[1].revents & libc::POLLHUP != 0 {
                return Ok(());
            }
            quiet(bell);
        }
    }

    /// The server may refuse, for example because the output has just gone. That is no reason to leave.
    fn do_it(&mut self, command: &Command) -> Result<(), Problem> {
        let packet = self.ask(command)?;
        match protocol::read_ack_message(&mut Cursor::new(packet)) {
            Err(protocol::ProtocolError::ServerError(e)) => {
                eprintln!("island: the sound stays as it is: {e:?}")
            }
            other => _ = other?,
        }
        Ok(())
    }
}

/// What the server knows about something, under this name. None if that is empty.
pub fn fact(about: &protocol::Props, name: &std::ffi::CStr) -> Option<String> {
    let words = String::from_utf8_lossy(about.get_bytes(name)?);
    let words = words.trim_end_matches('\0').trim();
    (!words.is_empty()).then(|| words.into())
}

/// Which of our commands this packet answers. News from the server has no number (all ones).
fn number(packet: &[u8]) -> Option<u32> {
    // After the descriptor: a letter and the command, a letter and the number.
    let at = protocol::DESCRIPTOR_SIZE + 6;
    packet.get(at..at + 4).map(|n| u32::from_be_bytes([n[0], n[1], n[2], n[3]]))
}

/// The password file. The server wants exactly 256 bytes; PipeWire accepts any, and never writes a file.
fn cookie() -> Vec<u8> {
    const LENGTH: usize = 256;
    let file = env::var_os("HOME").and_then(|_| pulseaudio::cookie_path_from_env());
    file.and_then(|f| fs::read(f).ok()).filter(|c| c.len() == LENGTH).unwrap_or(vec![0; LENGTH])
}

fn loudest(channels: &ChannelVolume) -> u32 {
    channels.channels().iter().map(Volume::as_u32).max().unwrap_or(0)
}

/// The same balance between left and right, with the loudest channel at this level.
fn at_level(channels: &ChannelVolume, level: f64) -> ChannelVolume {
    let wanted = level.max(0.0) * Volume::NORM.as_u32() as f64;
    let loudest = loudest(channels) as f64;
    let mut new = ChannelVolume::empty();
    for channel in channels.channels() {
        let part = if loudest > 0.0 { channel.as_u32() as f64 / loudest } else { 1.0 };
        new.push(Volume::from_u32_clamped((wanted * part).round() as u32));
    }
    new
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channels(all: &[f64]) -> ChannelVolume {
        let mut c = ChannelVolume::empty();
        all.iter().for_each(|l| c.push(Volume::from_u32_clamped((l * 65536.0) as u32)));
        c
    }

    #[test]
    fn balance_is_kept() {
        assert_eq!(at_level(&channels(&[0.5, 0.25]), 1.0), channels(&[1.0, 0.5]));
        assert_eq!(at_level(&channels(&[0.5, 0.25]), 0.0), channels(&[0.0, 0.0]));
        assert_eq!(at_level(&channels(&[0.0, 0.0]), 0.5), channels(&[0.5, 0.5]));
        assert_eq!(at_level(&channels(&[]), 0.5), channels(&[]));
    }

    #[test]
    fn answers_are_told_from_news() {
        let mut packet = vec![];
        protocol::write_command_message(&mut packet, 7, &Command::GetServerInfo, 35).unwrap();
        assert_eq!(number(&packet), Some(7));
        assert_eq!(number(&packet[..12]), None);
    }
}
