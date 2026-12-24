//! Events from the screen, the pointer and the keyboard, passed on to the island.
//!
//! Wayland calls `event` once for everything that happens. Each one below does as little as possible:
//! it remembers what it must and calls a method of `App`.

use std::os::unix::fs::FileExt;

use wayland_client::globals::GlobalListContents;
use wayland_client::protocol::wl_keyboard::{self, KeyState, WlKeyboard};
use wayland_client::protocol::wl_pointer::{self, WlPointer};
use wayland_client::protocol::wl_surface::{self, WlSurface};
use wayland_client::protocol::wl_touch::{self, WlTouch};
use wayland_client::protocol::{
    wl_buffer, wl_callback, wl_compositor, wl_output, wl_region, wl_registry, wl_seat, wl_shm, wl_shm_pool,
};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::{
    self, ExtIdleNotificationV1,
};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::ExtIdleNotifierV1;
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::{
    Shape as Cursor, WpCursorShapeDeviceV1,
};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_manager_v1::WpCursorShapeManagerV1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::{
    self, WpFractionalScaleV1,
};
use wayland_protocols::wp::viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::ZwlrLayerShellV1;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    self, KeyboardInteractivity, ZwlrLayerSurfaceV1,
};
use xkbcommon::xkb;

use crate::app::{App, FALL, MAIN};
use crate::clock;
use crate::message::Kind;
use crate::page::Page;
use crate::screens::Monitor;
use crate::sheet::Sheet;

/// The left button, as Linux numbers it.
const LEFT_BUTTON: u32 = 0x110;
const RIGHT_BUTTON: u32 = 0x111;

/// What the island knows about pointer and keyboard.
pub struct Input {
    pub pointer: (f64, f64),
    /// The last scroll came from a mouse wheel, not from fingers.
    pub wheel: bool,
    over: bool,
    /// Needed to change the cursor.
    entered: u32,
    cursor: Option<Cursor>,
    cursors: Option<WpCursorShapeDeviceV1>,
    /// One of each at most, however many are plugged in: with two, every click would count twice.
    mouse: Option<wl_pointer::WlPointer>,
    fingers: Option<wl_touch::WlTouch>,
    keys: Option<wl_keyboard::WlKeyboard>,
    pub cursor_manager: Option<WpCursorShapeManagerV1>,

    keymap: Option<xkb::State>,
    /// Keys a second, and milliseconds before the first repeat.
    repeat: (i32, i32),
    /// The key that is being handled was not pressed again: it is held down.
    pub repeats: bool,
    /// The key held down, and when it repeats.
    held: Option<(u32, f64)>,
    /// We have the keyboard.
    pub focused: bool,
    /// Asking firmly, until we have it.
    firm: bool,
    asked: KeyboardInteractivity,
    /// The keyboard went elsewhere: close then.
    pub close_at: Option<f64>,
}

impl Default for Input {
    fn default() -> Self {
        Input {
            pointer: (0.0, 0.0),
            wheel: false,
            over: false,
            entered: 0,
            cursor: None,
            cursors: None,
            mouse: None,
            fingers: None,
            keys: None,
            cursor_manager: None,
            keymap: None,
            repeat: (25, 400),
            repeats: false,
            held: None,
            focused: false,
            firm: false,
            asked: KeyboardInteractivity::None,
            close_at: None,
        }
    }
}

impl Input {
    /// Take the keyboard, or give it back.
    ///
    /// Umbriel only hands it over when asked firmly. Once we have it we hold it loosely, so a click
    /// elsewhere takes it away again, and that closes the panel.
    pub fn take_keyboard(&mut self, yes: bool, sheet: &Sheet) {
        self.close_at = None;
        self.firm = yes && !self.focused;
        if !yes {
            self.held = None;
        }
        self.ask(yes, sheet);
    }

