//! The programs' icons: found, drawn at the right size on a thread of their own, and kept.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::{env, fs, thread};

use resvg::tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};
use resvg::usvg;

use crate::theme::{Rgb, blend};

/// Folders of an icon theme, best first.
const SIZES: [&str; 9] =
    ["scalable", "64x64", "128x128", "96x96", "256x256", "512x512", "48x48", "1024x1024", "32x32"];
/// Larger files are not icons and would only fill the memory.
const LARGEST_FILE: u64 = 8 << 20;

/// A name, and a size in real pixels.
type Key = (String, u32);

struct Kept {
    plain: Pixmap,
    tinted: Pixmap,
}

pub enum Icon<'a> {
    Ready(&'a Pixmap),
    /// Not drawn yet; it will be there in a moment.
    Coming,
    /// The program has none, or it cannot be read.
    Missing,
}

pub struct Icons {
    kept: HashMap<Key, Option<Kept>>,
    asked: HashSet<Key>,
    coming: Option<Receiver<(Key, Option<Pixmap>)>>,
    /// The screen's scale, set by `want`.
    scale: f64,
    theme: String,
    tint: (Rgb, f64),
}

impl Icons {
    pub fn new(theme: &str, accent: Rgb, strength: f64) -> Icons {
        Icons {
            kept: HashMap::new(),
            asked: HashSet::new(),
            coming: None,
            scale: 1.0,
            theme: theme.into(),
            tint: (accent, strength),
        }
    }

    /// Have these ready at `size` points. Returns at once; they come later, see `arrived`.
    pub fn want<'a>(&mut self, names: impl Iterator<Item = &'a str>, size: f64, scale: f64) {
        self.scale = scale;
        if self.coming.is_some() {
            return; // asked again when these have arrived
        }
        let pixels = self.pixels(size);
        let new: Vec<Key> =
            names.map(|n| (n.to_string(), pixels)).filter(|k| !self.asked.contains(k)).collect();
        if new.is_empty() {
            return;
        }
        self.asked.extend(new.iter().cloned());
        let (send, receive) = channel();
        self.coming = Some(receive);
        let theme = self.theme.clone();
        thread::spawn(move || {
            let folders = theme_folders(&theme);
            for key in new {
                let picture = find(&folders, &key.0).and_then(|file| draw(&file, key.1));
                if send.send((key, picture)).is_err() {
                    return; // nobody waits for them any more
                }
            }
        });
    }

    pub fn are_coming(&self) -> bool {
        self.coming.is_some()
    }

    /// Take in what has been drawn. True if there was something.
    pub fn arrived(&mut self) -> bool {
        let mut any = false;
        while let Some(receive) = &self.coming {
            match receive.try_recv() {
                Ok((key, picture)) => {
                    let (accent, strength) = self.tint;
                    let kept = picture.map(|plain| Kept { tinted: tint(&plain, accent, strength), plain });
                    self.kept.insert(key, kept);
                    any = true;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => (self.coming, any) = (None, true),
            }
        }
        any
    }

    pub fn get(&self, name: &str, size: f64, tinted: bool) -> Icon<'_> {
        match self.kept.get(&(name.to_string(), self.pixels(size))) {
            Some(Some(kept)) => Icon::Ready(if tinted { &kept.tinted } else { &kept.plain }),
            Some(None) => Icon::Missing,
            None => Icon::Coming,
        }
    }

    /// The wallpaper or the settings changed.
    pub fn retint(&mut self, accent: Rgb, strength: f64) {
        if self.tint != (accent, strength) {
            self.tint = (accent, strength);
            self.kept.values_mut().flatten().for_each(|k| k.tinted = tint(&k.plain, accent, strength));
        }
    }

    fn pixels(&self, size: f64) -> u32 {
        (size * self.scale).round().max(1.0) as u32
    }
}

/// The picture in shades of one colour: dark parts become a deep accent, light parts a pale one.
///
/// `strength` 0 leaves it as it is, 1 replaces its own colours completely.
fn tint(picture: &Pixmap, accent: Rgb, strength: f64) -> Pixmap {
    let (deep, pale) = (blend(accent, [0; 3], 0.8), blend(accent, [255; 3], 0.75));
    let shades: Vec<Rgb> = (0..=255u32)
        .map(|light| {
            let light = light as f64 / 255.0;
            if light < 0.5 {
                blend(deep, accent, light * 2.0)
            } else {
                blend(accent, pale, light * 2.0 - 1.0)
            }
        })
        .collect();
    let mut out = picture.clone();
    for p in out.data_mut().as_chunks_mut::<4>().0 {
        let alpha = p[3] as u32;
        if alpha == 0 {
            continue;
        }
        // Pixels are blue, green, red, alpha, and already multiplied by alpha.
        let light = (p[2] as u32 * 54 + p[1] as u32 * 183 + p[0] as u32 * 19) / 256 * 255 / alpha;
        let shade = shades[light.min(255) as usize];
        for i in 0..3 {
            let wanted = shade[2 - i] as f64 * alpha as f64 / 255.0;
            p[i] = (p[i] as f64 + (wanted - p[i] as f64) * strength).round().min(alpha as f64) as u8;
        }
    }
    out
}

