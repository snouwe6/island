//! Finds the fonts: the one from the settings, or Inter, which comes with the island. And for letters it
//! lacks, such as emoji or Japanese, the system's fonts, but only once somebody writes such a letter.
//! Learned from mist, yami, DynamicRust and kumaUI, see THIRD-PARTY.md.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::{env, fs, io, ptr, slice, thread};

use swash::text::{Category, Codepoint, Script};
use swash::{FontRef, tag_from_bytes};

use crate::text::Words;

/// None if there is no usable font. The clock then shows dots, and the panel has no words.
pub fn load(chosen: &str) -> Option<Words> {
    let home = env::var("HOME").unwrap_or_default();
    let mut files: Vec<PathBuf> = vec![];
    if !chosen.is_empty() {
        files.push(chosen.replacen('~', &home, 1).into());
    }
    files.extend(env::var("ISLAND_FONT").ok().map(PathBuf::from));
    if let Ok(program) = env::current_exe() {
        // Installed: bin/island beside share/island. Built here: target/release/island beside share/fonts.
        for (up, below) in [(2, "share/island"), (3, "share/fonts")] {
            files.extend(program.ancestors().nth(up).map(|p| p.join(below).join("InterVariable.ttf")));
        }
    }
    for file in &files {
        match fs::read(file).ok().and_then(Words::new) {
            Some(words) => return Some(words),
            None if file.exists() => eprintln!("island: {} is not a usable font", file.display()),
            None => {}
        }
    }
    eprintln!("island: found no font, tried {files:?}");
    None
}

/// Letters that share a font.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Group {
    Emoji,
    Script(Script),
    /// Chinese characters and what is written with them. They look different in Japan (JP), Korea (KR),
    /// China (SC) and Taiwan (TC).
    Han(&'static str),
}

impl Group {
    pub fn of(letter: char, region: &'static str) -> Group {
        match letter.script() {
            Script::Han | Script::Hiragana | Script::Katakana | Script::Hangul | Script::Bopomofo => {
                Group::Han(region)
            }
            // Their full stops, brackets and wide letters.
            _ if matches!(letter as u32, 0x3000..=0x303f | 0xff00..=0xffef) => Group::Han(region),
            script => Group::Script(script),
        }
    }

    /// What fontconfig is asked. The family first: "sans" alone gives Korean shapes for Japanese, and emoji
    /// in black and white.
    fn question(self, letter: char) -> String {
        let family = match self {
            Group::Emoji => return "emoji".into(),
            Group::Han(region) => format!("Noto Sans CJK {region}"),
            Group::Script(Script::Common | Script::Inherited | Script::Unknown) => {
                "Noto Sans Symbols,Noto Sans Symbols2,Noto Sans Math".into()
            }
            Group::Script(script) => format!("Noto Sans {}", script.name().replace('-', "\\-")),
        };
        format!("{family},sans:medium:charset={:x}", letter as u32)
    }
}

/// Whose Chinese characters: other letters of the text tell, else the language of the user.
pub fn region(text: &str, language: &str) -> &'static str {
    let by_text = text.chars().find_map(|c| match c.script() {
        Script::Hiragana | Script::Katakana => Some("JP"),
        Script::Hangul => Some("KR"),
        Script::Bopomofo => Some("TC"),
        _ => None,
    });
    by_text.unwrap_or(match language {
        l if l.starts_with("ja") => "JP",
        l if l.starts_with("ko") => "KR",
        l if l.starts_with("zh_TW") || l.starts_with("zh_HK") => "TC",
        _ => "SC",
    })
}

/// Such as "de_DE.UTF-8".
pub fn language() -> String {
    let set = |name: &&str| env::var(name).ok().filter(|v| !v.is_empty());
    ["LC_ALL", "LC_CTYPE", "LANG"].iter().find_map(set).unwrap_or_default()
}

/// A file as memory. The system reads only the parts somebody looks at, and may forget them again: a font
/// with all Chinese characters has 30 MB.
struct Mapped {
    start: *const u8,
    length: usize,
}

