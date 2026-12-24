//! Music on the island: the small cover and the moving bars beside the time, and the player on the
//! panel. What players do is heard in `players.rs`, covers are made in `cover.rs`, and the bars listen
//! in `bars.rs`.

use std::cell::RefCell;
use std::time::Instant;

use crate::app::App;
use crate::bars::{Bars, Levels};
use crate::cover::Covers;
use crate::layout::{COVER, Small, Touch};
use crate::page::Page;
use crate::players::{Player, Players, Wish};
use crate::view::in_pixels;
use crate::{apps, umbriel, whose};

/// Finger travel sideways for another song, and the pause that ends a movement.
const SIDEWAYS: f64 = 60.0;
const LIFTED: f64 = 0.25;
/// How hard the closed island is knocked aside by another song.
const KNOCK: f64 = 260.0;
/// While the player is on screen it is read again this often: not every player announces jumps.
const LOOK: f64 = 5.0;

/// Two fingers over the island move up and down for the volume or sideways for another song, never both.
#[derive(Default)]
pub struct Sideways {
    side: f64,
    down: f64,
    last: f64,
    done: bool,
}

impl Sideways {
    /// Fingers moved this much. The answer is 1 for the next song, -1 for the one before, once.
    fn add(&mut self, side: f64, down: f64, now: f64) -> Option<i32> {
        if now - self.last > LIFTED {
            *self = Sideways::default();
        }
        self.last = now;
        self.side += side;
        self.down += down.abs();
        let far = self.side.abs() >= SIDEWAYS && self.side.abs() > self.down;
        let first = far && !self.done;
        self.done |= far;
        first.then_some(self.side.signum() as i32)
    }

    /// Is this movement mostly sideways?
    fn is_side(&self, now: f64) -> bool {
        now - self.last <= LIFTED && (self.done || self.side.abs() > self.down)
    }
}

/// Everything the island knows about music.
#[derive(Default)]
pub struct Music {
    players: Option<Players>,
    pub player: Option<Player>,
    pub covers: Option<Covers>,
    bars: Option<Bars>,
    pub levels: Levels,
    /// It is paused, and leaves the clock at this moment.
    leaves: Option<f64>,
    /// The pointer holds the song's bar here, 0 to 1.
    pub held: Option<f64>,
    /// The button pressed last, which gives way for a moment.
    pub pressed: Option<Touch>,
    /// The pointer is on the song's name or its cover.
    pub pointed: bool,
    /// The desktop file a player named last, and its program.
    starts: RefCell<Option<(String, Option<apps::App>)>>,
    sideways: Sideways,
    /// Read the players again at this moment.
    look: f64,
    /// The next second of the song on the panel.
    tick: Option<f64>,
}

impl Music {
    /// For the main loop: news from players, a cover, the bars.
    pub fn fds(&self) -> [i32; 3] {
        [
            self.players.as_ref().map_or(-1, |p| p.fd()),
            self.covers.as_ref().map_or(-1, |c| c.fd()),
            self.bars.as_ref().map_or(-1, |b| b.fd()),
        ]
    }

    pub fn is_playing(&self) -> bool {
        self.player.as_ref().is_some_and(|p| p.playing)
    }

    pub fn is_listening(&self) -> bool {
        self.bars.is_some()
    }

    /// How far the song is, 0 to 1, and in seconds. None for a live stream.
    pub fn progress(&self) -> Option<(f64, f64)> {
        let player = self.player.as_ref()?;
        let length = player.length?;
        let part = self.held.unwrap_or(player.position(Instant::now()) / length);
        Some((part.clamp(0.0, 1.0), part.clamp(0.0, 1.0) * length))
    }
}

/// How to get to the program that plays.
pub enum Way {
    Window(String),
    /// It has none we know of, but says it can show itself.
    Raise,
    Start(apps::App),
}

impl App {
    /// Start or stop hearing players, as the settings say.
    pub fn set_up_music(&mut self) {
        let settings = &self.config.music;
        if !settings.closed && !settings.panel {
            self.music = Music::default();
        } else if let Some(players) = &self.music.players {
            players.ignore(&settings.ignore);
        } else {
            let problem = |e: &std::io::Error| eprintln!("island: no music: {e}");
            self.music.covers = Covers::new().inspect_err(problem).ok();
            self.music.players = Players::start(&settings.ignore).inspect_err(problem).ok();
        }
        self.show_music();
        self.fetch_cover();
    }

