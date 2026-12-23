//! Umbriel's side: where the windows are, which came and went, and telling it what to do.
use serde_json::{Value, json};
use std::{env, io::{ErrorKind, Read, Write}, os::{fd::{AsRawFd, RawFd}, unix::net::UnixStream}, time::Duration};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Window { pub id: String, pub x: f64, pub y: f64, pub w: f64, pub h: f64, pub output: String, pub focused: bool, pub visible: bool, pub fullscreen: bool, pub aside: bool }
#[derive(Clone, Debug, PartialEq)]
pub enum News { Opened(Window), Closed(Window), Moved }

#[derive(Default)]
pub struct Umbriel { stream: Option<UnixStream>, rest: Vec<u8>, pub windows: Vec<Window>, known: bool, /// where each screen starts, and its size
    pub screens: Vec<(String, f64, f64, f64, f64)> }

fn path() -> String { env::var("UMBRIEL_SOCKET").unwrap_or_else(|_| format!("{}/umbriel-{}.sock", env::var("XDG_RUNTIME_DIR").unwrap_or_default(), env::var("WAYLAND_DISPLAY").unwrap_or_default())) }
/// One command. Never waits for the answer longer than a moment: the island must not freeze.
pub fn tell(request: Value) -> Result<(), String> {
    let go = || -> std::io::Result<String> {
        let mut s = UnixStream::connect(path())?; s.set_read_timeout(Some(Duration::from_millis(200)))?; s.set_write_timeout(Some(Duration::from_millis(200)))?;
        s.write_all(format!("{request}\n").as_bytes())?; let mut b = [0; 1024]; let n = s.read(&mut b)?; Ok(String::from_utf8_lossy(&b[..n]).into_owned())
    };
    match go() { Ok(a) if a.contains("\"err\"") => Err(a.trim().into()), Ok(_) => Ok(()), Err(e) => Err(e.to_string()) }
}
pub fn spawn(command: &str) -> Result<(), String> { tell(json!({"cmd": "action", "action": "spawn", "command": command})) }

/// While the island runs, windows pour out of it. Set for this session only, never written to a file.
const POUR: [(&str, &str); 6] = [("windows_in.curve", "\"linear\""), ("windows_in.duration_ms", "560"), ("windows_in.effect", "\"pour\""), ("windows_out.curve", "\"linear\""), ("windows_out.duration_ms", "220"), ("windows_out.effect", "\"pour\"")];
pub fn pour(on: bool) {
    for (k, v) in POUR { let key = format!("animation.{k}"); let r = if on { tell(json!({"cmd": "config-set", "args": [key, v]})) } else { tell(json!({"cmd": "config-unset", "args": [key]})) }; if let (Err(e), true) = (r, on) { eprintln!("island: windows will not pour ({key}: {e})"); return pour(false); } }
}

fn window(v: &Value) -> Option<Window> {
    let (n, b, s) = (|k: &str| v[k].as_f64(), |k: &str| v[k].as_bool().unwrap_or(false), |k: &str| v[k].as_str().unwrap_or("").to_string());
    Some(Window { id: v["id"].as_str()?.into(), x: n("x")?, y: n("y")?, w: n("w")?, h: n("h")?, output: s("output"), focused: b("focused"), visible: b("visible"), fullscreen: b("fullscreen") || b("maximized_to_edges"), aside: !s("scratchpad").is_empty() || s("workspace").is_empty() || b("minimized") })
}

