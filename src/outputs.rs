//! Where the sound can come out: which outputs are worth showing, what to call them, and choosing one.
//!
//! A sound card reports every socket it has, also the empty ones, under names such as "Alder Lake PCH-P
//! High Definition Audio Controller HDMI / DisplayPort 3 Output". Only what is connected is shown, by the
//! shortest name that says what it is. Hiding empty sockets was learned from yami, see THIRD-PARTY.md.

use std::collections::HashMap;
use std::ffi::{CStr, CString};

use pulseaudio::protocol::SinkInfo;
use pulseaudio::protocol::port_info::{PortAvailable, PortInfo, PortType};

use crate::app::App;
use crate::bluetooth::Bluetooth;
use crate::message::Kind;
use crate::sound;

/// What it looks like.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Look {
    #[default]
    Speaker,
    Headphones,
    Screen,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Output {
    /// The sound server's names for it, and for the socket when there are several to choose from.
    pub id: CString,
    pub port: Option<CString>,
    pub name: String,
    pub look: Look,
    pub in_use: bool,
    /// The address of a Bluetooth device.
    pub address: Option<String>,
}

fn look(port: Option<PortType>, words: &str) -> Look {
    match port {
        Some(PortType::Headphones | PortType::Headset | PortType::Handsfree) => return Look::Headphones,
        Some(PortType::Hdmi | PortType::Tv | PortType::Video) => return Look::Screen,
        Some(PortType::Speaker) => return Look::Speaker,
        _ => {}
    }
    let words = words.to_lowercase();
    let has = |all: &[&str]| all.iter().any(|word| words.contains(word));
    if has(&["headphone", "headset", "earbud", "airpods"]) {
        Look::Headphones
    } else if has(&["hdmi", "displayport"]) {
        Look::Screen
    } else {
        Look::Speaker
    }
}

/// `bluez_output.AA_BB_CC_DD_EE_FF.1` has the device's address in it.
fn address(id: &str) -> Option<String> {
    let middle = id.strip_prefix("bluez_output.").or(id.strip_prefix("bluez_sink."))?;
    let address = middle.split('.').next()?.replace('_', ":");
    (address.len() == 17).then_some(address)
}

/// The outputs to show, `used` being the one in use.
pub fn worth_showing(sinks: &[SinkInfo], used: Option<&CStr>) -> Vec<Output> {
    let text = |words: &Option<CString>| words.as_ref().map(|w| w.to_string_lossy().into_owned());
    let mut all = vec![];
    for sink in sinks {
        let is_used = used == Some(&*sink.name);
        let id = sink.name.to_string_lossy();
        let address = address(&id);
        let whole = text(&sink.description).filter(|d| !d.is_empty()).unwrap_or(id.into_owned());
        let there = |(n, port): &(usize, &PortInfo)| {
            port.available != PortAvailable::No || is_used && *n == sink.active_port
        };
        let ports: Vec<_> = sink.ports.iter().enumerate().filter(there).collect();
        if ports.is_empty() && !sink.ports.is_empty() {
            continue; // nothing is plugged in
        }
        let several = ports.len() > 1;
        // What the device is called says more than its only socket, unless it is a part of the computer.
        let built_in = sound::fact(&sink.props, c"device.bus").as_deref() == Some("pci");
        if ports.is_empty() || !(built_in || several) {
            let kind = ports.first().map(|p| p.1.port_type);
            let form = sound::fact(&sink.props, c"device.form_factor").unwrap_or_default();
            let look = look(kind, &format!("{whole} {form}"));
            all.push(Output {
                id: sink.name.clone(),
                port: None,
                name: whole,
                look,
                in_use: is_used,
                address,
            });
            continue;
        }
        for (n, port) in ports {
            let socket = text(&port.description).unwrap_or(port.name.to_string_lossy().into_owned());
            let look = look(Some(port.port_type), &socket);
            // A screen's own name is there, if it told the card.
            let nick = sound::fact(&sink.props, c"node.nick").filter(|_| look == Look::Screen && !several);
            all.push(Output {
                id: sink.name.clone(),
                port: several.then(|| port.name.clone()),
                name: nick.unwrap_or(socket),
                look,
                in_use: is_used && n == sink.active_port,
                address: address.clone(),
            });
        }
    }
    // Two cards may both have a "Speaker".
    let names: Vec<String> = all.iter().map(|o| o.name.clone()).collect();
    for output in &mut all {
        if names.iter().filter(|name| **name == output.name).count() > 1 {
            let sink = sinks.iter().find(|s| s.name == output.id);
            if let Some(whole) = sink.and_then(|s| text(&s.description)).filter(|w| *w != output.name) {
                output.name = format!("{} ({whole})", output.name);
            }
        }
    }
    // Two of the same kind are only told apart by a number.
    let mut seen: HashMap<String, usize> = HashMap::new();
    for output in &mut all {
        let count = seen.entry(output.name.clone()).or_default();
        *count += 1;
        if *count > 1 {
            output.name = format!("{} {count}", output.name);
        }
    }
    all
}

/// How full the headset is, if it says so.
pub fn battery(output: &Output, blue: &Bluetooth) -> Option<u8> {
    let address = output.address.as_ref()?;
    blue.devices.iter().find(|d| d.address.eq_ignore_ascii_case(address))?.battery
}

impl App {
    /// What the output in use looks like, for the volume.
    pub fn output_look(&self) -> Look {
        self.sound_outputs.iter().find(|o| o.in_use).map_or(Look::default(), |o| o.look)
    }

    pub fn use_output(&mut self, output: &Output) {
        if let Some(sound) = &self.sound {
            sound.use_output(output.id.clone(), output.port.clone());
        }
    }

