//! Hears from BlueZ which devices there are, connects them, and pairs new ones.
//!
//! Pairing a device is not enough: without being trusted a headset connects once, drops after some
//! seconds and is forgotten (k4 found out why). So a new device is paired, trusted and connected, in that
//! order. While it pairs, BlueZ may ask whether both sides show the same number. The island answers only
//! for the device it was asked to pair, and only then (an idea of Tide Island's).

use std::time::{Duration, Instant};

use rustbus::message_builder::DynamicHeader;
use rustbus::params::{Base, Param};

use crate::bus::{Bus, Desk, Lasting, Line, Objects, Problem, Value, Woken, get, settled, value};
use crate::network::Radio;

const NAME: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const BATTERY: &str = "org.bluez.Battery1";
const AGENTS: &str = "org.bluez.AgentManager1";
/// Where BlueZ finds us with its questions.
const AGENT: &str = "/island/agent";
const REJECTED: &str = "org.bluez.Error.Rejected";

/// Headsets take their time.
const PATIENCE: Duration = Duration::from_secs(40);

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub name: String,
    /// `AA:BB:CC:DD:EE:FF`. Two devices can have one name.
    pub address: String,
    /// BlueZ's word for its kind, for example `audio-headset`.
    pub kind: String,
    pub connected: bool,
    pub paired: bool,
    /// Percent, if it says so.
    pub battery: Option<u8>,
    path: String,
    trusted: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bluetooth {
    /// None without an adapter.
    pub radio: Option<Radio>,
    /// Connected ones first, then paired ones, then those around, by name.
    pub devices: Vec<Device>,
    /// The address of the one that is being connected, disconnected or paired.
    pub busy: Option<String>,
    /// Does that device show this number too? Six digits.
    pub question: Option<String>,
    /// Name, and why it did not work.
    pub trouble: Option<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    Radio(bool),
    /// By address. A new device is paired first.
    Connect(String),
    Disconnect(String),
    /// Yes or no to the question.
    Answer(bool),
    /// Somebody looks at the list, or no longer.
    Watch(bool),
}

impl Lasting for Wish {
    fn lasts(&self) -> bool {
        matches!(self, Wish::Watch(_))
    }
}

pub fn start() -> std::io::Result<Line<Bluetooth, Wish>> {
    Line::start("bluetooth", NAME, |desk| Office::open()?.serve(desk))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Pair,
    Connect,
    Disconnect,
}

/// Something that takes long. Its answer is not waited for.
struct Task {
    device: Device,
    step: Step,
    number: u32,
    until: Instant,
}

struct Office {
    bus: Bus,
    all: Objects,
    task: Option<Task>,
    /// BlueZ's question: what an answer has to refer to, and the number.
    question: Option<(DynamicHeader, String)>,
    trouble: Option<(String, String)>,
    watched: bool,
    discovering: bool,
}

impl Office {
    fn open() -> Result<Office, Problem> {
        let mut bus = Bus::connect(NAME)?;
        for interface in [ADAPTER, DEVICE, BATTERY] {
            bus.listen_to(interface)?;
        }
        bus.listen_to_objects()?;
        let all = bus.objects("/")?;
        Ok(Office { bus, all, task: None, question: None, trouble: None, watched: false, discovering: false })
    }

    fn serve(&mut self, desk: &Desk<Bluetooth, Wish>) -> Result<(), Problem> {
        loop {
            for wish in desk.wishes() {
                self.act(wish);
            }
            self.answer_calls()?;
            self.all = self.bus.objects("/")?;
            self.follow_task();
            self.look_around();
            let mut now = bluetooth(&self.all);
            if !self.watched {
                now.devices.retain(|d| d.paired); // the others are only shown to somebody who looks
            }
            now.busy = self.task.as_ref().map(|t| t.device.address.clone());
            now.question = self.question.as_ref().map(|q| q.1.clone());
            now.trouble = self.trouble.clone();
            desk.say(now);
            if self.bus.wait(&desk.bell, self.task.as_ref().map(|t| t.until))? == Woken::Over {
                return Ok(());
            }
        }
    }

