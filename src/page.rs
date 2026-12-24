//! Pages of the panel, one thing on each: the programs, the sound, the networks around, Bluetooth, the
//! notifications, and what you may want to change about the island.
//!
//! A page is only other content for the same list (`picker.rs`). So keys, pointer, two fingers, a finger on
//! the screen and typing to find something work the same everywhere. What a row does is its `Act`.

use crate::app::App;
use crate::apps::App as Program;
use crate::bluetooth::{self, Bluetooth};
use crate::calendar::Calendar;
use crate::clock;
use crate::layout::Places;
use crate::message::{Kind, Tone};
use crate::network::{self, Lock, Network, Radio, Trouble};
use crate::notice::Notice;
use crate::outputs::{self, Look, Output};
use serde::Deserialize;

/// The names are those of the settings and of the function `page`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Page {
    #[default]
    Programs,
    #[serde(rename = "wifi")]
    Network,
    Bluetooth,
    /// What plays, and where it comes out.
    Sound,
    Messages,
    Calendar,
    Settings,
}

impl Page {
    /// In the order of the tabs.
    pub const ALL: [Page; 7] = [
        Page::Programs,
        Page::Sound,
        Page::Network,
        Page::Bluetooth,
        Page::Messages,
        Page::Calendar,
        Page::Settings,
    ];

    /// What functions call it, and what stands on its tab.
    pub fn names(self) -> (&'static str, &'static str) {
        match self {
            Page::Programs => ("programs", "Apps"),
            Page::Sound => ("sound", "Sound"),
            Page::Network => ("wifi", "Wi-Fi"),
            Page::Bluetooth => ("bluetooth", "Bluetooth"),
            Page::Messages => ("messages", "Messages"),
            Page::Calendar => ("calendar", "Calendar"),
            Page::Settings => ("settings", "Settings"),
        }
    }
}

/// The symbol before a row.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Sign {
    /// How strong it is, 0 to 100.
    Wifi(u8),
    Cable,
    Bluetooth,
    Output(Look),
    /// How loud in percent, with a bar on the row, and whether it is muted.
    Volume(u32, bool),
    /// Do not disturb: on or off.
    Bell(bool),
    /// The picture that came with this notification, else the icon of this name, else the program's letter.
    Message(u32, String, String),
    #[default]
    Nothing,
}

/// What the page Settings changes. Each goes on to its next choice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Setting {
    View,
    Tint,
    Place,
    Figures,
    TimerSound,
}

/// What Enter, a click or a tap on a row does.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Act {
    Network(network::Wish),
    Bluetooth(bluetooth::Wish),
    /// The sound comes out here from now on.
    Output(Output),
    /// The next of: off, for an hour, on.
    Quiet,
    Mute,
    /// To the program that sent this notification.
    Message(u32),
    Set(Setting),
    /// Go to this day and its month.
    Day(i64),
    #[default]
    Nothing,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub name: String,
    /// After the name, as much as there is room for.
    pub more: String,
    /// At the right end.
    pub detail: String,
    pub sign: Sign,
    /// Connected or on.
    pub bright: bool,
    pub act: Act,
    /// The same row after news has this name again, also when it says and does something else.
    pub key: String,
}

fn radio_row(name: &str, radio: Radio, act: Act) -> Row {
    let sign = match name {
        "Wi-Fi" => Sign::Wifi(if radio == Radio::On { 100 } else { 0 }),
        _ => Sign::Bluetooth,
    };
    let detail = match radio {
        Radio::On => "On",
        Radio::Off => "Off",
        Radio::Locked => "Off by a switch or key",
    };
    let (bright, act) = (radio == Radio::On, if radio == Radio::Locked { Act::Nothing } else { act });
    Row {
        name: name.into(),
        detail: detail.into(),
        sign,
        bright,
        act,
        key: "radio".into(),
        ..Default::default()
    }
}

fn silence(name: &str, from: &str) -> Vec<Row> {
    let name = format!("Nothing heard from {name}");
    vec![Row { name, detail: from.into(), key: "radio".into(), ..Default::default() }]
}

