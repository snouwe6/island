//! The island: one clock that becomes whatever is needed.
//!   island                  run it
//!   island msg FUNCTION     call one of its functions, from a key, a corner or a script
mod apps; mod fingers; mod icons; mod paint; mod seat; mod sheet; mod spring; mod umbriel;
use paint::{Canvas, Rgb, Words, mix};
use seat::{PANEL, REST, fall, panel_left, seat};
use sheet::{Sheet, Tools};
use spring::{BOUNCE, CALM, Spring, rubber};
use std::{env, fs, io::{Read, Write}, os::{fd::{AsRawFd, IntoRawFd, RawFd}, unix::net::{UnixListener, UnixStream}}, process::exit, sync::atomic::{AtomicBool, Ordering}, time::{Duration, Instant}};
use umbriel::{News, Umbriel};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum, delegate_noop, globals::{GlobalListContents, registry_queue_init}, protocol::{*, wl_keyboard::KeyState}};
use wayland_protocols::wp::{cursor_shape::v1::client::{wp_cursor_shape_device_v1::{Shape, WpCursorShapeDeviceV1}, wp_cursor_shape_manager_v1::WpCursorShapeManagerV1}, fractional_scale::v1::client::{wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1, wp_fractional_scale_v1::{self, WpFractionalScaleV1}}, viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter}};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1::ZwlrLayerShellV1, zwlr_layer_surface_v1::{self, KeyboardInteractivity, ZwlrLayerSurfaceV1}};
use xkbcommon::xkb;

/// Everything the island can do has a name.
const FUNCTIONS: &[(&str, &str)] = &[("open", "open the panel, ready to type"), ("close", "back to a clock"), ("toggle", "open or close"), ("sit", "sit on the window in use: on, off, or nothing to change"), ("look", "the figures: clean or dots"), ("apps", "show the programs as: icons, list, or nothing to change"), ("type", "open and type this"), ("state", "say how it is, for scripts"), ("help", "this list"), ("quit", "stop")];
const MAIN: u32 = 0; const FALL: u32 = 1;
const SIZE: (f64, f64) = (624.0, 516.0);
const FALL_SECONDS: f64 = 0.16; // the pour effect in umbriel/pour waits exactly this long
const REACH: f64 = 300.0; // finger travel from clock to panel, the same as Umbriel's own gestures

const HOP: spring::Feel = (0.5, 2400.0); // the highlight is already half a row away, hops on and settles
/// The place at this point of the panel, counted from the first one shown.
fn place_at((x, y): (f64, f64), l: &Lay) -> Option<usize> { let (c, r) = (((x - 16.0) / l.w).floor(), ((y - LIST) / l.h).floor()); ((0.0..l.cols as f64).contains(&c) && (0.0..l.rows as f64).contains(&r)).then_some(r as usize * l.cols + c as usize) }
/// The word at the bottom right that changes list to icons and back.
fn on_switch((x, y): (f64, f64)) -> bool { (PANEL.0 - 92.0..PANEL.0 - 16.0).contains(&x) && (392.0..428.0).contains(&y) }
/// Small finger movements add up until they are worth a row; turning round starts afresh.
fn rolled(sum: &mut f64, by: f64, step: f64) -> isize { if !by.is_finite() { return 0; } if *sum * by < 0.0 { *sum = 0.0; } *sum += by; let n = (*sum / step).trunc(); *sum -= n * step; n as isize }

struct Drop { from: (f64, f64), to: (f64, f64), start: f64, home: bool }
struct Theme { ink: Rgb, dim: Rgb, accent: Rgb }

pub struct App {
    tools: Tools, main: Sheet, falling: Option<Sheet>, drops: Vec<Drop>, qh: QueueHandle<App>, born: Instant, last: Option<u32>, late: (u32, u32),
    open: Spring, x: Spring, y: Spring, swell: Spring, wide: Spring, sit: bool, hidden: bool, placed: bool, margins: (i32, i32),
    words: Option<Words>, figures: Option<paint::Figures>, dots: bool, theme: Theme, apps: Vec<apps::App>, found: Vec<usize>, chosen: usize, top: usize, query: String, trouble: Option<String>,
    umbriel: Umbriel, screen: (f64, f64, f64, f64), outputs: Vec<(wl_output::WlOutput, String)>, here: String,
    keys: Option<(xkb::State, i32, i32)>, held: Option<(u32, f64)>, hover: bool, pointer: (f64, f64), focus: bool, firm: bool, lost: Option<f64>, asked: KeyboardInteractivity,
    pull: Option<Pull>, push: Option<Pull>, dead: bool,
    icons: icons::Icons, grid: bool, side: Spring,
    pick: Spring, pop: Spring, roll: f64, shapes: Option<WpCursorShapeManagerV1>, hand: Option<WpCursorShapeDeviceV1>, entered: u32, shape: Option<Shape>,
}
/// Fingers on the island: from where, how far, and how fast lately.
struct Pull { start: f64, way: f64, side: f64, sure: bool, trail: Vec<(f64, f64)>, until: f64 }
impl Pull {
    fn new(start: f64, sure: bool) -> Self { Pull { start, way: 0.0, side: 0.0, sure, trail: vec![], until: f64::MAX } }
    fn speed(&self, now: f64) -> f64 { let (Some(a), Some(b)) = (self.trail.first(), self.trail.last()) else { return 0.0 }; if now - b.0 > 0.06 || b.0 - a.0 < 0.001 { 0.0 } else { (b.1 - a.1) / (b.0 - a.0) / REACH } }
    fn add(&mut self, t: f64, by: f64) { self.way += by; self.trail.push((t, self.way)); let last = t; self.trail.retain(|p| last - p.0 < 0.09); }
}

