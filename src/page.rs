//! Pages of the panel: the programs, the networks around, Bluetooth, and the notifications.
//!
//! A page is only other content for the same list (`picker.rs`). So keys, pointer, two fingers, a finger on
//! the screen and typing to find something work the same everywhere. What a row does is its `Act`.

use crate::app::App;
use crate::apps::App as Program;
use crate::bluetooth::{self, Bluetooth};
use crate::clock;
use crate::network::{self, Lock, Network, Radio, Trouble};
use crate::notice::Notice;
use crate::outputs::{self, Look, Output};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Page {
    #[default]
    Programs,
    Network,
    Bluetooth,
    /// Where the sound comes out.
    Sound,
    Messages,
}

/// The symbol before a row.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Sign {
    /// How strong it is, 0 to 100.
    Wifi(u8),
    Cable,
    Bluetooth,
    Output(Look),
    /// Do not disturb: on or off.
    Bell(bool),
    /// The picture that came with this notification, else the icon of this name, else the program's letter.
    Message(u32, String, String),
    #[default]
    Nothing,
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
    /// To the program that sent this notification.
    Message(u32),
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
    key: String,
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

impl App {
    /// Pages are always a list.
    pub fn is_grid(&self) -> bool {
        self.grid && self.page == Page::Programs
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
        self.watch(true);
        self.picker.query.clear();
        self.rows = self.page_rows();
        self.picker.apps = match page {
            Page::Programs => vec![],
            _ => as_programs(&self.rows),
        };
        if page == Page::Programs {
            self.picker.fill(self.everything(), &self.config.apps.hidden);
        }
        self.picker.search();
        self.picker.rearrange(self.layout.places(self.is_grid()));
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
        self.forget_pictures();
        self.picker.rearrange(self.layout.places(self.is_grid()));
    }

    /// Let the radios look around only while somebody can see it.
    fn watch(&mut self, yes: bool) {
        let looked = match self.page {
            Page::Programs | Page::Sound => return,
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
            Page::Sound => output_rows(&self.sound_outputs, &self.radios.blue),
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
            Act::Message(id) => {
                self.open_message(id);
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
        }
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