fn network_rows(net: &Network) -> Vec<Row> {
    let mut rows = vec![];
    // Over Wi-Fi it is one of the rows below.
    if let Some(link) = net.link.as_ref().filter(|l| l.strength.is_none()) {
        rows.push(Row {
            name: link.name.clone(),
            detail: "Connected".into(),
            sign: Sign::Cable,
            bright: true,
            key: "cable".into(),
            ..Default::default()
        });
    }
    let Some(radio) = net.radio else {
        if rows.is_empty() {
            return silence("Wi-Fi", "NetworkManager");
        }
        return rows;
    };
    let switch = Act::Network(network::Wish::Radio(radio != Radio::On));
    rows.insert(0, radio_row("Wi-Fi", radio, switch));
    rows.extend(net.spots.iter().map(|spot| {
        let joining = net.joining.as_ref() == Some(&spot.name);
        let detail = match spot.lock {
            _ if spot.connected => "Connected",
            _ if joining => "Joining",
            Lock::Other => "Has to be set up elsewhere",
            _ if spot.known => "Known",
            Lock::Password => "Password",
            Lock::Open => "Open",
        };
        let join = network::Wish::Join { name: spot.name.clone(), lock: spot.lock, password: None };
        Row {
            name: spot.name.clone(),
            detail: detail.into(),
            sign: Sign::Wifi(spot.strength),
            bright: spot.connected,
            act: Act::Network(if spot.connected { network::Wish::Leave } else { join }),
            key: format!("{:?} {}", spot.lock, spot.name),
            ..Default::default()
        }
    }));
    rows
}

fn bluetooth_rows(blue: &Bluetooth) -> Vec<Row> {
    use bluetooth::Wish;
    let Some(radio) = blue.radio else { return silence("Bluetooth", "BlueZ") };
    let sign = Sign::Bluetooth;
    // While a device waits for an answer there is nothing else to do.
    if let Some(code) = &blue.question {
        return [("The device shows it too", code.as_str(), true), ("It shows something else", "", false)]
            .map(|(name, detail, yes)| Row {
                name: name.into(),
                detail: detail.into(),
                sign: sign.clone(),
                bright: yes,
                act: Act::Bluetooth(Wish::Answer(yes)),
                key: format!("answer {yes}"),
                ..Default::default()
            })
            .to_vec();
    }
    let mut rows = vec![radio_row("Bluetooth", radio, Act::Bluetooth(Wish::Radio(radio != Radio::On)))];
    rows.extend(blue.devices.iter().map(|d| {
        let busy = blue.busy.as_ref() == Some(&d.address);
        let detail = match (d.connected, d.battery) {
            _ if busy => "One moment".into(),
            (true, Some(battery)) => format!("Connected, {battery}%"),
            (true, None) => "Connected".into(),
            (false, _) if d.paired => "Paired".into(),
            _ => "New".into(),
        };
        let address = d.address.clone();
        let act = if d.connected { Wish::Disconnect(address) } else { Wish::Connect(address) };
        Row {
            name: d.name.clone(),
            detail,
            sign: sign.clone(),
            bright: d.connected,
            act: Act::Bluetooth(act),
            key: d.address.clone(),
            ..Default::default()
        }
    }));
    rows
}

fn volume_row(level: f64, muted: bool) -> Row {
    let percent = (level * 100.0).round() as u32;
    Row {
        name: "Volume".into(),
        detail: if muted { "Muted".into() } else { format!("{percent}%") },
        sign: Sign::Volume(percent, muted),
        act: Act::Mute,
        key: "volume".into(),
        ..Default::default()
    }
}

fn output_rows(all: &[Output], blue: &Bluetooth) -> Vec<Row> {
    if all.is_empty() {
        return silence("a sound output", "PipeWire");
    }
    let row = |output: &Output| {
        let battery = outputs::battery(output, blue).map(|b| format!("{b}%"));
        let used = output.in_use.then(|| "In use".to_string());
        Row {
            name: output.name.clone(),
            detail: used.into_iter().chain(battery).collect::<Vec<_>>().join(", "),
            sign: Sign::Output(output.look),
            bright: output.in_use,
            act: Act::Output(output.clone()),
            key: format!("{:?} {:?}", output.id, output.port),
            ..Default::default()
        }
    };
    all.iter().map(row).collect()
}

