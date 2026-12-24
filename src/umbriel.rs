//! Umbriel's side: where the windows are, which came and went, and telling it what to do.
use serde_json::{Value, json};
use std::{
    env,
    io::{ErrorKind, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd, RawFd},
        unix::net::UnixStream,
    },
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Window {
    pub id: String,
    /// Place and size in points. All screens share one plane.
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// The screen's name.
    pub output: String,
    pub focused: bool,
    pub visible: bool,
    pub fullscreen: bool,
    /// Minimised, in the dropdown, or on no workspace.
    pub aside: bool,
    /// The program's name, the process it belongs to, and what is written on it.
    pub program: String,
    pub process: Option<i32>,
    pub title: String,
}
/// Name, place and size of a screen, in points.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Screen {
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
impl Screen {
    /// Until Umbriel tells.
    pub fn unknown() -> Screen {
        Screen { width: 1440.0, height: 900.0, ..Default::default() }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Opened(Window),
    Closed(Window),
    /// Something about the windows is different.
    Moved,
    /// A screen came, went, or has another size.
    Screens,
}

#[derive(Default)]
pub struct Umbriel {
    stream: Option<UnixStream>,
    /// The start of a line that has not arrived completely.
    rest: Vec<u8>,
    pub windows: Vec<Window>,
    /// The windows by their number, the one used last first.
    used: Vec<String>,
    /// The first list has come.
    known: bool,
    pub screens: Vec<Screen>,
    /// The name of the screen in use, also when no window is on it.
    pub screen_in_use: Option<String>,
}

fn path() -> String {
    // Set but empty is as good as not set: connecting to nothing says "Invalid argument" for ever.
    env::var("UMBRIEL_SOCKET").ok().filter(|p| !p.is_empty()).unwrap_or_else(|| {
        format!(
            "{}/umbriel-{}.sock",
            env::var("XDG_RUNTIME_DIR").unwrap_or_default(),
            env::var("WAYLAND_DISPLAY").unwrap_or_default()
        )
    })
}
/// Longer than this nothing waits for Umbriel: the island must not freeze with it.
const PATIENCE: Duration = Duration::from_millis(200);

/// A line to Umbriel. The ordinary `connect` has no limit: it waits for ever when Umbriel hangs and others
/// already stand in line.
fn dial() -> std::io::Result<UnixStream> {
    use nix::sys::socket::{AddressFamily, SockFlag, SockType, UnixAddr, connect, socket};
    let address = UnixAddr::new(path().as_str())?;
    let flags = SockFlag::SOCK_NONBLOCK | SockFlag::SOCK_CLOEXEC;
    let fd = socket(AddressFamily::Unix, SockType::Stream, flags, None)?;
    // SAFETY: just made, and nobody else has it.
    let line = unsafe { UnixStream::from_raw_fd(fd) };
    let until = Instant::now() + PATIENCE;
    loop {
        match connect(fd, &address) {
            Ok(()) => break,
            Err(nix::Error::EAGAIN) if Instant::now() < until => std::thread::sleep(Duration::from_millis(5)),
            Err(e) => return Err(e.into()),
        }
    }
    line.set_nonblocking(false)?;
    line.set_read_timeout(Some(PATIENCE))?;
    line.set_write_timeout(Some(PATIENCE))?;
    Ok(line)
}

/// One command. Never waits for the answer longer than a moment: the island must not freeze.
pub fn tell(request: Value) -> Result<(), String> {
    let go = || -> std::io::Result<String> {
        let mut s = dial()?;
        s.write_all(format!("{request}\n").as_bytes())?;
        let mut b = [0; 1024];
        let n = s.read(&mut b)?;
        Ok(String::from_utf8_lossy(&b[..n]).into_owned())
    };
    match go() {
        Ok(a) if a.contains("\"err\"") => Err(a.trim().into()),
        Ok(_) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}
/// Go to this window, wherever it is: another workspace, minimised, or in the dropdown.
pub fn go_to(window: &str) -> Result<(), String> {
    tell(json!({"cmd": "action", "action": "window-focus", "window": window}))
}

/// End the session at once. The island has asked twice already.
pub fn log_out() -> Result<(), String> {
    tell(json!({"cmd": "action", "action": "session-quit", "skip_confirmation": true}))
}

/// Start a program, as if Umbriel's own key did it.
pub fn spawn(command: &str) -> Result<(), String> {
    tell(json!({"cmd": "action", "action": "spawn", "command": command}))
}

/// While the island runs, windows pour out of it. Set for this session only, never written to a file.
const POUR: [(&str, &str); 6] = [
    ("windows_in.curve", "\"linear\""),
    ("windows_in.duration_ms", "560"),
    ("windows_in.effect", "\"pour\""),
    ("windows_out.curve", "\"linear\""),
    ("windows_out.duration_ms", "220"),
    ("windows_out.effect", "\"pour\""),
];
/// Let windows pour out of the island, or give Umbriel its own animations back.
pub fn pour(on: bool) {
    for (k, v) in POUR {
        let key = format!("animation.{k}");
        let r = if on {
            tell(json!({"cmd": "config-set", "args": [key, v]}))
        } else {
            tell(json!({"cmd": "config-unset", "args": [key]}))
        };
        if let (Err(e), true) = (r, on) {
            eprintln!("island: windows will not pour ({key}: {e})");
            return pour(false);
        }
    }
}

fn screen(v: &Value) -> Option<Screen> {
    Some(Screen {
        name: v["name"].as_str()?.into(),
        x: v["position"]["x"].as_f64()?,
        y: v["position"]["y"].as_f64()?,
        width: v["logical_size"]["width"].as_f64()?,
        height: v["logical_size"]["height"].as_f64()?,
    })
}
fn window(v: &Value) -> Option<Window> {
    let (n, b, s) = (
        |k: &str| v[k].as_f64(),
        |k: &str| v[k].as_bool().unwrap_or(false),
        |k: &str| v[k].as_str().unwrap_or("").to_string(),
    );
    Some(Window {
        id: v["id"].as_str()?.into(),
        x: n("x")?,
        y: n("y")?,
        w: n("w")?,
        h: n("h")?,
        output: s("output"),
        focused: b("focused"),
        visible: b("visible"),
        fullscreen: b("fullscreen") || b("maximized_to_edges"),
        aside: !s("scratchpad").is_empty() || s("workspace").is_empty() || b("minimized"),
        program: s("app_id"),
        process: v["pid"].as_i64().map(|id| id as i32),
        title: s("title"),
    })
}

impl Window {
    /// The same in everything but its title.
    fn stands_like(&self, other: &Window) -> bool {
        let Window {
            title: _,
            id,
            x,
            y,
            w,
            h,
            output,
            focused,
            visible,
            fullscreen,
            aside,
            program,
            process,
        } = self;
        (id, x, y, w, h, output) == (&other.id, &other.x, &other.y, &other.w, &other.h, &other.output)
            && (focused, visible, fullscreen, aside)
                == (&other.focused, &other.visible, &other.fullscreen, &other.aside)
            && (program, process) == (&other.program, &other.process)
    }
    /// An ordinary window on this screen: it falls out of the island and comes home.
    pub fn can_fall_on(&self, screen: &str) -> bool {
        self.visible && !self.aside && !self.fullscreen && self.output == screen
    }
}

impl Umbriel {
    pub fn fd(&self) -> Option<RawFd> {
        self.stream.as_ref().map(|s| s.as_raw_fd())
    }
    /// Ask to hear about screens and windows. False if Umbriel is not there.
    pub fn connect(&mut self) -> bool {
        (self.known, self.rest) = (false, vec![]);
        self.stream = (|| {
            let mut s = dial().ok()?;
            s.write_all(b"{\"cmd\":\"subscribe\",\"events\":[\"outputs\",\"windows\"]}\n").ok()?;
            s.set_nonblocking(true).ok()?;
            Some(s)
        })();
        self.stream.is_some()
    }
    /// Everything that happened since the last time.
    pub fn read(&mut self) -> Vec<News> {
        let Some(s) = &mut self.stream else { return vec![] };
        let mut b = [0; 16384];
        loop {
            match s.read(&mut b) {
                Ok(0) => {
                    self.stream = None;
                    break;
                }
                Ok(n) => self.rest.extend(&b[..n]),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(_) => {
                    self.stream = None;
                    break;
                }
            }
        }
        let mut news = vec![];
        while let Some(i) = self.rest.iter().position(|c| *c == b'\n') {
            let l: Vec<u8> = self.rest.drain(..=i).collect();
            if let Ok(v) = serde_json::from_slice(&l) {
                self.take(&v, &mut news);
            }
        }
        news
    }
    fn take(&mut self, v: &Value, news: &mut Vec<News>) {
        let Some(data) = v["data"].as_array() else { return };
        match v["event"].as_str() {
            Some("outputs") => {
                self.screens = data.iter().filter_map(screen).collect();
                let used = data.iter().find(|s| s["focused"] == true);
                self.screen_in_use = used.and_then(|s| Some(s["name"].as_str()?.into()));
                news.push(News::Screens);
            }
            Some("windows") => {
                let new: Vec<Window> = data.iter().filter_map(window).collect();
                if self.known {
                    // the first list is what was already there
                    news.extend(
                        new.iter()
                            .filter(|w| !self.windows.iter().any(|o| o.id == w.id))
                            .cloned()
                            .map(News::Opened),
                    );
                    news.extend(
                        self.windows
                            .iter()
                            .filter(|o| !new.iter().any(|w| o.id == w.id))
                            .cloned()
                            .map(News::Closed),
                    );
                }
                self.known = true;
                // Songs and pages change titles all the time. That moves nothing.
                let still = new.len() == self.windows.len()
                    && new.iter().zip(&self.windows).all(|(new, old)| new.stands_like(old));
                self.windows = new;
                if !still {
                    news.push(News::Moved);
                }
                self.used.retain(|id| self.windows.iter().any(|w| w.id == *id));
                let active = data.iter().find(|w| w["active"] == true).and_then(|w| w["id"].as_str());
                if let Some(id) = active.filter(|id| self.used.first().is_none_or(|first| first != id)) {
                    self.used.retain(|other| other != id);
                    self.used.insert(0, id.into());
                }
            }
            _ => {}
        }
    }
    /// The window in use.
    pub fn focused(&self) -> Option<&Window> {
        self.windows.iter().find(|w| w.focused && w.visible && !w.aside)
    }
    /// All windows, the one used last first. Those not used since the start come at the end.
    pub fn by_use(&self) -> Vec<&Window> {
        let place = |w: &&Window| self.used.iter().position(|id| *id == w.id).unwrap_or(usize::MAX);
        let mut all: Vec<&Window> = self.windows.iter().collect();
        all.sort_by_key(place);
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn list(ids: &[&str]) -> Value {
        json!({"event": "windows", "data": ids.iter().map(|i| json!({"id": i, "x": 9, "y": 53, "w": 706, "h": 838, "output": "eDP-1", "workspace": "ws-1", "focused": true, "visible": true})).collect::<Vec<_>>()})
    }
    fn names(n: &[News]) -> Vec<String> {
        n.iter()
            .map(|n| match n {
                News::Opened(w) => format!("+{}", w.id),
                News::Closed(w) => format!("-{}", w.id),
                News::Moved => "~".into(),
                News::Screens => "#".into(),
            })
            .collect()
    }
    #[test]
    fn windows_that_were_there_do_not_fall_again() {
        let (mut u, mut n) = (Umbriel::default(), vec![]);
        u.take(&list(&["a"]), &mut n);
        assert_eq!(names(&n), ["~"]);
    }
    #[test]
    fn comings_and_goings() {
        let (mut u, mut n) = (Umbriel::default(), vec![]);
        u.take(&list(&["a"]), &mut n);
        n.clear();
        u.take(&list(&["b"]), &mut n);
        assert_eq!(names(&n), ["+b", "-a", "~"]);
        n.clear();
        u.take(&list(&["b"]), &mut n);
        assert!(n.is_empty());
    }
    #[test]
    fn another_title_moves_nothing() {
        let (mut u, mut n) = (Umbriel::default(), vec![]);
        let mut all = list(&["a", "b"]);
        u.take(&all, &mut n);
        n.clear();
        all["data"][0]["title"] = json!("The next song");
        u.take(&all, &mut n);
        assert_eq!((n.len(), u.windows[0].title.as_str()), (0, "The next song"));
    }
    #[test]
    fn the_window_used_last_comes_first() {
        let (mut u, mut n) = (Umbriel::default(), vec![]);
        for active in [2, 0, 1, 0] {
            let mut all = list(&["a", "b", "c"]);
            all["data"][active]["active"] = json!(true);
            u.take(&all, &mut n);
        }
        let order = |u: &Umbriel| u.by_use().iter().map(|w| w.id.clone()).collect::<String>();
        assert_eq!(order(&u), "abc");
        u.take(&list(&["c", "b", "d"]), &mut n);
        assert_eq!(order(&u), "bcd", "closed ones are forgotten, new ones come last");
    }
    #[test]
    fn odd_lines_are_ignored() {
        let (mut u, mut n) = (Umbriel::default(), vec![]);
        u.take(&json!({"event": "windows", "data": [{"id": 4}, {}]}), &mut n);
        u.take(&json!([1]), &mut n);
        u.take(&json!({"err": "no"}), &mut n);
        assert!(u.windows.is_empty());
    }
    #[test]
    fn a_dropdown_is_no_seat() {
        let (mut u, mut n) = (Umbriel::default(), vec![]);
        u.take(&json!({"event": "windows", "data": [{"id": "d", "x": 1, "y": 1, "w": 1, "h": 1, "focused": true, "visible": true, "workspace": "", "scratchpad": "terminal"}]}), &mut n);
        assert_eq!(u.focused(), None);
    }
}