    /// A player had something to say.
    pub fn hear_players(&mut self) {
        let Some(players) = &self.music.players else { return };
        let after = players.read();
        let now = self.now();
        let before = std::mem::replace(&mut self.music.player, after);
        let playing = |p: &Option<Player>| p.as_ref().is_some_and(|p| p.playing);
        if self.music.is_playing() {
            self.music.leaves = None;
        } else if playing(&before) {
            self.music.leaves = Some(now + self.config.music.paused_seconds);
        }
        if self.music.player.is_none() {
            (self.music.leaves, self.music.held) = (None, None);
        }
        if let (Some(before), Some(after)) = (&before, &self.music.player)
            && !after.is_same_song(before)
        {
            self.music.held = None;
        }
        self.show_music();
        self.fetch_cover();
        let same = match (&before, &self.music.player) {
            (Some(before), Some(after)) => after.looks_like(before, Instant::now()),
            (None, None) => true,
            _ => false,
        };
        // It is asked every few seconds. Most answers are no news.
        if !same {
            self.draw();
        }
    }

    /// Room beside the time, or not.
    fn show_music(&mut self) {
        let shown = self.config.music.closed && (self.music.is_playing() || self.music.leaves.is_some());
        let (target, now) = (if shown { 1.0 } else { 0.0 }, self.now());
        if self.motion.music.target != target {
            let feel = if shown { self.feels.open } else { self.feels.close };
            self.motion.music.go(target, feel, now);
        }
    }

    /// Have the cover of the song made for this screen.
    pub fn fetch_cover(&mut self) {
        let pixels = COVER.map(|side| (side * self.main.scale).round() as u32);
        let download = self.config.music.download_covers;
        if let (Some(covers), Some(player)) = (&mut self.music.covers, &self.music.player) {
            covers.want(player.cover.as_deref(), (pixels[0], pixels[1]), download);
        }
    }

    pub fn collect_cover(&mut self) {
        let now = self.now();
        if self.music.covers.as_mut().is_some_and(|c| c.arrived()) {
            // It comes in a little small, and springs to its size.
            self.motion.cover.hold(0.7);
            self.motion.cover.go(1.0, self.feels.open, now);
            self.draw();
        }
    }

    /// Listen to the music only while its bars can be seen, and always to the output in use.
    pub fn listen_if_seen(&mut self) {
        let seen = self.config.music.closed
            && self.config.music.bars
            && self.music.is_playing()
            && !self.is_hidden()
            && self.motion.open.target < 0.5;
        let output = self.loudness.as_ref().map(|l| &l.output).filter(|_| seen);
        if self.music.bars.as_ref().map(|b| &b.output) == output {
            return;
        }
        self.music.bars = output.and_then(|output| Bars::start(output.clone()).ok());
        if self.music.bars.is_none() {
            self.music.levels = Levels::default();
            self.draw();
        }
    }

    /// The bars moved. Only their own small place is drawn again.
    pub fn move_bars(&mut self) {
        let Some(levels) = self.music.bars.as_ref().map(|b| b.read()) else { return };
        // Without sound to hear they stand still. It is tried again with the next song or output.
        let levels = levels.unwrap_or_default().map(|level| in_pixels(level, self.main.scale));
        if levels != self.music.levels {
            self.music.levels = levels;
            self.draw_bars();
        }
    }

    /// Let go of a paused song, and count the seconds of one that plays.
    /// Returns when to look again.
    pub fn music_alarm(&mut self, now: f64) -> f64 {
        if self.music.leaves.is_some_and(|at| now >= at) {
            self.music.leaves = None;
            self.show_music();
            self.draw();
        }
        let mut next = self.music.leaves.unwrap_or(f64::MAX);
        if self.layout.player.is_some()
            && self.motion.open.value > 0.5
            && let Some(player) = self.music.player.as_ref().filter(|p| p.playing)
        {
            if now >= self.music.look {
                self.music.look = now + LOOK;
                self.music.players.iter().for_each(|p| p.look());
            }
            let second = now + 1.02 - player.position(Instant::now()).fract();
            if self.music.tick.replace(self.music.tick.filter(|at| now < *at).unwrap_or(second))
                != self.music.tick
            {
                self.draw();
            }
            next = next.min(self.music.tick.unwrap_or(second));
        } else {
            self.music.tick = None;
        }
        next
    }

    /// The player is on the page Sound, whether something plays or not: an open panel must not move
    /// under the pointer.
    pub fn arrange_player(&mut self) {
        self.music.starts.take(); // something may have been installed
        let settings = &self.config.music;
        self.layout.show_player(settings.panel && self.page == Page::Sound);
        self.layout.small = settings.panel && settings.everywhere && self.layout.player.is_none();
        let (big, now) = (if self.layout.player.is_some() { 1.0 } else { 0.0 }, self.now());
        // Seen by someone, the cover goes from one to the other, without a swing. Else it is there already.
        match settings.everywhere && self.is_open() && self.motion.open.value > 0.5 {
            true => self.motion.player.go(big, self.feels.close, now),
            false => self.motion.player.hold(big),
        }
        self.ask_player();
    }

