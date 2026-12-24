//! The island itself: its state, and everything it can do.
//!
//! Events come in from `wayland.rs` (screen, pointer, keyboard), `fingers.rs` (touchpad), `umbriel.rs`
//! (windows) and `control.rs` (named functions). They change the state here; `draw` shows it.

use std::time::Instant;

use wayland_client::QueueHandle;

use crate::battery::{Battery, Power};
use crate::brightness::Brightness;
use crate::calendar::Calendar;
use crate::card;
use crate::chime::Ringing;
use crate::clock;
use crate::config::{self, Config, Place, Remembered};
use crate::icons::Icons;
use crate::layout::{Layout, MUSIC};
use crate::message::{Kind, Messages};
use crate::motion::{Feels, Motion, music_room};
use crate::music::Music;
use crate::notices::Notices;
use crate::outputs::Output;
use crate::page::{Asking, Page, PageSwipe, Row};
use crate::paint::mix;
use crate::picker::{Picker, steps};
use crate::pull::{Pull, Verdict};
use crate::radios::Radios;
use crate::screens::{Leaving, Monitor};
use crate::seat::{fall, panel_left, seat};
use crate::session::Session;
use crate::sheet::{Sheet, Tools};
use crate::sound::{Loudness, Sound};
use crate::spring::rubber;
use crate::text::{Figures, Words};
use crate::theme::Theme;
use crate::timer::Timers;
use crate::touch::Touch;
use crate::umbriel::{self, News, Screen, Umbriel};
use crate::view::{self, Shape, Song, View};
use crate::watched::{self, Use, Watched};
use crate::wayland::Input;
use crate::{apps, font};

/// Numbers of the two pieces of screen, to tell their events apart.
pub const MAIN: u32 = 0;
pub const FALL: u32 = 1;
/// How long a window falls. The pour effect in umbriel/pour waits exactly this long.
const FALL_SECONDS: f64 = 0.16;
/// Two fingers on the panel that pause this long have let go.
const SCROLL_END: f64 = 0.06;

/// A drop on its way between the island and a window.
struct Drop {
    from: (f64, f64),
    to: (f64, f64),
    start: f64,
    /// Back to the island.
    home: bool,
}

/// Sitting on a window that has just opened.
struct Visit {
    window: String,
    until: f64,
}

/// Two fingers pushing the panel shut, and when they count as lifted.
struct Push {
    pull: Pull,
    until: f64,
}

/// For `island msg state`.
#[derive(Default)]
pub struct Frames {
    /// Every picture and part of one that was drawn.
    pub drawn: u32,
    /// Those that were part of a movement.
    pub shown: u32,
    pub late: u32,
    /// The screen's time of the last one while something moves.
    pub last: Option<u32>,
    /// The minute on the last one, see `clock::minute`.
    pub minute: i64,
}

pub struct App {
    // Settings and what follows from them.
    pub config: Config,
    pub remembered: Remembered,
    pub layout: Layout,
    pub feels: Feels,
    pub theme: Theme,

    // What there is to see.
    pub motion: Motion,
    pub picker: Picker,
    pub icons: Icons,
    pub words: Option<Words>,
    figures: Option<Figures>,
    /// Icons instead of a list, and tinted ones.
    pub grid: bool,
    pub tinted: bool,
    pub dots: bool,
    /// What went wrong, shown in the footer.
    pub trouble: Option<String>,

    // Volume, brightness and battery, and showing them. `levels.rs` has what they do.
    pub messages: Messages,
    pub sound: Option<Sound>,
    /// Where the sound can come out.
    pub sound_outputs: Vec<Output>,
    /// Tells who uses the microphone, a camera, or sees the screen.
    pub watched: Option<Watched>,
    /// Those it shows: first one for each kind, in the order of the marks.
    pub users: Vec<Use>,
    pub marks: Vec<watched::Kind>,
    pub loudness: Option<Loudness>,
    /// Until then the volume of a new output may change by itself.
    pub sound_settles: f64,
    pub brightness: Option<Brightness>,
    pub light: Option<f64>,
    pub battery: Option<Battery>,
    pub power: Option<Power>,
    /// The lowest battery level that was already told.
    pub warned: Option<u8>,
    /// The bar the pointer holds.
    pub dragged: Option<Kind>,
    /// That bar is on a row of the page Sound.
    pub dragged_on_row: bool,

    /// What plays, and showing it. `music.rs` has what it does.
    pub music: Music,
    pub radios: Radios,
    pub session: Session,
    pub timers: Timers,
    /// Timers end with a sound.
    pub timers_ring: bool,
    pub ringing: Option<Ringing>,
    /// What was last seen of a timer: how far it was, and whether it was held.
    pub timer_drawn: Option<(u64, bool)>,
    /// What other programs have to say. `notices.rs` has what it does.
    pub notices: Notices,
    /// What the panel shows, and its rows if those are not programs.
    pub page: Page,
    pub rows: Vec<Row>,
    /// The field asks for a password instead of searching.
    pub asking: Option<Asking>,

    // Where it is.
    pub place: Place,
    visit: Option<Visit>,
    pub hidden: bool,
    placed: bool,
    /// Its piece of screen is gone and there is no other yet, see `screens.rs`.
    pub lost: bool,
    /// On its way to another screen.
    pub leaving: Option<Leaving>,
    /// Its outline in the last picture.
    pub shape: Shape,
    pub umbriel: Umbriel,
    /// The screen it is on, and that screen's name.
    pub screen: Screen,
    pub here: String,
    pub monitors: Vec<Monitor>,

