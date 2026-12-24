//! Notices when the settings file or the wallpaper's colours change.
//!
//! It watches their folders, not the files: most programs save by putting a new file in place.

use std::ffi::CString;
use std::fs;
use std::os::fd::RawFd;
use std::path::Path;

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
    pub fn new(config: &Path, palette: &Path) -> Watch {
        // SAFETY: plain call; a negative answer means that nothing is watched, and poll skips it.
        let fd = unsafe { libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK) };
        let _ = config.parent().map(fs::create_dir_all); // so that a first settings file is noticed too
        let mut watch = Watch { fd, config: -1, palette: -1 };
        watch.config = watch.add(config);
        watch.palette = watch.add(palette);
        watch
    }

    fn add(&self, file: &Path) -> i32 {
        let folder = file.parent().and_then(|f| CString::new(f.to_str()?).ok());
        let events = libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO | libc::IN_DELETE;
        // SAFETY: `folder` is a C string that lives through the call.
        folder.map_or(-1, |f| unsafe { libc::inotify_add_watch(self.fd, f.as_ptr(), events) })
    }

    /// The settings may name another palette now. This adds to the same watch and never starts a new
    /// one: a change made while the settings were being read would be lost with the old.
    /// True if it is another folder, whose colours have to be read.
    pub fn follow(&mut self, palette: &Path) -> bool {
        let new = self.add(palette);
        std::mem::replace(&mut self.palette, new) != new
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Editors write a new file and put it in the old one's place. That is two changes, and the second
    /// can come while the island still reads the first.
    #[test]
    fn a_change_during_the_reading_is_not_lost() {
        let box_ = std::env::temp_dir().join(format!("island-watch-{}", std::process::id()));
        let (settings, new) = (box_.join("a/config.toml"), box_.join("a/config.toml.new"));
        let (palette, other) = (box_.join("b/colours.json"), box_.join("c/colours.json"));
        for folder in ["a", "b", "c"] {
            fs::create_dir_all(box_.join(folder)).unwrap();
        }
        let mut watch = Watch::new(&settings, &palette);
        fs::write(&new, "one").unwrap();
        assert!(watch.read().config);
        // The settings are read here, and meanwhile:
        fs::rename(&new, &settings).unwrap();
        assert!(!watch.follow(&palette));
        assert!(watch.read().config, "lost");

        assert!(watch.follow(&other));
        fs::write(&other, "{}").unwrap();
        let changed = watch.read();
        assert!(changed.palette && !changed.config);
        fs::remove_dir_all(&box_).unwrap();
    }
}
