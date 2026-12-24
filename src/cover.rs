//! The cover of the song: fetched and made small on a thread, and only the newest one is kept.
//!
//! Its address comes from whatever is playing, which can be any web page. So it is fetched with
//! limits: only over https, only from the open internet, never large and never slow. The check of the
//! address was written after yami's, see THIRD-PARTY.md.

use std::io::{Cursor, Read, Write};
use std::net::{IpAddr, ToSocketAddrs};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;
use std::{fs, thread};

use image::imageops::FilterType;
use image::{ImageReader, Limits};
use resvg::tiny_skia::Pixmap;

use crate::players::quiet;

/// Bytes of a file, and pixels along one side. Covers are far below both.
const LARGEST_FILE: u64 = 8 << 20;
const LARGEST_SIDE: u32 = 6000;
/// When the internet does not answer, try again after these many seconds. It may not be up yet just after
/// the computer started.
const AGAIN: [u64; 2] = [3, 10];
/// Seconds a download may take.
const SLOWEST: &str = "8";

/// Round corners, as a part of the side: beside the clock, and on the panel.
const CORNERS: (f64, f64) = (0.28, 0.18);

/// The same picture for beside the clock and for the panel.
pub struct Cover {
    pub small: Pixmap,
    pub large: Pixmap,
}

/// Sides in real pixels.
type Sizes = (u32, u32);

/// From a thread: which one it is, and the picture if it could be had.
type Made = (u64, Option<Cover>);

pub struct Covers {
    /// None: this song has none, or it cannot be had.
    pub now: Option<Cover>,
    /// What `now` belongs to, or will when it is here.
    wanted: Option<(Option<String>, Sizes)>,
    arrived: (Sender<Made>, Receiver<Made>),
    /// Counts what was wanted, so a slow one for an earlier song is not taken for this one.
    turn: u64,
    /// Rung by the threads.
    bell: (UnixStream, UnixStream),
}

impl Covers {
    pub fn new() -> std::io::Result<Covers> {
        let bell = UnixStream::pair()?;
        bell.0.set_nonblocking(true)?;
        Ok(Covers { now: None, wanted: None, arrived: channel(), turn: 0, bell })
    }

    pub fn fd(&self) -> RawFd {
        self.bell.0.as_raw_fd()
    }

    /// Have this one. Until it is here the one before stays, so nothing flashes.
    pub fn want(&mut self, url: Option<&str>, sizes: Sizes, download: bool) {
        let wanted = Some((url.map(String::from), sizes));
        if self.wanted == wanted {
            return;
        }
        self.wanted = wanted;
        self.turn += 1;
        let (turn, url) = (self.turn, url.map(String::from));
        let (send, bell) = (self.arrived.0.clone(), self.bell.1.try_clone());
        thread::spawn(move || {
            let get = || make(&url.as_deref().and_then(|url| fetch(url, download))?, sizes);
            let tell = |cover| {
                let _ = send.send((turn, cover));
                let _ = bell.as_ref().map(|mut bell| bell.write(&[1]));
            };
            let cover = get();
            let retry = cover.is_none() && download && url.as_ref().is_some_and(|u| u.starts_with("https:"));
            tell(cover); // also when there is none, or the last song's would stay
            for pause in AGAIN.iter().filter(|_| retry) {
                thread::sleep(Duration::from_secs(*pause));
                if let Some(cover) = get() {
                    return tell(Some(cover));
                }
            }
        });
    }

    /// True when the cover is another one now.
    pub fn arrived(&mut self) -> bool {
        quiet(&self.bell.0);
        let newest = self.arrived.1.try_iter().filter(|(turn, _)| *turn == self.turn).last();
        let Some((_, cover)) = newest else { return false };
        let same = cover.is_none() && self.now.is_none();
        self.now = cover;
        !same
    }
}

