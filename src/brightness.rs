//! Hears and sets the brightness of the laptop's screen.
//!
//! The kernel tells about every change, whoever made it, as if the file had been written; so waiting
//! costs nothing. Setting goes to the file when we may write it, and otherwise through logind, which
//! needs no admin rights. The order of devices and the one percent come from yami, see THIRD-PARTY.md.

use std::ffi::CString;
use std::fs;
use std::os::fd::RawFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::{env, thread};

use rustbus::connection::Timeout;
use rustbus::{MessageBuilder, RpcConn};

/// Never darker than this: with a black screen nobody finds the way back.
const DARKEST: f64 = 0.01;
/// How long logind may take.
const PATIENCE: Duration = Duration::from_secs(2);

pub struct Brightness {
    folder: PathBuf,
    /// The highest number the file takes.
    max: f64,
    fd: RawFd,
    setter: Option<Sender<u32>>,
    asked: u64,
    done: Arc<AtomicU64>,
    trouble: Arc<Mutex<Option<String>>>,
}

fn number(file: &Path) -> Option<f64> {
    fs::read_to_string(file).ok()?.trim().parse().ok()
}

/// `$ISLAND_BACKLIGHT`, or the best one there is: the kernel advises firmware, then platform, then raw.
fn find() -> Option<PathBuf> {
    if let Some(folder) = env::var_os("ISLAND_BACKLIGHT") {
        return Some(folder.into());
    }
    let all = fs::read_dir("/sys/class/backlight").ok()?.flatten().map(|entry| entry.path());
    all.min_by_key(|folder| {
        let kind = fs::read_to_string(folder.join("type")).unwrap_or_default();
        let rank = ["firmware", "platform", "raw"].iter().position(|k| *k == kind.trim());
        (rank.unwrap_or(3), folder.clone())
    })
}

impl Brightness {
    /// None without a backlight, as on most desktop computers.
    pub fn start() -> Option<Brightness> {
        let folder = find()?;
        let max = number(&folder.join("max_brightness")).filter(|m| *m > 0.0)?;
        number(&folder.join("brightness"))?;
        // SAFETY: plain call; the answer is checked.
        let fd = unsafe { libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK) };
        if fd < 0 {
            return None;
        }
        // Firmware that changes the light by itself only touches the second one.
        for file in ["brightness", "actual_brightness"] {
            if let Ok(path) = CString::new(folder.join(file).to_string_lossy().as_bytes()) {
                // SAFETY: `path` is a C string that lives through the call.
                unsafe { libc::inotify_add_watch(fd, path.as_ptr(), libc::IN_MODIFY) };
            }
        }
        Some(Brightness {
            folder,
            max,
            fd,
            setter: None,
            asked: 0,
            done: Arc::default(),
            trouble: Arc::default(),
        })
    }

    pub fn fd(&self) -> RawFd {
        self.fd
    }

    /// The level now, from 0 to 1. Nothing while a wish of ours is on its way: that news is old.
    pub fn read(&self) -> Option<f64> {
        let mut bytes = [0u8; 4096];
        // SAFETY: reads at most the buffer's length into it.
        while unsafe { libc::read(self.fd, bytes.as_mut_ptr().cast(), bytes.len()) } > 0 {}
        if self.done.load(Ordering::Acquire) != self.asked {
            return None;
        }
        number(&self.folder.join("brightness")).map(|now| (now / self.max).clamp(0.0, 1.0))
    }

    /// Set it, and say what it will be.
    pub fn set(&mut self, level: f64) -> f64 {
        let level = level.clamp(DARKEST, 1.0);
        let value = (level * self.max).round().max(1.0) as u32;
        let setter = self.setter.get_or_insert_with(|| {
            let (sender, wishes) = channel();
            let (folder, done, trouble) = (self.folder.clone(), self.done.clone(), self.trouble.clone());
            thread::spawn(move || keep_setting(&folder, &wishes, &done, &trouble));
            sender
        });
        if setter.send(value).is_ok() {
            self.asked += 1;
        }
        level
    }

    /// Why it did not work, once.
    pub fn trouble(&self) -> Option<String> {
        self.trouble.lock().ok()?.take()
    }
}

impl Drop for Brightness {
    fn drop(&mut self) {
        // SAFETY: the fd is ours and nobody else closes it.
        unsafe { libc::close(self.fd) };
    }
}

/// The thread that sets it, because logind may take its time. Of several wishes only the last counts.
fn keep_setting(folder: &Path, wishes: &Receiver<u32>, done: &AtomicU64, trouble: &Mutex<Option<String>>) {
    let mut bus = None;
    while let Ok(mut value) = wishes.recv() {
        let mut count = 1;
        while let Ok(newer) = wishes.try_recv() {
            (value, count) = (newer, count + 1);
        }
        if fs::write(folder.join("brightness"), value.to_string()).is_err()
            && let Err(problem) = ask_logind(&mut bus, folder, value)
        {
            bus = None; // connect again next time
            eprintln!("island: cannot set the brightness: {problem}");
            if let Ok(mut trouble) = trouble.lock() {
                *trouble = Some("The brightness cannot be set".into());
            }
        }
        done.fetch_add(count, Ordering::Release);
    }
}

fn ask_logind(bus: &mut Option<RpcConn>, folder: &Path, value: u32) -> Result<(), String> {
    let patience = Timeout::Duration(PATIENCE);
    let bus = match bus {
        Some(bus) => bus,
        None => bus.insert(RpcConn::system_conn(patience).map_err(|e| e.to_string())?),
    };
    let mut call = MessageBuilder::new()
        .call("SetBrightness")
        .with_interface("org.freedesktop.login1.Session")
        .on("/org/freedesktop/login1/session/auto")
        .at("org.freedesktop.login1")
        .build();
    let name = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
    call.body.push_param3("backlight", name.as_str(), value).map_err(|e| e.to_string())?;
    let sent = bus.send_message(&mut call).map_err(|e| e.to_string())?;
    let number = sent.write(patience).map_err(|(_, e)| e.to_string())?;
    let answer = bus.wait_response(number, patience).map_err(|e| e.to_string())?;
    match answer.typ {
        rustbus::MessageType::Error => {
            Err(answer.dynheader.error_name.unwrap_or_else(|| "logind refused".into()))
        }
        _ => Ok(()),
    }
}