    /// The function `output`: all of them, or choose one.
    pub fn call_output(&mut self, words: &str) -> Result<String, String> {
        if self.level(Kind::Volume).is_none() || self.sound_outputs.is_empty() {
            return Err("there is no sound output".into());
        }
        let all = &self.sound_outputs;
        let wanted = match words.trim() {
            "" => {
                let line = |o: &Output| {
                    let battery = battery(o, &self.radios.blue).map(|b| format!("{b}%"));
                    let about: Vec<String> =
                        o.in_use.then(|| "in use".into()).into_iter().chain(battery).collect();
                    let about =
                        if about.is_empty() { String::new() } else { format!(" ({})", about.join(", ")) };
                    format!("{}{about}", o.name)
                };
                return Ok(all.iter().map(line).collect::<Vec<_>>().join("\n"));
            }
            "next" => &all[all.iter().position(|o| o.in_use).map_or(0, |n| (n + 1) % all.len())],
            name => {
                let same = |o: &&Output| o.name.to_lowercase() == name.to_lowercase();
                all.iter().find(same).ok_or(format!("no output called {name}"))?
            }
        }
        .clone();
        self.use_output(&wanted);
        Ok(wanted.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pulseaudio::protocol::port_info::PortDirection;

    fn text(words: &str) -> CString {
        CString::new(words).unwrap()
    }

    fn sink(
        id: &str,
        about: &str,
        facts: &[(&CStr, &CStr)],
        ports: &[(&str, PortType, PortAvailable)],
    ) -> SinkInfo {
        let mut sink = SinkInfo::new_dummy(0);
        (sink.name, sink.description) = (text(id), Some(text(about)));
        for (name, value) in facts {
            sink.props.set_bytes(*name, value.to_bytes_with_nul());
        }
        sink.ports = ports
            .iter()
            .map(|(name, kind, available)| PortInfo {
                name: text(name),
                description: Some(text(name)),
                port_type: *kind,
                available: *available,
                dir: PortDirection::Output,
                priority: 0,
                availability_group: None,
            })
            .collect();
        sink.active_port = 0;
        sink
    }

    fn names(all: &[SinkInfo], used: &CStr) -> Vec<String> {
        worth_showing(all, Some(used)).into_iter().map(|o| o.name).collect()
    }

    /// As a laptop reports it: three sockets for screens and a speaker, all by one long name.
    fn laptop(plugged: PortAvailable) -> Vec<SinkInfo> {
        let card = "Alder Lake PCH-P High Definition Audio Controller";
        let screen = |n: u32, nick: &CStr, there| {
            let socket = format!("HDMI / DisplayPort {n} Output");
            let facts = [(c"device.bus", c"pci"), (c"node.nick", nick)];
            sink(
                &format!("hdmi{n}"),
                &format!("{card} {socket}"),
                &facts,
                &[(&socket, PortType::Hdmi, there)],
            )
        };
        let facts = [(c"device.bus", c"pci"), (c"node.nick", c"Speaker")];
        let port = [("Speaker", PortType::Speaker, PortAvailable::Unknown)];
        vec![
            screen(2, c"HDMI 2", PortAvailable::No),
            screen(1, c"LG ULTRAGEAR", plugged),
            sink("speaker", &format!("{card} Speaker"), &facts, &port),
        ]
    }

    #[test]
    fn only_what_is_connected_by_short_names() {
        assert_eq!(names(&laptop(PortAvailable::No), c"speaker"), ["Speaker"]);
        assert_eq!(names(&laptop(PortAvailable::Yes), c"speaker"), ["LG ULTRAGEAR", "Speaker"]);
        assert_eq!(
            names(&laptop(PortAvailable::No), c"hdmi2"),
            ["HDMI 2", "Speaker"],
            "the one in use always"
        );
        let all = worth_showing(&laptop(PortAvailable::Yes), Some(c"speaker"));
        assert_eq!((all[0].look, all[1].look), (Look::Screen, Look::Speaker));
        assert_eq!((all[0].in_use, all[1].in_use), (false, true));
    }

    #[test]
    fn sockets_of_one_card_are_told_apart() {
        let ports = [
            ("Speaker", PortType::Speaker, PortAvailable::Unknown),
            ("Headphones", PortType::Headphones, PortAvailable::Yes),
        ];
        let card = sink("card", "Built-in", &[(c"device.bus", c"pci")], &ports);
        let all = worth_showing(&[card], Some(c"card"));
        assert_eq!(all.iter().map(|o| o.name.as_str()).collect::<Vec<_>>(), ["Speaker", "Headphones"]);
        assert_eq!((all[0].in_use, all[1].in_use), (true, false));
        assert_eq!(all[1].port, Some(text("Headphones")));
        let two = [sink("a", "Card A", &[], &ports), sink("b", "Card B", &[], &ports)];
        assert_eq!(names(&two, c"a")[0], "Speaker (Card A)");
        let twins = [sink("a", "Desk", &[], &[]), sink("b", "Desk", &[], &[])];
        assert_eq!(names(&twins, c"a"), ["Desk", "Desk 2"]);
    }

    #[test]
    fn a_headset_by_its_own_name_with_its_battery() {
        let port = [("Headset", PortType::Headset, PortAvailable::Yes)];
        let all = worth_showing(&[sink("bluez_output.00_00_00_00_00_01.1", "Buds", &[], &port)], None);
        assert_eq!(
            (all[0].name.as_str(), all[0].look, &all[0].port),
            ("Buds", Look::Headphones, &None)
        );
        assert_eq!(all[0].address.as_deref(), Some("00:00:00:00:00:01"));
        assert_eq!(address("alsa_output.pci"), None);
        assert_eq!(address("bluez_output.odd"), None);
    }
}
