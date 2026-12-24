//! Notifications on the island: taking them in, showing them, and what your hands do with them.
//! `post.rs` talks with the programs that send them, `notice.rs` has the rules.

use std::collections::HashMap;

use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Proxy, QueueHandle};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::ExtIdleNotificationV1;
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::ExtIdleNotifierV1;

use crate::app::App;
use crate::card::{self, Card, Part};
use crate::notice::{Moment, Out, Stage};
use crate::post::{Event, Picture, Post};
use crate::{umbriel, whose};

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

/// Two fingers that began on a message. Until they stop, they do nothing else.
struct Push {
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
        self.pictures.retain(|id, _| list.iter().any(|e| e.0.id == *id));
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
        if !settings.enabled {
            let out = self.notices.stage.clear();
            self.notices.settle(out);
            (self.notices.post, self.notices.ours) = (None, false);
        } else if self.notices.post.is_none() {
            let problem = |e: &std::io::Error| eprintln!("island: no notifications: {e}");
            self.notices.post = Post::start().inspect_err(problem).ok();
        }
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
        let moment = self.moment();
        let out = self.notices.stage.tick(now, moment);
        if !out.is_empty() {
            self.notices.settle(out);
        }
        self.notices.stage.hold(self.input.is_over() || self.touch.is_some(), now);
        let seconds = self.config.notifications.pause;
        let wanted = seconds > 0.0 && !moment.open && !moment.fullscreen && self.notices.stage.wants_pause();
        self.notices.watch_for_pause(wanted, seconds, &self.qh);
        self.show_card(moment, now);
        self.notices.stage.next(now, moment)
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
        let mut window = None;
        let out = match part {
            Part::Cross => stage.put_away(id),
            Part::Button(n) => match notice.buttons.get(n).map(|b| b.0.clone()) {
                Some(key) => stage.press(id, &key),
                None => vec![],
            },
            Part::Body => {
                // Programs cannot come forward by themselves on Wayland, so we fetch the window.
                let found = whose::window(&self.umbriel.by_use(), &notice.whose, &notice.title);
                window = found.map(|w| w.id.clone());
                match stage.press(id, "default") {
                    out if out.is_empty() => stage.put_away(id), // the click means nothing to its sender
                    out => out,
                }
            }
        };
        self.notices.settle(out);
        if let Some(Err(problem)) = window.map(|w| umbriel::go_to(&w)) {
            eprintln!("island: cannot go to the window: {problem}");
        }
        self.draw();
        true
    }

    /// Away with the one that shows.
    pub fn put_card_away(&mut self) {
        if let Some(id) = self.notices.stage.shown().map(|n| n.id).filter(|_| self.has_card()) {
            let out = self.notices.stage.put_away(id);
            self.notices.settle(out);
            self.draw();
        }
    }

    /// Two fingers on the touchpad. True if they are for a message.
    pub fn scroll_card(&mut self, side: f64, up: f64) -> bool {
        let now = self.now();
        if self.notices.push.as_ref().is_none_or(|p| now > p.until) {
            // A wheel is for the volume, as always.
            let ours = self.has_card() && !self.input.wheel;
            self.notices.push = ours.then_some(Push { until: 0.0, side: 0.0, up: 0.0, done: false });
        }
        let Some(push) = &mut self.notices.push else { return false };
        push.until = now + SCROLL_END;
        (push.side, push.up) = (push.side + side, push.up + up);
        if !push.done && (push.up > PUSH || push.side.abs() > PUSH) {
            push.done = true;
            self.put_card_away();
        }
        true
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
            ["clear"] => stage.clear(),
            ["close"] => stage.put_away(shown.ok_or("nothing shows")?),
            ["press", id, key] => {
                let out = stage.press(number(id)?, key);
                if out.is_empty() {
                    return Err("nobody waits for that".into());
                }
                out
            }
            _ => return Err("takes clear, close, press NUMBER BUTTON or nothing".into()),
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
            "kept": stage.list().iter().map(|e| e.0.id).collect::<Vec<_>>(),
            "pictures": notices.pictures.keys().collect::<Vec<_>>(),
        })
    }
}