impl App {
    fn now(&self) -> f64 { self.born.elapsed().as_secs_f64() }
    fn is_open(&self) -> bool { self.open.target > 0.5 }
    fn show(&mut self, yes: bool, speed: Option<f64>) {
        let now = self.now(); if let Some(v) = speed { self.open.speed = v; }
        if yes && !self.is_open() { self.query.clear(); self.search(); if self.apps.is_empty() { self.apps = apps::all(); self.search(); } }
        self.open.go(if yes { 1.0 } else { 0.0 }, if yes { BOUNCE } else { CALM }, now); self.keyboard(yes); self.pictures(); if !yes { self.held = None; self.apps = vec![]; self.found = vec![]; }
    }
    /// Umbriel hands over the keyboard only when asked firmly; after that a soft hold lets go when you click elsewhere.
    fn keyboard(&mut self, yes: bool) { (self.firm, self.lost) = (yes && !self.focus, None); self.ask(yes); }
    fn ask(&mut self, open: bool) { let k = if !open { KeyboardInteractivity::None } else if self.firm { KeyboardInteractivity::Exclusive } else { KeyboardInteractivity::OnDemand }; if k != self.asked { self.asked = k; self.main.layer.set_keyboard_interactivity(k); self.main.surface.commit(); } }
    fn search(&mut self) { self.found = apps::find(&self.apps, &self.query); (self.chosen, self.top, self.roll) = (0, 0, 0.0); self.pick.hold(0.0); self.side.hold(0.0); }
    fn choose(&mut self, by: isize) { if self.found.is_empty() { return; } self.chosen = self.chosen.saturating_add_signed(by).min(self.found.len() - 1); let l = self.lay(); let row = self.chosen / l.cols; self.top = (self.top / l.cols).clamp(row.saturating_sub(l.rows - 1), row) * l.cols; }
    fn lay(&self) -> &'static Lay { if self.grid { &GRID } else { &ROWS } }
    fn pictures(&mut self) { if self.grid && self.is_open() { let px = (ICON * self.main.scale).round() as u32; self.icons.want(self.apps.iter().map(|a| a.icon.as_str()), px); } }
    /// List or icons. It is remembered; the chosen program stays chosen.
    fn arrange(&mut self, grid: bool) { self.grid = grid; self.top = 0; self.roll = 0.0; self.choose(0); let l = self.lay(); let n = self.chosen - self.top.min(self.chosen); self.pick.hold((n / l.cols) as f64); self.side.hold((n % l.cols) as f64); self.pictures(); let m = memory(); if let Some(d) = m.parent() { let _ = fs::create_dir_all(d); } let _ = fs::write(m, if grid { "icons\n" } else { "list\n" }); }
    fn run(&mut self) { let Some(a) = self.found.get(self.chosen).map(|i| &self.apps[*i]) else { return }; let c = if a.terminal { format!("alacritty -e {}", a.exec) } else { a.exec.clone() }; match umbriel::spawn(&c) { Ok(()) => { self.trouble = None; self.show(false, None) } Err(e) => self.trouble = Some(format!("Umbriel would not open it: {e}")) } }

    /// Where the pointer is on the open panel, and the row under it.
    fn spot(&self) -> (f64, f64) { (self.pointer.0 + self.margins.0 as f64 - panel_left(self.x.value, PANEL.0, self.screen.2), self.pointer.1 + self.margins.1 as f64 - self.y.value) }
    fn row(&self) -> Option<usize> { let i = self.top + place_at(self.spot(), self.lay())?; (self.is_open() && i < self.found.len()).then_some(i) }
    /// The pointer moved: the row under it is the chosen one, and the pointer says what a click would do.
    fn aim(&mut self) { if let Some(i) = self.row() && i != self.chosen { self.chosen = i; self.draw(); } self.cursor(); }
    fn cursor(&mut self) {
        let (x, y) = self.spot(); let want = if !self.is_open() || self.row().is_some() || on_switch((x, y)) { Shape::Pointer } else if (16.0..PANEL.0 - 16.0).contains(&x) && (88.0..134.0).contains(&y) { Shape::Text } else { Shape::Default };
        if self.hover && self.shape != Some(want) && let Some(h) = &self.hand { h.set_shape(self.entered, want); self.shape = Some(want); }
    }

    fn go_home_or_sit(&mut self) {
        if let Some(s) = self.umbriel.screens.iter().find(|s| s.0 == self.here) { self.screen = (s.1, s.2, s.3, s.4); }
        let w = self.umbriel.focused().filter(|w| w.output == self.here); let s = seat(self.sit, self.screen, w); self.hidden = s.hidden && !self.is_open(); let now = self.now();
        if self.placed { self.x.go(s.x, BOUNCE, now); self.y.go(s.y, BOUNCE, now); } else { self.x.hold(s.x); self.y.hold(s.y); self.placed = true; }
    }
    fn news(&mut self) {
        for n in self.umbriel.read() { let now = self.now(); match n {
            News::Opened(w) if w.visible && !w.aside && w.output == self.here && !w.fullscreen => { let p = self.mouth(); self.swell.kick(150.0, BOUNCE, now); self.drops.push(Drop { from: p, to: (w.x - self.screen.0 + w.w / 2.0, w.y - self.screen.1), start: now, home: false }); }
            News::Closed(w) if w.visible && !w.aside && w.output == self.here && !w.fullscreen => { let p = self.mouth(); self.drops.push(Drop { from: (w.x - self.screen.0 + w.w / 2.0, w.y - self.screen.1), to: p, start: now + 0.15, home: true }); }
            News::Opened(_) | News::Closed(_) => {} News::Moved => self.go_home_or_sit(),
        } }
        if !self.drops.is_empty() && self.falling.is_none() {
            let low = self.drops.iter().map(|d| d.from.1.max(d.to.1)).fold(0.0, f64::max) + 48.0; let s = Sheet::new(&self.tools, &self.qh, FALL, "island-fall", self.screen.2, low.min(self.screen.3), self.main.scale);
            let r = self.tools.compositor.create_region(&self.qh, ()); s.surface.set_input_region(Some(&r)); r.destroy(); s.surface.commit(); self.falling = Some(s);
        }
    }
    /// The bottom of the island, where drops leave and come home.
    fn mouth(&self) -> (f64, f64) { (self.x.target, self.y.target + REST.1 + 1.0) }

