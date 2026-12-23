//! Notices when the settings file or the wallpaper's colours change.
//!
//! It watches their folders, not the files: most programs save by putting a new file in place.

use std::ffi::CString;
use std::fs;
use std::os::fd::RawFd;
use std::path::Path;

use crate::config::{self, Config};
use crate::theme;

pub struct Watch {
    fd: RawFd,
    config: i32,
    palette: i32,
}

pub struct Changed {
    pub config: bool,
    pub palette: bool,
}

impl Watch {
    pub fn new(config: &Config) -> Watch {
        // SAFETY: plain call; a negative answer means that nothing is watched, and poll skips it.
        let fd = unsafe { libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK) };
        let add = |file: &Path| {
            let folder = file.parent().and_then(|f| CString::new(f.to_str()?).ok());
            let events = libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO | libc::IN_DELETE;
            // SAFETY: `folder` is a C string that lives through the call.
            folder.map_or(-1, |f| unsafe { libc::inotify_add_watch(fd, f.as_ptr(), events) })
        };
        let file = config::file();
        let _ = file.parent().map(fs::create_dir_all); // so that a first settings file is noticed too
        Watch { fd, config: add(&file), palette: add(Path::new(&theme::palette_file(&config.colours))) }
    }

    pub fn fd(&self) -> RawFd {
        self.fd
    }

    pub fn read(&self) -> Changed {
        let mut changed = Changed { config: false, palette: false };
        let mut buffer = [0u8; 4096];
        loop {
            // SAFETY: reads at most the buffer's length into it.
            let length = unsafe { libc::read(self.fd, buffer.as_mut_ptr().cast(), buffer.len()) };
            if length <= 0 {
                return changed;
            }
            // Each message: watch, mask, cookie, length of the name (4 bytes each), name.
            let mut at = 0;
            while at + 16 <= length as usize {
                let number = |i: usize| i32::from_ne_bytes(buffer[at + i..at + i + 4].try_into().unwrap());
                changed.config |= number(0) == self.config;
                changed.palette |= number(0) == self.palette;
                at += 16 + number(12).max(0) as usize;
            }
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: the fd is ours and nobody else closes it.
        unsafe { libc::close(self.fd) };
    }
}
