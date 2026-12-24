//! Who uses the microphone or a camera, and who sees the screen.
//!
//! Three places know: the sound server (who records), the system (which program holds a camera open) and
//! PipeWire (who gets pictures of the screen, or of a camera through it). One thread listens to all three
//! and sleeps in between. Any of them may be missing, or come back later.
//!
//! What nobody here can see: programs that copy the screen without asking for a share, such as
//! wf-recorder. Only the compositor knows of those.
//!
//! What must not count was learned from Mandara, the cameras from yami, see THIRD-PARTY.md.

use std::ffi::{CString, OsStr};
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use std::{env, fs, thread};

use crate::pipewire::PipeWire;
use crate::sound::Server;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Microphone,
    Camera,
    Screen,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Microphone => "microphone",
            Kind::Camera => "camera",
            Kind::Screen => "screen",
        }
    }
}

/// A program that listens or watches.
#[derive(Clone, Debug, PartialEq)]
pub struct Use {
    pub kind: Kind,
    pub name: String,
    pub process: Option<i32>,
}

/// Without a server, try again after this many seconds, then twice as long, up to the second number.
const AGAIN: (u64, u64) = (1, 30);
/// Browsers open every camera for a moment to see which there are. Look only after this long.
const SETTLE: Duration = Duration::from_millis(300);
/// They hold cameras open for others. Who those are, PipeWire tells.
const GO_BETWEENS: [&str; 2] = ["pipewire", "wireplumber"];

pub struct Watched {
    now: Arc<Mutex<Vec<Use>>>,
    bell: UnixStream,
}

impl Watched {
    pub fn start() -> std::io::Result<Watched> {
        let (bell, theirs) = UnixStream::pair()?;
        bell.set_nonblocking(true)?;
        theirs.set_nonblocking(true)?;
        let now = Arc::new(Mutex::new(vec![]));
        let for_thread = now.clone();
        thread::Builder::new()
            .name("watched".into())
            .spawn(move || Watcher::new().run(&for_thread, &theirs))?;
        Ok(Watched { now, bell })
    }

    pub fn fd(&self) -> RawFd {
        self.bell.as_raw_fd()
    }

