//! Hears about the battery and the charger.
//!
//! The kernel announces when a charger comes or goes. It can stay silent while the battery slowly
//! empties, so without a charger the level is also read once a minute. Both happen on a thread of its
//! own: reading the level takes over 20 ms on some laptops, longer than a picture may take. With a
//! charger in, the thread sleeps until something happens. No helper program is started.
//! Listening to the kernel was learned from kumaUI, see THIRD-PARTY.md.

use std::fs;
use std::io::{self, ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use std::{env, thread};

/// Without a charger, look again after this long.
const AGAIN: Duration = Duration::from_secs(60);
/// One plug makes several announcements, and some drivers announce being read. Never look more often.
const APART: Duration = Duration::from_secs(1);
/// The kernel's announcements are at most 2 KB and a line.
const LONGEST: usize = 8 * 1024;
/// The kernel's own announcements. Group 2 is what udev makes of them.
const FROM_KERNEL: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Power {
    /// How full, 0 to 100. Several batteries count as one.
    pub percent: u8,
    pub plugged: bool,
}

/// Something worth showing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum News {
    /// The charger came or went.
    Power,
    Low,
    /// Below the last of the levels: the computer goes off soon.
    Critical,
}

pub struct Battery {
    now: Arc<Mutex<Option<Power>>>,
    /// One byte means "look": from the thread to the island, and the other way round.
    bell: UnixStream,
}

impl Battery {
    /// None on a computer without a battery.
    pub fn start() -> Option<Battery> {
        let folder = env::var_os("ISLAND_POWER").map_or("/sys/class/power_supply".into(), PathBuf::from);
        batteries(&folder).next()?;
        let (bell, theirs) = UnixStream::pair().ok()?;
        bell.set_nonblocking(true).ok()?;
        theirs.set_nonblocking(true).ok()?;
        let now = Arc::default();
        let for_thread = Arc::clone(&now);
        let thread = thread::Builder::new().name("battery".into());
        thread.spawn(move || keep_looking(&folder, &for_thread, &theirs)).ok()?;
        Some(Battery { now, bell })
    }

    pub fn fd(&self) -> RawFd {
        self.bell.as_raw_fd()
    }

    /// The newest that is known.
    pub fn read(&self) -> Option<Power> {
        quiet(&self.bell);
        *self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Look now, without waiting for the kernel. The answer comes later, like any other news.
    pub fn look(&self) {
        let _ = (&self.bell).write(&[1]);
    }
}

/// Forget the bell's bytes. False when nobody holds the other end any more.
fn quiet(mut bell: &UnixStream) -> bool {
    let mut bytes = [0; 64];
    loop {
        match bell.read(&mut bytes) {
            Ok(0) => return false,
            Ok(_) => {}
            Err(e) => return e.kind() == ErrorKind::WouldBlock || e.kind() == ErrorKind::Interrupted,
        }
    }
}

/// The thread: look, tell when it changed, and sleep until there is a reason to look again.
fn keep_looking(folder: &Path, shared: &Mutex<Option<Power>>, bell: &UnixStream) {
    let kernel = listen().inspect_err(|e| eprintln!("island: chargers are noticed late: {e}")).ok();
    let mut last = None;
    loop {
        let (now, looked) = (look(folder), Instant::now());
        if now != last {
            last = now;
            *shared.lock().unwrap_or_else(PoisonError::into_inner) = now;
            let _ = (&*bell).write(&[1]);
        }
        let sleeps = kernel.is_some() && now.is_some_and(|p| p.plugged);
        let until = looked + AGAIN;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let timeout = if sleeps { -1 } else { left.as_millis() as i32 + 1 };
            let mut polled = [bell.as_raw_fd(), kernel.as_ref().map_or(-1, AsRawFd::as_raw_fd)]
                .map(|fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 });
            // SAFETY: `polled` is a list of this length and outlives the call.
            let woken = unsafe { libc::poll(polled.as_mut_ptr(), polled.len() as _, timeout) };
            if polled[0].revents != 0 {
                if !quiet(bell) {
                    return; // the island is gone
                }
                break;
            }
            if woken == 0 {
                break;
            }
            if let Some(kernel) = &kernel
                && polled[1].revents != 0
                && has_power_event(kernel)
            {
                thread::sleep(APART.saturating_sub(looked.elapsed()));
                has_power_event(kernel); // the look that comes now answers these as well
                break;
            }
        }
    }
}

