//! Messages from other programs: which one is on the island, which ones wait, and which are only kept.
//!
//! Nothing here draws or talks to anybody. `post.rs` brings the messages and tells their senders how they
//! ended; `notices.rs` shows them. The rules, in short:
//! - One at a time, in the order they came. Urgent ones go first.
//! - Most wait for a pause in what you do, but not longer than [`LONGEST`].
//! - A question (it has buttons and never ends by itself) and an urgent one stay until you did something.
//!   They step aside for others that only pass, and come back.
//! - Every message is kept in the list, and its sender hears exactly once how it ended.
//!
//! Learned from kumaUI, yami and drip, see THIRD-PARTY.md.

use std::collections::VecDeque;

use crate::whose::Whose;

/// So many at most wait behind the one that shows. Older ones are only in the list then.
pub const WAITING: usize = 3;
/// So many are kept in the list.
pub const KEPT: usize = 100;
/// It waits this many seconds for a pause, then it comes anyway.
pub const LONGEST: f64 = 8.0;
/// The pointer keeps it, but not for longer than this: maybe it only lies there.
pub const HELD: f64 = 60.0;
/// After the pointer left it stays at least this long.
const LEFT: f64 = 1.5;
/// The shortest and longest time a message shows, in seconds, whatever its sender wants.
const TIME: (f64, f64) = (3.0, 10.0);
/// So many letters are read in the usual time. Each second more is for the second number.
const READ: (usize, f64) = (60, 30.0);

/// What a program wants you to know.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notice {
    pub id: u32,
    /// When it came, in seconds as the computer counts them.
    pub at: i64,
    /// The sender's address on the bus. Only it gets answers.
    pub sender: String,
    pub program: String,
    /// The name of an icon.
    pub icon: String,
    /// To find the sender's window.
    pub whose: Whose,
    pub title: String,
    pub body: String,
    /// What the sender calls each button, and what is written on it.
    pub buttons: Vec<(String, String)>,
    /// A click on the message itself means something to the sender.
    pub clickable: bool,
    pub urgent: bool,
    /// Milliseconds. 0 is never, less is up to us.
    pub expire: i32,
    /// Not for the list.
    pub transient: bool,
    /// Only for the list: you do not want to see this program's messages.
    pub listed_only: bool,
    /// Pressing a button does not end it.
    pub resident: bool,
    /// The sender still listens, and has not heard that it ended.
    pub alive: bool,
}

/// What the sender has to hear.
#[derive(Clone, Debug, PartialEq)]
pub enum Out {
    /// It ended: 1 its time was over, 2 you put it away, 3 the sender did.
    Closed(u32, u32),
    Pressed(u32, String),
}

/// What else goes on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// The panel is open. It has the list.
    pub open: bool,
    /// Something of the island's own, such as the volume, is in its place.
    pub covered: bool,
    pub fullscreen: bool,
    /// Nobody types or moves the pointer right now.
    pub pause: bool,
}

struct Shown {
    id: u32,
    /// Seconds it still has. One that stays steps aside after them, if somebody waits.
    left: f64,
    /// Up to here they are counted, and whether they go on.
    counted: f64,
    runs: bool,
    /// The pointer is on it since then.
    held: Option<f64>,
}

/// The one that shows, the ones that wait, and the list.
pub struct Stage {
    /// Newest first, with the time each came and whether you have seen it.
    list: Vec<(Notice, f64, bool)>,
    waiting: VecDeque<u32>,
    shown: Option<Shown>,
    /// How long one usually shows.
    pub seconds: f64,
    /// Do not disturb.
    pub quiet: bool,
}

impl Notice {
    /// Somebody waits for an answer.
    pub fn is_question(&self) -> bool {
        self.alive && self.expire == 0 && !self.buttons.is_empty()
    }

    /// It does not leave by itself.
    pub fn stays(&self) -> bool {
        self.urgent || self.is_question()
    }

    /// How long it shows, when one usually shows for `usual` seconds. None: it stays.
    pub fn seconds(&self, usual: f64) -> Option<f64> {
        if self.stays() {
            return None;
        }
        Some(match self.expire {
            0 => TIME.1.max(usual),
            1.. => (self.expire as f64 / 1000.0).clamp(TIME.0, TIME.1),
            _ => {
                let letters = self.title.chars().count() + self.body.chars().count();
                let more = letters.saturating_sub(READ.0) as f64 / READ.1;
                (usual + more).min(TIME.1.max(usual))
            }
        })
    }
}

