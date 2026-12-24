//! The settings file.
//!
//! Every setting lives in one of the structs below, with its default in `Default`, and is described for
//! people in `config/default.toml`. A test makes sure that file and the defaults never differ.
//!
//! To add a setting: add the field, its default, a line in `config/default.toml`, and a check in
//! `Config::problems` if some values make no sense.

use crate::page::Page;
use serde::Deserialize;
use std::{env, fs, path::PathBuf};

use crate::message::Kind;
use crate::spring::Feel;

/// The setting for the screen in use, whichever that is.
pub const USED: &str = "used";

/// The documented defaults, printed by `island config`.
pub const DEFAULT_FILE: &str = include_str!("../config/default.toml");

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub clock: Clock,
    pub panel: Panel,
    pub apps: Apps,
    pub colours: Colours,
    pub motion: Motion,
    pub messages: Messages,
    pub music: Music,
    pub notifications: Notifications,
    pub watched: Watched,
    pub session: Session,
    pub timer: Timer,
    pub behaviour: Behaviour,
    pub font: Font,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    Clean,
    Dots,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum View {
    Last,
    List,
    Icons,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tint {
    Last,
    None,
    Wallpaper,
}

/// How the island shows something for a moment.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shown {
    /// The clock becomes a bar.
    Stretch,
    /// The clock stays, and the bar comes out below it.
    Card,
}

/// Where the closed island is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    /// What was chosen last. Only in the settings.
    Last,
    /// On the window in use.
    #[default]
    Follow,
    /// At the top; it only visits a window that has just opened.
    Visit,
    /// Always at the top.
    Top,
}