    pub fn read(&self) -> Vec<Use> {
        let mut bytes = [0; 64];
        while matches!((&self.bell).read(&mut bytes), Ok(1..)) {}
        self.now.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

/// Something that can be away, and when to look for it again.
struct Part<T> {
    there: Option<T>,
    next: Instant,
    pause: u64,
}

impl<T> Part<T> {
    fn new() -> Self {
        Part { there: None, next: Instant::now(), pause: AGAIN.0 }
    }

    /// True if it has just come.
    fn find(&mut self, connect: impl FnOnce() -> Option<T>) -> bool {
        if self.there.is_some() || Instant::now() < self.next {
            return false;
        }
        self.there = connect();
        if self.there.is_some() {
            self.pause = AGAIN.0;
            return true;
        }
        self.wait();
        false
    }

    fn lose(&mut self) {
        self.there = None;
        self.wait();
    }

    fn wait(&mut self) {
        self.next = Instant::now() + Duration::from_secs(self.pause);
        self.pause = (self.pause * 2).min(AGAIN.1);
    }

    /// When to look again. None: it is there.
    fn alarm(&self) -> Option<Instant> {
        self.there.is_none().then_some(self.next)
    }
}

struct Watcher {
    sound: Part<Server>,
    pictures: Part<PipeWire>,
    cameras: Option<Cameras>,
    /// Look who holds a camera at this moment.
    look: Option<Instant>,
    /// When there was last news of a camera.
    news: Instant,
    recording: Vec<Use>,
    holding: Vec<Use>,
}

impl Watcher {
    fn new() -> Watcher {
        let cameras = Cameras::watch();
        let look = cameras.is_some().then(Instant::now);
        let (sound, pictures) = (Part::new(), Part::new());
        Watcher { sound, pictures, cameras, look, news: Instant::now(), recording: vec![], holding: vec![] }
    }

    /// The thread. It ends with the island.
    fn run(mut self, now: &Mutex<Vec<Use>>, mut bell: &UnixStream) {
        loop {
            if self.sound.find(|| Server::connect().and_then(|mut s| s.follow_recordings().map(|()| s)).ok())
            {
                self.look_at_recordings();
            }
            self.pictures.find(|| PipeWire::connect().ok());
            if self.look.is_some_and(|at| Instant::now() >= at) {
                // One program may open a camera and hand it to another, and only the opening makes news. So the
                // last look comes well after the last news.
                let last = self.news + SETTLE;
                self.look = (Instant::now() < last).then_some(last);
                self.holding = self.cameras.as_ref().map_or(vec![], Cameras::holders);
            }
            let all = self.everybody();
            {
                let mut now = now.lock().unwrap_or_else(PoisonError::into_inner);
                if *now != all {
                    *now = all;
                    let _ = bell.write(&[1]);
                }
            }

            let wait =
                |fd: Option<RawFd>| libc::pollfd { fd: fd.unwrap_or(-1), events: libc::POLLIN, revents: 0 };
            let mut polled = [
                wait(self.sound.there.as_ref().map(Server::fd)),
                wait(self.pictures.there.as_ref().map(PipeWire::fd)),
                wait(self.cameras.as_ref().map(|c| c.fd.as_raw_fd())),
            ];
            let alarms = [self.sound.alarm(), self.pictures.alarm(), self.look];
            let next = alarms.into_iter().flatten().min();
            // One more, so as not to wake a moment too early.
            let timeout = next.map_or(-1, |t| (t - Instant::now()).as_millis() as i32 + 1);
            // SAFETY: a list of three that outlives the call.
            unsafe { libc::poll(polled.as_mut_ptr(), 3, timeout) };
            if polled[0].revents != 0 {
                match self.sound.there.as_mut().map(Server::hear) {
                    Some(Ok(())) => self.look_at_recordings(),
                    _ => self.lose_sound(),
                }
            }
            if polled[1].revents != 0
                && !matches!(self.pictures.there.as_mut().map(PipeWire::read), Some(Ok(())))
            {
                self.pictures.lose();
            }
            if polled[2].revents != 0 && self.cameras.as_mut().is_some_and(Cameras::changed) {
                self.news = Instant::now();
                self.look.get_or_insert(self.news + SETTLE);
            }
        }
    }

    fn lose_sound(&mut self) {
        self.sound.lose();
        self.recording.clear();
    }

    fn look_at_recordings(&mut self) {
        match self.sound.there.as_mut().map(Server::recordings) {
            Some(Ok(all)) => {
                let own = std::process::id() as i32;
                self.recording = all
                    .into_iter()
                    .filter(|(_, process)| *process != Some(own))
                    .map(|(name, process)| Use { kind: Kind::Microphone, name, process })
                    .collect();
            }
            _ => self.lose_sound(),
        }
    }

    /// Each program once for each thing it uses.
    fn everybody(&self) -> Vec<Use> {
        let viewers = self.pictures.there.as_ref().map_or(vec![], PipeWire::viewers);
        let viewers = viewers.into_iter().map(|v| {
            let kind = if v.camera { Kind::Camera } else { Kind::Screen };
            Use { kind, name: v.name, process: v.process }
        });
        let all = self.recording.iter().chain(&self.holding).cloned().chain(viewers);
        let mut once: Vec<Use> = vec![];
        for one in all {
            if !once.iter().any(|o| (o.kind, &o.name) == (one.kind, &one.name)) {
                once.push(one);
            }
        }
        once.sort_by_key(|one| one.kind); // keeps the order within a kind
        once
    }
}

/// The cameras' files. The system tells when one is opened or closed.
struct Cameras {
    folder: PathBuf,
    fd: OwnedFd,
}

/// Cameras are called video0, video1...
fn is_camera(file: &OsStr) -> bool {
    file.as_bytes().strip_prefix(b"video").is_some_and(|n| !n.is_empty() && n.iter().all(u8::is_ascii_digit))
}

impl Cameras {
    /// `$ISLAND_CAMERAS`, or the system's own folder.
    fn watch() -> Option<Cameras> {
        let folder = env::var_os("ISLAND_CAMERAS").map_or("/dev".into(), PathBuf::from);
        // SAFETY: makes a new descriptor, or says no.
        let fd = unsafe { libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK) };
        if fd < 0 {
            return None;
        }
        // SAFETY: just made, and nobody else has it.
        let cameras = Cameras { folder, fd: unsafe { OwnedFd::from_raw_fd(fd) } };
        // A new camera may only be read once its rights are set, which is a change of its attributes.
        cameras.follow(&cameras.folder, libc::IN_CREATE | libc::IN_ATTRIB);
        cameras.follow_all();
        Some(cameras)
    }

    fn follow(&self, path: &Path, events: u32) {
        let Ok(path) = CString::new(path.as_os_str().as_bytes()) else { return };
        // SAFETY: a path that outlives the call. The same path again changes nothing.
        unsafe { libc::inotify_add_watch(self.fd.as_raw_fd(), path.as_ptr(), events) };
    }

    fn follow_all(&self) {
        for file in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            if is_camera(&file.file_name()) {
                self.follow(&file.path(), libc::IN_OPEN | libc::IN_CLOSE_WRITE | libc::IN_CLOSE_NOWRITE);
            }
        }
    }

