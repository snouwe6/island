//! Network and Bluetooth on the island: hearing both, and their functions. Their pages are in `page.rs`.
//! What the services say is heard in `network.rs` and `bluetooth.rs`, each on a thread of its own that
//! starts when somebody asks for the first time.

use std::io;

use crate::app::App;
use crate::bluetooth::{self, Bluetooth};
use crate::bus::Line;
use crate::network::{self, Lock, Network, Radio, Trouble};

/// Everything the island knows about both.
#[derive(Default)]
pub struct Radios {
    network: Option<Line<Network, network::Wish>>,
    pub net: Network,
    bluetooth: Option<Line<Bluetooth, bluetooth::Wish>>,
    pub blue: Bluetooth,
}

impl Radios {
    /// What to wait for in the main loop. -1 is nothing.
    pub fn fds(&self) -> [i32; 2] {
        [self.network.as_ref().map_or(-1, |n| n.fd()), self.bluetooth.as_ref().map_or(-1, |b| b.fd())]
    }

    pub fn ask_network(&mut self, wish: network::Wish) -> Result<(), String> {
        self.network().map(|line| line.ask(wish))
    }

    pub fn ask_bluetooth(&mut self, wish: bluetooth::Wish) -> Result<(), String> {
        self.bluetooth().map(|line| line.ask(wish))
    }

    fn network(&mut self) -> Result<&Line<Network, network::Wish>, String> {
        begin(&mut self.network, network::start)
    }

    fn bluetooth(&mut self) -> Result<&Line<Bluetooth, bluetooth::Wish>, String> {
        begin(&mut self.bluetooth, bluetooth::start)
    }
}

/// The first one to ask starts it.
fn begin<S, W>(
    line: &mut Option<Line<S, W>>,
    start: impl Fn() -> io::Result<Line<S, W>>,
) -> Result<&Line<S, W>, String> {
    if line.is_none() {
        *line = Some(start().map_err(|e| e.to_string())?);
    }
    line.as_ref().ok_or_else(|| "it does not start".into())
}

impl App {
    pub fn hear_network(&mut self) {
        if let Some(network) = &self.radios.network {
            self.radios.net = network.read();
            self.refresh_page();
        }
    }

    pub fn hear_bluetooth(&mut self) {
        if let Some(bluetooth) = &self.radios.bluetooth {
            self.radios.blue = bluetooth.read();
            self.refresh_page();
        }
    }

    /// The function `wifi`. Without words it says how it is.
    pub fn call_wifi(&mut self, words: &str) -> Result<String, String> {
        use network::Wish;
        let (word, rest) = words.split_once(' ').unwrap_or((words, ""));
        let net = self.radios.net.clone();
        let line = self.radios.network()?;
        let wish = match (word, rest) {
            ("", _) => return Ok(say_network(&net)),
            ("on", "") => Wish::Radio(true),
            ("off", "") => Wish::Radio(false),
            ("leave", "") => Wish::Leave,
            ("look", "") => Wish::Watch(true),
            ("look", "off") => Wish::Watch(false),
            ("join", name) if !name.is_empty() => {
                // The one that was joined before, or else the strongest: they are in that order.
                let spot =
                    net.spots.iter().find(|s| s.name == name).ok_or("no network has that name here")?;
                Wish::Join { name: name.into(), lock: spot.lock, password: None }
            }
            ("password", password) if !password.is_empty() => {
                let Some(Trouble::NeedsPassword(name) | Trouble::WrongPassword(name)) = net.trouble else {
                    return Err("no network is waiting for a password".into());
                };
                Wish::Join { name, lock: Lock::Password, password: Some(password.into()) }
            }
            _ => return Err("takes on, off, look, join NAME, password, leave or nothing".into()),
        };
        line.ask(wish);
        Ok("ok".into())
    }

    /// The function `bluetooth`. Without words it says how it is.
    pub fn call_bluetooth(&mut self, words: &str) -> Result<String, String> {
        use bluetooth::Wish;
        let (word, rest) = words.split_once(' ').unwrap_or((words, ""));
        let blue = self.radios.blue.clone();
        let line = self.radios.bluetooth()?;
        let find = |name: &str| -> Result<String, String> {
            let device = blue.devices.iter().find(|d| d.name == name || d.address == name);
            device.map(|d| d.address.clone()).ok_or_else(|| "no device has that name here".into())
        };
        let wish = match (word, rest) {
            ("", _) => return Ok(say_bluetooth(&blue)),
            ("on", "") => Wish::Radio(true),
            ("off", "") => Wish::Radio(false),
            ("look", "") => Wish::Watch(true),
            ("look", "off") => Wish::Watch(false),
            ("connect", name) if !name.is_empty() => Wish::Connect(find(name)?),
            ("disconnect", name) if !name.is_empty() => Wish::Disconnect(find(name)?),
            ("yes" | "no", "") if blue.question.is_none() => return Err("nobody asked anything".into()),
            ("yes", "") => Wish::Answer(true),
            ("no", "") => Wish::Answer(false),
            _ => return Err("takes on, off, look, connect NAME, disconnect NAME, yes, no or nothing".into()),
        };
        line.ask(wish);
        Ok("ok".into())
    }
}

fn say_radio(radio: Option<Radio>) -> &'static str {
    match radio {
        None => "not there",
        Some(Radio::On) => "on",
        Some(Radio::Off) => "off",
        Some(Radio::Locked) => "off by a switch or key of the computer",
    }
}

fn say_network(net: &Network) -> String {
    let mut lines = vec![format!("wi-fi {}", say_radio(net.radio))];
    if let Some(link) = &net.link {
        let strength = link.strength.map(|s| format!(" {s}%")).unwrap_or_default();
        lines.push(format!("connected: {}{strength}", link.name));
    }
    lines.extend(net.joining.iter().map(|name| format!("joining: {name}")));
    lines.extend(net.trouble.iter().map(|trouble| match trouble {
        Trouble::NeedsPassword(name) => format!("needs a password: {name}"),
        Trouble::WrongPassword(name) => format!("wrong password: {name}"),
        Trouble::Failed(name, why) => format!("failed: {name}, {why}"),
    }));
    lines.extend(net.spots.iter().map(|s| {
        let lock = match s.lock {
            Lock::Open => "open",
            Lock::Password => "password",
            Lock::Other => "other",
        };
        let known = if s.known { ", known" } else { "" };
        format!("{:3}% {} ({lock}{known})", s.strength, s.name)
    }));
    lines.join("\n")
}

fn say_bluetooth(blue: &Bluetooth) -> String {
    let mut lines = vec![format!("bluetooth {}", say_radio(blue.radio))];
    lines.extend(blue.busy.iter().map(|address| format!("busy: {address}")));
    lines.extend(blue.question.iter().map(|code| format!("does the device show {code}? yes or no")));
    lines.extend(blue.trouble.iter().map(|(name, why)| format!("failed: {name}, {why}")));
    lines.extend(blue.devices.iter().map(|d| {
        let state = match (d.connected, d.paired) {
            (true, _) => "connected",
            (false, true) => "paired",
            _ => "new",
        };
        let battery = d.battery.map(|b| format!(", {b}%")).unwrap_or_default();
        format!("{} ({state}{battery})", d.name)
    }));
    lines.join("\n")
}