impl Place {
    /// Its name in settings and functions, and what the panel calls it.
    pub fn names(self) -> (&'static str, &'static str) {
        match self {
            Place::Last => ("last", ""),
            Place::Follow => ("follow", "Follows windows"),
            Place::Visit => ("visit", "Visits new windows"),
            Place::Top => ("top", "Stays at the top"),
        }
    }
    /// The next one, for a click.
    pub fn next(self) -> Place {
        match self {
            Place::Follow => Place::Visit,
            Place::Visit => Place::Top,
            Place::Top | Place::Last => Place::Follow,
        }
    }
    pub fn named(name: &str) -> Option<Place> {
        [Place::Follow, Place::Visit, Place::Top].into_iter().find(|p| p.names().0 == name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Wallpaper,
    Fixed,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Primary,
    Secondary,
    Tertiary,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Clock {
    pub style: Style,
    pub hours: u32,
    pub width: f64,
    pub height: f64,
    pub top: f64,
    pub week: Week,
}

/// The day a week begins with.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Week {
    Monday,
    Sunday,
}

impl Week {
    /// As a number; Sunday is 0.
    pub fn begins(self) -> i64 {
        (self == Week::Monday).into()
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Panel {
    pub width: f64,
    pub height: f64,
    pub corner: f64,
    pub pages: bool,
    pub tabs: Vec<Page>,
    /// How full the battery is, top right.
    pub battery: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Apps {
    pub view: View,
    pub names: bool,
    pub icons_in_list: bool,
    pub columns: usize,
    pub icon_theme: String,
    pub terminal: String,
    pub hidden: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Colours {
    pub source: Source,
    pub palette: String,
    pub accent_from: Role,
    pub accent: String,
    pub background: String,
    pub background_tint: f64,
    pub grey_tint: f64,
    pub icon_tint: Tint,
    pub icon_tint_strength: f64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Motion {
    pub speed: f64,
    pub reduce: bool,
    pub open: Feel,
    pub close: Feel,
    pub highlight: Feel,
    pub level: Feel,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Messages {
    pub volume: bool,
    pub brightness: bool,
    pub battery: bool,
    pub low: Vec<u8>,
    pub low_seconds: f64,
    pub style: Shown,
    pub seconds: f64,
    pub step: f64,
    pub scroll: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Behaviour {
    pub place: Place,
    /// A screen's name, or `USED`.
    pub screen: String,
    pub visit_time: f64,
    pub pour: bool,
    pub fingers: u32,
    pub swipe_distance: f64,
    pub close_after: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Font {
    pub file: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Music {
    pub closed: bool,
    pub bars: bool,
    pub panel: bool,
    pub everywhere: bool,
    pub paused_seconds: f64,
    pub download_covers: bool,
    pub swipe: bool,
    pub ignore: Vec<String>,
}

/// Messages from other programs.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Notifications {
    pub enabled: bool,
    pub seconds: f64,
    pub pause: f64,
    pub dot: bool,
    pub muted: Vec<String>,
}

/// Lock, sleep, restart and so on, among the programs.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Session {
    pub actions: bool,
    pub lock_before_sleep: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Timer {
    pub line: bool,
    pub sound: TimerSound,
}

/// `true`, `false`, "last", or a WAV file.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum TimerSound {
    Rings(bool),
    Named(String),
}

impl TimerSound {
    /// Whether it rings. None: as it was last chosen in the panel.
    pub fn rings(&self) -> Option<bool> {
        match self {
            TimerSound::Rings(yes) => Some(*yes),
            TimerSound::Named(name) => (name != "last").then_some(true),
        }
    }

    /// The sound of your own. "~/" is your home.
    pub fn file(&self) -> Option<PathBuf> {
        let TimerSound::Named(name) = self else { return None };
        match name.strip_prefix("~/") {
            Some(rest) => Some(PathBuf::from(env::var("HOME").unwrap_or_default()).join(rest)),
            None => (name != "last").then(|| name.into()),
        }
    }
}

impl Default for Timer {
    fn default() -> Self {
        Timer { line: true, sound: TimerSound::Named("last".into()) }
    }
}

impl Default for Session {
    fn default() -> Self {
        Session { actions: true, lock_before_sleep: true }
    }
}

/// The marks while something listens or watches.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Watched {
    pub microphone: bool,
    pub camera: bool,
    pub screen: bool,
    pub ignore: Vec<String>,
}

impl Default for Watched {
    fn default() -> Self {
        Watched { microphone: true, camera: true, screen: true, ignore: vec![] }
    }
}

impl Default for Notifications {
    fn default() -> Self {
        Notifications { enabled: true, seconds: 5.0, pause: 1.0, dot: true, muted: vec![] }
    }
}

impl Default for Music {
    fn default() -> Self {
        Music {
            closed: true,
            bars: true,
            panel: true,
            everywhere: true,
            paused_seconds: 5.0,
            download_covers: true,
            swipe: true,
            ignore: vec![],
        }
    }
}

impl Default for Clock {
    fn default() -> Self {
        Clock { style: Style::Clean, hours: 24, width: 84.0, height: 32.0, top: 6.0, week: Week::Monday }
    }
}

impl Default for Panel {
    fn default() -> Self {
        Panel {
            width: 520.0,
            height: 448.0,
            corner: 28.0,
            pages: true,
            tabs: Page::ALL.to_vec(),
            battery: true,
        }
    }
}

impl Default for Apps {
    fn default() -> Self {
        Apps {
            view: View::Last,
            names: true,
            icons_in_list: true,
            columns: 5,
            icon_theme: "Papirus-Dark".into(),
            terminal: String::new(),
            hidden: vec![],
        }
    }
}

impl Default for Colours {
    fn default() -> Self {
        Colours {
            source: Source::Wallpaper,
            palette: String::new(),
            accent_from: Role::Primary,
            accent: "#d2792c".into(),
            background: "#000000".into(),
            background_tint: 0.0,
            grey_tint: 0.25,
            icon_tint: Tint::Last,
            icon_tint_strength: 1.0,
        }
    }
}

impl Default for Motion {
    fn default() -> Self {
        Motion {
            speed: 1.0,
            reduce: false,
            open: (0.62, 420.0),
            close: (1.0, 800.0),
            highlight: (0.5, 2400.0),
            level: (1.0, 1000.0),
        }
    }
}

impl Default for Messages {
    fn default() -> Self {
        Messages {
            volume: true,
            brightness: true,
            battery: true,
            low: vec![20, 5],
            low_seconds: 6.0,
            style: Shown::Stretch,
            seconds: 1.6,
            step: 5.0,
            scroll: true,
        }
    }
}

impl Messages {
    pub fn shows(&self, kind: Kind) -> bool {
        match kind {
            Kind::Volume => self.volume,
            Kind::Brightness => self.brightness,
            Kind::Battery => self.battery,
        }
    }
}

impl Default for Behaviour {
    fn default() -> Self {
        Behaviour {
            place: Place::Last,
            screen: USED.into(),
            visit_time: 1.5,
            pour: true,
            fingers: 4,
            swipe_distance: 300.0,
            close_after: 0.25,
        }
    }
}

impl Apps {
    /// What to put before a program that needs a terminal: the setting, or `$TERMINAL`, which is
    /// where a system says which one it uses. Nearly every terminal takes `-e`.
    pub fn in_terminal(&self, system: Option<String>) -> String {
        if !self.terminal.is_empty() {
            return self.terminal.clone();
        }
        format!("{} -e", system.filter(|name| !name.is_empty()).unwrap_or("xterm".into()))
    }
}

impl Motion {
    /// A spring from the settings with `speed` and `reduce` applied. Stiffness goes with speed squared.
    pub fn feel(&self, (damping, stiffness): Feel) -> Feel {
        (if self.reduce { 1.0 } else { damping }, stiffness * self.speed * self.speed)
    }
}

impl Config {
    /// Read settings from text. The error is one sentence for people.
    pub fn parse(text: &str) -> Result<Config, String> {
        let config: Config = toml::from_str(text).map_err(|e| {
            let line = e.span().map_or(0, |s| text[..s.start.min(text.len())].matches('\n').count() + 1);
            let what = e.message().lines().next().unwrap_or("not valid");
            if line > 0 { format!("settings, line {line}: {what}") } else { format!("settings: {what}") }
        })?;
        match config.problem() {
            Some(p) => Err(format!("settings: {p}")),
            None => Ok(config),
        }
    }

    /// The first value that makes no sense.
    fn problem(&self) -> Option<String> {
        let ranges = [
            ("clock.width", self.clock.width, 60.0, 400.0),
            ("clock.height", self.clock.height, 20.0, 100.0),
            ("clock.top", self.clock.top, 0.0, 400.0),
            ("panel.width", self.panel.width, 320.0, 1400.0),
            ("panel.height", self.panel.height, 288.0, 1000.0),
            ("panel.corner", self.panel.corner, 0.0, 100.0),
            ("apps.columns", self.apps.columns as f64, 1.0, 16.0),
            ("colours.background_tint", self.colours.background_tint, 0.0, 1.0),
            ("colours.grey_tint", self.colours.grey_tint, 0.0, 1.0),
            ("colours.icon_tint_strength", self.colours.icon_tint_strength, 0.0, 1.0),
            ("motion.speed", self.motion.speed, 0.25, 4.0),
            ("messages.seconds", self.messages.seconds, 0.3, 30.0),
            ("messages.low_seconds", self.messages.low_seconds, 0.3, 60.0),
            ("messages.step", self.messages.step, 1.0, 50.0),
            ("notifications.seconds", self.notifications.seconds, 1.0, 60.0),
            ("notifications.pause", self.notifications.pause, 0.0, 8.0),
            ("music.paused_seconds", self.music.paused_seconds, 0.0, 3600.0),
            ("behaviour.visit_time", self.behaviour.visit_time, 0.2, 60.0),
            ("behaviour.swipe_distance", self.behaviour.swipe_distance, 50.0, 2000.0),
            ("behaviour.close_after", self.behaviour.close_after, 0.0, 60.0),
        ];
        for (name, value, low, high) in ranges {
            if !(low..=high).contains(&value) {
                return Some(format!("{name} must be from {low} to {high}"));
            }
        }
        for (name, (damping, stiffness)) in [
            ("open", self.motion.open),
            ("close", self.motion.close),
            ("highlight", self.motion.highlight),
            ("level", self.motion.level),
        ] {
            if !(0.2..=1.0).contains(&damping) || !(20.0..=10_000.0).contains(&stiffness) {
                return Some(format!("motion.{name} needs damping 0.2 to 1 and stiffness 20 to 10000"));
            }
        }
        for (name, value) in [("accent", &self.colours.accent), ("background", &self.colours.background)] {
            if crate::theme::hex(value).is_none() {
                return Some(format!("colours.{name} must look like \"#d2792c\""));
            }
        }
        if self.messages.low.iter().any(|level| !(1..=99).contains(level)) {
            return Some("messages.low must be numbers from 1 to 99".into());
        }
        if ![12, 24].contains(&self.clock.hours) {
            return Some("clock.hours must be 12 or 24".into());
        }
        None
    }

    /// Read the settings file. No file means the defaults.
    pub fn load() -> Result<Config, String> {
        match fs::read_to_string(file()) {
            Ok(text) => Config::parse(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(format!("settings: {e}")),
        }
    }
}

/// `$ISLAND_CONFIG`, or `~/.config/island/config.toml`.
pub fn file() -> PathBuf {
    env::var("ISLAND_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|_| folder("XDG_CONFIG_HOME", ".config").join("config.toml"))
}

/// The island's own folder below one of the standard places.
fn folder(variable: &str, below_home: &str) -> PathBuf {
    let base = env::var(variable).map(PathBuf::from);
    base.unwrap_or_else(|_| PathBuf::from(env::var("HOME").unwrap_or_default()).join(below_home))
        .join("island")
}

/// What was last chosen in the panel itself. Used where a setting says "last".
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Remembered {
    pub icons: bool,
    pub tint: bool,
    pub place: Place,
    /// Do not disturb, until it is switched off.
    pub quiet: bool,
    /// Timers end without a sound.
    pub silent_timers: bool,
}

impl Remembered {
    fn file() -> PathBuf {
        folder("XDG_STATE_HOME", ".local/state").join("last.toml")
    }
    pub fn load() -> Self {
        fs::read_to_string(Self::file()).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default()
    }
    fn text(self) -> String {
        let Remembered { icons, tint, place, quiet, silent_timers } = self;
        let place = place.names().0;
        format!(
            "icons = {icons}\ntint = {tint}\nplace = \"{place}\"\nquiet = {quiet}\nsilent_timers = {silent_timers}\n"
        )
    }
    pub fn save(self) {
        let file = Self::file();
        let _ = file.parent().map(fs::create_dir_all);
        if let Err(e) = fs::write(&file, self.text()) {
            eprintln!("island: cannot remember the choice in {}: {e}", file.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_documented_file_is_the_default() {
        assert_eq!(Config::parse(DEFAULT_FILE), Ok(Config::default()));
        assert_eq!(Config::parse(""), Ok(Config::default()));
    }

    #[test]
    fn one_line_is_enough() {
        let c = Config::parse("[clock]\nhours = 12").unwrap();
        assert_eq!((c.clock.hours, c.clock.width), (12, 84.0));
    }

    #[test]
    fn mistakes_are_explained() {
        let error = |t: &str| Config::parse(t).unwrap_err();
        assert!(error("[clock]\nwidht = 9").contains("line 2"), "{}", error("[clock]\nwidht = 9"));
        assert!(error("[clock]\nwidht = 9").contains("widht"));
        assert!(error("[motion]\nspeed = 0").contains("motion.speed"));
        assert!(error("[motion]\nspeed = nan").contains("motion.speed"));
        assert!(error("[motion]\nopen = [0, 1]").contains("motion.open"));
        assert!(error("[colours]\naccent = \"red\"").contains("colours.accent"));
        assert!(error("[messages]\nlow = [0]").contains("messages.low"));
        assert!(error("[apps]\nview = \"tree\"").contains("line 2"));
        assert!(error("[[[").starts_with("settings"));
    }

    #[test]
    fn choices_are_remembered() {
        for place in [Place::Follow, Place::Visit, Place::Top] {
            let chosen = Remembered { icons: true, tint: false, place, quiet: true, silent_timers: true };
            assert_eq!(toml::from_str(&chosen.text()), Ok(chosen));
            assert_eq!(Place::named(place.names().0), Some(place));
        }
        // written before there was a place to choose
        assert_eq!(toml::from_str::<Remembered>("icons = true").unwrap().place, Place::Follow);
        assert_eq!(Place::Follow.next().next().next(), Place::Follow);
    }

    #[test]
    fn the_terminal_is_the_systems_unless_set() {
        let mut apps = Apps::default();
        assert_eq!(apps.in_terminal(Some("kitty".into())), "kitty -e");
        assert_eq!(
            (apps.in_terminal(None), apps.in_terminal(Some("".into()))),
            ("xterm -e".into(), "xterm -e".into())
        );
        apps.terminal = "foot".into();
        assert_eq!(apps.in_terminal(Some("kitty".into())), "foot");
    }

    #[test]
    fn less_motion_never_bounces() {
        let m = Motion { reduce: true, speed: 2.0, ..Default::default() };
        assert_eq!(m.feel((0.5, 100.0)), (1.0, 400.0));
    }
}