    fn act(&mut self, wish: Wish) {
        if wish != Wish::Watch(false) {
            self.trouble = None;
        }
        let find = |address: &str| bluetooth(&self.all).devices.into_iter().find(|d| d.address == address);
        match wish {
            Wish::Watch(yes) => self.watched = yes,
            Wish::Answer(yes) => self.answer(yes),
            Wish::Radio(on) => {
                if let Some(adapter) = adapter(&self.all)
                    && let Err(e) = self.bus.set(&adapter, ADAPTER, "Powered", on)
                {
                    self.trouble = Some(("Bluetooth".into(), e.to_string()));
                }
            }
            // One thing at a time: BlueZ refuses the second anyway.
            Wish::Connect(_) | Wish::Disconnect(_) if self.task.is_some() => {}
            Wish::Connect(address) => {
                if let Some(device) = find(&address) {
                    let step = if device.paired { Step::Connect } else { Step::Pair };
                    self.begin(device, step);
                }
            }
            Wish::Disconnect(address) => {
                if let Some(device) = find(&address) {
                    self.begin(device, Step::Disconnect);
                }
            }
        }
    }

    fn begin(&mut self, device: Device, step: Step) {
        let go = |office: &mut Office| -> Result<u32, Problem> {
            if step == Step::Pair {
                office.stop_discovery(); // it slows pairing down
                let mut message = office.bus.call("/org/bluez", AGENTS, "RegisterAgent");
                message.body.push_old_params(&[
                    Param::Base(Base::ObjectPath(AGENT.into())),
                    Param::Base(Base::String("DisplayYesNo".into())),
                ])?;
                office.bus.ask(message)?;
            } else if step == Step::Connect && !device.trusted {
                office.bus.set(&device.path, DEVICE, "Trusted", true)?;
            }
            let method = match step {
                Step::Pair => "Pair",
                Step::Connect => "Connect",
                Step::Disconnect => "Disconnect",
            };
            office.bus.send(office.bus.call(&device.path, DEVICE, method))
        };
        match go(self) {
            Ok(number) => {
                self.task = Some(Task { device, step, number, until: Instant::now() + PATIENCE });
            }
            Err(e) => {
                self.dismiss_agent(step);
                self.trouble = Some((device.name, plain(&e.to_string())));
            }
        }
    }

    /// Has the device done it?
    fn follow_task(&mut self) {
        let Some(task) = &self.task else { return };
        let late = Instant::now() >= task.until;
        let result = match self.bus.connection.try_get_response(task.number) {
            Some(answer) => settled(answer).map(drop).map_err(|e| e.to_string()),
            None if late => Err("it does not answer".into()),
            None => return,
        };
        let Some(Task { mut device, step, .. }) = self.task.take() else { return };
        self.dismiss_agent(step);
        match (result, step) {
            (Ok(()), Step::Pair) => {
                device.paired = true;
                self.begin(device, Step::Connect);
            }
            (Ok(()), _) => {}
            (Err(e), Step::Pair) if late => {
                let _ = self.bus.send(self.bus.call(&device.path, DEVICE, "CancelPairing"));
                self.trouble = Some((device.name, e));
            }
            (Err(e), _) => self.trouble = Some((device.name, plain(&e))),
        }
    }

    fn dismiss_agent(&mut self, step: Step) {
        if step != Step::Pair {
            return;
        }
        self.question = None;
        let mut message = self.bus.call("/org/bluez", AGENTS, "UnregisterAgent");
        if message.body.push_old_param(&Param::Base(Base::ObjectPath(AGENT.into()))).is_ok() {
            let _ = self.bus.ask(message);
        }
    }