    // The pieces of screen it is drawn on.
    pub tools: Tools,
    pub qh: QueueHandle<App>,
    pub main: Sheet,
    margins: (i32, i32),
    pub falling: Option<Sheet>,
    drops: Vec<Drop>,

    // Keyboard, pointer and fingers.
    pub input: Input,
    /// The finger on the touchscreen.
    pub touch: Option<Touch>,
    swipe: Option<Pull>,
    push: Option<Push>,
    pub scrolled: f64,
    pub tab_swipe: PageSwipe,
    pub calendar: Calendar,
    pub month_swipe: PageSwipe,

    pub frames: Frames,
    started: Instant,
    pub quit: bool,
}

impl App {
    pub fn new(
        config: Config,
        trouble: Option<String>,
        tools: Tools,
        main: Sheet,
        qh: QueueHandle<App>,
    ) -> App {
        let layout = Layout::new(&config);
        let theme = Theme::load(&config.colours);
        let remembered = Remembered::load();
        let mut words = font::load(&config.font.file);
        let mut app = App {
            feels: Feels::new(&config.motion),
            motion: Motion::new(&config, &layout),
            picker: Picker::new(layout.places(false)),
            icons: Icons::new(&config.apps.icon_theme, theme.accent, config.colours.icon_tint_strength),
            figures: words.as_mut().map(|w| w.figures()),
            words,
            grid: false,
            tinted: false,
            dots: false,
            trouble,
            messages: Messages::default(),
            sound: Sound::start().inspect_err(|e| eprintln!("island: no volume: {e}")).ok(),
            loudness: None,
            sound_settles: 0.0,
            sound_outputs: vec![],
            watched: Watched::start().inspect_err(|e| eprintln!("island: cannot see who watches: {e}")).ok(),
            users: vec![],
            marks: vec![],
            light: None,
            brightness: Brightness::start(),
            battery: Battery::start(),
            power: None,
            warned: None,
            dragged: None,
            dragged_on_row: false,
            music: Music::default(),
            radios: Radios::default(),
            timers: Timers::new(),
            timers_ring: true,
            ringing: None,
            timer_drawn: None,
            session: Session::new().expect("two ends of a line can be made"),
            notices: Notices::new(),
            page: Page::Programs,
            rows: vec![],
            asking: None,
            place: Place::Follow,
            visit: None,
            hidden: false,
            placed: false,
            lost: false,
            leaving: None,
            shape: Shape { x: 0.0, y: 0.0, width: 0.0, height: 0.0 },
            umbriel: Umbriel::default(),
            screen: Screen::unknown(),
            here: String::new(),
            monitors: vec![],
            tools,
            qh,
            main,
            margins: (i32::MIN, 0),
            falling: None,
            drops: vec![],
            input: Input::default(),
            touch: None,
            swipe: None,
            push: None,
            scrolled: 0.0,
            tab_swipe: PageSwipe::default(),
            calendar: Calendar::default(),
            month_swipe: PageSwipe::default(),
            frames: Frames::default(),
            started: Instant::now(),
            quit: false,
            config,
            remembered,
            layout,
            theme,
        };
        app.light = app.brightness.as_ref().and_then(|b| b.read());
        app.apply_choices();
        app.set_up_music();
        app.set_up_notices();
        app
    }

    /// List or icons, tinted or not, clean or dots: from the settings, or what was used last.
    fn apply_choices(&mut self) {
        self.grid = match self.config.apps.view {
            config::View::Last => self.remembered.icons,
            view => view == config::View::Icons,
        };
        self.tinted = match self.config.colours.icon_tint {
            config::Tint::Last => self.remembered.tint,
            tint => tint == config::Tint::Wallpaper,
        };
        self.place = match self.config.behaviour.place {
            Place::Last => self.remembered.place,
            place => place,
        };
        self.dots = self.config.clock.style == config::Style::Dots;
        self.timers_ring = self.config.timer.sound.rings().unwrap_or(!self.remembered.silent_timers);
        if self.page == Page::Calendar {
            self.fill_days(); // the week may begin on another day now
        }
        self.picker.rearrange(self.places());
        self.place_highlight();
    }

    /// Seconds since the island started.
    pub fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    pub fn is_open(&self) -> bool {
        self.motion.open.target > 0.5
    }

    // ── Settings and colours ─────────────────────────────────────────────────────────────────────

    /// The settings file changed. With a mistake in it, the last good settings stay.
    pub fn reload_config(&mut self) {
        let config = match Config::load() {
            Ok(config) => config,
            Err(problem) => {
                eprintln!("island: {problem}");
                self.trouble = Some(problem);
                return self.draw();
            }
        };
        self.trouble = None;
        if config == self.config {
            return self.draw();
        }
        let old = std::mem::replace(&mut self.config, config);
        self.layout = Layout::new(&self.config);
        self.arrange_player();
        self.feels = Feels::new(&self.config.motion);
        self.place_tab(true);
        self.main.resize(self.layout.sheet.0, self.layout.sheet.1);
        self.margins = (i32::MIN, 0);
        if self.messages.shown().is_some_and(|kind| !self.config.messages.shows(kind)) {
            self.messages.keep(0.0);
            self.messages.expires(f64::MAX);
            self.end_message();
        }
        self.see_who_watches();
        if old.font != self.config.font {
            self.words = font::load(&self.config.font.file);
            self.figures = self.words.as_mut().map(|w| w.figures());
        }
        if old.apps.icon_theme != self.config.apps.icon_theme {
            self.icons = Icons::new(&self.config.apps.icon_theme, self.theme.accent, 1.0);
        }
        if old.behaviour.pour != self.config.behaviour.pour {
            umbriel::pour(self.config.behaviour.pour);
        }
        let now = self.now();
        self.motion.width.go(self.layout.clock.0, self.feels.close, now);
        self.apply_choices();
        if old.music != self.config.music {
            self.set_up_music();
        }
        self.set_up_notices();
        self.notices.stale = true;
        self.reload_theme();
        self.move_to_seat();
        self.fetch_icons();
        self.draw();
    }

