//! Notifications on the island: taking them in, showing them, and what your hands do with them.
//! `post.rs` talks with the programs that send them, `notice.rs` has the rules.

use std::collections::HashMap;

use tiny_skia::Pixmap;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Proxy, QueueHandle};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::ExtIdleNotificationV1;
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::ExtIdleNotifierV1;

use crate::app::App;
use crate::card::{self, Card, Part};
use crate::notice::{Moment, Notice, Out, Stage};
use crate::page::{Act, Page};
use crate::post::{Event, Picture, Post};
use crate::view::Bell;
use crate::{clock, umbriel, view, whose};

/// A click this soon after a message came, in seconds, was meant for what was there before.
const TOO_NEW: f64 = 0.35;
/// A finger folds a message away over this many points.
const FOLD: f64 = 160.0;
/// Folded further than this when the finger lifts, it is put away.
const FOLDED: f64 = 0.75;
/// Two fingers have to go this far, in points.
const PUSH: f64 = 40.0;
/// So long after the last bit of a scroll, the next one is a new one. The fingers may be long gone: a
/// touchpad lets a scroll run out.
const SCROLL_END: f64 = 0.25;

/// A row of the list has to be pushed this far to be put away, in points.
const SLID: f64 = 90.0;
/// "For an hour", in minutes.
const HOUR: f64 = 60.0;

/// Two fingers that began on a message. Until they stop, they do nothing else.
struct Push {
    /// A row of the list. None: the message on the island.
    row: Option<u32>,
    until: f64,
    side: f64,
    up: f64,
    done: bool,
}

pub struct Notices {
    post: Option<Post>,
    /// We are the one who gets them, and not another program.
    pub ours: bool,
    pub stage: Stage,
    /// Pictures that came with them, by number.
    pub pictures: HashMap<u32, Picture>,
    /// The one on the island, or the last one, which may still be leaving.
    pub card: Option<Card>,
    /// It has to be made again.
    pub stale: bool,
    pub pointed: Option<Part>,
    push: Option<Push>,
    /// The row of the list that is being pushed aside, and how far.
    pub slide: Option<(u32, f64)>,
    /// There is a dot beside the time.
    pub dot: bool,
    /// The pictures, small enough for the list. Only while it is open.
    pub small: HashMap<u32, Pixmap>,
    /// Do not disturb until then, in seconds since 1970.
    quiet_until: Option<i64>,

    pub seat: Option<WlSeat>,
    /// Tells when nobody types or moves the pointer. Not every compositor has it.
    pub idler: Option<ExtIdleNotifierV1>,
    /// Only while a message waits for that.
    watch: Option<ExtIdleNotificationV1>,
    pub paused: bool,
}

impl Notices {
    pub fn new() -> Notices {
        Notices {
            post: None,
            ours: false,
            stage: Stage::new(5.0),
            pictures: HashMap::new(),
            card: None,
            stale: false,
            pointed: None,
            push: None,
            slide: None,
            dot: false,
            small: HashMap::new(),
            quiet_until: None,
            seat: None,
            idler: None,
            watch: None,
            paused: false,
        }
    }

    pub fn fd(&self) -> i32 {
        self.post.as_ref().map_or(-1, |p| p.fd())
    }

    /// Something ended or was answered: tell the senders, and forget what belongs to it.
    fn settle(&mut self, out: Vec<Out>) {
        let list = self.stage.list();
        let had_pictures = !self.pictures.is_empty();
        self.pictures.retain(|id, _| list.iter().any(|e| e.0.id == *id));
        self.small.retain(|id, _| list.iter().any(|e| e.0.id == *id));
        if had_pictures && self.pictures.is_empty() {
            // One small thing above them is enough for glibc to keep their room. (Learned from mist.)
            // SAFETY: only gives back what is free.
            unsafe { libc::malloc_trim(0) };
        }
        self.stale = true;
        if let Some(post) = &self.post {
            post.answer(out);
        }
    }

    /// Ask to be told of a pause, or stop that. At rest nothing wakes us.
    fn watch_for_pause(&mut self, yes: bool, seconds: f64, qh: &QueueHandle<App>) {
        if yes == self.watch.is_some() {
            return;
        }
        self.paused = false;
        if let Some(watch) = self.watch.take() {
            return watch.destroy();
        }
        let (Some(idler), Some(seat)) = (&self.idler, &self.seat) else { return };
        let time = (seconds * 1000.0) as u32;
        // The newer question does not mind films that keep the screen on.
        self.watch = Some(match idler.version() {
            1 => idler.get_idle_notification(time, seat, qh, ()),
            _ => idler.get_input_idle_notification(time, seat, qh, ()),
        });
    }
}

