//! Hears from NetworkManager which networks there are, and tells it which one to join.
//!
//! No program is started: `nmcli` can hang, and shows a password to everybody on the computer. A password
//! is passed on once and not kept here; NetworkManager remembers it with the network.
//! What is counted as connected, how twins are told apart and when to scan was learned from kumaUI, yami,
//! mandara, Tide Island and Atoll.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use rustbus::params::{Base, Container, Dict, Param, Variant};
use rustbus::signature;

use crate::bus::{Bus, Desk, Lasting, Line, Objects, Problem, Value, Woken, first, get, value};

const NAME: &str = "org.freedesktop.NetworkManager";
const ROOT: &str = "/org/freedesktop/NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";
const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const NOWHERE: &str = "/";

/// NetworkManager's numbers, see its page "Types".
const IS_WIFI: u32 = 2;
const ACTIVATED: u32 = 2;
const DEACTIVATED: u32 = 4;
const PRIVACY: u32 = 1;
const PASSWORD: u32 = 0x100;
const COMPANY: u32 = 0x200 | 0x2000;
const PASSWORD_NEW: u32 = 0x400;
/// Reasons of a device that mean the password was wrong or is missing.
const SECRETS: std::ops::RangeInclusive<u32> = 7..=11;

/// While somebody looks at the list, look around this often. A scan takes the card off its channel.
const SCAN: Duration = Duration::from_secs(10);
/// NetworkManager may show a connection this much later than it promised it.
const APPEARS: Duration = Duration::from_secs(2);
/// Joining may take this long.
const PATIENCE: Duration = Duration::from_secs(45);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Radio {
    On,
    Off,
    /// By a switch or a key of the computer, which the island cannot undo.
    Locked,
}

/// What it takes to join.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lock {
    Open,
    Password,
    /// A company's or an old kind, which has to be set up elsewhere first.
    Other,
}

/// A network in range. Several stations with one name and one lock are one network.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub name: String,
    /// 0 to 100.
    pub strength: u8,
    pub lock: Lock,
    /// It was joined before.
    pub known: bool,
    pub connected: bool,
}