    /// The wallpaper or the colour settings changed.
    pub fn reload_theme(&mut self) {
        self.theme = Theme::load(&self.config.colours);
        self.icons.retint(self.theme.accent, self.config.colours.icon_tint_strength);
        self.draw();
    }

    // ── Opening and closing ──────────────────────────────────────────────────────────────────────

    /// Open or close. `speed` is what the fingers gave it, in openings per second.
    pub fn show(&mut self, open: bool, speed: Option<f64>) {
        if open && self.lost {
            return;
        }
        if open {
            self.stay();
        }
        let now = self.now();
        self.forget_press();
        if let Some(speed) = speed {
            self.motion.open.speed = speed;
        }
        if open && !self.is_open() {
            self.look_at_session();
            self.prepare();
            // A window low on the screen: the panel goes up until it fits.
            let lowest = (self.screen.height - self.layout.panel.1 - 8.0).max(8.0);
            if self.motion.y.target > lowest {
                self.motion.y.go(lowest, self.feels.open, now);
            }
        }
        let (target, feel) = if open { (1.0, self.feels.open) } else { (0.0, self.feels.close) };
        self.motion.open.go(target, feel, now);
        self.input.take_keyboard(open, &self.main);
        if open {
            self.fetch_icons();
        } else {
            self.leave_page();
            self.picker.empty();
            self.move_to_seat();
        }
    }

    /// Fill the panel before it shows.
    fn prepare(&mut self) {
        self.arrange_player();
        self.picker.rearrange(self.places());
        self.place_tab(true);
        if self.picker.apps.is_empty() {
            self.picker.fill(self.everything(), &self.config.apps.hidden);
        }
        self.picker.query.clear();
        self.offer_timers();
        self.picker.search();
        self.motion.caret.hold(0.0);
        self.place_highlight();
    }

    /// Have the icons drawn that the panel needs.
    pub fn fetch_icons(&mut self) {
        let programs = self.page == Page::Programs;
        if self.is_open() && programs && (self.grid || self.config.apps.icons_in_list) {
            let size = view::icon_size(self.grid, self.config.apps.names);
            let programs = self.picker.apps.iter().filter(|a| a.action.is_none() && a.timer.is_none());
            self.icons.want(programs.map(|a| a.icon.as_str()), size, self.main.scale);
        }
        self.fetch_card_icon();
        self.fetch_row_icons();
    }

    pub fn icons_are_coming(&self) -> bool {
        self.icons.are_coming()
    }

    /// Take in icons that are ready.
    pub fn collect_icons(&mut self) {
        if self.icons.arrived() {
            self.fetch_icons(); // the size may have changed meanwhile
            self.draw();
        }
    }

    /// Take in fonts that were found for letters ours lacks.
    pub fn collect_fonts(&mut self) {
        if self.words.as_mut().is_some_and(|w| w.arrived()) {
            self.notices.stale = true; // its texts were cut without those letters
            self.draw();
        }
    }

    // ── Choosing a program ───────────────────────────────────────────────────────────────────────

    /// Put the highlight at the chosen program at once, without a hop.
    pub fn place_highlight(&mut self) {
        let (column, row) = self.picker.position();
        self.motion.column.hold(column);
        self.motion.row.hold(row);
        self.motion.scroll.hold(self.picker.first_row() as f64);
        self.scrolled = 0.0;
    }

    /// Move the choice. At the end the highlight knocks, so a key never seems dead.
    pub fn choose(&mut self, by: isize) {
        if self.page == Page::Calendar {
            return self.move_day(by);
        }
        let now = self.now();
        let moved = self.picker.choose(by);
        self.motion.scroll.hold(self.picker.first_row() as f64);
        if moved {
            self.forget_press();
            self.motion.highlight(self.picker.position(), self.feels.highlight, now);
        } else if !self.picker.found.is_empty() {
            self.motion.knock(by.signum() as f64, self.feels.highlight, now);
        }
    }

    /// Search for this text. The typing line hops along and the results come up from below.
    pub fn search(&mut self, query: String) {
        if self.page == Page::Calendar {
            self.turn_to(Page::Programs); // there is nothing to search among days
        }
        let now = self.now();
        self.forget_press();
        let before = std::mem::take(&mut self.picker.found);
        self.picker.query = query;
        if self.asking.is_some() {
            self.picker.found = before.clone();
        } else {
            self.offer_timers();
            self.picker.search();
            self.choose_newest();
            self.place_highlight();
        }
        self.trouble = None;
        if self.picker.found != before {
            self.motion.rise.hold(8.0);
            self.motion.rise.go(0.0, self.feels.highlight, now);
        }
        self.motion.pop.kick(50.0, self.feels.highlight, now);
        let (scale, text) = (self.main.scale, self.field_text());
        let width = self.words.as_mut().map_or(0.0, |w| w.width(&text, 16.0, scale));
        let end = if self.picker.query.is_empty() { 0.0 } else { width + 1.0 };
        self.motion.caret.hop(end, 5.0, self.feels.highlight, now);
    }