impl App {
    /// Begin or stop being the notification server, as the settings say.
    pub fn set_up_notices(&mut self) {
        let settings = &self.config.notifications;
        self.notices.watch_for_pause(false, 0.0, &self.qh);
        self.notices.stage.seconds = settings.seconds;
        self.notices.stage.quiet = self.remembered.quiet || self.notices.quiet_until.is_some();
        if !settings.enabled {
            let out = self.notices.stage.clear();
            self.notices.settle(out);
            (self.notices.post, self.notices.ours) = (None, false);
        } else if self.notices.post.is_none() {
            let problem = |e: &std::io::Error| eprintln!("island: no notifications: {e}");
            self.notices.post = Post::start().inspect_err(problem).ok();
        }
    }

    /// The island itself has something to say, in the same way as everybody else.
    pub fn say(&mut self, notice: Notice) {
        let now = self.now();
        let out = self.notices.stage.arrive(notice, now);
        self.notices.settle(out);
    }

    /// News from the programs that send.
    pub fn read_post(&mut self) {
        let now = self.now();
        let events = self.notices.post.as_ref().map(|p| p.read()).unwrap_or_default();
        let mut out = vec![];
        for event in events {
            let stage = &mut self.notices.stage;
            match event {
                Event::Ours(yes) => self.notices.ours = yes,
                Event::Came(mut notice, picture) => {
                    let id = notice.id;
                    let muted = &self.config.notifications.muted;
                    let is_program = |name: &String| name.to_lowercase() == notice.program.to_lowercase();
                    notice.listed_only = muted.iter().any(is_program);
                    out.extend(stage.arrive(*notice, now));
                    match picture {
                        Some(picture) => _ = self.notices.pictures.insert(id, picture),
                        None => _ = self.notices.pictures.remove(&id),
                    }
                }
                Event::Withdrawn(id) => out.extend(stage.withdraw(id)),
                Event::Is(sender, processes) => stage.know(&sender, &processes),
                Event::Gone(sender) => stage.gone(&sender, now),
            }
        }
        self.notices.settle(out);
        self.notices.stale = true;
    }

    fn moment(&self) -> Moment {
        let covered = self.messages.shown().is_some();
        let at_once = self.config.notifications.pause <= 0.0 || self.notices.idler.is_none();
        let pause = at_once || self.notices.paused;
        Moment { open: self.is_open(), covered, fullscreen: self.hidden, pause }
    }

    /// Let messages come and go. Returns when to look again.
    pub fn notice_alarm(&mut self, now: f64) -> f64 {
        let quiet_ends = self.quiet_alarm(now);
        let moment = self.moment();
        let out = self.notices.stage.tick(now, moment);
        if !out.is_empty() {
            self.notices.settle(out);
        }
        self.notices.stage.hold(self.input.is_over() || self.touch.is_some(), now);
        let seconds = self.config.notifications.pause;
        let wanted = seconds > 0.0 && !moment.open && !moment.fullscreen && self.notices.stage.wants_pause();
        self.notices.watch_for_pause(wanted, seconds, &self.qh);
        if self.notices.stale && self.page == Page::Messages {
            self.notices.stage.see_all();
            self.refresh_page();
            self.fetch_row_icons();
        }
        self.show_card(moment, now);
        let dot = self.config.notifications.dot && self.notices.stage.missed();
        if std::mem::replace(&mut self.notices.dot, dot) != dot {
            self.draw();
        }
        self.notices.stage.next(now, moment).min(quiet_ends).min(self.slide_alarm(now))
    }

    /// Two fingers pushed a row, but not far enough: it goes back when they have stopped.
    fn slide_alarm(&mut self, now: f64) -> f64 {
        let Some(push) = self.notices.push.as_ref().filter(|p| p.row.is_some()) else { return f64::MAX };
        if now < push.until {
            return push.until;
        }
        self.notices.push = None;
        if self.notices.slide.take().is_some() {
            self.draw();
        }
        f64::MAX
    }