    /// Questions from BlueZ, and from anybody else on the bus: those get a no.
    fn answer_calls(&mut self) -> Result<(), Problem> {
        while let Some(call) = self.bus.question() {
            let header = call.dynheader.clone();
            let method = header.member.clone().unwrap_or_default();
            let said = call.unmarshall_all().map(|m| m.params.iter().map(value).collect::<Vec<_>>());
            let said = said.unwrap_or_default();
            let ours = self.task.as_ref().is_some_and(|t| {
                t.step == Step::Pair && said.first().and_then(Value::text) == Some(&t.device.path)
            });
            match method.as_str() {
                "Release" | "Cancel" => {
                    self.question = None;
                    self.bus.accept(&header)?;
                }
                "RequestConfirmation" if ours => {
                    let code = said.get(1).and_then(Value::number).unwrap_or(0);
                    self.question = Some((header, format!("{code:06}"))); // the person answers
                }
                // It is the device the person has just chosen.
                "RequestAuthorization" | "AuthorizeService" if ours => self.bus.accept(&header)?,
                _ => self.bus.refuse(&header, REJECTED)?,
            }
        }
        Ok(())
    }

    fn answer(&mut self, yes: bool) {
        let Some((header, _)) = self.question.take() else { return };
        let _ = if yes { self.bus.accept(&header) } else { self.bus.refuse(&header, REJECTED) };
    }

    /// Search for new devices only while somebody looks, and never while one is pairing or connecting.
    fn look_around(&mut self) {
        let on = bluetooth(&self.all).radio == Some(Radio::On);
        let wanted = self.watched && on && self.task.is_none();
        if wanted && !self.discovering {
            let Some(adapter) = adapter(&self.all) else { return };
            self.discovering = self.bus.ask(self.bus.call(&adapter, ADAPTER, "StartDiscovery")).is_ok();
        } else if !wanted {
            self.stop_discovery();
        }
    }

    fn stop_discovery(&mut self) {
        if std::mem::take(&mut self.discovering)
            && let Some(adapter) = adapter(&self.all)
        {
            let _ = self.bus.ask(self.bus.call(&adapter, ADAPTER, "StopDiscovery"));
        }
    }
}

// ── What BlueZ says, in our words ────────────────────────────────────────────────────────────────────

/// The first adapter. A second one is rare, and has devices of its own.
fn adapter(all: &Objects) -> Option<String> {
    all.iter().filter(|(_, interfaces)| interfaces.contains_key(ADAPTER)).map(|(path, _)| path).min().cloned()
}

fn bluetooth(all: &Objects) -> Bluetooth {
    let Some(adapter) = adapter(all) else { return Bluetooth::default() };
    let radio = match get(all, &adapter, ADAPTER, "PowerState").and_then(Value::text) {
        Some("off-blocked") => Radio::Locked,
        _ if get(all, &adapter, ADAPTER, "Powered").is_some_and(Value::yes) => Radio::On,
        _ => Radio::Off,
    };
    let device = |path: &String| {
        let of = |name| get(all, path, DEVICE, name);
        let text = |name| of(name).and_then(Value::text).unwrap_or_default().trim().to_string();
        if text("Adapter") != adapter {
            return None;
        }
        let (paired, address) = (of("Paired").is_some_and(Value::yes), text("Address"));
        // Without a name of its own it is one of the many things that only send a signal now and then.
        if address.is_empty() || (!paired && text("Name").is_empty()) {
            return None;
        }
        let battery = get(all, path, BATTERY, "Percentage").and_then(Value::number);
        Some(Device {
            name: [text("Alias"), text("Name"), address.clone()].into_iter().find(|n| !n.is_empty())?,
            kind: text("Icon"),
            connected: of("Connected").is_some_and(Value::yes),
            paired,
            battery: battery.map(|b| b.min(100) as u8),
            path: path.clone(),
            trusted: of("Trusted").is_some_and(Value::yes),
            address,
        })
    };
    // BlueZ remembers devices while its radio is off, but nobody can reach them.
    let mut devices: Vec<Device> =
        if radio == Radio::On { all.keys().filter_map(device).collect() } else { vec![] };
    devices.sort_by_cached_key(|d| (!d.connected, !d.paired, d.name.to_lowercase(), d.address.clone()));
    Bluetooth { radio: Some(radio), devices, ..Bluetooth::default() }
}