    fn fall(&mut self) {
        let now = self.now(); let arrived = self.drops.iter().filter(|d| d.home && now >= d.start + FALL_SECONDS).count();
        if arrived > 0 { self.swell.kick(110.0, BOUNCE, now); } self.drops.retain(|d| now < d.start + FALL_SECONDS + if d.home { 0.0 } else { 0.06 });
        if self.drops.is_empty() { self.falling = None; return; }
        let Some(s) = &mut self.falling else { return }; if !s.ready || s.waiting { return; } let drops = &self.drops;
        s.show(&self.tools, &self.qh, true, |c| for d in drops {
            let t = (now - d.start) / FALL_SECONDS; if t < 0.0 { continue; } let (x, y) = fall(d.from, d.to, t);
            if t < 1.0 {
                if t < 0.45 && !d.home { let n = 1.0 - t / 0.45; for i in 0..6 { let k = i as f64 / 6.0; c.dot(mix(d.from.0, x, k), mix(d.from.1, y, k), 7.0 * n * (1.0 - 0.6 * (k * 3.14).sin()), [0; 3], 1.0); } } // the neck, until it tears
                let r = if d.home { mix(5.0, 9.0, t) } else { mix(10.0, 8.0, t) }; c.dot(x, y, r + 1.0, [0x2a; 3], 1.0); c.dot(x, y, r, [0; 3], 1.0);
            } else { let k = (t - 1.0) * FALL_SECONDS / 0.06; let w = mix(18.0, 120.0, k); c.body(d.to.0 - w / 2.0, d.to.1 - 1.0, w, mix(12.0, 3.0, k), 6.0, [0; 3], 1.0 - k); } // it hits the edge and spreads
        });
    }

    fn draw(&mut self) {
        if !self.main.ready || self.main.waiting || !self.placed { return; }
        let now = self.now(); let (n, l) = (self.chosen - self.top, self.lay()); let to = ((n / l.cols) as f64, (n % l.cols) as f64); if to != (self.pick.target, self.side.target) { self.pick.hop(to.0, 0.5, HOP, now); self.side.hop(to.1, 0.5, HOP, now); self.pop.kick(70.0, HOP, now); }
        for s in [&mut self.open, &mut self.x, &mut self.y, &mut self.swell, &mut self.wide, &mut self.pick, &mut self.side, &mut self.pop] { s.tick(now); }
        let p = self.open.value; let k = p.clamp(0.0, 1.0); let hurry = (self.x.speed.abs() * 0.022).min(46.0); let swell = self.swell.value;
        let (w, h) = (mix(self.wide.value + hurry + swell * 1.6, PANEL.0, p).max(24.0), mix(REST.1 - hurry * 0.16 + swell, PANEL.1, p).max(16.0));
        let left = mix(self.x.value - w / 2.0, panel_left(self.x.value, w, self.screen.2), k); let top = self.y.value + (1.0 - k) * hurry * 0.08;
        let (mx, my) = ((left + w / 2.0 - SIZE.0 / 2.0).floor(), (top - 6.0).floor()); let margins = (mx as i32, my as i32); let (x, y) = (left - mx, top - my);
        if margins != self.margins { self.margins = margins; self.main.layer.set_margin(margins.1, 0, 0, margins.0); }
        let moving = self.open.moving || self.x.moving || self.y.moving || self.swell.moving || self.wide.moving || self.pick.moving || self.side.moving || self.pop.moving;
        let r = self.tools.compositor.create_region(&self.qh, ()); if !self.hidden { r.add(x as i32, y as i32, w as i32, h as i32); } self.main.surface.set_input_region(Some(&r)); r.destroy();
        let (hour, minute, day, date) = clock(); let App { main, tools, qh, words, theme, apps, found, top: first, query, trouble, hidden, figures, dots, pick, side, pop, icons, grid, .. } = self;
        if let Some(w) = words { w.sweep(); }
        let shown = main.show(tools, qh, moving, |c| {
            if *hidden { return; }
            c.body(x, y, w, h, mix(16.0, 28.0, k), [0x2a; 3], 1.0); c.body(x + 1.0, y + 1.0, w - 2.0, h - 2.0, mix(15.0, 27.0, k), [0; 3], 1.0);
            let wide = ((w - REST.0) / (HOVER - REST.0)).clamp(0.0, 1.0);
            let low = h.min(REST.1 + swell.max(0.0)); // it stays along the top while the panel grows below it
            match figures { // the time: it only ever travels and grows
                Some(g) if !*dots => { let tall = mix(11.5, 34.0, k); c.figures(g, hour, minute, x + mix(mix((w - g.width(tall)) / 2.0, 16.0, wide), EDGE, k), y + mix((low - tall) / 2.0, 30.0, k), tall, theme.ink, theme.accent) }
                _ => { let cell = mix(2.6, 5.4, k); c.time(hour, minute, x + mix(mix((w - 27.2 * cell) / 2.0, 14.0, wide), EDGE, k), y + mix((low - 7.0 * cell) / 2.0, 28.0, k), cell, theme.ink) }
            }
            let Some(f) = words else { return }; let clip = [x + 6.0, y + 2.0, x + w - 6.0, y + h - 2.0];
            let hint = ((w - 130.0) / 60.0).clamp(0.0, 1.0) * (1.0 - k * 5.0).clamp(0.0, 1.0); if hint > 0.0 && p < 0.2 { c.text(f, &date[..], x + 82.0, y + 7.0, 13.0, theme.dim, hint, clip); }
            let a = ((p - 0.3) / 0.5).clamp(0.0, 1.0); if a > 0.0 { panel(c, f, theme, x, y, a, clip, &Panel { day: &day, date: &date, query, apps, found, pick: pick.value, pop: pop.value, first: *first, trouble: trouble.as_deref(), side: side.value, icons, grid: *grid }); }
        });
        if shown && !moving { self.last = None; }
    }

