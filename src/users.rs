//! What the island does with those who listen or watch: the marks, their names, and the way to them.
//! `watched.rs` finds them.

use crate::app::App;
use crate::config;
use crate::layout::Layout;
use crate::umbriel;
use crate::watched::{Kind, Use};
use crate::whose::{self, Whose};

/// Those that are wanted, each kind's first one before all others: the marks stand above the first names.
fn in_order(all: Vec<Use>, settings: &config::Watched) -> (Vec<Use>, Vec<Kind>) {
    let wanted = |u: &Use| {
        let kind = match u.kind {
            Kind::Microphone => settings.microphone,
            Kind::Camera => settings.camera,
            Kind::Screen => settings.screen,
        };
        kind && !settings.ignore.iter().any(|name| whose::is_same(name, &u.name))
    };
    let (mut first, mut others, mut kinds) = (vec![], vec![], vec![]);
    for user in all.into_iter().filter(wanted) {
        if kinds.contains(&user.kind) {
            others.push(user);
        } else {
            kinds.push(user.kind);
            first.push(user);
        }
    }
    first.append(&mut others);
    (first, kinds)
}

impl App {
    /// A program began or stopped to listen or to watch, or the settings changed.
    pub fn see_who_watches(&mut self) {
        let Some(watched) = &self.watched else { return };
        let (users, marks) = in_order(watched.read(), &self.config.watched);
        if users == self.users {
            return;
        }
        let (room, now) = (marks.len() as f64, self.now());
        let feel = if room > self.motion.marks.target { self.feels.open } else { self.feels.close };
        (self.users, self.marks) = (users, marks);
        self.motion.marks.go(room, feel, now);
        self.draw();
    }

    /// How much wider the marks make the island at this moment.
    pub fn marks_width(&self) -> f64 {
        Layout::marks_room(self.motion.marks.value) * (1.0 - self.motion.open.value.clamp(0.0, 1.0))
    }

    pub fn call_watched(&mut self, words: &str) -> Result<String, String> {
        if let Some(name) = words.strip_prefix("go ") {
            let user = self.users.iter().find(|u| whose::is_same(&u.name, name)).cloned();
            self.go_to_user(&user.ok_or(format!("{name} uses nothing"))?)?;
            return Ok("ok".into());
        }
        if !words.is_empty() {
            return Err("takes nothing, or go NAME".into());
        }
        let lines: Vec<String> =
            self.users.iter().map(|u| format!("{}: {}", u.kind.name(), u.name)).collect();
        Ok(if lines.is_empty() { "nobody".into() } else { lines.join("\n") })
    }

    /// To the window of the program that listens or watches. That is where it can be stopped.
    pub fn go_to_user(&mut self, user: &Use) -> Result<(), String> {
        let processes = user.process.map_or(vec![], whose::family);
        let whose = Whose { processes, names: vec![user.name.clone()] };
        let window = whose::window(&self.umbriel.by_use(), &whose, "").map(|w| w.id.clone());
        umbriel::go_to(&window.ok_or(format!("{} has no window", user.name))?)?;
        self.show(false, None);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(kind: Kind, name: &str) -> Use {
        Use { kind, name: name.into(), process: None }
    }

    #[test]
    fn every_kind_is_seen_before_a_second_program() {
        let all = vec![
            user(Kind::Microphone, "a"),
            user(Kind::Microphone, "b"),
            user(Kind::Microphone, "c"),
            user(Kind::Screen, "d"),
        ];
        let (users, kinds) = in_order(all, &config::Watched::default());
        assert_eq!(users.iter().map(|u| u.name.as_str()).collect::<String>(), "adbc");
        assert_eq!(kinds, [Kind::Microphone, Kind::Screen]);
    }

    #[test]
    fn some_may_do_so_unseen() {
        let settings =
            config::Watched { camera: false, ignore: vec!["Firefox".into()], ..Default::default() };
        let all = vec![user(Kind::Microphone, "firefox"), user(Kind::Camera, "x"), user(Kind::Screen, "y")];
        assert_eq!(in_order(all, &settings), (vec![user(Kind::Screen, "y")], vec![Kind::Screen]));
    }
}
