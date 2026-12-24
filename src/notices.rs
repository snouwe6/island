//! Notifications on the island: taking them in, showing them, and what your hands do with them.
//! `post.rs` talks with the programs that send them, `notice.rs` has the rules.

use std::collections::HashMap;

use crate::app::App;
use crate::notice::{Moment, Out, Stage};
use crate::post::{Event, Picture, Post};

pub struct Notices {
    post: Option<Post>,
    /// We are the one who gets them, and not another program.
    pub ours: bool,
    pub stage: Stage,
    /// Pictures that came with them, by number.
    pub pictures: HashMap<u32, Picture>,
}

impl Notices {
    pub fn new() -> Notices {
        Notices { post: None, ours: false, stage: Stage::new(5.0), pictures: HashMap::new() }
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
}

impl App {
    /// Begin or stop being the notification server, as the settings say.
    pub fn set_up_notices(&mut self) {
        let settings = &self.config.notifications;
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
    }

    fn moment(&self) -> Moment {
        let covered = self.messages.shown().is_some();
        Moment { open: self.is_open(), covered, fullscreen: self.hidden, pause: true }
    }

    /// Let messages come and go. Returns when to look again.
    pub fn notice_alarm(&mut self, now: f64) -> f64 {
        let moment = self.moment();
        let out = self.notices.stage.tick(now, moment);
        if !out.is_empty() {
            self.notices.settle(out);
        }
        self.notices.stage.next(now, moment)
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
            "waiting": stage.waiting(),
            "new": stage.unseen(),
            "kept": stage.list().iter().map(|e| e.0.id).collect::<Vec<_>>(),
            "pictures": notices.pictures.keys().collect::<Vec<_>>(),
        })
    }
}