/// Newest first. `quiet` says how it is with "Do not disturb". Not `ours`: they go to another program.
fn message_rows(list: &[(Notice, f64, bool)], ours: bool, quiet: String, hours: u32) -> Vec<Row> {
    let is_quiet = quiet != "Off";
    let mut rows = vec![Row {
        name: "Do not disturb".into(),
        detail: quiet,
        sign: Sign::Bell(!is_quiet),
        bright: is_quiet,
        act: Act::Quiet,
        key: "quiet".into(),
        ..Default::default()
    }];
    rows.extend(list.iter().map(|(n, ..)| Row {
        name: if n.title.is_empty() { n.program.clone() } else { n.title.clone() },
        more: n.body.clone(),
        detail: clock::when(n.at, hours),
        sign: Sign::Message(n.id, n.icon.clone(), n.program.clone()),
        bright: false,
        act: Act::Message(n.id),
        key: n.id.to_string(),
    }));
    if list.is_empty() {
        let name = if ours { "No messages" } else { "Another program receives them" };
        rows.push(Row { name: name.into(), key: "none".into(), ..Default::default() });
    }
    rows
}

/// The rows as programs, for the list and its search.
fn as_programs(rows: &[Row]) -> Vec<Program> {
    let program = |row: &Row| Program {
        name: row.name.clone(),
        words: match &row.sign {
            Sign::Message(_, _, program) => format!("{program} {}", row.more).to_lowercase(),
            _ => row.detail.to_lowercase(),
        },
        ..Default::default()
    };
    rows.iter().map(program).collect()
}

/// Each says how it is now.
fn setting_rows(icons: bool, tinted: bool, place: &str, dots: bool, rings: bool) -> Vec<Row> {
    let row = |setting: Setting, name: &str, now: &str| Row {
        name: name.into(),
        detail: now.into(),
        act: Act::Set(setting),
        key: name.into(),
        ..Default::default()
    };
    vec![
        row(Setting::View, "Programs", if icons { "Icons" } else { "List" }),
        row(Setting::Tint, "Tint", if tinted { "On" } else { "Off" }),
        row(Setting::Place, "Clock", place),
        row(Setting::Figures, "Figures", if dots { "Dots" } else { "Clean" }),
        row(Setting::TimerSound, "Timer sound", if rings { "On" } else { "Off" }),
    ]
}

/// Days lower than this cannot be hit with a finger, or read. Then the panel is too low for a calendar.
const SMALLEST_DAY: f64 = 24.0;

impl App {
    /// The tabs, in the order of the settings. The programs are always there: they are the way back.
    pub fn tabs(&self) -> Vec<Page> {
        let mut tabs: Vec<Page> = vec![];
        for page in self.config.panel.tabs.iter().filter(|_| self.config.panel.pages) {
            let has_use = match page {
                Page::Messages => self.config.notifications.enabled,
                Page::Calendar => self.layout.month().height >= SMALLEST_DAY,
                _ => true,
            };
            if has_use && !tabs.contains(page) {
                tabs.push(*page);
            }
        }
        if !tabs.contains(&Page::Programs) {
            tabs.insert(0, Page::Programs);
        }
        tabs
    }

    /// The tab under the pointer. One alone is not shown.
    pub fn tab_at(&self, at: (f64, f64)) -> Option<Page> {
        let tabs = self.tabs();
        self.layout.tab_at(at, tabs.len()).filter(|_| tabs.len() > 1).map(|n| tabs[n])
    }

    /// The next tab, or the one before. `round`: after the last comes the first.
    pub fn turn(&mut self, by: isize, round: bool) {
        let tabs = self.tabs();
        let (count, here) = (tabs.len() as isize, tabs.iter().position(|p| *p == self.page));
        let to = here.map_or(0, |n| n as isize + by);
        let to = if round { to.rem_euclid(count) } else { to.clamp(0, count - 1) };
        self.turn_to(tabs[to as usize]);
    }

    /// Two fingers or a finger over the tabs: one page for each movement.
    pub fn swipe_tabs(&mut self, by: f64) {
        let (now, wheel) = (self.now(), self.input.wheel);
        if let Some(way) = self.tab_swipe.add(by, wheel, now) {
            self.turn(way, false);
            self.draw();
        }
    }

    /// The light behind the open tab goes there, or is there already.
    pub fn place_tab(&mut self, at_once: bool) {
        if let Some(n) = self.tabs().iter().position(|p| *p == self.page) {
            let now = self.now();
            match at_once {
                true => self.motion.tab.hold(n as f64),
                false => self.motion.tab.hop(n as f64, 0.5, self.feels.highlight, now),
            }
        }
    }