impl Shown {
    /// Take off the time that has gone by since the last look.
    fn count(&mut self, now: f64) {
        if self.runs {
            self.left -= (now - self.counted).max(0.0);
        }
        self.counted = now;
    }

    fn is_over(&self) -> bool {
        self.left <= 1e-6
    }

    fn is_held(&self, now: f64) -> bool {
        self.held.is_some_and(|since| now < since + HELD)
    }
}

impl Stage {
    pub fn new(seconds: f64) -> Stage {
        Stage { list: vec![], waiting: VecDeque::new(), shown: None, seconds, quiet: false }
    }

    pub fn get(&self, id: u32) -> Option<&Notice> {
        self.list.iter().find(|e| e.0.id == id).map(|e| &e.0)
    }

    /// The one that shows.
    pub fn shown(&self) -> Option<&Notice> {
        self.get(self.shown.as_ref()?.id)
    }

    /// Has nobody seen the end of this one yet? It is on the island, or will come.
    pub fn awaits(&self, id: u32) -> bool {
        self.waiting.contains(&id) || self.shown.as_ref().is_some_and(|s| s.id == id)
    }

    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }

    /// Is there one that would come at the next pause?
    pub fn wants_pause(&self) -> bool {
        self.waiting.iter().any(|id| !self.stays(*id))
    }

    /// How many neither were on the island nor in the list while you looked at it.
    pub fn unseen(&self) -> usize {
        self.list.iter().filter(|e| !e.2).count()
    }

    pub fn list(&self) -> &[(Notice, f64, bool)] {
        &self.list
    }

    /// Did something come that should have been seen and was not?
    pub fn missed(&self) -> bool {
        !self.quiet && self.list.iter().any(|e| !e.2 && !e.0.listed_only)
    }

    /// Bring one from the list onto the island again.
    pub fn show_again(&mut self, id: u32, now: f64) {
        if self.get(id).is_none() {
            return;
        }
        if let Some(other) = self.shown.take().filter(|s| s.id != id) {
            self.waiting.push_front(other.id);
        }
        self.bring_on(id, now);
    }

    /// Somebody looks at the list.
    pub fn see_all(&mut self) {
        self.list.iter_mut().for_each(|e| e.2 = true);
    }

    /// The time it gets when it comes on. One that stays gets as much before it steps aside.
    fn time_of(&self, id: u32) -> f64 {
        self.get(id).and_then(|n| n.seconds(self.seconds)).unwrap_or(self.seconds)
    }

    fn stays(&self, id: u32) -> bool {
        self.get(id).is_some_and(|n| n.stays())
    }

    fn is_urgent(&self, id: u32) -> bool {
        self.get(id).is_some_and(|n| n.urgent)
    }

    /// A new message, or a new version of one with the same number.
    pub fn arrive(&mut self, notice: Notice, now: f64) -> Vec<Out> {
        let id = notice.id;
        self.list.retain(|e| e.0.id != id);
        self.list.insert(0, (notice, now, false));
        let mut out = vec![];
        while self.list.len() > KEPT {
            let oldest = self.list[KEPT].0.id;
            out.extend(self.remove(oldest, 1));
        }
        let time = self.time_of(id);
        if let Some(shown) = self.shown.as_mut().filter(|s| s.id == id) {
            shown.count(now);
            shown.left = time;
            return out;
        }
        if self.get(id).is_some_and(|n| n.listed_only) || (self.quiet && !self.stays(id)) {
            self.waiting.retain(|other| *other != id);
        } else if !self.waiting.contains(&id) {
            self.waiting.push_back(id);
        }
        let passing = |stage: &Stage| stage.waiting.iter().filter(|w| !stage.stays(**w)).count();
        while passing(self) > WAITING {
            let oldest = self.waiting.iter().position(|w| !self.stays(*w));
            oldest.map(|n| self.waiting.remove(n));
        }
        out
    }

    /// Look at the clock: what leaves, and what comes on.
    pub fn tick(&mut self, now: f64, moment: Moment) -> Vec<Out> {
        let mut out = vec![];
        // The panel has all of it, and a film is not disturbed. What still matters comes back afterwards.
        let urgent = self.shown().is_some_and(|n| n.urgent);
        if (moment.open || (moment.fullscreen && !urgent))
            && let Some(shown) = self.shown.take()
        {
            self.waiting.push_front(shown.id);
        }
        if moment.open || self.quiet {
            let mut waiting = std::mem::take(&mut self.waiting);
            waiting.retain(|id| self.stays(*id));
            self.waiting = waiting;
        }
        if let Some(shown) = &mut self.shown {
            shown.count(now);
            shown.runs = !moment.covered && !shown.is_held(now);
            let (id, over) = (shown.id, shown.is_over() && shown.runs);
            if over && !self.stays(id) {
                self.shown = None;
                out = self.expire(id);
            } else if over && let Some(next) = self.choose(now, moment, Some(id)) {
                self.waiting.push_front(id);
                self.bring_on(next, now);
            }
        }
        if self.shown.is_none()
            && let Some(next) = self.choose(now, moment, None)
        {
            self.bring_on(next, now);
        }
        out
    }

    fn bring_on(&mut self, id: u32, now: f64) {
        self.waiting.retain(|other| *other != id);
        self.list.iter_mut().filter(|e| e.0.id == id).for_each(|e| e.2 = true);
        self.shown = Some(Shown { id, left: self.time_of(id), counted: now, runs: true, held: None });
    }

    /// From when on it may come. None: not in this moment.
    fn ready(&self, id: u32, moment: Moment) -> Option<f64> {
        let (notice, came, _) = self.list.iter().find(|e| e.0.id == id)?;
        let kept_out = moment.open || moment.covered || (moment.fullscreen && !notice.urgent);
        match notice.stays() || moment.pause {
            _ if kept_out => None,
            true => Some(*came),
            false => Some(came + LONGEST),
        }
    }

    /// Those that may take the place of `instead_of`. Two that stay must not take turns for ever.
    fn candidates(&self, instead_of: Option<u32>) -> impl Iterator<Item = u32> {
        let urgent = instead_of.is_some_and(|id| self.is_urgent(id));
        let all = self.waiting.iter().copied();
        all.filter(move |id| instead_of.is_none() || !self.stays(*id) || (self.is_urgent(*id) && !urgent))
    }

    fn choose(&self, now: f64, moment: Moment, instead_of: Option<u32>) -> Option<u32> {
        let ready = |id: &u32| self.ready(*id, moment).is_some_and(|from| from <= now);
        let first = self.candidates(instead_of).filter(|id| self.is_urgent(*id)).find(ready);
        first.or_else(|| self.candidates(instead_of).find(ready))
    }

    /// When to look again, if nothing else happens.
    pub fn next(&self, now: f64, moment: Moment) -> f64 {
        let soonest = |instead_of| {
            let all = self.candidates(instead_of).filter_map(|id| self.ready(id, moment));
            all.fold(f64::MAX, f64::min).max(now)
        };
        let Some(shown) = &self.shown else { return soonest(None) };
        if moment.covered {
            return f64::MAX;
        }
        if let Some(since) = shown.held.filter(|_| shown.is_held(now)) {
            return since + HELD;
        }
        let end = shown.counted + shown.left.max(0.0);
        if self.stays(shown.id) { soonest(Some(shown.id)).max(end) } else { end }
    }

    /// The pointer came onto the message, or left it.
    pub fn hold(&mut self, yes: bool, now: f64) {
        let Some(shown) = &mut self.shown else { return };
        if yes == shown.held.is_some() {
            return;
        }
        shown.count(now);
        shown.held = yes.then_some(now);
        shown.runs = !yes;
        if !yes {
            shown.left = shown.left.max(LEFT);
        }
    }

    /// Its time is over. In the list it can still be clicked, unless the sender set the time.
    fn expire(&mut self, id: u32) -> Vec<Out> {
        let Some(entry) = self.list.iter_mut().find(|e| e.0.id == id) else { return vec![] };
        if entry.0.transient {
            return self.remove(id, 1);
        }
        let ends = entry.0.expire > 0 && std::mem::take(&mut entry.0.alive);
        if ends { vec![Out::Closed(id, 1)] } else { vec![] }
    }

    fn remove(&mut self, id: u32, why: u32) -> Vec<Out> {
        let Some(n) = self.list.iter().position(|e| e.0.id == id) else { return vec![] };
        let (notice, ..) = self.list.remove(n);
        self.waiting.retain(|other| *other != id);
        self.shown.take_if(|s| s.id == id);
        if notice.alive { vec![Out::Closed(id, why)] } else { vec![] }
    }

    /// You are done with it.
    pub fn put_away(&mut self, id: u32) -> Vec<Out> {
        self.remove(id, 2)
    }

    /// Its sender takes it back.
    pub fn withdraw(&mut self, id: u32) -> Vec<Out> {
        self.remove(id, 3)
    }

    /// A button, or "default" for the message itself.
    pub fn press(&mut self, id: u32, key: &str) -> Vec<Out> {
        let Some(notice) = self.get(id).filter(|n| n.alive) else { return vec![] };
        if !(key == "default" && notice.clickable || notice.buttons.iter().any(|b| b.0 == key)) {
            return vec![];
        }
        let mut out = vec![Out::Pressed(id, key.into())];
        if !notice.resident {
            out.extend(self.put_away(id));
        }
        out
    }

    /// Away with all of them. Everybody who still waits hears it.
    pub fn clear(&mut self) -> Vec<Out> {
        let all: Vec<u32> = self.list.iter().map(|e| e.0.id).collect();
        all.into_iter().flat_map(|id| self.put_away(id)).collect()
    }

    /// Which process this sender is.
    pub fn know(&mut self, sender: &str, processes: &[i32]) {
        for (notice, ..) in self.list.iter_mut().filter(|e| e.0.sender == sender) {
            notice.whose.processes = processes.into();
        }
    }

    /// This sender left the bus. Its messages stay, but nobody would hear an answer.
    pub fn gone(&mut self, sender: &str, now: f64) {
        let asked = self.shown().is_some_and(|n| n.sender == sender && n.is_question());
        for (notice, ..) in self.list.iter_mut().filter(|e| e.0.sender == sender) {
            notice.alive = false;
        }
        // A question may have been there for hours. As a mere message it still gets its time.
        if let (true, Some(shown)) = (asked, &mut self.shown) {
            shown.count(now);
            shown.left = shown.left.max(self.seconds);
        }
    }
}