fn fetch(url: &str, download: bool) -> Option<Vec<u8>> {
    if let Some(path) = url.strip_prefix("file://") {
        let path = String::from_utf8(plain(path)).ok()?;
        if !fs::metadata(&path).ok().filter(|m| m.is_file())?.len().le(&LARGEST_FILE) {
            return None;
        }
        return fs::read(path).ok();
    }
    if download { load(url) } else { None }
}

/// `%20` is a space, and so on.
fn plain(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < bytes.len() {
        let code = text.get(i + 1..i + 3).filter(|_| bytes[i] == b'%');
        match code.and_then(|code| u8::from_str_radix(code, 16).ok()) {
            Some(byte) => (out.push(byte), i += 3),
            None => (out.push(bytes[i]), i += 1),
        };
    }
    out
}

/// Host and port of an https address, if it is an ordinary one.
fn host(url: &str) -> Option<(&str, u16)> {
    let whole = url.strip_prefix("https://")?.split(['/', '?', '#']).next()?;
    let (host, port) = match whole.split_once(':') {
        Some((host, port)) => (host, port.parse().ok()?),
        None => (whole, 443),
    };
    let ordinary = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'.';
    (!host.is_empty() && host.bytes().all(ordinary)).then_some((host, port))
}

/// On the open internet, and not this computer or something at home, such as the router.
fn is_public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            let shared = a == 100 && (64..128).contains(&b); // between a provider and its customers
            !(a == 0
                || a >= 224
                || shared
                || v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_documentation())
        }
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => is_public(v4.into()),
            // 2000::/3 is the open internet; 2002::/16 can hide an address of the older kind.
            None => (0x2000..0x4000).contains(&v6.segments()[0]) && v6.segments()[0] != 0x2002,
        },
    }
}

fn load(url: &str) -> Option<Vec<u8>> {
    let (host, port) = host(url)?;
    let addresses: Vec<IpAddr> = (host, port).to_socket_addrs().ok()?.map(|a| a.ip()).collect();
    if !addresses.iter().all(|a| is_public(*a)) {
        return None;
    }
    // The very address that was checked, so a second look-up cannot lead elsewhere.
    let to = match addresses.first()? {
        IpAddr::V6(v6) => format!("::[{v6}]:{port}"),
        IpAddr::V4(v4) => format!("::{v4}:{port}"),
    };
    let size = LARGEST_FILE.to_string();
    let mut curl = Command::new("curl")
        .args(["-q", "-sf", "--globoff", "--proto", "=https", "--noproxy", "*", "--max-time", SLOWEST])
        .args(["--max-filesize", &size, "--connect-to", &to, "--", url])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .inspect_err(|e| eprintln!("island: no covers from the internet without curl: {e}"))
        .ok()?;
    let mut bytes = vec![];
    let read = curl.stdout.take()?.take(LARGEST_FILE + 1).read_to_end(&mut bytes);
    if bytes.len() as u64 > LARGEST_FILE {
        let _ = curl.kill();
    }
    let ended = curl.wait().ok()?;
    (read.is_ok() && ended.success()).then_some(bytes)
}

fn make(bytes: &[u8], (small, large): Sizes) -> Option<Cover> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(LARGEST_SIDE), Some(LARGEST_SIDE));
    limits.max_alloc = Some(128 << 20);
    reader.limits(limits);
    let picture = reader.decode().ok()?;
    // The middle of a wide picture, as videos have.
    let side = picture.width().min(picture.height());
    let (x, y) = ((picture.width() - side) / 2, (picture.height() - side) / 2);
    let large = picture.crop_imm(x, y, side, side).resize_exact(large, large, FilterType::Triangle);
    let small = large.resize_exact(small, small, FilterType::Triangle);
    Some(Cover { small: round(&small.to_rgba8(), CORNERS.0)?, large: round(&large.to_rgba8(), CORNERS.1)? })
}