    fn call(&mut self, line: &str) -> String {
        let (f, rest) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
        match f {
            "open" => self.show(true, None), "close" => self.show(false, None), "toggle" => { let o = self.is_open(); self.show(!o, None) }
            "sit" => { self.sit = match rest { "on" => true, "off" => false, "" => !self.sit, _ => return "sit takes on, off or nothing".into() }; self.go_home_or_sit(); }
            "look" => match rest { "clean" => self.dots = false, "dots" => self.dots = true, _ => return "look takes clean or dots".into() },
            "apps" => { let g = match rest { "icons" => true, "list" => false, "" => !self.grid, _ => return "apps takes icons, list or nothing".into() }; self.arrange(g); }
            "type" => { if !self.is_open() { self.show(true, None); } self.query = rest.into(); self.search(); }
            "finger" => self.finger(rest),
            "state" => { let n = self.now(); self.open.tick(n); let s = serde_json::json!({"open": self.open.value, "x": self.x.value, "y": self.y.value, "sit": self.sit, "keyboard": self.focus, "found": self.found.iter().take(5).map(|i| self.apps[*i].name.clone()).collect::<Vec<_>>(), "query": self.query, "chosen": self.chosen, "grid": self.grid, "pictures": !self.icons.waiting(), "falling": self.drops.len(), "frames": self.late.0, "late": self.late.1, "screen": self.here, "trouble": self.trouble}); return s.to_string(); }
            "help" => return FUNCTIONS.iter().map(|(n, d)| format!("{n:8} {d}")).collect::<Vec<_>>().join("\n"), "quit" => self.dead = true,
            _ => return format!("no function called {f:?}; try: island msg help"),
        }
        self.draw(); "ok".into()
    }
    /// b FINGERS | u DX DY SECONDS | e CANCELLED SECONDS
    fn finger(&mut self, line: &str) {
        let f: Vec<f64> = line.split(' ').skip(1).filter_map(|n| n.parse().ok().filter(|v: &f64| v.is_finite())).collect();
        match (line.as_bytes().first(), &f[..]) {
            (Some(b'b'), [n]) => self.pull = (*n == 4.0).then(|| { let v = self.open.value; Pull::new(v, false) }),
            (Some(b'u'), [dx, dy, t]) => {
                let at = { let n = self.now(); self.open.tick(n); self.open.value }; let Some(p) = &mut self.pull else { return }; p.side += dx; p.add(*t, *dy);
                if !p.sure { if p.way.hypot(p.side) < 6.0 { return; } if p.side.abs() > p.way.abs() || (p.way < 0.0 && at < 0.02) { self.pull = None; return; } (p.sure, p.start) = (true, at); } // sideways, and up from rest, are Umbriel's
                let v = rubber(p.start + p.way / REACH); if !self.is_open() && self.apps.is_empty() { self.apps = apps::all(); self.query.clear(); self.search(); } self.open.hold(v); self.draw();
            }
            (Some(b'e'), [off, t]) => { let Some(p) = self.pull.take().filter(|p| p.sure) else { return }; let v = p.speed(*t); let yes = if *off == 1.0 { p.start > 0.5 } else { self.open.value + v * 0.12 > 0.5 }; self.land(yes, v); }
            _ => {}
        }
    }
    fn land(&mut self, yes: bool, speed: f64) { let v = self.open.value; self.show(yes, Some(speed)); if (v - self.open.target).abs() < 0.001 { self.open.moving = true; } self.draw(); }

    #[allow(non_upper_case_globals)]
    fn key(&mut self, code: u32) {
        let Some((state, ..)) = &self.keys else { return }; let c = (code + 8).into(); let (sym, text) = (state.key_get_one_sym(c), state.key_get_utf8(c)); let ctrl = state.mod_name_is_active(xkb::MOD_NAME_CTRL, xkb::STATE_MODS_EFFECTIVE);
        if !self.is_open() { return; } use xkb::keysyms::*; let l = self.lay();
        match sym.raw() {
            KEY_Escape => if self.query.is_empty() { self.show(false, None) } else { self.query.clear(); self.search() }, KEY_Return | KEY_KP_Enter => self.run(),
            KEY_Tab => self.choose(1), KEY_ISO_Left_Tab => self.choose(-1), KEY_Right if self.grid => self.choose(1), KEY_Left if self.grid => self.choose(-1),
            KEY_Down => self.choose(l.cols as isize), KEY_Up => self.choose(-(l.cols as isize)), KEY_Page_Down => self.choose((l.rows * l.cols) as isize), KEY_Page_Up => self.choose(-((l.rows * l.cols) as isize)), KEY_i if ctrl => self.arrange(!self.grid),
            KEY_BackSpace => { if ctrl { let t = self.query.trim_end(); let n = t.rfind(' ').map_or(0, |i| i + 1); self.query.truncate(n); } else { self.query.pop(); } self.search() }
            _ if !ctrl && !text.is_empty() && !text.chars().any(char::is_control) => { self.trouble = None; self.query += &text; self.search() } _ => return,
        } self.draw();
    }
    fn click(&mut self) {
        if !self.is_open() { return self.show(true, None); }
        if let Some(i) = self.row() { self.chosen = i; self.run(); } else if on_switch(self.spot()) { self.arrange(!self.grid); }
    }
    /// Everything that happens by itself. Returns how long nothing will.
    fn alarms(&mut self) -> i32 {
        let now = self.now(); let mut next = now + (60 - unsafe { libc::time(std::ptr::null_mut()) } % 60) as f64 + 0.02;
        if let Some((k, at)) = self.held { if now >= at { let rate = self.keys.as_ref().map_or(25, |k| k.1).max(1); self.held = Some((k, now + 1.0 / rate as f64)); self.key(k); } if let Some((_, at)) = self.held { next = next.min(at); } }
        if let Some(at) = self.lost { if now >= at { self.lost = None; if self.is_open() && !self.focus { if self.pull.is_some() || self.push.is_some() { self.lost = Some(now + 0.1); } else { self.show(false, None); self.draw(); } } } } if let Some(at) = self.lost { next = next.min(at); }
        if let Some(p) = &self.push { if now >= p.until { let (p, v) = (self.push.take().unwrap(), self.open.value); let s = p.trail.first().zip(p.trail.last()).map_or(0.0, |(a, b)| if b.0 - a.0 < 0.001 { 0.0 } else { (b.1 - a.1) / (b.0 - a.0) / REACH }); self.land(v + s * 0.12 > 0.5, s); } else { next = next.min(p.until); } }
        if self.umbriel.fd().is_none() { next = next.min(now + 1.0); }
        ((next - now) * 1000.0).ceil().clamp(0.0, 60_000.0) as i32
    }
}

const ROW: f64 = 40.0; const ICON: f64 = 44.0;
/// How the programs are laid out below LIST: how many beside and below each other, and how big a place is.
struct Lay { cols: usize, rows: usize, w: f64, h: f64, step: f64 }
const ROWS: Lay = Lay { cols: 1, rows: 6, w: PANEL.0 - 32.0, h: ROW, step: 20.0 }; const GRID: Lay = Lay { cols: 6, rows: 3, w: (PANEL.0 - 32.0) / 6.0, h: 80.0, step: 40.0 };
 const LIST: f64 = 146.0; const EDGE: f64 = 28.0; const HOVER: f64 = 184.0;