    /// Bring what the island shows in line with what `Stage` says. The only place that moves it, but for
    /// fingers.
    fn show_card(&mut self, moment: Moment, now: f64) {
        let notices = &mut self.notices;
        let shown = notices.stage.shown();
        let same = |c: &Card| shown.is_none_or(|n| n.id == c.id && notices.stage.waiting() == c.waiting);
        if let Some(notice) = shown
            && (notices.stale || !notices.card.as_ref().is_some_and(same))
            && let Some(words) = &mut self.words
        {
            let waiting = notices.stage.waiting();
            let picture = notices.pictures.get(&notice.id);
            let mut card = Card::new(words, notice, picture, waiting, now, self.main.scale);
            let there = self.motion.notice.value > 0.05;
            match &notices.card {
                // The same buttons in the same places: a click still means what it did.
                Some(old) if old.id == card.id && old.buttons == card.buttons => card.since = old.since,
                Some(_) if there => self.motion.swell.kick(90.0, self.feels.open, now),
                _ => {}
            }
            match there {
                true => self.motion.tall.go(card.height, self.feels.open, now),
                false => self.motion.tall.hold(card.height),
            }
            notices.card = Some(card);
            self.fetch_card_icon();
            self.point_at_card();
            self.draw();
        }
        self.notices.stale = false;
        let yes = self.notices.stage.shown().is_some() && !moment.covered && !moment.open;
        let (goal, feel) = if yes { (1.0, self.feels.open) } else { (0.0, self.feels.close) };
        let held = |id| self.touch.as_ref().is_some_and(|t| t.is_folding(id));
        let folding = yes && self.notices.stage.shown().is_some_and(|n| held(n.id));
        if self.motion.notice.target != goal && !folding {
            self.motion.notice.go(goal, feel, now);
            self.draw();
        }
    }

    pub fn fetch_card_icon(&mut self) {
        if let Some(card) = self.notices.card.as_ref().filter(|c| !c.icon.is_empty()) {
            self.icons.want(std::iter::once(card.icon.as_str()), card::SIDE, self.main.scale);
        }
    }

    // ── Hands ────────────────────────────────────────────────────────────────────────────────────

    /// A message is on the island, and nothing covers it.
    pub fn has_card(&self) -> bool {
        let covered = self.messages.shown().is_some();
        !self.is_open() && !covered && self.notices.stage.shown().is_some() && self.motion.notice.value > 0.5
    }

    fn pointed_part(&self) -> Option<Part> {
        let (x, y) = self.on_island();
        let card = self.notices.card.as_ref().filter(|_| self.has_card())?;
        card.at((x - (self.shape.width - card::WIDTH) / 2.0, y))
    }

    pub fn point_at_card(&mut self) {
        let pointed = self.pointed_part().filter(|_| self.input.is_over());
        if std::mem::replace(&mut self.notices.pointed, pointed) != pointed {
            self.draw();
        }
    }

    /// A click, or a tap. True if it was for a message, also for one that is just coming or going.
    pub fn press_card(&mut self) -> bool {
        let covered = self.messages.shown().is_some();
        if self.is_open() || covered || (self.motion.notice.value < 0.05 && !self.motion.notice.moving) {
            return false;
        }
        let Some(card) = &self.notices.card else { return false };
        let Some(part) = self.pointed_part().filter(|_| self.now() >= card.since + TOO_NEW) else {
            return true;
        };
        let (id, stage) = (card.id, &mut self.notices.stage);
        let Some(notice) = stage.shown() else { return true };
        let out = match part {
            Part::Cross => stage.put_away(id),
            Part::Button(n) => match notice.buttons.get(n).map(|b| b.0.clone()) {
                Some(key) => stage.press(id, &key),
                None => vec![],
            },
            Part::Body => {
                self.go_to_sender(id);
                return true;
            }
        };
        self.notices.settle(out);
        self.draw();
        true
    }

    fn window_of(&self, notice: &Notice) -> Option<String> {
        whose::window(&self.umbriel.by_use(), &notice.whose, &notice.title).map(|w| w.id.clone())
    }

    /// Tell the sender that its message was clicked, and bring its window forward. Programs cannot do that
    /// by themselves on Wayland.
    fn go_to_sender(&mut self, id: u32) {
        let window = self.notices.stage.get(id).and_then(|n| self.window_of(n));
        let out = match self.notices.stage.press(id, "default") {
            out if out.is_empty() => self.notices.stage.put_away(id), // the click means nothing to it
            out => out,
        };
        self.notices.settle(out);
        if let Some(Err(problem)) = window.map(|w| umbriel::go_to(&w)) {
            eprintln!("island: cannot go to the window: {problem}");
        }
        self.draw();
    }

    // ── The list ─────────────────────────────────────────────────────────────────────────────────

    /// Messages have a tab, unless notifications are switched off.
    pub fn shows_bell(&self) -> bool {
        self.config.notifications.enabled
    }

    pub fn bell(&self) -> Option<Bell> {
        let stage = &self.notices.stage;
        self.shows_bell().then(|| Bell { new: stage.unseen() > 0, quiet: stage.quiet })
    }