    /// Remove the last letter or word.
    pub fn erase(&mut self, word: bool) {
        self.picker.erase(word);
        let query = self.picker.query.clone();
        self.search(query);
    }

    /// Escape: one step back. A password, the search, the page, the panel.
    pub fn back(&mut self) {
        if self.asking.is_some() {
            self.forget_password();
        } else if !self.picker.query.is_empty() {
            self.search(String::new());
        } else if self.page != Page::Programs {
            self.turn_to(Page::Programs);
        } else {
            self.show(false, None);
        }
    }

    /// Enter: send the password, or do what the chosen row does.
    pub fn enter(&mut self) {
        if self.asking.is_some() { self.send_password() } else { self.launch() }
    }

    /// Start the chosen program, or do what the row of a page says.
    pub fn launch(&mut self) {
        if self.page != Page::Programs {
            return self.act();
        }
        let Some(app) = self.picker.chosen_app() else { return };
        if let Some(action) = app.action {
            return self.press_action(action);
        }
        if let Some(wish) = app.timer.clone() {
            return self.press_timer(wish);
        }
        match self.start(app) {
            Ok(()) => self.show(false, None),
            Err(e) => self.trouble = Some(format!("Umbriel would not open it: {e}")),
        }
    }

    /// Start a program, in a terminal if it needs one.
    pub fn start(&self, app: &apps::App) -> Result<(), String> {
        umbriel::spawn(&match app.terminal {
            true => format!("{} {}", self.config.apps.in_terminal(std::env::var("TERMINAL").ok()), app.exec),
            false => app.exec.clone(),
        })
    }

    /// Show icons or a list, and remember it. The chosen program stays chosen.
    pub fn set_view(&mut self, icons: bool) {
        (self.grid, self.remembered.icons) = (icons, icons);
        self.remembered.save();
        self.picker.rearrange(self.places());
        self.place_highlight();
        self.fetch_icons();
    }

    /// Tint the icons with the wallpaper's accent or not, and remember it.
    pub fn set_tint(&mut self, on: bool) {
        (self.tinted, self.remembered.tint) = (on, on);
        self.remembered.save();
    }

    /// Where the closed island stays, and remember it. An open panel moves there when it closes:
    /// it must not run away from the pointer that chose.
    pub fn set_place(&mut self, place: Place) {
        (self.place, self.remembered.place) = (place, place);
        self.remembered.save();
        self.visit = None;
        self.move_to_seat();
    }

    // ── Pointer ──────────────────────────────────────────────────────────────────────────────────

    /// The pointer's place on the open panel.
    pub fn pointer(&self) -> (f64, f64) {
        let (x, y) = self.input.pointer;
        let left = panel_left(self.motion.x.value, self.layout.panel.0, self.screen.width);
        (x + self.margins.0 as f64 - left, y + self.margins.1 as f64 - self.motion.y.value)
    }

    /// From a place on our own piece of screen to one on the whole screen.
    pub fn on_screen(&self, (x, y): (f64, f64)) -> (f64, f64) {
        (x + self.margins.0 as f64, y + self.margins.1 as f64)
    }

    /// The pointer's place on the island as it was last drawn, open or closed.
    pub fn on_island(&self) -> (f64, f64) {
        (self.input.pointer.0 - self.shape.x, self.input.pointer.1 - self.shape.y)
    }

    pub fn pointed_app(&self) -> Option<usize> {
        self.picker.at(self.picker.places.at(self.pointer())?).filter(|_| self.is_open())
    }

    pub fn pointer_enters(&mut self) {
        let now = self.now();
        self.motion.width.go(self.layout.hovered, self.feels.open, now);
        self.input.stay_open();
        self.keep_message();
        self.point_at_card();
        // A panel that grows under a resting pointer must not choose something by itself.
        if self.motion.open.value > 0.9 {
            self.pointer_moves();
        }
        self.show_cursor();
        self.draw();
    }

    pub fn pointer_leaves(&mut self) {
        let now = self.now();
        self.motion.width.go(self.layout.clock.0, self.feels.close, now);
        if self.is_open() {
            self.input.close_soon_without_keyboard(now + self.config.behaviour.close_after);
        }
        (self.music.pointed, self.notices.pointed) = (false, None);
        self.draw();
    }

    /// The program under the pointer becomes the chosen one.
    pub fn pointer_moves(&mut self) {
        if self.drag_level() || self.drag_song(self.pointer()) {
            return;
        }
        if let Some(n) = self.pointed_app()
            && n != self.picker.chosen
        {
            match self.page {
                Page::Calendar => self.point_at_day(n),
                _ => self.choose(n as isize - self.picker.chosen as isize),
            }
            self.draw();
        }
        self.point_at_player(self.pointer());
        self.point_at_card();
        self.show_cursor();
    }

    /// Hand, text or arrow: what a click here would do.
    fn show_cursor(&mut self) {
        use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::Shape as Cursor;
        let at = self.pointer();
        let cursor = if !self.is_open()
            || self.pointed_app().is_some()
            || self.tab_at(at).is_some()
            || self.clears_messages(at)
            || self.month_arrow_at(at).is_some()
            || self.layout.is_date(at)
            || self.layout.user_at(at, self.users.len()).is_some()
            || self.player_at(at).is_some()
            || self.is_timer(at)
        {
            Cursor::Pointer
        } else if self.layout.is_field(at) && self.page != Page::Calendar {
            Cursor::Text
        } else {
            Cursor::Default
        };
        self.input.show_cursor(cursor);
    }