    /// Read what happened. False: nothing about cameras.
    fn changed(&mut self) -> bool {
        const HEAD: usize = 16;
        let (mut opened, mut came) = (false, false);
        let mut bytes = [0u8; 4096];
        loop {
            // SAFETY: writes at most as much as there is room for.
            let size = unsafe { libc::read(self.fd.as_raw_fd(), bytes.as_mut_ptr().cast(), bytes.len()) };
            if size <= 0 {
                break;
            }
            let mut rest = &bytes[..size as usize];
            while rest.len() >= HEAD {
                let length = u32::from_ne_bytes([rest[12], rest[13], rest[14], rest[15]]) as usize;
                let name = &rest[HEAD..(HEAD + length).min(rest.len())];
                let name = name.split(|b| *b == 0).next().unwrap_or_default();
                // News of the folder carries a file's name; news of a camera itself does not.
                came |= is_camera(OsStr::from_bytes(name));
                opened |= name.is_empty();
                rest = &rest[(HEAD + length).min(rest.len())..];
            }
        }
        if came {
            self.follow_all();
        }
        opened || came
    }

    /// The programs that have a camera open. Those of other people cannot be seen.
    fn holders(&self) -> Vec<Use> {
        let mut all = vec![];
        for process in fs::read_dir("/proc").into_iter().flatten().flatten() {
            let Some(id) = process.file_name().to_str().and_then(|n| n.parse::<i32>().ok()) else { continue };
            let files = fs::read_dir(process.path().join("fd")).into_iter().flatten().flatten();
            let holds = files
                .filter_map(|file| fs::read_link(file.path()).ok())
                .any(|file| file.parent() == Some(&self.folder) && file.file_name().is_some_and(is_camera));
            let name = if holds { program(&process.path()) } else { continue };
            if !GO_BETWEENS.contains(&name.as_str()) {
                all.push(Use { kind: Kind::Camera, name, process: Some(id) });
            }
        }
        all.sort_by_key(|one| one.process);
        all
    }
}

/// What the program of this process is called.
fn program(process: &Path) -> String {
    let short = fs::read_to_string(process.join("comm")).unwrap_or_default();
    let file = fs::read_link(process.join("exe")).ok();
    let file = file.as_ref().and_then(|f| f.file_name()).map(|f| f.to_string_lossy());
    plain_name(short.trim(), file.as_deref())
}

/// NixOS wraps programs: firefox runs as ".firefox-wrapped", which the system cuts to 15 letters.
fn plain_name(short: &str, file: Option<&str>) -> String {
    let name = if short.starts_with('.') { file.unwrap_or(short) } else { short };
    let name = name.strip_prefix('.').unwrap_or(name);
    let name = name.split("-wrap").next().unwrap_or(name);
    if name.is_empty() { "A program".into() } else { name.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_wrapped_programs() {
        assert_eq!(plain_name("cheese", Some("cheese")), "cheese");
        assert_eq!(plain_name("sleep", Some("coreutils")), "sleep");
        assert_eq!(plain_name(".firefox-wrappe", Some(".firefox-wrapped")), "firefox");
        assert_eq!(plain_name(".firefox-wrappe", None), "firefox");
        assert_eq!(plain_name("", None), "A program");
    }

    #[test]
    fn what_is_a_camera() {
        let yes = |name: &str| is_camera(OsStr::new(name));
        assert!(yes("video0") && yes("video12"));
        assert!(!yes("video") && !yes("videodev") && !yes("vcs1") && !yes(""));
    }

    #[test]
    fn a_missing_part_is_looked_for_less_and_less() {
        let mut part: Part<()> = Part::new();
        assert!(!part.find(|| None));
        assert_eq!(part.pause, 2);
        assert!(!part.find(|| Some(())), "not before its time");
        part.next = Instant::now();
        assert!(part.find(|| Some(())));
        assert_eq!((part.pause, part.alarm()), (1, None));
    }
}
