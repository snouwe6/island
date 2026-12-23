//! Finds the font: the one from the settings, or Inter, which comes with the island.

use std::path::PathBuf;
use std::{env, fs};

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