    /// The time left of a timer, beside the clock of the open panel.
    pub fn is_timer(&self, at: (f64, f64)) -> bool {
        self.is_open()
            && self.messages.shown().is_none()
            && self.timers.seen().is_some()
            && match self.small_player() {
                Some(small) => small.is_words(at),
                None => self.layout.is_timer(at),
            }
    }

    pub fn click(&mut self) {
        if self.press_level() || self.press_card() {
            return;
        }
        let on_timer = self.is_timer(self.pointer());
        if self.press_volume() || (!on_timer && self.press_player(self.pointer())) {
            return self.draw();
        }
        if !self.is_open() {
            self.show(true, None);
        } else if let Some(way) = self.month_arrow_at(self.pointer()) {
            self.move_month(way);
        } else if self.layout.is_date(self.pointer()) {
            self.turn_to(Page::Calendar);
            self.go_to_day(clock::today()); // the way back to it, if the calendar was open already
        } else if let Some(page) = self.tab_at(self.pointer()) {
            self.turn_to(page);
        } else if self.clears_messages(self.pointer()) {
            self.clear_messages();
        } else if self.is_timer(self.pointer()) {
            self.turn_to(Page::Programs);
            self.search("timer".into());
        } else if let Some(n) = self.layout.user_at(self.pointer(), self.users.len()) {
            let user = self.users[n].clone();
            if let Err(problem) = self.go_to_user(&user) {
                self.trouble = Some(problem);
            }
        } else if let Some(n) = self.pointed_app() {
            self.forget_password(); // a row was meant, not the field
            match self.page {
                Page::Calendar => self.point_at_day(n),
                _ => self.choose(n as isize - self.picker.chosen as isize),
            }
            self.launch();
        }
        self.show_cursor();
        self.draw();
    }

    /// Whatever was held is let go without doing anything.
    pub fn forget_held(&mut self) {
        (self.dragged, self.music.held) = (None, None);
        self.draw();
    }

    /// The two arrows beside the calendar's field: a month back or on.
    fn month_arrow_at(&self, at: (f64, f64)) -> Option<isize> {
        self.layout.month_arrow_at(at).filter(|_| self.is_open() && self.page == Page::Calendar)
    }

    /// The words "Clear all" are here.
    fn clears_messages(&self, at: (f64, f64)) -> bool {
        self.is_open() && self.has_messages() && self.layout.is_beside_field(at)
    }

    /// There is something to clear away, and no search in its place.
    pub fn has_messages(&self) -> bool {
        let is_message = |r: &crate::page::Row| matches!(r.act, crate::page::Act::Message(_));
        self.page == Page::Messages && self.picker.query.is_empty() && self.rows.iter().any(is_message)
    }

    /// The button is up again.
    pub fn release(&mut self) {
        self.dragged = None;
        self.release_song();
    }

    /// Two fingers. Over the programs they move the choice, above them they push the panel shut.
    pub fn scroll(&mut self, by: f64) {
        let (now, open) = (self.now(), self.motion.open.value);
        if self.scroll_card(0.0, by) {
            return;
        }
        if !self.is_upright(by) {
            return;
        }
        if self.push.is_none() {
            if !self.is_open() {
                if self.config.messages.scroll && self.swipe.is_none() {
                    // Fingers push the page up for more; a wheel counts the other way.
                    self.scroll_level(if self.input.wheel { -by } else { by });
                }
                return;
            }
            if self.tab_at(self.pointer()).is_some() {
                return self.swipe_tabs(by);
            }
            if self.page == Page::Calendar && self.picker.places.is_below_top(self.pointer().1) {
                return self.swipe_month(by);
            }
            if self.picker.places.is_below_top(self.pointer().1) {
                let rows = steps(&mut self.scrolled, by, self.picker.places.scroll);
                if rows != 0 {
                    self.choose(rows * self.picker.places.columns as isize);
                    self.draw();
                }
                return;
            }
            if by <= 0.0 || self.swipe.is_some() {
                return;
            }
        }
        let distance = self.config.behaviour.swipe_distance;
        let push = self.push.get_or_insert_with(|| Push { pull: Pull::scroll(open, distance), until: 0.0 });
        push.until = now + SCROLL_END;
        if let Verdict::Ours(open) = push.pull.add(now, 0.0, -by, open) {
            self.follow(open);
        }
    }

    // ── Swipes ───────────────────────────────────────────────────────────────────────────────────

    /// Fingers are moving it, or about to.
    pub fn is_held(&self) -> bool {
        self.swipe.is_some() || self.push.is_some() || self.touch.is_some()
    }

    pub fn swipe_begins(&mut self, fingers: u32) {
        let ours = fingers > 0 && fingers == self.config.behaviour.fingers && !self.lost;
        if ours {
            self.come_here();
        }
        let distance = self.config.behaviour.swipe_distance;
        self.swipe = ours.then(|| Pull::swipe(self.motion.open.value, distance));
    }

    pub fn swipe_moves(&mut self, side: f64, down: f64, time: f64) {
        let now = self.now();
        self.motion.open.tick(now);
        let open = self.motion.open.value;
        match self.swipe.as_mut().map(|s| s.add(time, side, down, open)) {
            Some(Verdict::Ours(open)) => self.pull_open(open),
            Some(Verdict::NotOurs) => self.swipe = None,
            Some(Verdict::Undecided) | None => {}
        }
    }