/// BlueZ's reasons are made for programs.
fn plain(reason: &str) -> String {
    let reason = reason.trim_start_matches("org.bluez.Error.");
    let known = [
        ("page-timeout", "it is off or too far away"),
        ("Page Timeout", "it is off or too far away"),
        ("host-is-down", "it is off or too far away"),
        ("Host is down", "it is off or too far away"),
        ("AuthenticationFailed", "the pairing failed"),
        ("Authentication Failed", "the pairing failed"),
        ("AuthenticationRejected", "it said no"),
        ("Authentication Rejected", "it said no"),
        ("AuthenticationCanceled", "it was cancelled"),
        ("Authentication Canceled", "it was cancelled"),
        ("profile-unavailable", "it offers nothing this computer can use"),
    ];
    known.iter().find(|(word, _)| reason.contains(word)).map_or(reason, |k| k.1).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::Properties;

    fn put(all: &mut Objects, path: &str, interface: &str, properties: &[(&str, Value)]) {
        let properties: Properties = properties.iter().map(|(n, v)| (n.to_string(), v.clone())).collect();
        all.entry(path.into()).or_default().insert(interface.into(), properties);
    }

    fn around(powered: bool, devices: &[(&str, &str, bool, bool)]) -> Objects {
        let mut all = Objects::new();
        put(&mut all, "/org/bluez/hci0", ADAPTER, &[("Powered", Value::Yes(powered))]);
        for (n, (alias, name, paired, connected)) in devices.iter().enumerate() {
            let text = |t: &str| Value::Text(t.into());
            put(
                &mut all,
                &format!("/org/bluez/hci0/dev_{n}"),
                DEVICE,
                &[
                    ("Adapter", text("/org/bluez/hci0")),
                    ("Address", text(&format!("00:00:00:00:00:0{n}"))),
                    ("Alias", text(alias)),
                    ("Name", text(name)),
                    ("Paired", Value::Yes(*paired)),
                    ("Connected", Value::Yes(*connected)),
                ],
            );
        }
        all
    }

    #[test]
    fn those_in_use_come_first_and_the_nameless_not_at_all() {
        let mut all = around(
            true,
            &[
                ("Speaker", "Speaker", false, false),
                ("00-00-00-00-00-01", "", false, false),
                ("mouse", "Mouse", true, false),
                ("Headset", "Headset", true, true),
                ("Keys", "", true, false),
            ],
        );
        put(&mut all, "/org/bluez/hci0/dev_3", BATTERY, &[("Percentage", Value::Number(85.0))]);
        put(&mut all, "/org/bluez/hci1/dev_9", DEVICE, &[("Adapter", Value::Text("/org/bluez/hci1".into()))]);
        let now = bluetooth(&all);
        let names: Vec<_> = now.devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["Headset", "Keys", "mouse", "Speaker"]);
        assert_eq!(now.devices[0].battery, Some(85));
    }

    #[test]
    fn a_radio_that_is_off_has_no_devices() {
        let now = bluetooth(&around(false, &[("Headset", "Headset", true, false)]));
        assert_eq!((now.radio, now.devices.len()), (Some(Radio::Off), 0));
        assert_eq!(bluetooth(&Objects::new()), Bluetooth::default());
    }

    #[test]
    fn reasons_can_be_read_by_people() {
        assert_eq!(plain("br-connection-page-timeout"), "it is off or too far away");
        assert_eq!(plain("org.bluez.Error.AuthenticationRejected"), "it said no");
        assert_eq!(plain("something new"), "something new");
    }
}