    pub fn open_messages(&mut self) {
        self.show(true, None);
        self.turn_to(Page::Messages);
        self.draw();
    }

    /// Somebody looks at the list now, or does not any more.
    pub fn look_at_messages(&mut self, yes: bool) {
        if yes {
            self.notices.stage.see_all();
        } else {
            self.forget_pictures();
        }
    }

    pub fn forget_pictures(&mut self) {
        (self.notices.small, self.notices.slide) = (HashMap::new(), None);
    }

    pub fn fetch_row_icons(&mut self) {
        if self.page != Page::Messages {
            return;
        }
        let (side, scale) = (view::icon_size(false, false), self.main.scale);
        let notices = &mut self.notices;
        for (id, picture) in &notices.pictures {
            if !notices.small.contains_key(id)
                && let Some(small) = picture.fitted(side * scale)
            {
                notices.small.insert(*id, small);
            }
        }
        let icons = notices.stage.list().iter().map(|e| e.0.icon.as_str()).filter(|i| !i.is_empty());
        self.icons.want(icons, side, scale);
    }

    /// The number of the message whose row is under the pointer.
    pub fn pointed_message(&self) -> Option<u32> {
        self.message_at(self.pointed_app()?)
    }

    fn message_at(&self, place: usize) -> Option<u32> {
        match self.rows.get(*self.picker.found.get(place)?)?.act {
            Act::Message(id) => Some(id),
            _ => None,
        }
    }

    pub fn put_chosen_away(&mut self) {
        if let Some(id) = self.message_at(self.picker.chosen) {
            self.put_away(id);
        }
    }

    pub fn clear_messages(&mut self) {
        let out = self.notices.stage.clear();
        self.notices.settle(out);
    }

    /// From the list to its sender. Where there is nowhere to go, or it has to be answered with a button,
    /// it comes out onto the island again.
    pub fn open_message(&mut self, id: u32) {
        let Some(notice) = self.notices.stage.get(id) else { return };
        let clickable = notice.alive && notice.clickable;
        let to_answer = notice.alive && !notice.buttons.is_empty();
        let go = clickable || (!to_answer && self.window_of(notice).is_some());
        self.show(false, None);
        if go {
            self.go_to_sender(id);
        } else {
            let now = self.now();
            self.notices.stage.show_again(id, now);
        }
    }

    // ── Do not disturb ───────────────────────────────────────────────────────────────────────────

    pub fn quiet_in_words(&self) -> String {
        match self.notices.quiet_until {
            Some(end) => format!("Until {}", clock::when(end, self.config.clock.hours)),
            None if self.remembered.quiet => "On".into(),
            None => "Off".into(),
        }
    }

    /// Off, for so many minutes, or on for good. Only the last one outlives a restart.
    fn set_quiet(&mut self, on: bool, minutes: Option<f64>) {
        let end = |m: f64| clock::seconds() + (m * 60.0).ceil() as i64;
        self.notices.quiet_until = minutes.filter(|_| on).map(end);
        let for_good = on && minutes.is_none();
        if self.remembered.quiet != for_good {
            self.remembered.quiet = for_good;
            self.remembered.save();
        }
        (self.notices.stage.quiet, self.notices.stale) = (on, true);
    }

    pub fn next_quiet(&mut self) {
        match (self.notices.quiet_until.is_some(), self.remembered.quiet) {
            (true, _) => self.set_quiet(true, None),
            (_, true) => self.set_quiet(false, None),
            _ => self.set_quiet(true, Some(HOUR)),
        }
    }

    /// Is the time over? Returns when to look again. The computer may have slept meanwhile, so this goes by
    /// the time of day.
    fn quiet_alarm(&mut self, now: f64) -> f64 {
        let Some(end) = self.notices.quiet_until else { return f64::MAX };
        let left = end - clock::seconds();
        if left > 0 {
            return now + left as f64;
        }
        self.set_quiet(false, None);
        f64::MAX
    }

    /// Away with the one that shows.
    pub fn put_card_away(&mut self) {
        if let Some(id) = self.notices.stage.shown().map(|n| n.id).filter(|_| self.has_card()) {
            self.put_away(id);
        }
    }

    fn put_away(&mut self, id: u32) {
        let out = self.notices.stage.put_away(id);
        self.notices.settle(out);
        self.draw();
    }