    fn ask(&mut self, yes: bool, sheet: &Sheet) {
        let wanted = match (yes, self.firm) {
            (false, _) => KeyboardInteractivity::None,
            (true, true) => KeyboardInteractivity::Exclusive,
            (true, false) => KeyboardInteractivity::OnDemand,
        };
        if wanted != self.asked {
            self.asked = wanted;
            sheet.layer.set_keyboard_interactivity(wanted);
            sheet.surface.commit();
        }
    }

    /// The piece of screen is gone. A new one starts without the keyboard and the pointer.
    pub fn forget_surface(&mut self) {
        (self.focused, self.firm, self.over) = (false, false, false);
        (self.held, self.cursor, self.close_at) = (None, None, None);
        self.asked = KeyboardInteractivity::None;
    }

    /// The pointer left. If the keyboard is not here either, nobody is using the panel.
    pub fn close_soon_without_keyboard(&mut self, at: f64) {
        if !self.focused && self.close_at.is_none() {
            self.close_at = Some(at);
        }
    }

    /// The pointer is back, so the panel is in use again, whoever has the keyboard. It closes when
    /// the pointer leaves the next time.
    pub fn stay_open(&mut self) {
        self.close_at = None;
    }

    /// The pointer is on the island.
    pub fn is_over(&self) -> bool {
        self.over
    }

    pub fn show_cursor(&mut self, cursor: Cursor) {
        if self.over
            && self.cursor != Some(cursor)
            && let Some(cursors) = &self.cursors
        {
            cursors.set_shape(self.entered, cursor);
            self.cursor = Some(cursor);
        }
    }

    /// The held key, if it is time for it again.
    pub fn repeated_key(&mut self, now: f64) -> Option<u32> {
        let (key, _) = self.held.filter(|(_, at)| now >= *at)?;
        self.held = Some((key, now + 1.0 / self.repeat.0.max(1) as f64));
        Some(key)
    }

    pub fn next_repeat(&self) -> f64 {
        self.held.map_or(f64::MAX, |(_, at)| at)
    }
}