/// What the computer is connected through.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub name: String,
    /// None over a cable.
    pub strength: Option<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Trouble {
    NeedsPassword(String),
    WrongPassword(String),
    /// Name, and why.
    Failed(String, String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Network {
    /// None without a Wi-Fi card.
    pub radio: Option<Radio>,
    pub link: Option<Link>,
    /// Connected ones first, then known ones, then the strongest.
    pub spots: Vec<Spot>,
    /// On the way to this one.
    pub joining: Option<String>,
    pub trouble: Option<Trouble>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    Radio(bool),
    Join {
        name: String,
        lock: Lock,
        password: Option<String>,
    },
    Leave,
    /// Somebody looks at the list, or no longer.
    Watch(bool),
}

impl Lasting for Wish {
    fn lasts(&self) -> bool {
        matches!(self, Wish::Watch(_))
    }
}

pub fn start() -> std::io::Result<Line<Network, Wish>> {
    Line::start("network", NAME, |desk| Office::open()?.serve(desk))
}

/// A network NetworkManager remembers.
#[derive(Clone, Debug, PartialEq)]
struct Profile {
    path: String,
    name: String,
    lock: Lock,
}

struct Attempt {
    name: String,
    lock: Lock,
    /// The connection NetworkManager is making.
    active: String,
    /// The profile that was made for it, to be removed when it fails.
    made: Option<String>,
    /// It was there, so when it is gone it has failed.
    seen: bool,
    begun: Instant,
}

struct Office {
    bus: Bus,
    profiles: Vec<Profile>,
    attempt: Option<Attempt>,
    trouble: Option<Trouble>,
    watched: bool,
    scan: Instant,
}

impl Office {
    fn open() -> Result<Office, Problem> {
        let mut bus = Bus::connect(NAME)?;
        // Only what is shown: statistics and addresses change all the time and must not wake anybody.
        for interface in [NAME, ACTIVE, DEVICE] {
            bus.listen_to(interface)?;
        }
        bus.listen(&format!("type='signal',sender='{NAME}',path='{ROOT}/Settings'"))?;
        let mut office = Office {
            bus,
            profiles: vec![],
            attempt: None,
            trouble: None,
            watched: false,
            scan: Instant::now(),
        };
        office.read_profiles()?;
        Ok(office)
    }

    fn serve(&mut self, desk: &Desk<Network, Wish>) -> Result<(), Problem> {
        loop {
            for wish in desk.wishes() {
                self.act(wish);
            }
            let all = self.bus.objects("/org/freedesktop")?;
            self.follow_attempt(&all);
            let mut now = network(&all, &self.profiles);
            now.joining = self.attempt.as_ref().map(|a| a.name.clone());
            now.trouble = self.trouble.clone();
            desk.say(now);

            // A restarted NetworkManager shows its cards a moment after itself.
            let looking = self.watched && wifi_device(&all).is_some();
            if looking && Instant::now() >= self.scan {
                self.scan = Instant::now() + SCAN;
                self.look_around(&all);
            }
            let until = [
                looking.then_some(self.scan),
                self.attempt.as_ref().map(|a| a.begun + if a.seen { PATIENCE } else { APPEARS }),
            ];
            match self.bus.wait(&desk.bell, until.into_iter().flatten().min())? {
                Woken::Over => return Ok(()),
                Woken::News => self.read_profiles()?,
                Woken::Bell | Woken::Time => {}
            }
        }
    }

    fn read_profiles(&mut self) -> Result<(), Problem> {
        let question = self.bus.call(&format!("{ROOT}/Settings"), SETTINGS, "ListConnections");
        let paths = self.bus.ask(question).ok().and_then(first).map(|v| v.texts()).unwrap_or_default();
        // They hardly ever change, and each takes a question of its own.
        if paths.iter().eq(self.profiles.iter().map(|p| &p.path)) {
            return Ok(());
        }
        self.profiles.clear();
        for path in paths {
            let question = self.bus.call(&path, PROFILE, "GetSettings");
            // It may be gone by now, or belong to somebody else.
            let settings = self.bus.ask(question).ok().and_then(first);
            let (name, lock) =
                settings.as_ref().and_then(wifi_profile).unwrap_or((String::new(), Lock::Other));
            self.profiles.push(Profile { path, name, lock });
        }
        Ok(())
    }

    fn look_around(&mut self, all: &Objects) {
        let Some(device) = wifi_device(all) else { return };
        let mut question = self.bus.call(&device, WIRELESS, "RequestScan");
        let nothing = Param::Container(Container::Dict(options([])));
        // It refuses when it has just scanned. That is not worth a word.
        if question.body.push_old_param(&nothing).is_ok() {
            let _ = self.bus.ask(question);
        }
    }

    fn act(&mut self, wish: Wish) {
        self.trouble = None;
        match wish {
            Wish::Watch(yes) => (self.watched, self.scan) = (yes, Instant::now()),
            Wish::Radio(on) => {
                if let Err(e) = self.bus.set(ROOT, NAME, "WirelessEnabled", on) {
                    self.trouble = Some(Trouble::Failed("Wi-Fi".into(), e.to_string()));
                }
            }
            Wish::Leave => {
                self.attempt = None;
                if let Ok(all) = self.bus.objects("/org/freedesktop")
                    && let Some(device) = wifi_device(&all)
                    && let Some(active) = get(&all, &device, DEVICE, "ActiveConnection").and_then(Value::text)
                {
                    self.stop(active);
                }
            }
            Wish::Join { name, lock, password } => {
                if let Err(e) = self.join(&name, lock, password) {
                    self.trouble = Some(Trouble::Failed(name, e.to_string()));
                }
            }
        }
    }

    fn stop(&mut self, active: &str) {
        let mut question = self.bus.call(ROOT, NAME, "DeactivateConnection");
        if question.body.push_old_param(&Param::Base(Base::ObjectPath(active.into()))).is_ok() {
            let _ = self.bus.ask(question);
        }
    }

    fn join(&mut self, name: &str, lock: Lock, password: Option<String>) -> Result<(), Problem> {
        let all = self.bus.objects("/org/freedesktop")?;
        let device = wifi_device(&all).ok_or("there is no Wi-Fi card")?;
        // Only one with the same lock: an open twin of a network with a password is somebody's trap.
        let known = self.profiles.iter().find(|p| p.name == name && p.lock == lock).cloned();
        let (method, params, made) = match known {
            Some(profile) => {
                if let Some(password) = password {
                    self.change_password(&profile.path, &password)?;
                }
                ("ActivateConnection", vec![place(&profile.path), place(&device), place(NOWHERE)], false)
            }
            None => {
                let point = strongest(&all, &device, name, lock).ok_or("it is out of reach")?;
                let kind = match (lock, &password) {
                    (Lock::Open, _) => None,
                    (Lock::Password, Some(password)) => {
                        let flags = locks(&all, &point);
                        Some((if flags & PASSWORD == 0 { "sae" } else { "wpa-psk" }, password.as_str()))
                    }
                    (Lock::Password, None) => {
                        self.trouble = Some(Trouble::NeedsPassword(name.into()));
                        return Ok(());
                    }
                    (Lock::Other, _) => return Err("this kind has to be set up elsewhere first".into()),
                };
                ("AddAndActivateConnection", vec![profile(name, kind), place(&device), place(&point)], true)
            }
        };
        let mut question = self.bus.call(ROOT, NAME, method);
        question.body.push_old_params(&params)?;
        let answer = self.bus.ask(question)?.unmarshall_all()?;
        let paths: Vec<String> = answer.params.iter().filter_map(|p| Some(value(p).text()?.into())).collect();
        self.attempt = Some(Attempt {
            name: name.into(),
            lock,
            active: paths.last().cloned().unwrap_or_default(),
            made: made.then(|| paths[0].clone()),
            seen: false,
            begun: Instant::now(),
        });
        Ok(())
    }

    /// The whole profile goes back as it was, with another password.
    fn change_password(&mut self, path: &str, password: &str) -> Result<(), Problem> {
        let question = self.bus.call(path, PROFILE, "GetSettings");
        let answer = self.bus.ask(question)?.unmarshall_all()?;
        let mut settings = answer.params.into_iter().next().ok_or("an empty profile")?;
        if let Param::Container(Container::Dict(all)) = &mut settings
            && let Some(Param::Container(Container::Dict(lock))) =
                all.map.get_mut(&Base::String("802-11-wireless-security".into()))
        {
            lock.map.insert(Base::String("psk".into()), variant(Param::Base(Base::String(password.into()))));
        }
        let mut change = self.bus.call(path, PROFILE, "Update");
        change.body.push_old_param(&settings)?;
        self.bus.ask(change).map(drop)
    }

    /// Did it work out?
    fn follow_attempt(&mut self, all: &Objects) {
        let Some(attempt) = &mut self.attempt else { return };
        let state = get(all, &attempt.active, ACTIVE, "State").and_then(Value::number);
        attempt.seen |= state.is_some();
        let (seen, waited) = (attempt.seen, attempt.begun.elapsed());
        match state {
            Some(ACTIVATED) => self.attempt = None,
            None if !seen && waited < APPEARS => {}
            Some(DEACTIVATED) | None => self.give_up(all, "it did not work"),
            Some(_) if waited >= PATIENCE => self.give_up(all, "it takes too long"),
            Some(_) => {}
        }
    }

    fn give_up(&mut self, all: &Objects, why: &str) {
        let Some(attempt) = self.attempt.take() else { return };
        let reason = wifi_device(all).and_then(|d| match get(all, &d, DEVICE, "StateReason") {
            Some(Value::Many(both)) => both.get(1).and_then(Value::number),
            _ => None,
        });
        let about_password = attempt.lock == Lock::Password && reason.is_some_and(|r| SECRETS.contains(&r));
        self.trouble = Some(match about_password {
            true => Trouble::WrongPassword(attempt.name),
            false => Trouble::Failed(attempt.name, why.into()),
        });
        self.stop(&attempt.active);
        // Or it would be tried again with the wrong password for ever.
        if let Some(made) = attempt.made {
            let question = self.bus.call(&made, PROFILE, "Delete");
            let _ = self.bus.ask(question);
        }
    }
}

// ── What NetworkManager says, in our words ───────────────────────────────────────────────────────────

fn wifi_device(all: &Objects) -> Option<String> {
    let is = |path: &&String| get(all, path, DEVICE, "DeviceType").and_then(Value::number) == Some(IS_WIFI);
    all.keys().filter(is).min().cloned()
}

fn locks(all: &Objects, point: &str) -> u32 {
    let flags = |name| get(all, point, POINT, name).and_then(Value::number).unwrap_or(0);
    flags("WpaFlags") | flags("RsnFlags")
}

fn lock_of(all: &Objects, point: &str) -> Lock {
    let (locks, flags) = (locks(all, point), get(all, point, POINT, "Flags").and_then(Value::number));
    if locks & (PASSWORD | PASSWORD_NEW) != 0 {
        Lock::Password
    } else if locks & COMPANY != 0 || (locks == 0 && flags.unwrap_or(0) & PRIVACY != 0) {
        Lock::Other
    } else {
        Lock::Open
    }
}

/// A network's name is bytes. Hidden ones have none, or only zeros.
fn name_of(bytes: Option<&Value>) -> Option<String> {
    let Some(Value::Bytes(bytes)) = bytes else { return None };
    let name = String::from_utf8_lossy(bytes).trim_matches('\0').to_string();
    (!name.is_empty()).then_some(name)
}

/// Stations of the card: path, name, lock, strength.
fn points(all: &Objects, device: &str) -> Vec<(String, String, Lock, u8)> {
    let paths = get(all, device, WIRELESS, "AccessPoints").map(Value::texts).unwrap_or_default();
    let read = |path: String| {
        let name = name_of(get(all, &path, POINT, "Ssid"))?;
        let strength = get(all, &path, POINT, "Strength").and_then(Value::number).unwrap_or(0).min(100) as u8;
        let lock = lock_of(all, &path);
        Some((path, name, lock, strength))
    };
    paths.into_iter().filter_map(read).collect()
}

fn strongest(all: &Objects, device: &str, name: &str, lock: Lock) -> Option<String> {
    let fits = points(all, device).into_iter().filter(|p| p.1 == name && p.2 == lock);
    fits.max_by_key(|p| p.3).map(|p| p.0)
}

fn network(all: &Objects, profiles: &[Profile]) -> Network {
    let root = |name| get(all, ROOT, NAME, name);
    let device = wifi_device(all);
    let radio = device.as_ref().map(|_| match () {
        _ if root("WirelessHardwareEnabled") == Some(&Value::Yes(false)) => Radio::Locked,
        _ if root("WirelessEnabled").is_some_and(Value::yes) => Radio::On,
        _ => Radio::Off,
    });
    let is_up = |path: &String| get(all, path, ACTIVE, "State").and_then(Value::number) == Some(ACTIVATED);
    // The one the internet goes through, or any that is up.
    let primary = root("PrimaryConnection").and_then(Value::text).map(String::from).filter(is_up);
    let up = primary.or_else(|| root("ActiveConnections").map(Value::texts)?.into_iter().find(is_up));

    let active =
        device.as_ref().and_then(|d| get(all, d, DEVICE, "ActiveConnection")?.text().map(String::from));
    let station =
        active.filter(is_up).and_then(|a| Some(get(all, &a, ACTIVE, "SpecificObject")?.text()?.to_string()));
    let mut spots: BTreeMap<(String, Lock), Spot> = BTreeMap::new();
    let (mut on_air, mut strength_now) = (None, 0);
    for (path, name, lock, strength) in device.iter().flat_map(|d| points(all, d)) {
        let connected = radio == Some(Radio::On) && station.as_ref() == Some(&path);
        if connected {
            (on_air, strength_now) = (Some(name.clone()), strength);
        }
        let known = profiles.iter().any(|p| p.name == name && p.lock == lock);
        let spot = spots.entry((name.clone(), lock)).or_insert(Spot {
            name,
            strength: 0,
            lock,
            known,
            connected: false,
        });
        spot.strength = spot.strength.max(strength);
        spot.connected |= connected;
    }
    let mut spots: Vec<Spot> = if radio == Some(Radio::On) { spots.into_values().collect() } else { vec![] };
    spots.sort_by_key(|s| (!s.connected, !s.known, std::cmp::Reverse(s.strength)));

    let link = up.and_then(|path| {
        let wireless = get(all, &path, ACTIVE, "Type").and_then(Value::text) == Some("802-11-wireless");
        let id = get(all, &path, ACTIVE, "Id")?.text()?.to_string();
        Some(match on_air.clone().filter(|_| wireless) {
            Some(name) => Link { name, strength: Some(strength_now) },
            None => Link { name: id, strength: wireless.then_some(strength_now) },
        })
    });
    Network { radio, link, spots, joining: None, trouble: None }
}

/// Name and lock of a remembered Wi-Fi network. None for cables, tunnels and so on.
fn wifi_profile(settings: &Value) -> Option<(String, Lock)> {
    let Value::Map(all) = settings else { return None };
    let part = |name: &str| if let Some(Value::Map(m)) = all.get(name) { Some(m) } else { None };
    let name = name_of(part("802-11-wireless")?.get("ssid"))?;
    let key = part("802-11-wireless-security").and_then(|s| s.get("key-mgmt")?.text());
    let lock = match key {
        None | Some("owe") => Lock::Open,
        Some("wpa-psk" | "sae") => Lock::Password,
        Some(_) => Lock::Other,
    };
    Some((name, lock))
}

// ── What we say to NetworkManager ────────────────────────────────────────────────────────────────────

fn place(path: &str) -> Param<'static, 'static> {
    Param::Base(Base::ObjectPath(path.into()))
}

fn variant(value: Param<'static, 'static>) -> Param<'static, 'static> {
    Param::Container(Container::Variant(Box::new(Variant { sig: value.sig(), value })))
}

/// Settings by name, each of any kind.
fn options<const N: usize>(all: [(&str, Param<'static, 'static>); N]) -> Dict<'static, 'static> {
    Dict {
        key_sig: signature::Base::String,
        value_sig: signature::Type::Container(signature::Container::Variant),
        map: all.into_iter().map(|(name, value)| (Base::String(name.into()), variant(value))).collect(),
    }
}

/// A new network, with its kind of lock and its password.
fn profile(name: &str, lock: Option<(&str, &str)>) -> Param<'static, 'static> {
    let text = |t: &str| Param::Base(Base::String(t.into()));
    let bytes = Param::Container(Container::Array(rustbus::params::Array {
        element_sig: signature::Type::Base(signature::Base::Byte),
        values: name.bytes().map(|b| Param::Base(Base::Byte(b))).collect(),
    }));
    let mut parts = vec![
        ("connection", options([("id", text(name)), ("type", text("802-11-wireless"))])),
        ("802-11-wireless", options([("ssid", bytes), ("mode", text("infrastructure"))])),
    ];
    if let Some((kind, password)) = lock {
        parts
            .push(("802-11-wireless-security", options([("key-mgmt", text(kind)), ("psk", text(password))])));
    }
    let map = parts.into_iter().map(|(n, p)| (Base::String(n.into()), Param::Container(Container::Dict(p))));
    let any = signature::Type::Container(signature::Container::Variant);
    Param::Container(Container::Dict(Dict {
        key_sig: signature::Base::String,
        value_sig: signature::Type::Container(signature::Container::Dict(
            signature::Base::String,
            Box::new(any),
        )),
        map: map.collect(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::Properties;

    fn put(all: &mut Objects, path: &str, interface: &str, properties: &[(&str, Value)]) {
        let properties: Properties = properties.iter().map(|(n, v)| (n.to_string(), v.clone())).collect();
        all.entry(path.into()).or_default().insert(interface.into(), properties);
    }
    fn text(t: &str) -> Value {
        Value::Text(t.into())
    }
    fn number(n: u32) -> Value {
        Value::Number(n as f64)
    }

    /// A card with these stations: name, strength, security. The first one is connected.
    fn around(stations: &[(&str, u32, u32)]) -> Objects {
        let mut all = Objects::new();
        let paths: Vec<Value> = (0..stations.len()).map(|n| text(&format!("/point/{n}"))).collect();
        put(
            &mut all,
            ROOT,
            NAME,
            &[
                ("WirelessEnabled", Value::Yes(true)),
                ("WirelessHardwareEnabled", Value::Yes(true)),
                ("ActiveConnections", Value::Many(vec![text("/active/1")])),
            ],
        );
        put(
            &mut all,
            "/device/1",
            DEVICE,
            &[("DeviceType", number(2)), ("ActiveConnection", text("/active/1"))],
        );
        put(&mut all, "/device/1", WIRELESS, &[("AccessPoints", Value::Many(paths))]);
        for (n, (name, strength, security)) in stations.iter().enumerate() {
            put(
                &mut all,
                &format!("/point/{n}"),
                POINT,
                &[
                    ("Ssid", Value::Bytes(name.as_bytes().to_vec())),
                    ("Strength", number(*strength)),
                    ("RsnFlags", number(*security)),
                    ("Flags", number((*security != 0) as u32)),
                ],
            );
        }
        put(
            &mut all,
            "/active/1",
            ACTIVE,
            &[
                ("State", number(ACTIVATED)),
                ("Id", text("my profile")),
                ("Type", text("802-11-wireless")),
                ("SpecificObject", text("/point/0")),
            ],
        );
        all
    }

    #[test]
    fn one_row_for_a_name_and_the_best_first() {
        let all =
            around(&[("Home", 40, PASSWORD), ("Cafe", 90, 0), ("Home", 70, PASSWORD), ("Work", 20, COMPANY)]);
        let known = [Profile { path: "/p".into(), name: "Work".into(), lock: Lock::Other }];
        let now = network(&all, &known);
        let rows: Vec<_> =
            now.spots.iter().map(|s| (s.name.as_str(), s.strength, s.lock, s.connected)).collect();
        assert_eq!(
            rows,
            [
                ("Home", 70, Lock::Password, true),
                ("Work", 20, Lock::Other, false),
                ("Cafe", 90, Lock::Open, false)
            ]
        );
        assert_eq!(now.link, Some(Link { name: "Home".into(), strength: Some(40) }));
        assert_eq!(now.radio, Some(Radio::On));
    }

    #[test]
    fn an_open_twin_is_another_network() {
        let all = around(&[("Home", 40, PASSWORD), ("Home", 95, 0)]);
        let known = [Profile { path: "/p".into(), name: "Home".into(), lock: Lock::Password }];
        let now = network(&all, &known);
        assert_eq!(now.spots.len(), 2);
        assert!(now.spots[0].known && !now.spots[1].known);
        assert_eq!(strongest(&all, "/device/1", "Home", Lock::Password).as_deref(), Some("/point/0"));
    }

    #[test]
    fn associated_is_not_connected() {
        let mut all = around(&[("Home", 40, PASSWORD)]);
        put(&mut all, "/active/1", ACTIVE, &[("State", number(1)), ("Id", text("x"))]);
        let now = network(&all, &[]);
        assert_eq!((now.link, now.spots[0].connected), (None, false));
    }

    #[test]
    fn odd_answers_do_no_harm() {
        assert_eq!(network(&Objects::new(), &[]), Network::default());
        let mut all = around(&[("", 40, 0), ("\0\0", 50, 0)]);
        assert!(network(&all, &[]).spots.is_empty(), "hidden ones have no name");
        put(&mut all, ROOT, NAME, &[("WirelessHardwareEnabled", Value::Yes(false))]);
        assert_eq!(network(&all, &[]).radio, Some(Radio::Locked));
    }

    #[test]
    fn remembered_networks_keep_their_lock() {
        let profile = |key: Option<&str>| {
            let mut all = Properties::new();
            let name = Value::Map([("ssid".to_string(), Value::Bytes(b"Home".to_vec()))].into());
            all.insert("802-11-wireless".into(), name);
            if let Some(key) = key {
                let lock = Value::Map([("key-mgmt".to_string(), text(key))].into());
                all.insert("802-11-wireless-security".into(), lock);
            }
            wifi_profile(&Value::Map(all)).unwrap().1
        };
        assert_eq!(
            [None, Some("sae"), Some("wpa-eap")].map(profile),
            [Lock::Open, Lock::Password, Lock::Other]
        );
        assert_eq!(wifi_profile(&Value::Map(Properties::new())), None);
    }
}