    /// Two fingers on the touchpad. True if they are for a message.
    pub fn scroll_card(&mut self, side: f64, up: f64) -> bool {
        let now = self.now();
        if self.notices.push.as_ref().is_none_or(|p| now > p.until) {
            // A wheel is for the volume, as always.
            let row = self.pointed_message().filter(|_| side != 0.0);
            let ours = (self.has_card() || row.is_some()) && !self.input.wheel;
            self.notices.push = ours.then_some(Push { row, until: 0.0, side: 0.0, up: 0.0, done: false });
        }
        let Some(push) = &mut self.notices.push else { return false };
        push.until = now + SCROLL_END;
        (push.side, push.up) = (push.side + side, push.up + up);
        if push.done {
            return true;
        }
        if let Some(id) = push.row {
            // Pushed to the left, the row goes to the left.
            self.notices.slide = Some((id, -push.side));
            if push.side.abs() > SLID {
                push.done = true;
                self.let_go_of_row();
            }
            self.draw();
        } else if push.up > PUSH || push.side.abs() > PUSH {
            push.done = true;
            self.put_card_away();
        } else if push.up < -PUSH {
            push.done = true;
            self.open_messages();
        }
        true
    }

    /// Far enough, it goes. Else it is back in its place.
    pub fn let_go_of_row(&mut self) {
        if let Some((id, _)) = self.notices.slide.take().filter(|(_, far)| far.abs() >= SLID) {
            self.put_away(id);
        }
        self.draw();
    }

    pub fn right_click(&mut self) {
        match self.pointed_message() {
            Some(id) => self.put_away(id),
            None => self.put_card_away(),
        }
    }

    /// A finger has pushed this message so far, in points. Its sender may have taken it back meanwhile: then
    /// the finger holds nothing any more, whatever comes next.
    pub fn fold_card(&mut self, id: u32, far: f64) {
        if self.shows(id) {
            self.motion.notice.hold((1.0 - far / FOLD).max(0.0));
            self.draw();
        }
    }

    fn shows(&self, id: u32) -> bool {
        self.notices.stage.shown().is_some_and(|n| n.id == id)
    }

    /// Far enough, it goes. Else `show_card` brings it back.
    pub fn let_go_of_card(&mut self, id: u32) {
        if self.shows(id) && self.motion.notice.value < FOLDED {
            let out = self.notices.stage.put_away(id);
            self.notices.settle(out);
        }
    }

    /// The function `notifications`.
    pub fn call_notices(&mut self, words: &str) -> Result<String, String> {
        let words: Vec<&str> = words.split_whitespace().collect();
        let stage = &mut self.notices.stage;
        let shown = stage.shown().map(|n| n.id);
        let number = |text: &str| text.parse::<u32>().map_err(|_| format!("{text} is no number"));
        let out = match words[..] {
            [] => return Ok(format!("{} new, {} kept", stage.unseen(), stage.list().len())),
            ["open"] => {
                self.come_here();
                self.open_messages();
                return Ok("ok".into());
            }
            ["quiet", how] => {
                let minutes = how.parse().ok().filter(|m| (0.0..=1440.0).contains(m));
                match (how, minutes) {
                    ("on" | "off", _) => self.set_quiet(how == "on", None),
                    (_, Some(minutes)) => self.set_quiet(true, Some(minutes)),
                    _ => return Err("quiet takes on, off or minutes, up to a day".into()),
                }
                self.draw();
                return Ok("ok".into());
            }
            ["clear"] => stage.clear(),
            ["close"] => stage.put_away(shown.ok_or("nothing shows")?),
            ["press", id, key] => {
                let out = stage.press(number(id)?, key);
                if out.is_empty() {
                    return Err("nobody waits for that".into());
                }
                out
            }
            _ => return Err("takes open, clear, close, press NUMBER BUTTON, quiet or nothing".into()),
        };
        self.notices.settle(out);
        self.draw();
        Ok("ok".into())
    }

    /// For the function `state`. Never a word of what they say.
    pub fn notices_state(&self) -> serde_json::Value {
        let (notices, stage) = (&self.notices, &self.notices.stage);
        serde_json::json!({
            "ours": notices.ours,
            "shown": stage.shown().map(|n| n.id),
            "seen": (self.motion.notice.value * 1000.0).round() / 1000.0,
            "waiting": stage.waiting(),
            "new": stage.unseen(),
            "quiet": match (notices.quiet_until, stage.quiet) {
                (Some(_), _) => "hour",
                (None, quiet) => if quiet { "on" } else { "off" },
            },
            "kept": stage.list().iter().map(|e| e.0.id).collect::<Vec<_>>(),
            "pictures": notices.pictures.keys().collect::<Vec<_>>(),
        })
    }
}