impl Dispatch<WlPointer, ()> for App {
    fn event(
        app: &mut Self,
        _: &WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use wl_pointer::{Axis, AxisSource, ButtonState, Event};
        match event {
            Event::Enter { serial, surface_x, surface_y, .. } => {
                app.input.pointer = (surface_x, surface_y);
                (app.input.over, app.input.entered, app.input.cursor) = (true, serial, None);
                app.pointer_enters();
            }
            Event::Leave { .. } => {
                app.input.over = false;
                app.pointer_leaves();
            }
            Event::Motion { surface_x, surface_y, .. } => {
                app.input.pointer = (surface_x, surface_y);
                app.pointer_moves();
            }
            Event::Button { state: WEnum::Value(ButtonState::Pressed), button: LEFT_BUTTON, .. } => {
                app.click()
            }
            Event::Button { button: LEFT_BUTTON, .. } => app.release(),
            Event::Button { state: WEnum::Value(ButtonState::Pressed), button: RIGHT_BUTTON, .. } => {
                app.right_click()
            }
            Event::AxisSource { axis_source } => {
                app.input.wheel = axis_source == WEnum::Value(AxisSource::Wheel);
            }
            Event::Axis { axis: WEnum::Value(Axis::VerticalScroll), value, .. } => app.scroll(value),
            Event::Axis { axis: WEnum::Value(Axis::HorizontalScroll), value, .. } => {
                app.scroll_sideways(value)
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtIdleNotificationV1, ()> for App {
    /// Nobody has typed or moved anything for a while, or somebody does again.
    fn event(
        app: &mut Self,
        _: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        app.notices.paused = matches!(event, ext_idle_notification_v1::Event::Idled);
    }
}

impl Dispatch<WlTouch, ()> for App {
    fn event(
        app: &mut Self,
        _: &WlTouch,
        event: wl_touch::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use wl_touch::Event;
        // Every event counts by itself, without waiting for `frame`: not every compositor sends the last one.
        match event {
            Event::Down { id, x, y, .. } => app.finger_down(id, (x, y)),
            Event::Motion { time, id, x, y } => app.finger_moves(id, (x, y), time as f64 / 1000.0),
            Event::Up { time, id, .. } => app.finger_up(id, time as f64 / 1000.0),
            Event::Cancel => app.finger_cancelled(),
            _ => {}
        }
    }
}

impl Dispatch<WlKeyboard, ()> for App {
    fn event(
        app: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use wl_keyboard::Event;
        match event {
            Event::Keymap { fd, size, .. } => {
                // Every program gets the same open file, so its reading position is shared too: read
                // from the start, wherever the last program left it.
                let mut text = vec![0; size as usize];
                match std::fs::File::from(fd).read_exact_at(&mut text, 0) {
                    Ok(()) => app.input.keymap = keymap(&text),
                    Err(e) => eprintln!("island: cannot read the keyboard's layout: {e}"),
                }
            }
            Event::Enter { .. } => {
                (app.input.focused, app.input.close_at) = (true, None);
                if app.input.firm {
                    app.input.firm = false;
                    let open = app.is_open();
                    app.input.ask(open, &app.main);
                }
            }
            Event::Leave { .. } => {
                (app.input.focused, app.input.held) = (false, None);
                if app.is_open() {
                    app.input.close_at = Some(app.now() + app.config.behaviour.close_after);
                }
            }
            Event::Key { key, state: WEnum::Value(KeyState::Pressed), .. } => {
                app.input.held = Some((key, app.now() + app.input.repeat.1 as f64 / 1000.0));
                app.key(key);
            }
            Event::Key { key, .. } if app.input.held.is_some_and(|h| h.0 == key) => app.input.held = None,
            Event::Modifiers { mods_depressed, mods_latched, mods_locked, group, .. } => {
                if let Some(state) = &mut app.input.keymap {
                    state.update_mask(mods_depressed, mods_latched, mods_locked, 0, 0, group);
                }
            }
            Event::RepeatInfo { rate, delay } => app.input.repeat = (rate, delay),
            _ => {}
        }
    }
}

fn keymap(text: &[u8]) -> Option<xkb::State> {
    let text = String::from_utf8_lossy(text).trim_end_matches('\0').to_string();
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let format = xkb::KEYMAP_FORMAT_TEXT_V1;
    let map = xkb::Keymap::new_from_string(&context, text, format, xkb::KEYMAP_COMPILE_NO_FLAGS);
    if map.is_none() {
        eprintln!("island: cannot understand the keyboard's layout, so typing will not work");
    }
    map.map(|m| xkb::State::new(&m))
}

impl App {
    /// A key on the open panel. To add or change a key, this is the place.
    #[allow(non_upper_case_globals)] // the names of keys come from xkb
    pub fn key(&mut self, code: u32) {
        use xkb::keysyms::*;
        let Some(state) = &self.input.keymap else { return };
        if !self.is_open() {
            return;
        }
        let code = (code + 8).into(); // xkb counts from 8
        let (key, text) = (state.key_get_one_sym(code).raw(), state.key_get_utf8(code));
        let ctrl = state.mod_name_is_active(xkb::MOD_NAME_CTRL, xkb::STATE_MODS_EFFECTIVE);
        // Most keyboards say ISO_Left_Tab for Shift+Tab, some say Tab.
        let shift = state.mod_name_is_active(xkb::MOD_NAME_SHIFT, xkb::STATE_MODS_EFFECTIVE);
        let row = self.picker.places.columns as isize;
        let page = row * self.picker.places.rows as isize;
        let days = self.page == Page::Calendar && !ctrl;
        match key {
            KEY_Escape => self.back(),
            KEY_Right if days => self.move_day(1),
            KEY_Left if days => self.move_day(-1),
            KEY_Page_Down if days => self.move_month(1),
            KEY_Page_Up if days => self.move_month(-1),
            KEY_Home | KEY_Return | KEY_KP_Enter if days => self.go_to_day(clock::today()),
            KEY_BackSpace if days => {}
            KEY_Return | KEY_KP_Enter => self.enter(),
            KEY_ISO_Left_Tab | KEY_Page_Up if ctrl => self.turn(-1, true),
            KEY_Tab if ctrl && shift => self.turn(-1, true),
            KEY_Tab | KEY_Page_Down if ctrl => self.turn(1, true),
            KEY_1..=KEY_9 if ctrl => {
                if let Some(page) = self.tabs().get((key - KEY_1) as usize) {
                    self.turn_to(*page);
                }
            }
            KEY_Tab => self.choose(1),
            KEY_ISO_Left_Tab => self.choose(-1),
            KEY_Right if self.is_grid() => self.choose(1),
            KEY_Left if self.is_grid() => self.choose(-1),
            KEY_Right if self.volume_is_chosen() => _ = self.call_level(Kind::Volume, "up"),
            KEY_Left if self.volume_is_chosen() => _ = self.call_level(Kind::Volume, "down"),
            KEY_Down => self.choose(row),
            KEY_Up => self.choose(-row),
            KEY_Page_Down => self.choose(page),
            KEY_Page_Up => self.choose(-page),
            KEY_BackSpace => self.erase(ctrl),
            KEY_d if ctrl => self.turn_to(Page::Calendar),
            KEY_n if ctrl => self.turn_to(Page::Network),
            KEY_b if ctrl => self.turn_to(Page::Bluetooth),
            KEY_s if ctrl => self.turn_to(Page::Sound),
            KEY_m if ctrl && self.shows_bell() => self.turn_to(Page::Messages),
            KEY_Delete if self.page == Page::Messages && ctrl => self.clear_messages(),
            KEY_Delete if self.page == Page::Messages => self.put_chosen_away(),
            KEY_o if ctrl => _ = self.call_music("open"),
            KEY_i | KEY_p | KEY_t if ctrl && !matches!(self.page, Page::Programs | Page::Settings) => {}
            KEY_i if ctrl => self.set_view(!self.grid),
            KEY_p if ctrl => self.set_place(self.place.next()),
            KEY_t if ctrl => self.set_tint(!self.tinted),
            _ if !ctrl && !days && !text.is_empty() && !text.chars().any(char::is_control) => {
                self.search(format!("{}{text}", self.picker.query));
            }
            _ => return,
        }
        if self.page == Page::Settings {
            self.refresh_page(); // a key may have changed one
        }
        self.draw();
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for App {
    fn event(
        app: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities { capabilities: WEnum::Value(has) } = event {
            // Told again whenever a device comes or goes, with all there is now.
            let can_release = wayland_client::Proxy::version(seat) >= 3;
            match (has.contains(wl_seat::Capability::Pointer), &app.input.mouse) {
                (true, None) => {
                    let mouse = seat.get_pointer(qh, ());
                    app.input.cursors =
                        app.input.cursor_manager.as_ref().map(|m| m.get_pointer(&mouse, qh, ()));
                    app.input.mouse = Some(mouse);
                }
                (false, Some(_)) => {
                    app.input.cursors.take().iter().for_each(|c| c.destroy());
                    app.input.mouse.take().iter().filter(|_| can_release).for_each(|m| m.release());
                    if std::mem::take(&mut app.input.over) {
                        app.forget_held();
                        app.pointer_leaves();
                    }
                }
                _ => {}
            }
            match (has.contains(wl_seat::Capability::Touch), &app.input.fingers) {
                (true, None) => app.input.fingers = Some(seat.get_touch(qh, ())),
                (false, Some(_)) => {
                    app.input.fingers.take().iter().filter(|_| can_release).for_each(|f| f.release());
                    app.finger_cancelled();
                }
                _ => {}
            }
            match (has.contains(wl_seat::Capability::Keyboard), &app.input.keys) {
                (true, None) => app.input.keys = Some(seat.get_keyboard(qh, ())),
                (false, Some(_)) => {
                    app.input.keys.take().iter().filter(|_| can_release).for_each(|k| k.release());
                    (app.input.focused, app.input.held) = (false, None);
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for App {
    /// A screen was plugged in, or is gone.
    fn event(
        app: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global { name, interface, version }
                if interface == "wl_output" && version >= 4 =>
            {
                let output = registry.bind(name, 4, qh, ());
                app.monitors.push(Monitor { number: name, output, name: String::new() });
                app.look_for_screen();
            }
            wl_registry::Event::GlobalRemove { name } => {
                if let Some(i) = app.monitors.iter().position(|m| m.number == name) {
                    app.monitors.swap_remove(i).output.release();
                    app.look_for_screen();
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_output::WlOutput, ()> for App {
    fn event(
        app: &mut Self,
        output: &wl_output::WlOutput,
        event: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = event
            && let Some(known) = app.monitors.iter_mut().find(|m| m.output == *output)
        {
            known.name = name;
        }
    }
}

impl Dispatch<WlSurface, u32> for App {
    /// The island appeared on another screen.
    fn event(
        app: &mut Self,
        _: &WlSurface,
        event: wl_surface::Event,
        id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_surface::Event::Enter { output } = event
            && *id == MAIN
            && let Some(monitor) = app.monitors.iter().find(|m| m.output == output)
        {
            app.is_on(monitor.name.clone());
        }
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, u32> for App {
    fn event(
        app: &mut Self,
        layer: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, .. } => {
                layer.ack_configure(serial);
                if *id == MAIN {
                    app.main.ready = true;
                    app.draw();
                } else if let Some(sheet) = &mut app.falling {
                    sheet.ready = true;
                    app.draw_fall();
                }
            }
            zwlr_layer_surface_v1::Event::Closed if *id == MAIN => app.lose_screen(),
            zwlr_layer_surface_v1::Event::Closed => app.stop_falling(),
            _ => {}
        }
    }
}

impl Dispatch<WpFractionalScaleV1, u32> for App {
    fn event(
        app: &mut Self,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            let scale = scale as f64 / 120.0; // it comes in 120ths
            if *id == MAIN {
                app.main.scale = scale;
                app.fetch_icons();
                app.draw();
            } else if let Some(sheet) = &mut app.falling {
                sheet.scale = scale;
            }
        }
    }
}

impl Dispatch<wl_buffer::WlBuffer, (u32, u32, usize)> for App {
    /// The screen has finished with a picture. If one was waiting for it, draw now.
    fn event(
        app: &mut Self,
        _: &wl_buffer::WlBuffer,
        _: wl_buffer::Event,
        (id, turn, i): &(u32, u32, usize),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if *id == MAIN {
            if app.main.freed(*turn, *i) {
                app.draw();
            }
        } else if app.falling.as_mut().is_some_and(|s| s.freed(*turn, *i)) {
            app.draw_fall();
        }
    }
}

impl Dispatch<wl_callback::WlCallback, u32> for App {
    /// Time for the next picture.
    fn event(
        app: &mut Self,
        _: &wl_callback::WlCallback,
        event: wl_callback::Event,
        id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let wl_callback::Event::Done { callback_data: time } = event else { return };
        if *id == FALL {
            if let Some(sheet) = &mut app.falling {
                sheet.waiting = false;
            }
            app.draw_fall();
            return app.draw();
        }
        if let Some(last) = app.frames.last {
            app.frames.shown += 1;
            // At 60 pictures a second, more than 25 ms means that one was missed.
            app.frames.late += (time.wrapping_sub(last) > 25) as u32;
        }
        app.frames.last = Some(time);
        app.main.waiting = false;
        app.draw();
    }
}

// These never say anything we need.
delegate_noop!(App: ignore wl_shm::WlShm);
delegate_noop!(App: wl_compositor::WlCompositor);
delegate_noop!(App: wl_shm_pool::WlShmPool);
delegate_noop!(App: wl_region::WlRegion);
delegate_noop!(App: ZwlrLayerShellV1);
delegate_noop!(App: WpViewporter);
delegate_noop!(App: ExtIdleNotifierV1);
delegate_noop!(App: WpViewport);
delegate_noop!(App: WpFractionalScaleManagerV1);
delegate_noop!(App: WpCursorShapeManagerV1);
delegate_noop!(App: WpCursorShapeDeviceV1);