struct Panel<'a> { day: &'a str, date: &'a str, query: &'a str, apps: &'a [apps::App], found: &'a [usize], pick: f64, pop: f64, first: usize, trouble: Option<&'a str>, side: f64, icons: &'a icons::Icons, grid: bool }
#[allow(clippy::too_many_arguments)]
fn panel(c: &mut Canvas, f: &mut Words, t: &Theme, x: f64, y: f64, a: f64, clip: [f64; 4], p: &Panel) {
    let right = clip[2] + 6.0; let full = (right - x - 32.0).max(0.0); let end = right - EDGE; // everything hangs from two edges
    let w = f.width(p.day, 15.0, c.scale); c.text(f, p.day, end - w, y + 27.0, 15.0, t.ink, a, clip); let w = f.width(p.date, 13.0, c.scale); c.text(f, p.date, end - w, y + 47.0, 13.0, t.dim, a, clip);
    if y + 136.0 < clip[3] { c.body(x + 16.0, y + 88.0, full, 46.0, 12.0, [0x17; 3], a); }
    let wide = if p.query.is_empty() { c.text(f, "Search", x + EDGE + 6.0, y + 100.0, 16.0, [0x8a; 3], a, clip); 0.0 } else { c.text(f, p.query, x + EDGE, y + 100.0, 16.0, t.ink, a, clip); f.width(p.query, 16.0, c.scale) + 1.0 };
    let caret = x + EDGE + wide; if caret < end && y + 122.0 < clip[3] { c.flat(caret, y + 101.0, 2.0, 20.0, t.accent, a); }
    if p.grid { grid(c, f, t, x, y, a, clip, p); } else {
        let top = y + LIST + p.pick * ROW; if !p.found.is_empty() && top + ROW <= clip[3] { let g = p.pop.clamp(-2.0, 2.0); c.body(x + 16.0 - g, top - g, full + 2.0 * g, ROW - 2.0 + 2.0 * g, 12.0 + g, t.accent, a); }
        for (n, i) in p.found.iter().skip(p.first).take(ROWS.rows).enumerate() {
            let top = y + LIST + n as f64 * ROW; if top + ROW > clip[3] { break; } let on = (n as f64 - p.pick).abs() < 0.5; let ink = if on { paint::on(t.accent) } else { t.ink };
            if on { let w = f.width("Enter", 12.0, c.scale); c.text(f, "Enter", end - w, top + 11.0, 12.0, ink, a, clip); }
            c.text(f, &p.apps[*i].name, x + EDGE, top + 9.0, 15.0, ink, a, [clip[0], clip[1], if on { end - 48.0 } else { end }, clip[3]]);
        }
    }
    if p.found.is_empty() && !p.query.is_empty() { c.text(f, "Nothing by that name", x + EDGE, y + LIST + 9.0, 15.0, t.dim, a, clip); }
    let other = if p.grid { "List" } else { "Icons" }; let w = f.width(other, 12.0, c.scale); c.text(f, other, end - w, y + 402.0, 12.0, t.dim, a, clip);
    let short = [clip[0], clip[1], end - 64.0, clip[3]]; let name = p.found.get(p.first + (p.pick.round() * GRID.cols as f64 + p.side.round()).max(0.0) as usize).filter(|_| p.grid);
    match (p.trouble, name) { (Some(e), _) => c.text(f, e, x + EDGE, y + 402.0, 12.0, [0xff, 0x6a, 0x6a], a, short), (_, Some(i)) => c.text(f, &p.apps[*i].name, x + EDGE, y + 399.0, 15.0, t.ink, a, short), _ => c.text(f, "Esc to go back", x + EDGE, y + 402.0, 12.0, t.dim, a, short) };
}
/// Only pictures; the chosen one stands on the accent and its name is at the bottom.
#[allow(clippy::too_many_arguments)]
fn grid(c: &mut Canvas, f: &mut Words, t: &Theme, x: f64, y: f64, a: f64, clip: [f64; 4], p: &Panel) {
    let l = &GRID; let tile = 68.0; let at = |col: f64, row: f64, size: f64| (x + 16.0 + (col + 0.5) * l.w - size / 2.0, y + LIST + (row + 0.5) * l.h - size / 2.0); let fits = |q: (f64, f64), size: f64| q.0 + size <= clip[2] && q.1 + size <= clip[3];
    let g = p.pop.clamp(-3.0, 3.0); let q = at(p.side, p.pick, tile + 2.0 * g); if !p.found.is_empty() && fits(q, tile) { c.body(q.0, q.1, tile + 2.0 * g, tile + 2.0 * g, 18.0 + g, t.accent, a); }
    for (n, i) in p.found.iter().skip(p.first).take(l.cols * l.rows).enumerate() {
        let q = at((n % l.cols) as f64, (n / l.cols) as f64, ICON); if !fits(q, ICON + 8.0) { continue; } let app = &p.apps[*i];
        if let Some(i) = p.icons.get(&app.icon) { c.picture(i, q.0, q.1, a); } else { c.body(q.0, q.1, ICON, ICON, 12.0, [0x26; 3], a); let s: String = app.name.chars().take(1).flat_map(char::to_uppercase).collect(); let w = f.width(&s, 20.0, c.scale); c.text(f, &s, q.0 + (ICON - w) / 2.0, q.1 + 9.0, 20.0, t.ink, a, clip); }
    }
}
fn clock() -> (u32, u32, String, String) {
    let mut now = 0; let mut t: libc::tm = unsafe { std::mem::zeroed() }; unsafe { libc::time(&mut now); libc::localtime_r(&now, &mut t); }
    let day = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"][t.tm_wday as usize % 7]; let month = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"][t.tm_mon as usize % 12];
    (t.tm_hour as u32, t.tm_min as u32, day.into(), format!("{} {month}", t.tm_mday))
}
fn palette() -> String { env::var("ISLAND_PALETTE").unwrap_or_else(|_| format!("{}/.config/noctalia/palettes/Wallpaper.json", env::var("HOME").unwrap_or_default())) }
/// The wallpaper's colours. A missing or odd file keeps the plain ones.
fn theme() -> Theme {
    let v: serde_json::Value = fs::read(palette()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let c = |k: &str, or: Rgb| v["dark"][k].as_str().and_then(|s| u32::from_str_radix(s.strip_prefix('#')?.get(..6)?, 16).ok()).map_or(or, |n| [(n >> 16) as u8, (n >> 8) as u8, n as u8]);
    // greys with only a breath of the picture; the accent is the one colour
    let calm = |c: Rgb, grey: f64| c.map(|v| mix(v as f64, grey, 0.75) as u8);
    Theme { ink: calm(c("on_surface", [0xf2; 3]), 244.0), dim: calm(c("on_surface_variant", [0xa3; 3]), 163.0), accent: c("primary", [0xf2; 3]) }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for App { fn event(a: &mut Self, r: &wl_registry::WlRegistry, e: wl_registry::Event, _: &GlobalListContents, _: &Connection, qh: &QueueHandle<Self>) { if let wl_registry::Event::Global { name, interface, version } = e && interface == "wl_output" && version >= 4 { a.outputs.push((r.bind(name, 4, qh, ()), String::new())); } } }
impl Dispatch<wl_output::WlOutput, ()> for App { fn event(a: &mut Self, o: &wl_output::WlOutput, e: wl_output::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) { if let wl_output::Event::Name { name } = e && let Some(x) = a.outputs.iter_mut().find(|x| x.0 == *o) { x.1 = name; } } }
impl Dispatch<wl_surface::WlSurface, u32> for App { fn event(a: &mut Self, _: &wl_surface::WlSurface, e: wl_surface::Event, id: &u32, _: &Connection, _: &QueueHandle<Self>) { if let wl_surface::Event::Enter { output } = e && *id == MAIN && let Some(x) = a.outputs.iter().find(|x| x.0 == output) && a.here != x.1 { a.here = x.1.clone(); a.go_home_or_sit(); a.draw(); } } }
impl Dispatch<ZwlrLayerSurfaceV1, u32> for App { fn event(a: &mut Self, l: &ZwlrLayerSurfaceV1, e: zwlr_layer_surface_v1::Event, id: &u32, _: &Connection, _: &QueueHandle<Self>) { match e {
    zwlr_layer_surface_v1::Event::Configure { serial, .. } => { l.ack_configure(serial); if *id == MAIN { a.main.ready = true; a.draw(); } else { if let Some(s) = &mut a.falling { s.ready = true; } a.fall(); } }
    zwlr_layer_surface_v1::Event::Closed => if *id == MAIN { a.dead = true; } else { a.falling = None; a.drops.clear(); }, _ => {} } } }
impl Dispatch<WpFractionalScaleV1, u32> for App { fn event(a: &mut Self, _: &WpFractionalScaleV1, e: wp_fractional_scale_v1::Event, id: &u32, _: &Connection, _: &QueueHandle<Self>) { if let wp_fractional_scale_v1::Event::PreferredScale { scale } = e { let s = scale as f64 / 120.0; if *id == MAIN { a.main.scale = s; a.draw(); } else if let Some(f) = &mut a.falling { f.scale = s; } } } }
impl Dispatch<wl_buffer::WlBuffer, (u32, u32, usize)> for App { fn event(a: &mut Self, _: &wl_buffer::WlBuffer, _: wl_buffer::Event, (id, turn, i): &(u32, u32, usize), _: &Connection, _: &QueueHandle<Self>) { if a.main.is(*id) { if a.main.freed(*turn, *i) { a.draw(); } } else if a.falling.as_mut().is_some_and(|f| f.freed(*turn, *i)) { a.fall(); } } }
impl Dispatch<wl_callback::WlCallback, u32> for App { fn event(a: &mut Self, _: &wl_callback::WlCallback, e: wl_callback::Event, id: &u32, _: &Connection, _: &QueueHandle<Self>) { if let wl_callback::Event::Done { callback_data: t } = e { if *id == MAIN { if let Some(l) = a.last { a.late.0 += 1; if t.wrapping_sub(l) > 25 { a.late.1 += 1; } } a.last = Some(t); a.main.waiting = false; a.draw(); } else { if let Some(f) = &mut a.falling { f.waiting = false; } a.fall(); a.draw(); } } } }
impl Dispatch<wl_seat::WlSeat, ()> for App { fn event(a: &mut Self, s: &wl_seat::WlSeat, e: wl_seat::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) { if let wl_seat::Event::Capabilities { capabilities: WEnum::Value(c) } = e { if c.contains(wl_seat::Capability::Pointer) { let p = s.get_pointer(qh, ()); a.hand = a.shapes.as_ref().map(|m| m.get_pointer(&p, qh, ())); } if c.contains(wl_seat::Capability::Keyboard) { s.get_keyboard(qh, ()); } } } }
impl Dispatch<wl_pointer::WlPointer, ()> for App { fn event(a: &mut Self, _: &wl_pointer::WlPointer, e: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) { let now = a.now(); match e {
    wl_pointer::Event::Enter { serial, surface_x, surface_y, .. } => { a.pointer = (surface_x, surface_y); a.hover = true; (a.entered, a.shape) = (serial, None); if a.open.value > 0.9 { a.aim(); } else { a.cursor(); } /* a panel growing under a resting pointer chooses nothing */ a.wide.go(HOVER, BOUNCE, now); a.draw(); }
    wl_pointer::Event::Leave { .. } => { a.hover = false; a.wide.go(REST.0, CALM, now); if a.is_open() && !a.focus && a.lost.is_none() { a.lost = Some(now + 0.25); } a.draw(); }
    wl_pointer::Event::Motion { surface_x, surface_y, .. } => { a.pointer = (surface_x, surface_y); a.aim(); }
    wl_pointer::Event::Button { state: WEnum::Value(wl_pointer::ButtonState::Pressed), button: 0x110, .. } => { a.click(); a.cursor(); a.draw(); }
    wl_pointer::Event::Axis { axis: WEnum::Value(wl_pointer::Axis::VerticalScroll), value, .. } if a.is_open() || a.push.is_some() => { // over the list two fingers move the choice, both ways; above it they push the island shut, and it follows them
        if a.push.is_none() && a.spot().1 >= LIST { let l = a.lay(); let n = rolled(&mut a.roll, value, l.step); if n != 0 { a.choose(n * l.cols as isize); a.draw(); } return; } if a.push.is_none() && value > 0.0 && a.pull.is_none() || a.push.is_some() { let v = a.open.value; let p = a.push.get_or_insert_with(|| Pull::new(v, true)); p.add(now, -value); p.until = now + 0.06; let v = rubber(p.start + p.way / REACH); a.open.value = v; a.open.moving = false; a.draw(); } }
    _ => {} } } }
impl Dispatch<wl_keyboard::WlKeyboard, ()> for App { fn event(a: &mut Self, _: &wl_keyboard::WlKeyboard, e: wl_keyboard::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) { match e {
    wl_keyboard::Event::Keymap { fd, size, .. } => { let mut t = vec![0; size as usize]; if std::os::unix::fs::FileExt::read_exact_at(&fs::File::from(fd), &mut t, 0).is_ok() { /* from the start, whoever read it before us */ let t = String::from_utf8_lossy(&t).trim_end_matches('\0').to_string(); let c = xkb::Context::new(xkb::CONTEXT_NO_FLAGS); if let Some(m) = xkb::Keymap::new_from_string(&c, t, xkb::KEYMAP_FORMAT_TEXT_V1, xkb::KEYMAP_COMPILE_NO_FLAGS) { let (r, d) = a.keys.as_ref().map_or((25, 400), |k| (k.1, k.2)); a.keys = Some((xkb::State::new(&m), r, d)); } } }
    wl_keyboard::Event::Enter { .. } => { a.focus = true; a.lost = None; if a.firm { a.firm = false; let o = a.is_open(); a.ask(o); } }
    wl_keyboard::Event::Leave { .. } => { a.focus = false; a.held = None; if a.is_open() { a.lost = Some(a.now() + 0.25); } }
    wl_keyboard::Event::Key { key, state: WEnum::Value(s), .. } => if s == KeyState::Pressed { let d = a.keys.as_ref().map_or(400, |k| k.2); a.held = Some((key, a.now() + d as f64 / 1000.0)); a.key(key); } else if a.held.is_some_and(|h| h.0 == key) { a.held = None; }
    wl_keyboard::Event::Modifiers { mods_depressed, mods_latched, mods_locked, group, .. } => if let Some(k) = &mut a.keys { k.0.update_mask(mods_depressed, mods_latched, mods_locked, 0, 0, group); }
    wl_keyboard::Event::RepeatInfo { rate, delay } => if let Some(k) = &mut a.keys { (k.1, k.2) = (rate, delay); } _ => {} } } }
delegate_noop!(App: ignore wl_shm::WlShm); delegate_noop!(App: wl_compositor::WlCompositor); delegate_noop!(App: wl_shm_pool::WlShmPool); delegate_noop!(App: wl_region::WlRegion); delegate_noop!(App: ZwlrLayerShellV1); delegate_noop!(App: WpViewporter); delegate_noop!(App: WpViewport); delegate_noop!(App: WpCursorShapeManagerV1); delegate_noop!(App: WpCursorShapeDeviceV1); delegate_noop!(App: WpFractionalScaleManagerV1);

fn memory() -> std::path::PathBuf { env::var("XDG_STATE_HOME").map(Into::into).unwrap_or_else(|_| std::path::PathBuf::from(env::var("HOME").unwrap_or_default()).join(".local/state")).join("island/apps") }
fn socket() -> String { env::var("ISLAND_SOCKET").unwrap_or_else(|_| format!("{}/island-{}.sock", env::var("XDG_RUNTIME_DIR").unwrap_or_default(), env::var("WAYLAND_DISPLAY").unwrap_or_default())) }
fn message(words: &[String]) -> ! {
    let go = || -> std::io::Result<String> { let mut s = UnixStream::connect(socket())?; s.set_read_timeout(Some(Duration::from_secs(2)))?; s.write_all(format!("{}\n", words.join(" ")).as_bytes())?; let mut r = String::new(); s.read_to_string(&mut r)?; Ok(r) };
    match go() { Ok(r) => { println!("{r}"); exit(if r.starts_with("no function") { 2 } else { 0 }) } Err(e) => { eprintln!("the island is not running ({e})"); exit(1) } }
}
fn font() -> Option<Words> { let p = env::var("ISLAND_FONT").ok().or_else(|| Some(env::current_exe().ok()?.parent()?.parent()?.join("share/island/InterVariable.ttf").to_string_lossy().into_owned()))?; match fs::read(&p) { Ok(b) => Words::new(b), Err(e) => { eprintln!("island: no font at {p} ({e}); the clock still works"); None } } }
fn watch_palette() -> RawFd { unsafe { let fd = libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK); let p = palette(); if let Some((d, _)) = p.rsplit_once('/') && let Ok(d) = std::ffi::CString::new(d) { libc::inotify_add_watch(fd, d.as_ptr(), libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO); } fd } }

static STOP: AtomicBool = AtomicBool::new(false);
extern "C" fn stop(_: libc::c_int) { STOP.store(true, Ordering::Relaxed); }

fn main() {
    let args: Vec<String> = env::args().skip(1).collect(); if args.first().is_some_and(|a| a == "msg") { message(&args[1..]); }
    if UnixStream::connect(socket()).is_ok() { eprintln!("an island is already running"); exit(1); }
    let c = Connection::connect_to_env().unwrap_or_else(|e| { eprintln!("island: no Wayland screen: {e}"); exit(1) }); let (g, mut q) = registry_queue_init::<App>(&c).expect("registry"); let qh = q.handle();
    let tools = (|| Some(Tools { compositor: g.bind(&qh, 4..=5, ()).ok()?, shm: g.bind(&qh, 1..=1, ()).ok()?, shell: g.bind(&qh, 1..=4, ()).ok()?, viewports: g.bind(&qh, 1..=1, ()).ok()?, scales: g.bind(&qh, 1..=1, ()).ok()? }))().unwrap_or_else(|| { eprintln!("island: this compositor lacks something it needs (layer shell, viewporter or fractional scale)"); exit(1) });
    let outputs = g.contents().with_list(|l| l.iter().filter(|o| o.interface == "wl_output" && o.version >= 4).map(|o| (g.registry().bind(o.name, 4, &qh, ()), String::new())).collect()); let _seat: Option<wl_seat::WlSeat> = g.bind(&qh, 1..=5, ()).ok();
    let main = Sheet::new(&tools, &qh, MAIN, "island", SIZE.0, SIZE.1, 1.0); main.surface.commit();
    let _ = fs::remove_file(socket()); let listener = UnixListener::bind(socket()).expect("socket"); listener.set_nonblocking(true).unwrap();
    let a_qh = qh.clone(); let mut words = font(); let mut a = App { tools, main, falling: None, drops: vec![], qh, born: Instant::now(), last: None, late: (0, 0), open: Spring::new(0.0, 0.0008), x: Spring::new(720.0, 0.2), y: Spring::new(6.0, 0.2), swell: Spring::new(0.0, 0.2), wide: Spring::new(REST.0, 0.2), sit: env::var("ISLAND_SIT").is_ok_and(|v| v == "1"), hidden: false, placed: false, margins: (i32::MIN, 0),
        figures: words.as_mut().map(|w| w.figures()), words, dots: env::var("ISLAND_LOOK").is_ok_and(|v| v == "dots"), theme: theme(), apps: vec![], found: vec![], chosen: 0, top: 0, query: String::new(), trouble: None, umbriel: Umbriel::default(), screen: (0.0, 0.0, 1440.0, 900.0), outputs, here: String::new(), keys: None, held: None, hover: false, pointer: (0.0, 0.0), focus: false, firm: false, lost: None, asked: KeyboardInteractivity::None, pull: None, push: None, dead: false,
        icons: Default::default(), grid: match env::var("ISLAND_APPS") { Ok(v) => v == "icons", _ => fs::read_to_string(memory()).is_ok_and(|v| v.trim() == "icons") }, side: Spring::new(0.0, 0.002),
        pick: Spring::new(0.0, 0.002), pop: Spring::new(0.0, 0.05), roll: 0.0, shapes: g.bind(&a_qh, 1..=1, ()).ok(), hand: None, entered: 0, shape: None };
    let colours = watch_palette(); let mut fingers = fingers::Fingers::new(); let mut clients: Vec<UnixStream> = vec![]; let mut tried = -10.0;
    for s in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] { unsafe { libc::signal(s, stop as *const () as libc::sighandler_t); } }
    let pours = env::var("ISLAND_POUR").is_ok_and(|v| v == "1"); if pours { umbriel::pour(true); }
    // wait for Umbriel's first word on screens and windows, so it starts in the right place
    a.umbriel.connect(); q.roundtrip(&mut a).expect("Wayland"); if a.here.is_empty() && let [(_, n)] = &a.outputs[..] { a.here = n.clone(); }
    while !a.dead && !STOP.load(Ordering::Relaxed) {
        let seen = (a.placed, a.hidden); a.news(); if (a.placed, a.hidden) != seen { a.draw(); } // found its place, or must hide or come back
        if !a.placed { if !a.umbriel.screens.is_empty() || a.now() > 0.3 { if a.here.is_empty() && let Some(s) = a.umbriel.screens.first() { a.here = s.0.clone(); } a.go_home_or_sit(); a.draw(); } }
        else if !a.main.waiting && (a.open.moving || a.x.moving || a.y.moving || a.swell.moving || a.wide.moving || a.pick.moving || a.side.moving || a.pop.moving) { a.draw(); }
        if a.umbriel.fd().is_none() && a.now() - tried > 1.0 { tried = a.now(); if a.umbriel.connect() && pours { umbriel::pour(true); } }
        let mut wait = a.alarms(); if !a.placed { wait = wait.min(50); } if a.icons.waiting() { wait = wait.min(16); }
        q.dispatch_pending(&mut a).expect("Wayland"); if q.flush().is_err() { break; } let Some(r) = q.prepare_read() else { continue };
        let mut p: Vec<libc::pollfd> = [r.connection_fd().as_raw_fd(), a.umbriel.fd().unwrap_or(-1), listener.as_raw_fd(), colours, fingers.as_ref().map_or(-1, |f| f.fd())].into_iter().chain(clients.iter().map(|c| c.as_raw_fd())).map(|fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 }).collect();
        let n = unsafe { libc::poll(p.as_mut_ptr(), p.len() as _, wait) }; let on = |i: usize| p[i].revents != 0;
        if n > 0 && on(0) { if r.read().is_err() { break; } } else { drop(r); } if n == 0 { a.draw(); } // a new minute
        if a.icons.arrived() { a.draw(); }
        if on(3) { let mut b = [0u8; 4096]; unsafe { while libc::read(colours, b.as_mut_ptr().cast(), b.len()) > 0 {} } a.theme = theme(); a.draw(); }
        if on(4) && let Some(f) = &mut fingers { for l in f.read() { a.finger(&l); } }
        for i in (0..clients.len()).rev() { if on(5 + i) { let mut c = clients.swap_remove(i); let mut b = [0; 2048]; if let Ok(n) = c.read(&mut b) && n > 0 { let r = a.call(&String::from_utf8_lossy(&b[..n])); let _ = c.write_all(r.as_bytes()); } } }
        if on(2) { while let Ok((c, _)) = listener.accept() { let _ = c.set_nonblocking(true); if clients.len() < 16 { clients.push(c); } } }
        q.dispatch_pending(&mut a).expect("Wayland");
    }
    if pours { umbriel::pour(false); } let _ = fs::remove_file(socket()); let _ = IntoRawFd::into_raw_fd(listener);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn a_place_is_found_under_the_pointer() {
        assert_eq!(place_at((260.0, LIST + 1.0), &ROWS), Some(0)); assert_eq!(place_at((260.0, LIST + ROW * 1.5), &ROWS), Some(1)); assert_eq!(place_at((17.0, LIST + 1.0), &GRID), Some(0)); assert_eq!(place_at((503.0, LIST + 239.0), &GRID), Some(17)); assert_eq!(place_at((16.0 + GRID.w * 1.5, LIST + 100.0), &GRID), Some(7));
        for l in [&ROWS, &GRID] { for p in [(260.0, LIST - 1.0), (4.0, LIST + 1.0), (506.0, LIST + 1.0), (260.0, LIST + 241.0), (f64::NAN, f64::NAN)] { assert_eq!(place_at(p, l), None, "{p:?}"); } }
    }
    #[test] fn small_finger_movements_add_up_both_ways() {
        let mut r = 0.0; assert_eq!((0..40).map(|_| rolled(&mut r, 1.5, 20.0)).sum::<isize>(), 3);
        r = 0.0; assert_eq!((0..40).map(|_| rolled(&mut r, -1.5, 20.0)).sum::<isize>(), -3);
        r = 19.0; assert_eq!(rolled(&mut r, -1.0, 20.0), 0); assert_eq!(r, -1.0); assert_eq!(rolled(&mut r, f64::NAN, 20.0), 0); assert_eq!(r, -1.0);
    }
}