impl Umbriel {
    pub fn fd(&self) -> Option<RawFd> { self.stream.as_ref().map(|s| s.as_raw_fd()) }
    pub fn connect(&mut self) -> bool {
        (self.known, self.rest) = (false, vec![]);
        self.stream = (|| { let mut s = UnixStream::connect(path()).ok()?; s.write_all(b"{\"cmd\":\"subscribe\",\"events\":[\"outputs\",\"windows\"]}\n").ok()?; s.set_nonblocking(true).ok()?; Some(s) })();
        self.stream.is_some()
    }
    pub fn read(&mut self) -> Vec<News> {
        let Some(s) = &mut self.stream else { return vec![] };
        let mut b = [0; 16384];
        loop { match s.read(&mut b) { Ok(0) => { self.stream = None; break; } Ok(n) => self.rest.extend(&b[..n]), Err(e) if e.kind() == ErrorKind::Interrupted => {} Err(e) if e.kind() == ErrorKind::WouldBlock => break, Err(_) => { self.stream = None; break; } } }
        let mut news = vec![];
        while let Some(i) = self.rest.iter().position(|c| *c == b'\n') { let l: Vec<u8> = self.rest.drain(..=i).collect(); if let Ok(v) = serde_json::from_slice(&l) { self.take(&v, &mut news); } }
        news
    }
    fn take(&mut self, v: &Value, news: &mut Vec<News>) {
        let Some(data) = v["data"].as_array() else { return };
        match v["event"].as_str() {
            Some("outputs") => self.screens = data.iter().filter_map(|o| Some((o["name"].as_str()?.into(), o["position"]["x"].as_f64()?, o["position"]["y"].as_f64()?, o["logical_size"]["width"].as_f64()?, o["logical_size"]["height"].as_f64()?))).collect(),
            Some("windows") => {
                let new: Vec<Window> = data.iter().filter_map(window).collect();
                if self.known { // the first list is what was already there
                    news.extend(new.iter().filter(|w| !self.windows.iter().any(|o| o.id == w.id)).cloned().map(News::Opened));
                    news.extend(self.windows.iter().filter(|o| !new.iter().any(|w| o.id == w.id)).cloned().map(News::Closed));
                }
                self.known = true; if new != self.windows { self.windows = new; news.push(News::Moved); }
            }
            _ => {}
        }
    }
    pub fn focused(&self) -> Option<&Window> { self.windows.iter().find(|w| w.focused && w.visible && !w.aside) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn list(ids: &[&str]) -> Value { json!({"event": "windows", "data": ids.iter().map(|i| json!({"id": i, "x": 9, "y": 53, "w": 706, "h": 838, "output": "eDP-1", "workspace": "ws-1", "focused": true, "visible": true})).collect::<Vec<_>>()}) }
    fn names(n: &[News]) -> Vec<String> { n.iter().map(|n| match n { News::Opened(w) => format!("+{}", w.id), News::Closed(w) => format!("-{}", w.id), News::Moved => "~".into() }).collect() }
    #[test] fn windows_that_were_there_do_not_fall_again() { let (mut u, mut n) = (Umbriel::default(), vec![]); u.take(&list(&["a"]), &mut n); assert_eq!(names(&n), ["~"]); }
    #[test] fn comings_and_goings() { let (mut u, mut n) = (Umbriel::default(), vec![]); u.take(&list(&["a"]), &mut n); n.clear(); u.take(&list(&["b"]), &mut n); assert_eq!(names(&n), ["+b", "-a", "~"]); n.clear(); u.take(&list(&["b"]), &mut n); assert!(n.is_empty()); }
    #[test] fn odd_lines_are_ignored() { let (mut u, mut n) = (Umbriel::default(), vec![]); u.take(&json!({"event": "windows", "data": [{"id": 4}, {}]}), &mut n); u.take(&json!([1]), &mut n); u.take(&json!({"err": "no"}), &mut n); assert!(u.windows.is_empty()); }
    #[test] fn a_dropdown_is_no_seat() { let (mut u, mut n) = (Umbriel::default(), vec![]); u.take(&json!({"event": "windows", "data": [{"id": "d", "x": 1, "y": 1, "w": 1, "h": 1, "focused": true, "visible": true, "workspace": "", "scratchpad": "terminal"}]}), &mut n); assert_eq!(u.focused(), None); }
}