// SAFETY: nobody writes to it, and it belongs to no thread.
unsafe impl Send for Mapped {}

impl Mapped {
    fn open(path: &Path) -> io::Result<Mapped> {
        let file = File::open(path)?;
        let length = file.metadata()?.len() as usize;
        // SAFETY: a new mapping that touches nothing of ours. Fonts are replaced by new files, not written over.
        let start = unsafe {
            libc::mmap(ptr::null_mut(), length, libc::PROT_READ, libc::MAP_PRIVATE, file.as_raw_fd(), 0)
        };
        if start == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        Ok(Mapped { start: start.cast(), length })
    }

    fn bytes(&self) -> &[u8] {
        // SAFETY: the mapping has this length and lives as long as `self`.
        unsafe { slice::from_raw_parts(self.start, self.length) }
    }
}

impl Drop for Mapped {
    fn drop(&mut self) {
        // SAFETY: from `mmap`, with the same length, and `bytes` cannot outlive `self`.
        unsafe { libc::munmap(self.start as *mut _, self.length) };
    }
}

/// One of the system's fonts.
struct Spare {
    group: Group,
    path: PathBuf,
    /// A file can have several fonts.
    index: usize,
    file: Mapped,
}

impl Spare {
    /// `line` is fontconfig's answer: index and file.
    fn open(group: Group, line: &str) -> Option<Spare> {
        let (index, path) = line.split_once(' ')?;
        // The upper half of the number names a style, for fonts with weights to choose from.
        let index = index.parse::<usize>().ok()? & 0xffff;
        let spare = Spare { group, path: path.into(), index, file: Mapped::open(Path::new(path)).ok()? };
        let font = FontRef::from_index(spare.file.bytes(), index)?;
        // swash draws emoji that are pictures or simple layers. The newest kind (COLR version 1) stays blank.
        let layers = font.table(tag_from_bytes(b"COLR")).is_some_and(|t| t.starts_with(&[0, 0]));
        let pictures = [b"CBDT", b"sbix"].iter().any(|t| font.table(tag_from_bytes(t)).is_some());
        (group != Group::Emoji || layers || pictures).then_some(spare)
    }

    fn font(&self) -> FontRef<'_> {
        FontRef::from_index(self.file.bytes(), self.index).expect("it was one when it was opened")
    }

    fn has(&self, letter: char) -> bool {
        self.font().charmap().map(letter) != 0
    }
}

pub enum Found {
    Here(usize),
    /// Asked for. It will be there in a moment.
    Coming,
    Nowhere,
}

/// After so many letters that no font has, a group is not asked about again. Else a message full of
/// strange letters would start hundreds of programs.
const PATIENCE: u32 = 8;

type Question = (Group, char);
type Answer = (Question, Option<Spare>);

/// The system's fonts, as far as they were needed.
#[derive(Default)]
pub struct Spares {
    fonts: Vec<Spare>,
    /// Letters that were looked for, and the font that has them.
    known: HashMap<Question, Option<usize>>,
    /// Groups with a question on its way: one at a time, because its font mostly has the next letter too.
    asked: HashSet<Group>,
    failed: HashMap<Group, u32>,
    thread: Option<(Sender<Question>, Receiver<Answer>)>,
}

