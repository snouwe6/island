//! Which window belongs to a program that is only known from the bus: a music player, or the sender of a
//! notification.
//!
//! The surest sign is its process. A program inside a terminal has no window of its own, but one of its
//! parents has. Programs in a box (Flatpak) have other numbers in there; for those the names are compared.

use std::fs;

use crate::umbriel::Window;

/// What is known of the program.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Whose {
    /// Its process and all its parents, nearest first.
    pub processes: Vec<i32>,
    /// Names it goes by: its desktop file, what it calls itself, its name on the bus.
    pub names: Vec<String>,
}

/// More parents than this is a loop, not a family.
const DEEPEST: usize = 32;

/// This process and its parents, without the first one of the computer.
pub fn family(process: i32) -> Vec<i32> {
    let mut all = vec![];
    let mut next = Some(process);
    while let Some(id) = next.filter(|id| *id > 1 && all.len() < DEEPEST) {
        all.push(id);
        next = fs::read_to_string(format!("/proc/{id}/stat")).ok().and_then(|stat| parent(&stat));
    }
    all
}

/// The second word after the program's name, which stands in brackets and may contain anything.
fn parent(stat: &str) -> Option<i32> {
    stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
}

/// `org.mozilla.firefox`, `Firefox` and `firefox.desktop` are the same.
pub fn is_same(one: &str, other: &str) -> bool {
    let plain = |name: &str| name.trim().trim_end_matches(".desktop").to_lowercase();
    let last = |name: &str| name.rsplit('.').next().unwrap_or("").to_string();
    let (one, other) = (plain(one), plain(other));
    !one.is_empty() && !other.is_empty() && (one == other || last(&one) == other || last(&other) == one)
}

/// The program's window. With several: the one with `about` in its title, else the one used last.
/// `windows` begin with the one used last.
pub fn window<'a>(windows: &[&'a Window], whose: &Whose, about: &str) -> Option<&'a Window> {
    let of = |process: &i32| -> Vec<&Window> {
        windows.iter().filter(|w| w.process == Some(*process)).copied().collect()
    };
    let mut own = whose.processes.iter().map(of).find(|all| !all.is_empty()).unwrap_or_default();
    if own.is_empty() {
        let named = |w: &&&Window| whose.names.iter().any(|name| is_same(name, &w.program));
        own = windows.iter().filter(named).copied().collect();
    }
    let about = about.trim().to_lowercase();
    let told = own.iter().find(|w| !about.is_empty() && w.title.to_lowercase().contains(&about));
    told.or(own.first()).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(id: &str, program: &str, title: &str, process: i32) -> Window {
        let (id, program, title) = (id.into(), program.into(), title.into());
        Window { id, program, title, process: Some(process), ..Default::default() }
    }

    fn found(windows: &[Window], processes: &[i32], names: &[&str], about: &str) -> Option<String> {
        let whose =
            Whose { processes: processes.into(), names: names.iter().map(|n| n.to_string()).collect() };
        window(&windows.iter().collect::<Vec<_>>(), &whose, about).map(|w| w.id.clone())
    }

    #[test]
    fn the_process_beats_the_name() {
        let all = [win("a", "firefox", "", 5), win("b", "zen", "", 7), win("c", "kitty", "", 3)];
        assert_eq!(found(&all, &[7], &["firefox"], "").as_deref(), Some("b"), "forks lie about their name");
        assert_eq!(found(&all, &[9, 8, 3, 2], &[], "").as_deref(), Some("c"), "a player in a terminal");
        assert_eq!(found(&all, &[42], &["Firefox"], "").as_deref(), Some("a"), "in a box");
        assert_eq!(found(&all, &[42], &["", "vlc"], ""), None);
    }

    #[test]
    fn of_several_the_one_with_the_song() {
        let all = [win("a", "x", "Mail", 5), win("b", "x", "My SONG - Tube", 5), win("c", "x", "", 5)];
        assert_eq!(found(&all, &[5], &[], "my song").as_deref(), Some("b"));
        assert_eq!(found(&all, &[5], &[], " ").as_deref(), Some("a"), "else the one used last");
    }

    #[test]
    fn names_in_all_their_spellings() {
        for (one, other) in
            [("org.mozilla.firefox", "Firefox"), ("mpv.desktop", "mpv"), ("Spotify", "spotify")]
        {
            assert!(is_same(one, other) && is_same(other, one), "{one} {other}");
        }
        assert!(!is_same("", "") && !is_same("org.a.b", "org.c.d") && !is_same("music", "musicbox"));
    }

    #[test]
    fn odd_names_do_not_hide_the_parent() {
        assert_eq!(parent("42 (a) b (c) S 17 42 42 0"), Some(17));
        assert_eq!(parent("nonsense"), None);
        assert!(family(std::process::id() as i32).len() > 1);
    }
}