fn listen() -> io::Result<OwnedFd> {
    // SAFETY: plain call; the answer is checked.
    let fd = unsafe {
        let kind = libc::SOCK_DGRAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK;
        libc::socket(libc::AF_NETLINK, kind, libc::NETLINK_KOBJECT_UEVENT)
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a new descriptor that nobody else owns.
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    // SAFETY: all zeros is a valid address of this kind.
    let mut address: libc::sockaddr_nl = unsafe { std::mem::zeroed() };
    address.nl_family = libc::AF_NETLINK as _;
    address.nl_groups = FROM_KERNEL;
    // SAFETY: the pointer and the length are those of `address`.
    let bound =
        unsafe { libc::bind(fd.as_raw_fd(), (&raw const address).cast(), size_of_val(&address) as _) };
    if bound < 0 { Err(io::Error::last_os_error()) } else { Ok(fd) }
}

/// Take in everything the kernel announced. Was something about power?
fn has_power_event(kernel: &OwnedFd) -> bool {
    let mut found = false;
    let mut bytes = [0u8; LONGEST];
    loop {
        // SAFETY: all zeros is a valid address of this kind.
        let mut sender: libc::sockaddr_nl = unsafe { std::mem::zeroed() };
        let mut size = size_of_val(&sender) as libc::socklen_t;
        // SAFETY: every pointer goes with the length of what it points to.
        let length = unsafe {
            let sender = (&raw mut sender).cast();
            libc::recvfrom(
                kernel.as_raw_fd(),
                bytes.as_mut_ptr().cast(),
                bytes.len(),
                0,
                sender,
                &raw mut size,
            )
        };
        if length < 0 {
            // Too many at once: some were lost, and one of those may have been ours.
            if io::Error::last_os_error().raw_os_error() == Some(libc::ENOBUFS) {
                found = true;
                continue;
            }
            return found;
        }
        // Port 0 is the kernel. Anything else is a program that talks here too.
        found |= sender.nl_pid == 0 && is_about_power(&bytes[..length as usize]);
    }
}

/// An announcement is a line and then `NAME=value`, with a zero byte after each.
fn is_about_power(event: &[u8]) -> bool {
    event.split(|byte| *byte == 0).any(|part| part == b"SUBSYSTEM=power_supply")
}

fn text(device: &Path, file: &str) -> String {
    fs::read_to_string(device.join(file)).unwrap_or_default().trim().into()
}

/// Devices of this computer. A mouse with a battery is there too, and says that it is a device.
fn devices(folder: &Path) -> impl Iterator<Item = (PathBuf, String)> {
    let all = fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
    all.filter(|device| text(device, "scope") != "Device").map(|device| {
        let kind = text(&device, "type");
        (device, kind)
    })
}

fn batteries(folder: &Path) -> impl Iterator<Item = PathBuf> {
    // An empty bay for a second battery says that nothing is present.
    devices(folder).filter(|(d, kind)| kind == "Battery" && text(d, "present") != "0").map(|(d, _)| d)
}

/// How it is now. None without a battery that says how full it is.
fn look(folder: &Path) -> Option<Power> {
    let mut found = vec![]; // how full, and how big
    let mut drains = false;
    for battery in batteries(folder) {
        let Ok(percent) = text(&battery, "capacity").parse::<f64>() else { continue };
        let size = ["energy_full", "charge_full"].iter().find_map(|file| text(&battery, file).parse().ok());
        found.push((percent, size.filter(|size: &f64| *size > 0.0)));
        drains |= text(&battery, "status") == "Discharging";
    }
    // Sizes only help when every battery tells its own.
    let sized = found.iter().all(|(_, size)| size.is_some());
    let weight = |size: Option<f64>| size.filter(|_| sized).unwrap_or(1.0);
    let whole: f64 = found.iter().map(|(_, size)| weight(*size)).sum();
    let full: f64 = found.iter().map(|(percent, size)| percent * weight(*size)).sum();
    if whole <= 0.0 {
        return None;
    }
    // A battery notices the charger seconds after the charger does, and one that is held at a limit
    // says all kinds of things. So the charger decides, if there is one to ask.
    let chargers: Vec<bool> = devices(folder)
        .filter(|(_, kind)| kind != "Battery" && kind != "UPS")
        .filter_map(|(device, _)| text(&device, "online").parse::<u8>().ok())
        .map(|online| online > 0)
        .collect();
    let plugged = if chargers.is_empty() { !drains } else { chargers.contains(&true) };
    Some(Power { percent: (full / whole).round().clamp(0.0, 100.0) as u8, plugged })
}

/// What is worth showing about `now`. `warned` remembers the lowest level that was already told; the
/// charger clears it, so a number that wavers does not warn again.
pub fn news(before: Option<Power>, now: Power, low: &[u8], warned: &mut Option<u8>) -> Option<News> {
    let changed = before.is_some_and(|b| b.plugged != now.plugged).then_some(News::Power);
    if now.plugged {
        *warned = None;
        return changed;
    }
    let level = low.iter().copied().filter(|level| now.percent <= *level).min();
    match level {
        Some(level) if warned.is_none_or(|warned| level < warned) => {
            *warned = Some(level);
            Some(if low.iter().min() == Some(&level) { News::Critical } else { News::Low })
        }
        _ => changed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A folder like `/sys/class/power_supply` with these devices and files.
    fn devices(name: &str, all: &[(&str, &[(&str, &str)])]) -> std::path::PathBuf {
        let folder = std::env::temp_dir().join(format!("island-power-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        for (device, files) in all {
            fs::create_dir_all(folder.join(device)).unwrap();
            for (file, text) in *files {
                fs::write(folder.join(device).join(file), format!("{text}\n")).unwrap();
            }
        }
        folder
    }

    fn seen(name: &str, all: &[(&str, &[(&str, &str)])]) -> Option<(u8, bool)> {
        let folder = devices(name, all);
        let power = look(&folder);
        fs::remove_dir_all(folder).unwrap();
        power.map(|p| (p.percent, p.plugged))
    }

    #[test]
    fn a_laptop_is_read() {
        let battery: (&str, &[(&str, &str)]) =
            ("BAT0", &[("type", "Battery"), ("status", "Not charging"), ("capacity", "97")]);
        assert_eq!(seen("on", &[("AC", &[("type", "Mains"), ("online", "1")]), battery]), Some((97, true)));
        // The battery's own word comes later than the charger's, so the charger decides.
        assert_eq!(seen("off", &[("AC", &[("type", "Mains"), ("online", "0")]), battery]), Some((97, false)));
        // One of several chargers is enough.
        let usb = ("ucsi", &[("type", "USB"), ("online", "1")][..]);
        let both = [("AC", &[("type", "Mains"), ("online", "0")][..]), usb, battery];
        assert_eq!(seen("usb", &both), Some((97, true)));
    }

    #[test]
    fn without_a_charger_the_battery_decides() {
        let with = |status| {
            seen(status, &[("BAT0", &[("type", "Battery"), ("status", status), ("capacity", "50")])])
        };
        assert_eq!(
            (with("Discharging"), with("Charging"), with("Full")),
            (Some((50, false)), Some((50, true)), Some((50, true)))
        );
    }

    #[test]
    fn only_the_computers_own_batteries_count() {
        let mouse = (
            "hid",
            &[("type", "Battery"), ("scope", "Device"), ("capacity", "3"), ("status", "Discharging")][..],
        );
        assert_eq!(seen("mouse", &[mouse]), None);
        let empty_slot = ("BAT1", &[("type", "Battery"), ("present", "0"), ("status", "Unknown")][..]);
        let battery = ("BAT0", &[("type", "Battery"), ("status", "Discharging"), ("capacity", "60")][..]);
        assert_eq!(seen("slot", &[mouse, empty_slot, battery]), Some((60, false)));
        assert_eq!(seen("none", &[]), None);
    }

    #[test]
    fn a_big_battery_counts_for_more_than_a_small_one() {
        let of = |full, percent| {
            [("type", "Battery"), ("status", "Discharging"), ("energy_full", full), ("capacity", percent)]
        };
        assert_eq!(
            seen("two", &[("BAT0", &of("60000000", "50")), ("BAT1", &of("20000000", "10"))]),
            Some((40, false))
        );
        // One that does not say how big it is: plainly the middle.
        let quiet = [("type", "Battery"), ("status", "Discharging"), ("capacity", "10")];
        assert_eq!(seen("odd", &[("BAT0", &of("60000000", "50")), ("BAT1", &quiet)]), Some((30, false)));
    }

    #[test]
    fn events_about_power_are_told_apart() {
        let event = |subsystem: &str| {
            format!("change@/devices/x\0ACTION=change\0DEVPATH=/devices/x\0SUBSYSTEM={subsystem}\0SEQNUM=7\0")
        };
        assert!(is_about_power(event("power_supply").as_bytes()));
        assert!(!is_about_power(event("backlight").as_bytes()));
        assert!(!is_about_power(b"change@/devices/power_supply/AC\0") && !is_about_power(b""));
    }

    #[test]
    fn plugging_in_and_out_is_news() {
        let (on, off) = (Power { percent: 60, plugged: true }, Power { percent: 60, plugged: false });
        let tell = |before, now| news(before, now, &[20, 5], &mut None);
        assert_eq!((tell(Some(off), on), tell(Some(on), off)), (Some(News::Power), Some(News::Power)));
        assert_eq!((tell(None, on), tell(None, off), tell(Some(on), on)), (None, None, None));
        assert_eq!(tell(Some(off), Power { percent: 59, ..off }), None, "using it up is not");
    }

    #[test]
    fn low_is_said_once_for_every_level() {
        let mut warned = None;
        let mut before = None;
        let mut at = |percent, plugged| {
            let now = Power { percent, plugged };
            news(before.replace(now), now, &[20, 5], &mut warned)
        };
        assert_eq!((at(21, false), at(20, false), at(19, false)), (None, Some(News::Low), None));
        // The number wavers; that is no reason to say it again.
        assert_eq!((at(21, false), at(20, false)), (None, None));
        assert_eq!((at(5, false), at(4, false)), (Some(News::Critical), None));
        assert_eq!(
            (at(4, true), at(4, false)),
            (Some(News::Power), Some(News::Critical)),
            "the charger starts it anew"
        );
    }

    #[test]
    fn low_from_the_start_and_in_one_leap() {
        let now = |percent| Power { percent, plugged: false };
        assert_eq!(news(None, now(12), &[20, 5], &mut None), Some(News::Low));
        assert_eq!(
            news(Some(now(40)), now(3), &[5, 20], &mut None),
            Some(News::Critical),
            "after a long sleep"
        );
        assert_eq!(news(None, now(1), &[], &mut None), None, "switched off");
        assert_eq!(
            news(None, now(18), &[20], &mut None),
            Some(News::Critical),
            "the last level is the critical one"
        );
    }
}