impl Spares {
    pub fn font(&self, n: usize) -> FontRef<'_> {
        self.fonts[n].font()
    }

    pub fn find(&mut self, group: Group, letter: char) -> Found {
        let question = (group, letter);
        if let Some(known) = self.known.get(&question) {
            return known.map_or(Found::Nowhere, Found::Here);
        }
        if let Some(n) = self.fonts.iter().position(|f| f.group == group && f.has(letter)) {
            self.known.insert(question, Some(n));
            return Found::Here(n);
        }
        if self.asked.contains(&group) {
            return Found::Coming;
        }
        let nobodys = matches!(
            letter.category(),
            Category::Unassigned | Category::PrivateUse | Category::Control | Category::Surrogate
        );
        // For emoji the answer is always the same font.
        let no_more = group == Group::Emoji && self.fonts.iter().any(|f| f.group == group);
        if nobodys || no_more || self.failed.get(&group).is_some_and(|n| *n >= PATIENCE) {
            return Found::Nowhere;
        }
        let (ask, _) = self.thread.get_or_insert_with(|| {
            let ((ask, questions), (answer, answers)) = (channel(), channel());
            thread::spawn(move || look_for_fonts(questions, answer));
            (ask, answers)
        });
        if ask.send(question).is_err() {
            return Found::Nowhere;
        }
        self.asked.insert(group);
        Found::Coming
    }

    pub fn are_coming(&self) -> bool {
        !self.asked.is_empty()
    }

    /// Take in what was found. True if there was an answer: all text can look different now.
    pub fn arrived(&mut self) -> bool {
        let mut any = false;
        while let Some((_, answers)) = &self.thread {
            match answers.try_recv() {
                Ok((question, found)) => {
                    any = true;
                    self.asked.remove(&question.0);
                    let found =
                        found.filter(|f| question.0 == Group::Emoji || f.has(question.1)).map(|new| {
                            let same =
                                |f: &Spare| (f.group, f.index, &f.path) == (new.group, new.index, &new.path);
                            self.fonts.iter().position(same).unwrap_or_else(|| {
                                self.fonts.push(new);
                                self.fonts.len() - 1
                            })
                        });
                    if found.is_none() {
                        *self.failed.entry(question.0).or_default() += 1;
                    }
                    let has = |n: &usize| self.fonts[*n].has(question.1);
                    self.known.insert(question, found.filter(has));
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    // There is no fontconfig. Whoever asks again hears "nowhere".
                    any |= !self.asked.is_empty();
                    self.asked.clear();
                    break;
                }
            }
        }
        any
    }
}

/// Runs on a thread of its own. `fc-match` takes about 12 ms, and more just after the computer started. It is
/// a program and not a library here, because it is needed a handful of times and then its memory is gone too.
fn look_for_fonts(questions: Receiver<Question>, answer: Sender<Answer>) {
    for (group, letter) in questions {
        let mut command = Command::new("fc-match");
        if group == Group::Emoji {
            command.arg("-s"); // all of them, best first: the first may be one that we cannot draw
        }
        let said = command.args(["-f", "%{index} %{file}\\n", "--", &group.question(letter)]).output();
        let lines = match &said {
            Ok(said) => String::from_utf8_lossy(&said.stdout),
            Err(problem) => {
                eprintln!("island: cannot run fc-match, so some letters are missing: {problem}");
                return;
            }
        };
        let found = lines.lines().take(20).find_map(|line| Spare::open(group, line));
        if answer.send(((group, letter), found)).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chinese_characters_belong_to_a_region() {
        assert_eq!(region("日本の", "en_US"), "JP");
        assert_eq!(region("한국 漢字", "ja_JP"), "KR");
        assert_eq!(region("漢字", "ja_JP.UTF-8"), "JP");
        assert_eq!(region("漢字", "zh_TW"), "TC");
        assert_eq!(region("漢字", "de_DE"), "SC");
    }

    #[test]
    fn the_family_is_named() {
        let ask = |c: char, region| Group::of(c, region).question(c);
        assert_eq!(ask('の', "JP"), "Noto Sans CJK JP,sans:medium:charset=306e");
        assert_eq!(ask('س', "SC"), "Noto Sans Arabic,sans:medium:charset=633");
        assert_eq!(Group::of('。', "JP"), Group::Han("JP"));
        assert!(ask('☃', "SC").contains("Symbols"));
    }

    #[test]
    fn letters_of_nobody_are_not_looked_for() {
        let mut spares = Spares::default();
        for letter in ['\u{e000}', '\u{10ff00}'] {
            assert!(matches!(spares.find(Group::of(letter, "SC"), letter), Found::Nowhere));
        }
        assert!(!spares.are_coming());
    }
}
