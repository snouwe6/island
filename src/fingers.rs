//! Swipes, read from the touchpad beside Umbriel, live. Keys and pointers are switched off here: none of our business.
use input::{
    DeviceCapability, Event, Libinput, LibinputInterface, SendEventsMode,
    event::{
        DeviceEvent, EventTrait, GestureEvent,
        gesture::{GestureEndEvent, GestureEventCoordinates, GestureEventTrait, GestureSwipeEvent},
    },
};
use std::{
    fs::{File, OpenOptions},
    os::{
        fd::{AsRawFd, OwnedFd, RawFd},
        unix::fs::OpenOptionsExt,
    },
    path::Path,
};

struct Files;
impl LibinputInterface for Files {
    fn open_restricted(&mut self, p: &Path, flags: i32) -> Result<OwnedFd, i32> {
        OpenOptions::new()
            .custom_flags(flags)
            .read(true)
            .open(p)
            .map(File::into)
            .map_err(|e| -e.raw_os_error().unwrap_or(libc::EIO))
    }
    fn close_restricted(&mut self, fd: OwnedFd) {
        drop(fd);
    }
}
pub struct Fingers(Libinput);
impl Fingers {
    /// None when we may not read the touchpad; everything still works by click and key.
    pub fn new() -> Option<Self> {
        if std::env::var("ISLAND_FINGERS").is_ok_and(|v| v == "0") {
            return None;
        }
        let mut l = Libinput::new_with_udev(Files);
        if l.udev_assign_seat("seat0").is_err() {
            eprintln!("island: cannot read the touchpad, swipes are off");
            return None;
        }
        Some(Fingers(l))
    }
    pub fn fd(&self) -> RawFd {
        self.0.as_raw_fd()
    }
    /// Swipes since the last time, as lines for `App::finger`: `b FINGERS`, `u DX DY SECONDS`,
    /// `e CANCELLED SECONDS`.
    pub fn read(&mut self) -> Vec<String> {
        let _ = self.0.dispatch();
        let mut out = vec![];
        for e in &mut self.0 {
            match e {
                Event::Device(DeviceEvent::Added(d)) => {
                    let d = d.device();
                    if !d.has_capability(DeviceCapability::Gesture) {
                        let _ = d.config_send_events_set_mode(SendEventsMode::DISABLED);
                    }
                }
                Event::Gesture(GestureEvent::Swipe(s)) => {
                    let t = s.time() as f64 / 1000.0;
                    match s {
                        GestureSwipeEvent::Begin(b) => out.push(format!("b {}", b.finger_count())),
                        GestureSwipeEvent::Update(u) => out.push(format!("u {} {} {t}", u.dx(), u.dy())),
                        GestureSwipeEvent::End(x) => out.push(format!("e {} {t}", x.cancelled() as u8)),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        out
    }
}