/// Tags that programs send. Everything else in angle brackets is what somebody wrote.
const TAGS: [&str; 9] = ["b", "i", "u", "a", "img", "br", "p", "span", "tt"];

/// Text from another program as one plain line of at most `most` letters.
pub fn plain(text: &str, most: usize) -> String {
    // Megabytes are not worth looking through.
    let mut end = text.len().min(most * 8 + 1000);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut rest = &text[..end];
    let mut out = String::new();
    while let Some(at) = rest.find('<') {
        let (before, tag) = rest.split_at(at);
        out.push_str(before);
        let inside = tag[1..].split('>').next().unwrap_or("");
        let name = inside.trim_start_matches('/').split(|c: char| !c.is_ascii_alphanumeric()).next();
        let is_tag = tag.len() > inside.len() + 1
            && name.is_some_and(|n| TAGS.contains(&n.to_ascii_lowercase().as_str()));
        if is_tag {
            if name.is_some_and(|n| ["br", "p"].contains(&n.to_ascii_lowercase().as_str())) {
                out.push(' ');
            }
            rest = &tag[inside.len() + 2..];
        } else {
            out.push('<');
            rest = &tag[1..];
        }
    }
    out.push_str(rest);
    // The last one last: "&amp;lt;" is the text "&lt;".
    for (code, letter) in
        [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&apos;", "'"), ("&#39;", "'"), ("&amp;", "&")]
    {
        out = out.replace(code, letter);
    }
    // Letters that turn the direction of all that follows could make one text look like another.
    let turns = |c: char| ('\u{202a}'..='\u{202e}').contains(&c) || ('\u{2066}'..='\u{2069}').contains(&c);
    let words: Vec<String> = out
        .split_whitespace()
        .map(|word| word.chars().filter(|c| !c.is_control() && !turns(*c)).collect::<String>())
        .filter(|word| !word.is_empty())
        .collect();
    let line = words.join(" ");
    if line.chars().count() <= most {
        return line;
    }
    line.chars().take(most.saturating_sub(1)).collect::<String>().trim_end().to_string() + "…"
}

#[cfg(test)]
mod tests {
    use super::*;

    const FREE: Moment = Moment { open: false, covered: false, fullscreen: false, pause: true };

    fn note(id: u32) -> Notice {
        Notice {
            id,
            sender: ":1.7".into(),
            title: format!("n{id}"),
            expire: -1,
            alive: true,
            ..Default::default()
        }
    }
    fn question(id: u32) -> Notice {
        Notice { buttons: vec![("yes".into(), "Yes".into())], expire: 0, ..note(id) }
    }
    fn urgent(id: u32) -> Notice {
        Notice { urgent: true, ..note(id) }
    }
    /// A stage where these arrived at 0, and what shows then.
    fn with(all: Vec<Notice>) -> Stage {
        let mut stage = Stage::new(5.0);
        all.into_iter().for_each(|n| drop(stage.arrive(n, 0.0)));
        stage.tick(0.0, FREE);
        stage
    }
    fn shown(stage: &Stage) -> u32 {
        stage.shown().map_or(0, |n| n.id)
    }

    #[test]
    fn one_after_the_other_in_order() {
        let mut s = with(vec![note(1), note(2)]);
        assert_eq!((shown(&s), s.waiting()), (1, 1));
        s.tick(4.9, FREE);
        assert_eq!(shown(&s), 1);
        s.tick(5.0, FREE);
        assert_eq!((shown(&s), s.next(5.0, FREE)), (2, 10.0));
        s.tick(10.0, FREE);
        assert_eq!((shown(&s), s.next(10.0, FREE), s.list().len(), s.unseen()), (0, f64::MAX, 2, 0));
    }

    #[test]
    fn it_waits_for_a_pause_but_not_for_ever() {
        let busy = Moment { pause: false, ..FREE };
        let mut s = Stage::new(5.0);
        s.arrive(note(1), 0.0);
        s.tick(0.0, busy);
        assert_eq!((shown(&s), s.next(0.0, busy)), (0, LONGEST));
        s.tick(LONGEST, busy);
        assert_eq!(shown(&s), 1);
        for now in [urgent(2), question(3)] {
            let (mut s, id) = (Stage::new(5.0), now.id);
            s.arrive(now, 0.0);
            s.tick(0.0, busy);
            assert_eq!(shown(&s), id, "these do not wait");
        }
    }

    #[test]
    fn over_fullscreen_only_what_is_urgent() {
        let film = Moment { fullscreen: true, ..FREE };
        let mut s = Stage::new(5.0);
        s.arrive(note(1), 0.0);
        s.tick(99.0, film);
        assert_eq!((shown(&s), s.next(99.0, film)), (0, f64::MAX), "and no waking up for it");
        s.arrive(urgent(2), 99.0);
        s.tick(99.0, film);
        assert_eq!(shown(&s), 2);
    }

    #[test]
    fn a_film_that_begins_sends_it_back_for_later() {
        let film = Moment { fullscreen: true, ..FREE };
        let mut s = with(vec![note(1), note(2)]);
        s.tick(1.0, film);
        assert_eq!((shown(&s), s.waiting()), (0, 2));
        s.arrive(urgent(3), 2.0);
        s.tick(2.0, film);
        assert_eq!(shown(&s), 3, "nothing stands in its way");
        s.put_away(3);
        s.tick(500.0, FREE);
        s.tick(504.0, FREE);
        assert_eq!(shown(&s), 1, "in its old place, with a whole time");
    }

    #[test]
    fn an_open_panel_has_the_list_instead() {
        let open = Moment { open: true, ..FREE };
        let mut s = with(vec![note(1), note(2), question(3)]);
        s.tick(1.0, open);
        assert_eq!((shown(&s), s.waiting()), (0, 1), "only the question comes back");
        s.tick(2.0, FREE);
        assert_eq!(shown(&s), 3);
    }

    #[test]
    fn the_volume_goes_first_and_takes_no_time_away() {
        let covered = Moment { covered: true, ..FREE };
        let mut s = with(vec![note(1)]);
        s.tick(2.0, covered);
        s.tick(60.0, covered);
        assert_eq!((shown(&s), s.next(60.0, covered)), (1, f64::MAX));
        s.tick(61.0, FREE);
        s.tick(63.9, FREE);
        assert_eq!(shown(&s), 1);
        s.tick(64.1, FREE);
        assert_eq!(shown(&s), 0);
    }

    #[test]
    fn the_pointer_holds_it_and_a_forgotten_one_does_not() {
        let mut s = with(vec![note(1)]);
        s.hold(true, 4.0);
        s.tick(30.0, FREE);
        assert_eq!(shown(&s), 1);
        s.hold(false, 30.0);
        s.tick(31.4, FREE);
        assert_eq!(shown(&s), 1, "a moment to come back");
        s.tick(31.6, FREE);
        assert_eq!(shown(&s), 0);
        let mut s = with(vec![note(1)]);
        s.hold(true, 0.0);
        s.tick(HELD, FREE);
        assert_eq!((shown(&s), s.next(HELD, FREE)), (1, HELD + 5.0));
        s.tick(HELD + 5.0, FREE);
        assert_eq!(shown(&s), 0);
    }

    #[test]
    fn a_question_steps_aside_and_comes_back() {
        let mut s = with(vec![question(1), note(2), question(3)]);
        s.tick(5.0, FREE);
        assert_eq!(shown(&s), 2);
        s.tick(10.0, FREE);
        assert_eq!(shown(&s), 1);
        s.tick(500.0, FREE);
        assert_eq!((shown(&s), s.waiting()), (1, 1), "two questions do not take turns for ever");
        assert_eq!(s.next(500.0, FREE), f64::MAX);
    }

    #[test]
    fn urgent_ones_go_first_and_stay() {
        let mut s = with(vec![note(1), note(2)]);
        s.arrive(urgent(3), 1.0);
        s.tick(5.0, FREE);
        assert_eq!(shown(&s), 3);
        s.tick(10.0, FREE);
        assert_eq!(shown(&s), 2);
        s.tick(15.0, FREE);
        s.tick(900.0, FREE);
        assert_eq!(shown(&s), 3);
    }

    #[test]
    fn a_flood_leaves_a_few_and_a_list() {
        let s = with((1..=250).map(note).collect());
        assert_eq!((shown(&s), s.waiting()), (248, WAITING - 1), "the newest ones");
        assert_eq!((s.list().len(), s.unseen()), (KEPT, KEPT - 1));
    }

    #[test]
    fn everybody_hears_once_how_it_ended() {
        // The sender gave no time: it can be clicked in the list, so it has not ended.
        let mut s = with(vec![note(1)]);
        assert_eq!(s.tick(5.0, FREE), []);
        assert_eq!(s.put_away(1), [Out::Closed(1, 2)]);
        assert_eq!((s.put_away(1), s.list().len()), (vec![], 0));
        // It gave one.
        let mut s = with(vec![Notice { expire: 4000, ..note(1) }]);
        assert_eq!(s.tick(4.0, FREE), [Out::Closed(1, 1)]);
        assert_eq!((s.list().len(), s.put_away(1)), (1, vec![]));
        // It wants no trace.
        let mut s = with(vec![Notice { transient: true, ..note(1) }]);
        assert_eq!((s.tick(5.0, FREE), s.list().len()), (vec![Out::Closed(1, 1)], 0));
        // Pushed out of the list, cleared, called back.
        let mut s = with((1..=KEPT as u32).map(note).collect());
        assert_eq!(s.arrive(note(1000), 1.0), [Out::Closed(1, 1)]);
        assert_eq!(s.withdraw(50), [Out::Closed(50, 3)]);
        assert_eq!(s.clear().len(), KEPT - 1);
        assert_eq!((shown(&s), s.waiting(), s.unseen()), (0, 0, 0));
    }

    #[test]
    fn a_press_answers_and_ends_it() {
        let mut s = with(vec![question(1)]);
        assert_eq!(s.press(1, "no such"), []);
        assert_eq!(s.press(1, "yes"), [Out::Pressed(1, "yes".into()), Out::Closed(1, 2)]);
        assert_eq!((shown(&s), s.press(1, "yes")), (0, vec![]));
        let mut s = with(vec![Notice { resident: true, ..question(1) }]);
        assert_eq!(s.press(1, "yes"), [Out::Pressed(1, "yes".into())]);
        assert_eq!(shown(&s), 1);
    }

    #[test]
    fn nobody_waits_for_an_answer_any_more() {
        let mut s = with(vec![question(1)]);
        s.arrive(urgent(2), 1.0);
        s.gone(":1.7", 1.0);
        assert_eq!((s.press(1, "yes"), s.shown().unwrap().stays()), (vec![], false));
        s.tick(6.0, FREE);
        assert_eq!(shown(&s), 2);
        s.tick(99.0, FREE);
        assert_eq!(shown(&s), 2, "urgent ones stay even so");
        // Most senders leave at once. That gives their message no more time.
        let mut s = with(vec![note(1)]);
        s.gone(":1.7", 4.0);
        s.tick(5.0, FREE);
        assert_eq!(shown(&s), 0);
    }

    #[test]
    fn a_new_version_takes_the_old_ones_place() {
        let mut s = with(vec![note(1), note(2)]);
        assert_eq!(s.arrive(Notice { title: "new".into(), ..note(1) }, 4.0), []);
        assert_eq!((s.shown().unwrap().title.as_str(), s.list().len(), s.waiting()), ("new", 2, 1));
        s.tick(8.9, FREE);
        assert_eq!(shown(&s), 1, "with a whole time of its own");
        s.tick(9.0, FREE);
        assert_eq!(shown(&s), 2);
        // One that waits keeps its place in the line.
        let mut s = with(vec![note(1), note(2), note(3)]);
        s.arrive(note(2), 1.0);
        s.tick(5.0, FREE);
        assert_eq!((shown(&s), s.waiting()), (2, 1));
    }

    #[test]
    fn quiet_keeps_all_but_the_urgent_and_the_questions_in_the_list() {
        let mut s = Stage::new(5.0);
        s.quiet = true;
        s.arrive(note(1), 0.0);
        s.tick(0.0, FREE);
        assert_eq!((shown(&s), s.unseen(), s.waiting()), (0, 1, 0));
        s.quiet = false;
        s.tick(1.0, FREE);
        assert_eq!(shown(&s), 0, "nothing is played back");
        s.quiet = true;
        s.arrive(question(2), 1.0);
        s.tick(1.0, FREE);
        assert_eq!(shown(&s), 2);
    }

    #[test]
    fn only_what_you_could_not_see_is_missed() {
        let mut s = with(vec![note(1), note(2)]);
        assert!(s.missed(), "the second one waits");
        s.tick(5.0, FREE);
        assert!(!s.missed());
        s.arrive(Notice { listed_only: true, ..note(3) }, 6.0);
        assert_eq!((s.missed(), s.unseen()), (false, 1), "you never want to see it");
        s.quiet = true;
        s.arrive(note(4), 6.0);
        assert!(!s.missed(), "quiet is quiet");
        s.quiet = false;
        assert!(s.missed(), "and then it says that something came");
        s.see_all();
        assert_eq!((s.missed(), s.unseen()), (false, 0));
    }

    #[test]
    fn one_from_the_list_comes_back_out() {
        let mut s = with(vec![note(1), question(2)]);
        s.tick(5.0, FREE);
        s.quiet = true;
        s.show_again(1, 100.0);
        s.tick(100.0, Moment { pause: false, ..FREE });
        assert_eq!((shown(&s), s.waiting()), (1, 1), "at once, and the other one waits again");
        s.tick(105.0, FREE);
        assert_eq!(shown(&s), 2);
        s.show_again(77, 105.0);
        assert_eq!(shown(&s), 2, "there is no such one");
    }

    #[test]
    fn time_to_read_it() {
        let seconds = |expire, body: &str| Notice { expire, body: body.into(), ..note(1) }.seconds(5.0);
        assert_eq!(
            (seconds(-1, "short"), seconds(1, ""), seconds(600_000, "")),
            (Some(5.0), Some(3.0), Some(10.0))
        );
        assert_eq!(seconds(0, "never, but nobody asks anything"), Some(10.0));
        let long = seconds(-1, &"word ".repeat(40)).unwrap();
        assert!((7.0..=10.0).contains(&long), "{long}");
        assert_eq!((urgent(1).seconds(5.0), question(1).seconds(5.0)), (None, None));
    }

    #[test]
    fn text_from_strangers() {
        for (sent, seen) in [
            ("<b>Bold</b> and <a href=\"x\">a link</a>", "Bold and a link"),
            ("one<br/>two\n\n  three\t", "one two three"),
            ("1 < 2 & 3 > 2", "1 < 2 & 3 > 2"),
            ("a <- b, x<y", "a <- b, x<y"),
            ("&amp;lt; &lt;b&gt; &quot;hi&quot; &#39;", "&lt; <b> \"hi\" '"),
            ("<b>never closed", "never closed"),
            ("<i", "<i"),
            ("\u{7}bell\u{202e}", "bell"),
            ("", ""),
        ] {
            assert_eq!(plain(sent, 100), seen, "{sent}");
        }
        assert_eq!(plain("äöüäöü", 4), "äöü…");
        assert_eq!(plain(&"<b>x</b>".repeat(2_000_000), 5).chars().count(), 5);
    }
}