/// Every folder of the theme, then of the ones that are always tried.
fn theme_folders(theme: &str) -> Vec<PathBuf> {
    let home = env::var("HOME").unwrap_or_default();
    let own = env::var("XDG_DATA_HOME").unwrap_or_else(|_| home + "/.local/share");
    let shared = env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    let bases: Vec<PathBuf> =
        std::iter::once(own.as_str()).chain(shared.split(':')).map(|d| Path::new(d).join("icons")).collect();
    let themes = [theme, "Papirus", "hicolor"];
    themes.iter().flat_map(|t| bases.iter().map(move |b| b.join(t))).filter(|d| d.is_dir()).collect()
}

fn find(folders: &[PathBuf], name: &str) -> Option<PathBuf> {
    if name.starts_with('/') {
        return Some(name.into());
    }
    if name.is_empty() || name.contains('/') {
        return None;
    }
    let sizes = folders.iter().flat_map(|f| SIZES.iter().map(move |s| f.join(s).join("apps")));
    sizes.flat_map(|d| ["svg", "png"].map(|end| d.join(format!("{name}.{end}")))).find(|f| f.is_file())
}

/// Draw a file into a square of this many pixels.
fn draw(file: &Path, pixels: u32) -> Option<Pixmap> {
    if fs::metadata(file).ok()?.len() > LARGEST_FILE {
        return None;
    }
    let bytes = fs::read(file).ok()?;
    let mut out = Pixmap::new(pixels, pixels)?;
    // As large as fits, in the middle.
    let place = |width: f32, height: f32| {
        let (side, scale) = (pixels as f32, pixels as f32 / width.max(height));
        Transform::from_translate((side - width * scale) / 2.0, (side - height * scale) / 2.0)
            .pre_scale(scale, scale)
    };
    if file.extension().is_some_and(|e| e == "svg") {
        // "nested" ignores links to other files: an icon has no business reading them.
        let tree =
            usvg::Tree::from_data_nested(&bytes, &usvg::Options::default(), &usvg::Resolvers::default());
        let tree = tree.ok()?;
        resvg::render(&tree, place(tree.size().width(), tree.size().height()), &mut out.as_mut());
    } else {
        let mut picture = Pixmap::decode_png(&bytes).ok()?;
        // Halving first keeps fine lines even when a large icon becomes a small one.
        while picture.width().min(picture.height()) >= pixels * 2 {
            picture = half(&picture)?;
        }
        let paint = PixmapPaint { quality: FilterQuality::Bicubic, ..Default::default() };
        let transform = place(picture.width() as f32, picture.height() as f32);
        out.draw_pixmap(0, 0, picture.as_ref(), &paint, transform, None);
    }
    // The screen wants blue first.
    out.data_mut().as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
    Some(out)
}

/// Half the size: every pixel is the average of four.
fn half(picture: &Pixmap) -> Option<Pixmap> {
    let mut out = Pixmap::new(picture.width() / 2, picture.height() / 2)?;
    let (from, from_row, to_row) = (picture.data(), picture.width() as usize * 4, out.width() as usize * 4);
    for (i, value) in out.data_mut().iter_mut().enumerate() {
        let (y, x, channel) = (i / to_row, i % to_row / 4, i % 4);
        let first = y * 2 * from_row + x * 8 + channel;
        let four = [first, first + 4, first + from_row, first + from_row + 4];
        *value = ((four.map(|n| from[n] as u32).iter().sum::<u32>() + 2) / 4) as u8;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use resvg::tiny_skia::Color;

    fn square(r: u8, g: u8, b: u8, side: u32) -> Pixmap {
        let mut p = Pixmap::new(side, side).unwrap();
        p.fill(Color::from_rgba8(r, g, b, 255));
        p
    }

    #[test]
    fn reads_svg_and_png_and_survives_bad_files() {
        let folder = env::temp_dir().join(format!("island-icons-{}", std::process::id()));
        let (vector, large) = (folder.join("T/scalable/apps"), folder.join("T/256x256/apps"));
        fs::create_dir_all(&vector).unwrap();
        fs::create_dir_all(&large).unwrap();
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="#ff0000"/></svg>"##;
        fs::write(vector.join("red.svg"), svg).unwrap();
        fs::write(vector.join("bad.svg"), "<svg").unwrap();
        fs::write(large.join("blue.png"), square(0, 0, 255, 256).encode_png().unwrap()).unwrap();
        fs::write(large.join("worse.png"), "nonsense").unwrap();

        let folders = [folder.join("T")];
        let middle = |name: &str| {
            draw(&find(&folders, name)?, 58).map(|p| p.data()[(58 * 29 + 29) * 4..][..4].to_vec())
        };
        assert_eq!(middle("red"), Some(vec![0, 0, 255, 255]));
        assert_eq!(middle("blue"), Some(vec![255, 0, 0, 255]));
        for name in ["bad", "worse", "none", "../red", ""] {
            assert_eq!(middle(name), None, "{name}");
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_tint_keeps_shape_and_shades() {
        let accent = [147, 172, 189];
        let pixel = |p: &Pixmap| [p.data()[2], p.data()[1], p.data()[0], p.data()[3]];
        let shade = |v: u8, strength: f64| pixel(&tint(&square(v, v, v, 1), accent, strength));
        assert_eq!(shade(90, 0.0), [90, 90, 90, 255], "no strength, no change");
        assert!(shade(0, 1.0)[2] < shade(128, 1.0)[2] && shade(128, 1.0)[2] < shade(255, 1.0)[2]);
        assert!(shade(128, 1.0)[0].abs_diff(accent[0]) < 4);
        assert_eq!(pixel(&tint(&Pixmap::new(1, 1).unwrap(), accent, 1.0)), [0; 4], "empty stays empty");
    }
}