    /// The small player, while there is a song for it and nothing else in its place.
    pub fn small_player(&self) -> Option<Small> {
        let free = self.is_open() && self.messages.shown().is_none() && self.music.player.is_some();
        self.layout.small_player(self.timers.seen().is_some()).filter(|_| free)
    }

    /// For the function `state`: where the song is shown.
    pub fn shown_player(&self) -> Option<&'static str> {
        match self.is_open() {
            true if self.layout.player.is_some() => Some("big"),
            true => self.layout.small_player(self.timers.seen().is_some()).map(|_| "small"),
            false => (self.motion.music.target > 0.5).then_some("clock"),
        }
    }

    /// The pointer is on one of the two players.
    pub fn is_on_player(&self, at: (f64, f64)) -> bool {
        self.layout.is_player(at) || self.small_player().is_some_and(|small| small.touch(at).is_some())
    }

    /// Where the song really is.
    pub fn ask_player(&self) {
        if let Some(players) = &self.music.players {
            players.look();
        }
    }

    // ── Doing something ──────────────────────────────────────────────────────────────────────────

    fn wish(&mut self, wish: Wish) {
        if let Some(players) = &self.music.players {
            players.ask(wish);
        }
    }

    /// Another song: the island gives a knock to that side.
    fn skip(&mut self, by: i32) {
        let now = self.now();
        self.wish(if by > 0 { Wish::Next } else { Wish::Previous });
        if !self.is_open() {
            self.motion.x.kick(-by as f64 * KNOCK, self.feels.open, now);
        }
        self.draw();
    }

    /// Jump in the song, and show it at once.
    fn jump(&mut self, to: f64) {
        self.wish(Wish::To(to));
        if let Some(player) = &mut self.music.player {
            player.jump(to);
        }
        self.draw();
    }

    /// The function `music`. Without words it only says what plays.
    pub fn call_music(&mut self, words: &str) -> Result<String, String> {
        let player = self.music.player.as_ref().ok_or("nothing plays")?;
        let (now, length) = (player.position(Instant::now()), player.length);
        match words.split_whitespace().collect::<Vec<_>>()[..] {
            [] => {
                let state = if player.playing { "plays" } else { "paused" };
                let by = if player.artist.is_empty() { "" } else { " - " };
                return Ok(format!("{state}: {}{by}{}", player.title, player.artist));
            }
            ["toggle"] => self.wish(Wish::Toggle),
            ["play"] => self.wish(Wish::Play),
            ["pause"] => self.wish(Wish::Pause),
            ["next"] => self.skip(1),
            ["previous"] => self.skip(-1),
            ["open"] => self.go_to_player()?,
            ["jump", to] => {
                let seconds: f64 =
                    to.parse().ok().filter(|s: &f64| s.is_finite()).ok_or("jump takes seconds")?;
                if !player.can_seek {
                    return Err("this player cannot jump".into());
                }
                // With a sign it counts from where the song is.
                let from = if to.starts_with(['+', '-']) { now } else { 0.0 };
                self.jump((from + seconds).clamp(0.0, length.unwrap_or(f64::MAX)));
            }
            _ => {
                return Err("takes toggle, play, pause, next, previous, jump SECONDS, open or nothing".into());
            }
        }
        Ok("ok".into())
    }

    /// What the pointer would touch of the player.
    pub fn player_at(&self, at: (f64, f64)) -> Option<Touch> {
        let small = self.small_player().and_then(|small| small.touch(at));
        let touch = small.or_else(|| self.layout.touch(at)).filter(|_| self.is_open())?;
        let can = self.music.player.as_ref().is_some_and(|p| match touch {
            Touch::Previous => p.can_previous,
            Touch::Toggle => true,
            Touch::Next => p.can_next,
            Touch::Song(_) => p.can_seek && p.length.is_some(),
            Touch::Program => self.way_to_player().is_some(),
            Touch::Player => self.leads_to_sound() || self.way_to_player().is_some(),
        });
        can.then_some(touch)
    }

    /// From the small player to the big one. Without that tab, or on it already, to the program.
    fn leads_to_sound(&self) -> bool {
        self.page != Page::Sound && self.tabs().contains(&Page::Sound)
    }

    /// The pointer pressed the player. True when that was for it.
    pub fn press_player(&mut self, at: (f64, f64)) -> bool {
        let Some(touch) = self.player_at(at) else { return false };
        match touch {
            Touch::Previous => self.skip(-1),
            Touch::Toggle => self.wish(Wish::Toggle),
            Touch::Next => self.skip(1),
            Touch::Player if self.leads_to_sound() => {
                self.turn_to(Page::Sound);
                return true;
            }
            Touch::Program | Touch::Player => {
                if let Err(e) = self.go_to_player() {
                    eprintln!("island: the player stays where it is: {e}");
                }
                return true;
            }
            Touch::Song(part) => {
                self.music.held = Some(part);
                return true;
            }
        }
        let now = self.now();
        self.music.pressed = Some(touch);
        self.motion.press.hold(0.0);
        self.motion.press.kick(-7.0, self.feels.highlight, now);
        true
    }

    /// How to get to the program that plays. None: it has no window and no way to open one.
    pub fn way_to_player(&self) -> Option<Way> {
        let player = self.music.player.as_ref()?;
        let program = &player.program;
        if let Some(window) = whose::window(&self.umbriel.by_use(), &program.whose, &player.title) {
            return Some(Way::Window(window.id.clone()));
        }
        if program.can_raise {
            return Some(Way::Raise);
        }
        self.program_to_start(&program.entry).map(Way::Start)
    }

    /// The program with this desktop file. Asked with every movement of the pointer, so it is remembered
    /// until the panel opens again.
    fn program_to_start(&self, entry: &str) -> Option<apps::App> {
        if entry.is_empty() {
            return None;
        }
        let mut known = self.music.starts.borrow_mut();
        if known.as_ref().is_none_or(|(name, _)| name != entry) {
            let app = apps::all().into_iter().find(|a| a.id == entry);
            *known = Some((entry.to_string(), app));
        }
        known.as_ref().and_then(|(_, app)| app.clone())
    }

    /// To the program that plays: its window comes forward, also from another workspace, and the island
    /// closes. Players are not asked first: on Wayland most of them cannot come forward by themselves.
    fn go_to_player(&mut self) -> Result<(), String> {
        match self.way_to_player().ok_or("the player has no window")? {
            Way::Window(id) => umbriel::go_to(&id)?,
            Way::Raise => self.wish(Wish::Raise),
            Way::Start(app) => self.start(&app)?,
        }
        self.show(false, None);
        Ok(())
    }

    /// The pointer is on this place of the panel: the song's name says where a click would lead.
    pub fn point_at_player(&mut self, at: (f64, f64)) {
        let leads = matches!(self.player_at(at), Some(Touch::Program | Touch::Player));
        let pointed = leads && !self.is_timer(at); // its time is in the same place
        if std::mem::replace(&mut self.music.pointed, pointed) != pointed {
            self.draw();
        }
    }

    /// The pointer moved. True while it holds the song's bar.
    pub fn drag_song(&mut self, at: (f64, f64)) -> bool {
        if self.music.held.is_none() {
            return false;
        }
        self.music.held = Some(self.layout.along_song(at.0));
        self.draw();
        true
    }

    /// The pointer let go: only now the player is told, or it would stutter along.
    pub fn release_song(&mut self) {
        if let Some(part) = self.music.held.take()
            && let Some(length) = self.music.player.as_ref().and_then(|p| p.length)
        {
            self.jump(part * length);
        }
    }

    /// Two fingers sideways. Like pages: pushed to the left, the next one comes.
    pub fn scroll_sideways(&mut self, by: f64) {
        if self.scroll_card(by, 0.0) {
            return;
        }
        if self.is_open() && self.tab_at(self.pointer()).is_some() {
            return self.swipe_tabs(by);
        }
        if self.is_open() && self.page == Page::Calendar && self.picker.places.is_below_top(self.pointer().1)
        {
            return self.swipe_month(by);
        }
        let on_player = !self.is_open() || self.is_on_player(self.pointer());
        if !self.config.music.swipe || self.music.player.is_none() || !on_player {
            return;
        }
        let now = self.now();
        if let Some(way) = self.music.sideways.add(by, 0.0, now) {
            self.skip(way);
        }
    }

    /// Two fingers up or down: false when they are really going sideways.
    pub fn is_upright(&mut self, by: f64) -> bool {
        let now = self.now();
        let side = self.music.sideways.is_side(now);
        self.music.sideways.add(0.0, by, now);
        !side
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sideways_is_one_song_at_a_time() {
        let mut s = Sideways::default();
        let moves = |s: &mut Sideways, from: f64, by: f64| -> Vec<i32> {
            (0..20).filter_map(|n| s.add(by, 0.5, from + n as f64 * 0.01)).collect()
        };
        assert_eq!(moves(&mut s, 1.0, 10.0), [1], "one long movement is one song");
        assert!(s.is_side(1.2));
        assert_eq!(moves(&mut s, 2.0, -10.0), [-1]);
        assert_eq!(moves(&mut s, 3.0, 1.0), [0; 0], "too short");
    }

    #[test]
    fn up_and_down_is_not_sideways() {
        let mut s = Sideways::default();
        assert!((0..40).all(|n| s.add(4.0, 9.0, 1.0 + n as f64 * 0.01).is_none()));
        assert!(!s.is_side(1.4));
    }
}
