//! The programs that can be opened, and how a few letters find them.
use crate::session::Action;
use crate::timer::Wish;
use std::{collections::HashSet, env, fs, path::PathBuf};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    pub name: String,
    /// The name of its desktop file, without the ending.
    pub id: String,
    /// The command, without field codes.
    pub exec: String,
    /// Other words it can be found by.
    pub words: String,
    /// A name in an icon theme, or a file.
    pub icon: String,
    /// It needs a terminal.
    pub terminal: bool,
    /// Not a program: something the computer does itself.
    pub action: Option<Action>,
    /// Not a program: something to do with a timer.
    pub timer: Option<Wish>,
}

/// The folders with desktop files, the user's own first.
fn dirs() -> Vec<PathBuf> {
    let home = env::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env::var("HOME").unwrap_or_default()).join(".local/share"));
    let all = env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    std::iter::once(home).chain(all.split(':').map(PathBuf::from)).map(|d| d.join("applications")).collect()
}

/// One desktop file. None if it should not be shown.
pub fn read(text: &str) -> Option<App> {
    let mut app = App::default();
    let (mut here, mut program) = (false, false);
    for l in text.lines().map(str::trim) {
        if l.starts_with('[') {
            here = l == "[Desktop Entry]";
            continue;
        }
        let Some((k, v)) = l.split_once('=').filter(|_| here) else { continue };
        match (k.trim(), v.trim()) {
            ("Name", v) => app.name = v.into(),
            ("Exec", v) => app.exec = command(v),
            ("Icon", v) => app.icon = v.into(),
            ("Type", v) => program = v == "Application",
            ("GenericName" | "Keywords", v) => {
                app.words += &v.to_lowercase();
                app.words.push(' ');
            }
            ("Terminal", v) => app.terminal = v == "true",
            ("NoDisplay" | "Hidden", "true") => return None,
            _ => {}
        }
    }
    (program && !app.name.is_empty() && !app.exec.is_empty()).then_some(app)
}
/// Exec without its field codes (%U and friends).
fn command(exec: &str) -> String {
    let (mut out, mut c) = (String::new(), exec.chars());
    while let Some(x) = c.next() {
        if x == '%' {
            if c.next() == Some('%') {
                out.push('%');
            }
        } else {
            out.push(x);
        }
    }
    out.trim().into()
}
/// Every program there is, by name.
pub fn all() -> Vec<App> {
    let (mut seen, mut out) = (HashSet::new(), vec![]);
    for d in dirs() {
        for f in fs::read_dir(d).into_iter().flatten().flatten() {
            let n = f.file_name();
            if !n.to_string_lossy().ends_with(".desktop") || !seen.insert(n) {
                continue; // the first folder wins, even when it hides one
            }
            if let Some(mut a) = fs::read_to_string(f.path()).ok().and_then(|t| read(&t)) {
                a.id = f.path().file_stem().unwrap_or_default().to_string_lossy().into();
                out.push(a);
            }
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}
/// How well letters fit: lower is better, None is not at all.
fn tier(a: &App, q: &str) -> Option<u8> {
    let n = a.name.to_lowercase();
    if n.starts_with(q) {
        Some(0)
    } else if a.action.is_some() {
        // Only the beginning of its name is as good as a program's.
        (n.contains(q) || a.words.contains(q)).then_some(3)
    } else if n.split([' ', '-', '_']).any(|w| w.starts_with(q)) {
        Some(1)
    } else if n.contains(q) {
        Some(2)
    } else if a.words.contains(q) {
        Some(3)
    } else {
        None
    }
}
/// Places in `apps`, best first. Equal ones keep their order, so nothing jumps.
pub fn find(apps: &[App], query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return (0..apps.len()).collect();
    }
    // What there is about a timer was made for these very words.
    let fits =
        |a: &App| if a.timer.is_some() { Some(Default::default()) } else { tier(a, &q).map(|t| (true, t)) };
    let mut r: Vec<_> = apps.iter().enumerate().filter_map(|(i, a)| fits(a).map(|t| (t, i))).collect();
    r.sort();
    r.into_iter().map(|(_, i)| i).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app(n: &str, w: &str) -> App {
        App { name: n.into(), words: w.into(), ..Default::default() }
    }
    #[test]
    fn reads_a_desktop_file() {
        let a = read("[Desktop Entry]\nType=Application\nName=Zen\nExec=zen --name \"a b\" %U\nKeywords=Web;Browser;\n[Desktop Action new]\nName=New\nExec=zen -n\n").unwrap();
        assert_eq!((a.name.as_str(), a.exec.as_str()), ("Zen", "zen --name \"a b\""));
        assert!(a.words.contains("browser"));
    }
    #[test]
    fn hides_what_asks_to_be_hidden() {
        assert_eq!(read("[Desktop Entry]\nType=Application\nName=A\nExec=a\nNoDisplay=true"), None);
        assert_eq!(read("[Desktop Entry]\nType=Link\nName=A\nExec=a"), None);
        assert_eq!(read("nonsense"), None);
    }
    #[test]
    fn percent_sign_survives() {
        assert_eq!(command("a %% %f b"), "a %  b");
    }
    #[test]
    fn start_beats_word_beats_middle_beats_keyword() {
        let l = [app("Backfire", ""), app("My Fire", ""), app("Firefox", ""), app("Zen", "firefox web")];
        assert_eq!(find(&l, " FIRE "), [2, 1, 0, 3]);
        assert!(find(&l, "qqq").is_empty());
        assert_eq!(find(&l, ""), [0, 1, 2, 3]);
    }
}