    pub fn swipe_ends(&mut self, cancelled: bool, time: f64) {
        if let Some(pull) = self.swipe.take() {
            self.let_go(&pull, time, cancelled);
        }
    }

    /// Fingers have the panel this far open.
    pub fn pull_open(&mut self, open: f64) {
        if self.picker.apps.is_empty() {
            self.prepare();
        }
        self.ask_player();
        self.follow(open);
    }

    /// The fingers of this pull are gone: open or shut, whichever it was going to.
    pub fn let_go(&mut self, pull: &Pull, time: f64, cancelled: bool) {
        if let Some((yes, speed)) = pull.end(time, self.motion.open.value, cancelled) {
            self.land(yes, speed);
        }
    }

    /// Exactly under the fingers; past either end it gives way less and less.
    fn follow(&mut self, open: f64) {
        self.motion.open.hold(rubber(open));
        self.draw();
    }

    fn land(&mut self, open: bool, speed: f64) {
        self.show(open, Some(speed));
        self.motion.open.moving = true;
        self.draw();
    }

    // ── Windows ──────────────────────────────────────────────────────────────────────────────────

    /// What Umbriel had to say about windows and screens.
    pub fn read_umbriel(&mut self) {
        let before = (self.placed, self.hidden);
        for news in self.umbriel.read() {
            let now = self.now();
            let feel = self.feels.open;
            match news {
                News::Opened(w) if w.can_fall_on(&self.here) => {
                    self.motion.swell.kick(150.0, feel, now);
                    let drop = Drop { from: self.mouth(), to: self.top_of(&w), start: now, home: false };
                    self.drops.push(drop);
                    if self.place == Place::Visit {
                        let until = now + self.config.behaviour.visit_time;
                        self.visit = Some(Visit { window: w.id, until });
                    }
                }
                News::Closed(w) if w.can_fall_on(&self.here) => {
                    let drop =
                        Drop { from: self.top_of(&w), to: self.mouth(), start: now + 0.15, home: true };
                    self.drops.push(drop);
                }
                News::Opened(_) | News::Closed(_) => {}
                News::Moved => self.move_to_seat(),
                News::Screens => self.screens_changed(),
            }
        }
        if !self.drops.is_empty() && self.falling.is_none() {
            self.open_fall_sheet();
        }
        // It found its place, or it has to hide or come back.
        if (self.placed, self.hidden) != before {
            self.draw();
        }
    }

    /// Before Umbriel has said where the screens are there is no place to be. After a moment, guess.
    pub fn place_if_needed(&mut self) {
        if self.placed || self.lost || (self.umbriel.screens.is_empty() && self.now() < 0.3) {
            return;
        }
        if self.here.is_empty()
            && let Some(first) = self.umbriel.screens.first()
        {
            // The compositor puts it on the one in use.
            self.here = self.umbriel.screen_in_use.clone().unwrap_or_else(|| first.name.clone());
        }
        self.move_to_seat();
        self.draw();
    }

    /// The next place is on another screen, or this one is different: go there at once, do not glide.
    pub fn settle_anew(&mut self) {
        self.placed = false;
        self.margins = (i32::MIN, 0);
    }

    /// No finger, button or drop goes on with what it was doing.
    pub fn let_go_of_everything(&mut self) {
        self.finger_cancelled();
        self.forget_held();
        (self.swipe, self.push) = (None, None);
        self.drops.clear();
    }

    pub fn is_placed(&self) -> bool {
        self.placed
    }

    /// Hang at the top or sit on a window, whichever `place` says. An open panel stays where it is.
    pub fn move_to_seat(&mut self) {
        if let Some(s) = self.umbriel.screens.iter().find(|s| s.name == self.here) {
            self.screen = s.clone();
        }
        let window = self.umbriel.focused().filter(|w| w.output == self.here);
        let sit_on = match self.place {
            Place::Follow => window,
            Place::Visit => self.visit.as_ref().and_then(|v| {
                self.umbriel.windows.iter().find(|w| w.id == v.window && w.can_fall_on(&self.here))
            }),
            Place::Top | Place::Last => None,
        };
        let seat = seat(window, sit_on, &self.screen, self.layout.clock, self.layout.top);
        self.hidden = seat.hidden && !self.is_open();
        if self.placed && (self.is_open() || self.is_going()) {
            return;
        }
        if self.placed {
            let now = self.now();
            self.motion.x.go(seat.x, self.feels.open, now);
            self.motion.y.go(seat.y, self.feels.open, now);
        } else {
            self.motion.x.hold(seat.x);
            self.motion.y.hold(seat.y);
            self.placed = true;
        }
    }

    /// The bottom of the island, where drops leave and come home.
    fn mouth(&self) -> (f64, f64) {
        (self.motion.x.target, self.motion.y.target + self.layout.clock.1 + 1.0)
    }

    fn top_of(&self, w: &umbriel::Window) -> (f64, f64) {
        (w.x - self.screen.x + w.w / 2.0, w.y - self.screen.y)
    }