    /// Pages are always a list.
    pub fn is_grid(&self) -> bool {
        self.grid && self.page == Page::Programs
    }

    /// Where the rows, icons or days of this page are.
    pub fn places(&self) -> Places {
        match self.page {
            Page::Calendar => self.layout.month(),
            _ => self.layout.places(self.is_grid()),
        }
    }

    /// Show another page. The panel keeps its size and its place.
    pub fn turn_to(&mut self, page: Page) {
        if page == self.page {
            return;
        }
        let now = self.now();
        self.forget_press();
        self.forget_password();
        self.watch(false);
        (self.page, self.trouble) = (page, None);
        self.arrange_player();
        self.place_tab(false);
        self.watch(true);
        self.picker.query.clear();
        if page == Page::Calendar {
            self.calendar = Calendar::at(clock::today());
        }
        self.rows = self.page_rows();
        self.picker.apps = match page {
            Page::Programs => vec![],
            _ => as_programs(&self.rows),
        };
        if page == Page::Programs {
            self.picker.fill(self.everything(), &self.config.apps.hidden);
        }
        self.picker.search();
        if page == Page::Calendar {
            self.fill_days();
        }
        self.picker.rearrange(self.places());
        self.choose_newest();
        self.place_highlight();
        self.motion.caret.hold(0.0);
        self.motion.rise.hold(14.0);
        self.motion.rise.go(0.0, self.feels.highlight, now);
        self.fetch_icons();
    }

    /// The list of messages begins at the newest one, not at the switch above it.
    pub fn choose_newest(&mut self) {
        if self.picker.query.is_empty() && matches!(self.rows.get(1), Some(Row { act: Act::Message(_), .. }))
        {
            self.picker.choose(1);
        }
    }

    /// The panel shut: the next time it begins with the programs.
    pub fn leave_page(&mut self) {
        self.forget_password();
        self.watch(false);
        (self.page, self.rows) = (Page::Programs, vec![]);
        // The player stays until the panel is shut: the cover travels from there to the clock.
        self.forget_pictures();
        self.picker.rearrange(self.places());
    }

    /// Let the radios look around only while somebody can see it.
    fn watch(&mut self, yes: bool) {
        let looked = match self.page {
            Page::Programs | Page::Sound | Page::Calendar | Page::Settings => return,
            Page::Messages => return self.look_at_messages(yes),
            Page::Network => self.radios.ask_network(network::Wish::Watch(yes)),
            Page::Bluetooth => self.radios.ask_bluetooth(bluetooth::Wish::Watch(yes)),
        };
        if let Err(problem) = looked {
            self.trouble = Some(problem);
        }
    }

    fn page_rows(&self) -> Vec<Row> {
        match self.page {
            Page::Programs => vec![],
            Page::Network => network_rows(&self.radios.net),
            Page::Bluetooth => bluetooth_rows(&self.radios.blue),
            Page::Sound => {
                let volume = self.level(Kind::Volume).map(|(now, tone)| volume_row(now, tone == Tone::Muted));
                let outputs = output_rows(&self.sound_outputs, &self.radios.blue);
                volume.into_iter().chain(outputs).collect()
            }
            Page::Calendar => self.days(),
            Page::Settings => {
                setting_rows(self.grid, self.tinted, self.place.names().1, self.dots, self.timers_ring)
            }
            Page::Messages => {
                let list = self.notices.stage.list();
                message_rows(list, self.notices.ours, self.quiet_in_words(), self.config.clock.hours)
            }
        }
    }

    /// News for the page. The chosen row stays chosen, wherever it is now.
    pub fn refresh_page(&mut self) {
        if self.page == Page::Programs {
            return;
        }
        match (self.page, &self.radios.net.trouble, &self.radios.blue.trouble) {
            (Page::Network, Some(Trouble::NeedsPassword(name)), _) => self.ask_password(name.clone(), false),
            (Page::Network, Some(Trouble::WrongPassword(name)), _) => self.ask_password(name.clone(), true),
            (Page::Network, Some(Trouble::Failed(name, why)), _)
            | (Page::Bluetooth, _, Some((name, why))) => {
                self.trouble = Some(format!("{name}: {why}"));
            }
            _ => {}
        }
        let rows = self.page_rows();
        if rows != self.rows {
            let row_of = |rows: &[Row], n: usize| rows.get(n).map(|r| r.key.clone());
            // Without the chosen message, the next one that is still there is the chosen one, else the one
            // before. For other pages that would be a trap: Enter would join somebody else's network.
            let (before, after) = self.picker.found.split_at(self.picker.chosen.min(self.picker.found.len()));
            let near = if self.page == Page::Messages { usize::MAX } else { 1 };
            let candidates = after.iter().chain(before.iter().rev()).take(near);
            let keys: Vec<_> = candidates.filter_map(|n| row_of(&self.rows, *n)).collect();
            self.rows = rows;
            self.picker.apps = as_programs(&self.rows);
            let same = keys.iter().find_map(|key| self.rows.iter().position(|r| r.key == *key));
            // A password is no search.
            let query = if self.asking.is_some() { String::new() } else { self.picker.query.clone() };
            self.picker.replaced(&query, same);
            if self.touch.is_none() {
                self.place_highlight();
            }
        }
        self.draw();
    }

