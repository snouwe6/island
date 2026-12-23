//! The programs' own pictures. Found and drawn once on a thread beside the island, then kept small.
use std::{collections::{HashMap, HashSet}, env, fs, path::{Path, PathBuf}, sync::mpsc::{Receiver, TryRecvError, channel}};
use resvg::{tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform}, usvg};

const SIZES: [&str; 9] = ["scalable", "64x64", "128x128", "96x96", "256x256", "512x512", "48x48", "1024x1024", "32x32"];
const BIGGEST: u64 = 8 << 20; // no icon needs more; a wrong file must not fill the memory

#[derive(Default)]
pub struct Icons { kept: HashMap<String, Option<Pixmap>>, asked: HashSet<String>, px: u32, coming: Option<Receiver<(String, Option<Pixmap>)>> }
impl Icons {
    /// Have these ready at `px` screen dots. Returns at once; they arrive later.
    pub fn want<'a>(&mut self, names: impl Iterator<Item = &'a str>, px: u32) {
        if self.coming.is_some() { return; } if px != self.px { self.kept.clear(); self.asked.clear(); self.px = px; }
        let new: Vec<String> = names.filter(|n| !n.is_empty() && !self.asked.contains(*n)).map(Into::into).collect(); if new.is_empty() { return; }
        self.asked.extend(new.iter().cloned()); let (tx, rx) = channel(); self.coming = Some(rx);
        std::thread::spawn(move || { let places = places(); for n in new { let p = find(&places, &n).and_then(|f| draw(&f, px)); if tx.send((n, p)).is_err() { return; } } });
    }
    pub fn waiting(&self) -> bool { self.coming.is_some() }
    /// Take in what has arrived. True if there was something.
    pub fn arrived(&mut self) -> bool { let mut any = false; while let Some(rx) = &self.coming { match rx.try_recv() { Ok((n, p)) => { self.kept.insert(n, p); any = true; } Err(TryRecvError::Empty) => break, Err(TryRecvError::Disconnected) => self.coming = None } } any }
    pub fn get(&self, name: &str) -> Option<&Pixmap> { self.kept.get(name)?.as_ref() }
}
/// Theme folders, best first.
fn places() -> Vec<PathBuf> {
    let home = env::var("XDG_DATA_HOME").unwrap_or_else(|_| env::var("HOME").unwrap_or_default() + "/.local/share"); let all = env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    let bases: Vec<PathBuf> = std::iter::once(home.as_str()).chain(all.split(':')).map(|d| Path::new(d).join("icons")).filter(|d| d.is_dir()).collect(); let chosen = env::var("ISLAND_ICONS").unwrap_or_else(|_| "Papirus-Dark".into());
    [chosen.as_str(), "Papirus", "hicolor"].iter().flat_map(|t| bases.iter().map(move |b| b.join(t))).filter(|d| d.is_dir()).collect()
}
fn find(places: &[PathBuf], name: &str) -> Option<PathBuf> {
    if name.starts_with('/') { return Some(name.into()); } if name.contains('/') { return None; }
    places.iter().flat_map(|p| SIZES.iter().map(move |s| p.join(s).join("apps"))).flat_map(|d| ["svg", "png"].map(|e| d.join(format!("{name}.{e}")))).find(|f| f.is_file())
}
fn draw(file: &Path, px: u32) -> Option<Pixmap> {
    if fs::metadata(file).ok()?.len() > BIGGEST { return None; } let bytes = fs::read(file).ok()?; let mut out = Pixmap::new(px, px)?;
    if file.extension().is_some_and(|e| e == "svg") {
        let t = usvg::Tree::from_data_nested(&bytes, &usvg::Options::default(), &usvg::Resolvers::default()).ok()?; let (w, h) = (t.size().width(), t.size().height()); let s = px as f32 / w.max(h);
        resvg::render(&t, Transform::from_translate((px as f32 - w * s) / 2.0, (px as f32 - h * s) / 2.0).pre_scale(s, s), &mut out.as_mut());
    } else {
        let mut p = Pixmap::decode_png(&bytes).ok()?;
        while p.width().min(p.height()) >= px * 2 { p = half(&p)?; } // in halves, so nothing sparkles
        let (w, h) = (p.width() as f32, p.height() as f32); let s = px as f32 / w.max(h);
        out.draw_pixmap(0, 0, p.as_ref(), &PixmapPaint { quality: FilterQuality::Bicubic, ..Default::default() }, Transform::from_translate((px as f32 - w * s) / 2.0, (px as f32 - h * s) / 2.0).pre_scale(s, s), None);
    }
    for d in out.data_mut().chunks_exact_mut(4) { d.swap(0, 2); } Some(out) // the screen wants blue first
}
fn half(p: &Pixmap) -> Option<Pixmap> {
    let (w, h) = (p.width() / 2, p.height() / 2); let mut o = Pixmap::new(w, h)?; let (row, s) = (p.width() as usize * 4, p.data());
    for (i, d) in o.data_mut().iter_mut().enumerate() { let (y, x) = (i / (w as usize * 4), i % (w as usize * 4)); let a = y * 2 * row + x / 4 * 8 + x % 4; *d = ((s[a] as u16 + s[a + 4] as u16 + s[a + row] as u16 + s[a + row + 4] as u16 + 2) / 4) as u8; } Some(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn pictures_come_from_both_kinds_and_bad_ones_do_no_harm() {
        let d = env::temp_dir().join(format!("island-icons-{}", std::process::id())); let a = d.join("T/scalable/apps"); let b = d.join("T/256x256/apps"); fs::create_dir_all(&a).unwrap(); fs::create_dir_all(&b).unwrap();
        fs::write(a.join("red.svg"), r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="#ff0000"/></svg>"##).unwrap();
        let mut p = Pixmap::new(256, 256).unwrap(); p.fill(resvg::tiny_skia::Color::from_rgba8(0, 0, 255, 255)); fs::write(b.join("blue.png"), p.encode_png().unwrap()).unwrap(); fs::write(b.join("bad.png"), b"nonsense").unwrap(); fs::write(a.join("bad.svg"), b"<svg").unwrap();
        let places = [d.join("T")]; let get = |n: &str| draw(&find(&places, n)?, 58).map(|p| p.data()[(58 * 29 + 29) * 4..][..4].to_vec());
        assert_eq!(get("red"), Some(vec![0, 0, 255, 255])); assert_eq!(get("blue"), Some(vec![255, 0, 0, 255])); for n in ["bad", "none", "../red", ""] { assert_eq!(get(n), None, "{n}"); } fs::remove_dir_all(d).unwrap();
    }
}