    /// Drops need a piece of screen of their own, only while they fall. Clicks go through it.
    fn open_fall_sheet(&mut self) {
        let lowest = self.drops.iter().map(|d| d.from.1.max(d.to.1)).fold(0.0, f64::max) + 48.0;
        let (width, height) = (self.screen.width, lowest.min(self.screen.height));
        let here = self.monitors.iter().find(|m| m.name == self.here).map(|m| &m.output);
        let (name, size) = ((FALL, "island-fall"), (width, height));
        let sheet = Sheet::new(&self.tools, &self.qh, name, here, size, self.main.scale);
        sheet.accept_input(&self.tools, &self.qh, None);
        sheet.surface.commit();
        self.falling = Some(sheet);
    }

    pub fn stop_falling(&mut self) {
        self.falling = None;
        self.drops.clear();
    }

    pub fn draw_fall(&mut self) {
        let now = self.now();
        let arrived = self.drops.iter().filter(|d| d.home && now >= d.start + FALL_SECONDS).count();
        if arrived > 0 {
            self.motion.swell.kick(110.0, self.feels.open, now);
        }
        // A drop that reached its window still spreads along the edge for a moment.
        const SPREAD: f64 = 0.06;
        self.drops.retain(|d| now < d.start + FALL_SECONDS + if d.home { 0.0 } else { SPREAD });
        if self.drops.is_empty() {
            self.falling = None;
            return;
        }
        let Some(sheet) = self.falling.as_mut().filter(|s| s.ready && !s.waiting) else { return };
        let (drops, body, line) = (&self.drops, self.theme.background, self.theme.line);
        sheet.show(&self.tools, &self.qh, true, |c| {
            for d in drops {
                let t = (now - d.start) / FALL_SECONDS;
                if t < 0.0 {
                    continue;
                }
                if t >= 1.0 {
                    let k = (t - 1.0) * FALL_SECONDS / SPREAD;
                    let width = mix(18.0, 120.0, k);
                    c.body(d.to.0 - width / 2.0, d.to.1 - 1.0, width, mix(12.0, 3.0, k), 6.0, body, 1.0 - k);
                    continue;
                }
                let (x, y) = fall(d.from, d.to, t);
                if t < 0.45 && !d.home {
                    // The neck between island and drop, until it tears.
                    let thick = 7.0 * (1.0 - t / 0.45);
                    for k in (0..6).map(|i| i as f64 / 6.0) {
                        let radius = thick * (1.0 - 0.6 * (k * std::f64::consts::PI).sin());
                        c.dot(mix(d.from.0, x, k), mix(d.from.1, y, k), radius, body, 1.0);
                    }
                }
                let radius = if d.home { mix(5.0, 9.0, t) } else { mix(10.0, 8.0, t) };
                c.dot(x, y, radius + 1.0, line, 1.0);
                c.dot(x, y, radius, body, 1.0);
            }
        });
    }

    // ── Drawing ──────────────────────────────────────────────────────────────────────────────────

    /// Show how it is now. While something moves, the screen asks for the next picture by itself.
    pub fn draw(&mut self) {
        self.main.drawing += 1;
        self.draw_all();
    }

    /// Only the music's bars changed.
    pub fn draw_bars(&mut self) {
        // While something moves they are drawn along with it.
        if self.main.waiting || self.motion.is_moving() || self.is_hidden() || !self.main.ready {
            return;
        }
        let area = view::bars_area(&self.layout, &self.motion, self.shape);
        let Some(area) = area else { return };
        let (theme, levels) = (&self.theme, self.music.levels);
        let drawn = self.main.show_part(area, |c| view::bars(c, theme, area, levels, 1.0));
        if drawn {
            self.frames.drawn += 1;
        } else {
            self.draw_all();
        }
    }

    fn draw_all(&mut self) {
        if !self.main.ready || self.main.waiting || !self.placed {
            return;
        }
        let now = self.now();
        self.motion.tick(now);
        let shape = self.place_sheet();
        let moving = self.motion.is_moving();
        self.shape = shape.without_marks(&self.motion);
        let hidden = self.is_hidden();
        let area = (!hidden).then_some(shape);
        self.main.accept_input(&self.tools, &self.qh, area);

        let view = View {
            motion: &self.motion,
            layout: &self.layout,
            theme: &self.theme,
            picker: &self.picker,
            icons: &self.icons,
            now: &clock::now(self.config.clock.hours),
            figures: self.figures.as_ref().filter(|_| !self.dots),
            grid: self.is_grid(),
            page: self.page,
            rows: &self.rows,
            field: &self.field_text(),
            hint: &self.field_hint(),
            tabs: &self.tabs(),
            clears: self.has_messages(),
            week: self.config.clock.week,
            today: clock::today(),
            tinted: self.tinted,
            names: self.config.apps.names,
            icons_in_list: self.config.apps.icons_in_list,
            trouble: self.trouble.as_deref(),
            pressed: self.session.pressed(),
            timer: self.timers.seen(),
            line: self.config.timer.line,
            music: self.music.player.as_ref().map(|player| Song {
                player,
                cover: self.music.covers.as_ref().and_then(|c| c.now.as_ref()),
                levels: self.music.levels,
                progress: self.music.progress(),
                pressed: self.music.pressed,
                pointed: self.music.pointed,
            }),
            card: self.notices.card.as_ref(),
            pointed: self.notices.pointed,
            dot: self.notices.dot,
            bell: self.bell(),
            pictures: &self.notices.small,
            slide: self.notices.slide,
            message: self.messages.last().and_then(|kind| Some((kind, self.level(kind)?))),
            users: &self.users,
            marks: &self.marks,
            output: self.output_look(),
            power: self.level(Kind::Battery).filter(|_| self.config.panel.battery),
        };
        let words = &mut self.words;
        if let Some(words) = words {
            words.sweep();
        }
        let shown = self.main.show(&self.tools, &self.qh, moving, |c| {
            if hidden {
                view::only_marks(c, view.theme, view.marks, shape);
            } else {
                view::draw(c, words.as_mut(), &view, shape);
            }
        });
        if shown {
            self.frames.drawn += 1;
            self.frames.minute = clock::minute();
        }
        if shown && !moving {
            self.frames.last = None;
        }
    }