    /// Do what the chosen row says.
    pub fn act(&mut self) {
        let row = self.picker.found.get(self.picker.chosen).and_then(|n| self.rows.get(*n));
        let Some(act) = row.map(|r| r.act.clone()) else { return };
        self.trouble = None;
        let asked = match act {
            Act::Network(wish) => self.radios.ask_network(wish),
            Act::Bluetooth(wish) => self.radios.ask_bluetooth(wish),
            Act::Output(output) => {
                self.use_output(&output);
                Ok(())
            }
            Act::Quiet => {
                self.next_quiet();
                Ok(())
            }
            Act::Mute => {
                self.mute();
                Ok(())
            }
            Act::Message(id) => {
                self.open_message(id);
                Ok(())
            }
            Act::Day(day) => {
                self.go_to_day(day);
                Ok(())
            }
            Act::Set(setting) => {
                match setting {
                    Setting::View => self.set_view(!self.grid),
                    Setting::Tint => self.set_tint(!self.tinted),
                    Setting::Place => self.set_place(self.place.next()),
                    Setting::Figures => self.dots = !self.dots,
                    Setting::TimerSound => self.set_timer_sound(!self.timers_ring),
                }
                self.refresh_page();
                Ok(())
            }
            Act::Nothing => Ok(()),
        };
        self.trouble = asked.err();
    }

    // ── A password ───────────────────────────────────────────────────────────────────────────────

    /// The search field asks for the password of this network.
    fn ask_password(&mut self, name: String, again: bool) {
        // The same question again, while somebody is typing the answer.
        let asking = Some(Asking { name, again });
        if self.asking == asking {
            return;
        }
        self.asking = asking;
        self.picker.query.clear();
        self.motion.caret.hold(0.0);
    }

    /// What was typed is gone, and the field searches again.
    pub fn forget_password(&mut self) {
        if self.asking.take().is_some() {
            self.picker.query.clear();
            self.motion.caret.hold(0.0);
            // Or the next news would ask again: any wish ends the old trouble.
            self.radios.net.trouble = None;
            let _ = self.radios.ask_network(network::Wish::Watch(true));
        }
    }

    /// Enter in the field: join with what was typed.
    pub fn send_password(&mut self) {
        let password = std::mem::take(&mut self.picker.query);
        let Some(Asking { name, .. }) = self.asking.take() else { return };
        self.motion.caret.hold(0.0);
        self.radios.net.trouble = None;
        let wish = network::Wish::Join { name, lock: Lock::Password, password: Some(password) };
        self.trouble = self.radios.ask_network(wish).err();
    }

    /// What the field shows: the search, or a dot for every letter of a password.
    pub fn field_text(&self) -> String {
        match self.asking {
            Some(_) => "\u{2022}".repeat(self.picker.query.chars().count()),
            None => self.picker.query.clone(),
        }
    }

    /// What an empty field says.
    pub fn field_hint(&self) -> String {
        match (&self.asking, self.page) {
            (Some(Asking { name, again: false }), _) => format!("Password for {name}"),
            (Some(Asking { name, again: true }), _) => format!("That was wrong. Password for {name}"),
            (None, Page::Programs) => "Search".into(),
            (None, Page::Network) => "Search networks".into(),
            (None, Page::Bluetooth) => "Search devices".into(),
            (None, Page::Sound) => "Search outputs".into(),
            (None, Page::Messages) => "Search messages".into(),
            (None, Page::Calendar) => self.day_in_words(),
            (None, Page::Settings) => "Search settings".into(),
        }
    }
}