/// The middle of any picture as a square with round corners, for the screen.
pub fn square(picture: image::RgbaImage, side: u32) -> Option<Pixmap> {
    let shorter = picture.width().min(picture.height());
    let (x, y) = ((picture.width() - shorter) / 2, (picture.height() - shorter) / 2);
    let middle = image::DynamicImage::from(picture).crop_imm(x, y, shorter, shorter);
    round(&middle.resize_exact(side, side, FilterType::Triangle).to_rgba8(), CORNERS.0)
}

/// For the screen: blue first, multiplied by alpha, and with round corners.
fn round(picture: &image::RgbaImage, corner: f64) -> Option<Pixmap> {
    let side = picture.width();
    let mut out = Pixmap::new(side, side)?;
    let radius = side as f64 * corner;
    // How far a point is into the corner's square, seen from the nearest corner.
    let into = |n: u32| {
        let middle = n as f64 + 0.5;
        (radius - middle.min(side as f64 - middle)).max(0.0)
    };
    for ((x, y, from), to) in picture.enumerate_pixels().zip(out.data_mut().as_chunks_mut::<4>().0) {
        let inside = (radius - into(x).hypot(into(y)) + 0.5).clamp(0.0, 1.0);
        let alpha = from[3] as f64 / 255.0 * inside;
        for i in 0..3 {
            to[i] = (from[2 - i] as f64 * alpha).round() as u8;
        }
        to[3] = (alpha * 255.0).round() as u8;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_open_internet() {
        assert_eq!(host("https://i.ytimg.com/vi/x.jpg?a=b"), Some(("i.ytimg.com", 443)));
        assert_eq!(host("https://a.b:8443"), Some(("a.b", 8443)));
        for odd in
            ["http://a.b/c", "https://", "https://me@a.b/", "https://[::1]/", "https://a b/", "ftp://a"]
        {
            assert_eq!(host(odd), None, "{odd}");
        }
        for home in
            ["127.0.0.1", "10.1.1.1", "192.168.0.1", "169.254.169.254", "100.64.0.1", "0.0.0.0", "::1"]
        {
            assert!(!is_public(home.parse().unwrap()), "{home}");
        }
        for home in ["::ffff:10.0.0.1", "fe80::1", "fd00::1", "2002:a00:1::", "224.0.0.1"] {
            assert!(!is_public(home.parse().unwrap()), "{home}");
        }
        assert!(is_public("8.8.8.8".parse().unwrap()) && is_public("2606:4700::1111".parse().unwrap()));
        assert!(load("https://127.0.0.1/x.png").is_none());
    }

    #[test]
    fn file_names_are_decoded() {
        assert_eq!(plain("/a%20b%C3%A9%2"), "/a bé%2".as_bytes());
        assert_eq!(plain("/100%/é"), "/100%/é".as_bytes());
        assert!(fetch("file:///nowhere/x.png", true).is_none());
        assert!(fetch("file:///dev/zero", true).is_none(), "it never ends");
        assert!(fetch("https://example.com/x.png", false).is_none(), "switched off");
    }

    #[test]
    fn wide_pictures_lose_their_sides() {
        // Red with blue sides.
        let wide = image::RgbaImage::from_fn(300, 100, |x, _| {
            image::Rgba(if (100..200).contains(&x) { [255, 0, 0, 255] } else { [0, 0, 255, 255] })
        });
        let mut png = Cursor::new(vec![]);
        wide.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let cover = make(png.get_ref(), (20, 60)).unwrap();
        assert_eq!((cover.small.width(), cover.large.width()), (20, 60));
        let at = |p: &Pixmap, x: u32, y: u32| p.data()[(y * p.width() + x) as usize * 4..][..4].to_vec();
        assert_eq!(at(&cover.large, 30, 30), [0, 0, 255, 255], "blue first");
        assert_eq!(at(&cover.large, 30, 0), [0, 0, 255, 255]);
        assert_eq!(at(&cover.large, 0, 0), [0, 0, 0, 0], "a round corner");
        assert!(make(b"not a picture", (20, 60)).is_none());
    }
}