    /// Over a fullscreen window only what the user just asked for or must know, until it has shrunk away.
    pub fn is_hidden(&self) -> bool {
        let message = self.messages.shown().is_some() || self.motion.message.moving;
        let notice = self.notices.stage.shown().is_some() || self.motion.notice.moving;
        let urgent = notice && self.notices.card.as_ref().is_some_and(|c| c.urgent);
        self.lost || self.hidden && !(message && self.messages.is_on_top()) && !urgent
    }

    /// Put the piece of screen where the island is, and say where on it the island goes.
    fn place_sheet(&mut self) -> Shape {
        let m = &self.motion;
        let open = m.open.value;
        let closed = 1.0 - open.clamp(0.0, 1.0);
        let swell = m.swell.value;
        // Moving fast sideways makes it longer and flatter.
        let hurry = (m.x.speed.abs() * 0.022).min(46.0);
        let message = m.message.value.max(0.0);
        let width = mix(m.width.value, self.layout.message_width(m.beside.value), message)
            + 2.0 * MUSIC * music_room(m, self.layout.style);
        let height = mix(self.layout.clock.1, self.layout.message.1, message);
        let notice = m.notice.value.max(0.0);
        let (width, height) = (mix(width, card::WIDTH, notice), mix(height, m.tall.value, notice));
        let marks = Layout::marks_room(m.marks.value);
        self.layout.make_room_for(m.marks.value);
        let clock = (width + marks + hurry + swell * 1.6, height - hurry * 0.16 + swell);
        let width = mix(clock.0, self.layout.panel.0, open).max(24.0);
        let height = mix(clock.1, self.layout.panel.1, open).max(16.0);
        let hanging = m.x.value - width / 2.0;
        // A wide island stays on the screen; the clock may hang over a narrow window's edge.
        let left = mix(
            panel_left(m.x.value, width, self.screen.width),
            hanging,
            closed * (1.0 - message.max(notice).min(1.0)),
        );
        let top = m.y.value + closed * hurry * 0.08;
        // A window low on the screen: a notification goes up until it fits.
        let lowest = (self.screen.height - m.tall.value - 8.0).max(8.0);
        let top = mix(top, top.min(lowest), closed * notice.min(1.0));

        // The sheet moves in whole points, the island on it takes care of the rest.
        let sheet_left = (left + width / 2.0 - self.layout.sheet.0 / 2.0).floor();
        let sheet_top = (top - 6.0).floor();
        let margins = (sheet_left as i32, sheet_top as i32);
        if margins != self.margins {
            self.margins = margins;
            self.main.layer.set_margin(margins.1, 0, 0, margins.0);
        }
        Shape { x: left - sheet_left, y: top - sheet_top, width, height }
    }

    // ── Things that happen by themselves ─────────────────────────────────────────────────────────

    /// Repeat keys, close when the keyboard is gone, let go of a scroll.
    /// Returns how many milliseconds nothing more will happen.
    pub fn alarms(&mut self) -> i32 {
        let now = self.now();
        let mut next = now + clock::until_next_minute() + 0.02;

        if let Some(key) = self.input.repeated_key(now) {
            self.input.repeats = true;
            self.key(key);
            self.input.repeats = false;
        }
        next = next.min(self.input.next_repeat());

        if let Some(at) = self.input.close_at {
            if now >= at {
                self.input.close_at = None;
                if self.is_held() {
                    self.input.close_at = Some(now + 0.1); // not from under the fingers
                } else if self.is_open() && !self.input.focused {
                    self.show(false, None);
                    self.draw();
                }
            }
            next = next.min(self.input.close_at.unwrap_or(next));
        }

        if let Some(visit) = &self.visit {
            if now >= visit.until {
                self.visit = None;
                self.move_to_seat();
                self.draw();
            } else {
                next = next.min(visit.until);
            }
        }

        if self.dragged.is_some() {
            self.keep_message();
        }
        if self.messages.expires(now) {
            self.end_message();
        }
        next = next.min(self.messages.next());
        next = next.min(self.screen_alarm(now));
        next = next.min(self.music_alarm(now));
        next = next.min(self.notice_alarm(now));
        self.stop_ringing_when_seen();
        next = next.min(self.session_alarm(now));
        next = next.min(self.timer_alarm(now));

        if let Some(push) = &self.push {
            if now >= push.until {
                let open = self.motion.open.value;
                let end = push.pull.end(now - SCROLL_END, open, false);
                self.push = None;
                if let Some((yes, speed)) = end {
                    self.land(yes, speed);
                }
            } else {
                next = next.min(push.until);
            }
        }

        if self.umbriel.fd().is_none() || !(self.placed || self.lost) {
            next = next.min(now + if self.placed || self.lost { 1.0 } else { 0.05 });
        }
        if self.icons_are_coming() || self.words.as_ref().is_some_and(|w| w.are_coming()) {
            next = next.min(now + 0.016);
        }
        ((next - now) * 1000.0).ceil().clamp(0.0, 60_000.0) as i32
    }
}