/// A swipe over the tabs or the calendar: far enough turns one page, and then nothing until the fingers rest.
#[derive(Default)]
pub struct PageSwipe {
    gone: f64,
    turned: Option<f64>,
    last: f64,
}

impl PageSwipe {
    /// Finger travel for one page, and how long the fingers have to rest before the next one.
    const FAR: f64 = 24.0;
    const REST: f64 = 0.2;

    /// 1 for the next page, -1 for the one before.
    pub fn add(&mut self, by: f64, wheel: bool, now: f64) -> Option<isize> {
        let since = if wheel { self.turned.unwrap_or(self.last) } else { self.last };
        if now - since > Self::REST {
            (self.gone, self.turned) = (0.0, None);
        }
        self.last = now;
        if self.turned.is_some() {
            return None;
        }
        self.gone += by;
        // A wheel says little and means a lot.
        let far = if wheel { 5.0 } else { Self::FAR };
        (self.gone.abs() >= far).then(|| {
            self.turned = Some(now);
            self.gone.signum() as isize
        })
    }
}

/// The network whose password is being typed.
#[derive(Clone, Debug, PartialEq)]
pub struct Asking {
    pub name: String,
    /// The one before was wrong.
    pub again: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::{Link, Spot};

    fn spot(name: &str, lock: Lock, known: bool, connected: bool) -> Spot {
        Spot { name: name.into(), strength: 50, lock, known, connected }
    }

    #[test]
    fn one_swipe_over_the_tabs_is_one_page() {
        let mut s = PageSwipe::default();
        let mut moves = |from: f64, by: f64, wheel: bool, every: f64| -> Vec<isize> {
            (0..20).filter_map(|n| s.add(by, wheel, from + n as f64 * every)).collect()
        };
        assert_eq!(moves(1.0, 8.0, false, 0.01), [1], "however far it goes");
        assert_eq!(moves(2.0, -8.0, false, 0.01), [-1]);
        assert!(moves(3.0, 1.0, false, 0.01).is_empty(), "a finger that only rests");
        assert_eq!(moves(5.0, 15.0, true, 0.25).len(), 20, "a wheel turned slowly: one each");
        assert!(moves(20.0, 15.0, true, 0.01).len() == 1, "and turned fast not all at once");
    }

    #[test]
    fn a_row_says_what_it_is_and_does_the_other_thing() {
        let net = Network {
            radio: Some(Radio::On),
            spots: vec![
                spot("Home", Lock::Password, true, true),
                spot("Cafe", Lock::Open, false, false),
                spot("Work", Lock::Other, false, false),
            ],
            joining: Some("Cafe".into()),
            ..Default::default()
        };
        let rows = network_rows(&net);
        let said: Vec<_> = rows.iter().map(|r| (r.name.as_str(), r.detail.as_str())).collect();
        assert_eq!(
            said,
            [
                ("Wi-Fi", "On"),
                ("Home", "Connected"),
                ("Cafe", "Joining"),
                ("Work", "Has to be set up elsewhere")
            ]
        );
        assert_eq!(rows[0].act, Act::Network(network::Wish::Radio(false)));
        assert_eq!(rows[1].act, Act::Network(network::Wish::Leave));
    }

    #[test]
    fn a_cable_shows_without_any_wifi() {
        let link = Some(Link { name: "Wired".into(), strength: None });
        assert_eq!(network_rows(&Network { link, ..Default::default() })[0].name, "Wired");
        assert_eq!(network_rows(&Network::default())[0].act, Act::Nothing);
    }

    #[test]
    fn a_locked_radio_does_nothing() {
        let rows = bluetooth_rows(&Bluetooth { radio: Some(Radio::Locked), ..Default::default() });
        assert_eq!((rows[0].act.clone(), rows[0].bright), (Act::Nothing, false));
    }

    #[test]
    fn a_question_leaves_only_yes_and_no() {
        let blue =
            Bluetooth { radio: Some(Radio::On), question: Some("004711".into()), ..Default::default() };
        let rows = bluetooth_rows(&blue);
        let acts: Vec<_> = rows.iter().map(|r| r.act.clone()).collect();
        assert_eq!(acts, [true, false].map(|yes| Act::Bluetooth(bluetooth::Wish::Answer(yes))));
        assert_eq!(rows[0].detail, "004711");
    }
}
