//! One piece of the screen the island draws on: two pictures in shared memory, swapped as the screen takes them.
use crate::{App, paint::Canvas};
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use wayland_client::{
    QueueHandle,
    protocol::{
        wl_buffer::WlBuffer,
        wl_shm::{self, WlShm},
        wl_surface::WlSurface,
    },
};
use wayland_protocols::wp::{
    fractional_scale::v1::client::{
        wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
        wp_fractional_scale_v1::WpFractionalScaleV1,
    },
    viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{Anchor, ZwlrLayerSurfaceV1},
};

/// What the screen's program (the compositor) offers us.
pub struct Tools {
    pub shm: WlShm,
    pub shell: ZwlrLayerShellV1,
    pub viewports: WpViewporter,
    pub scales: WpFractionalScaleManagerV1,
    pub compositor: wayland_client::protocol::wl_compositor::WlCompositor,
}
/// One of the two pictures.
struct Picture {
    buffer: WlBuffer,
    /// Where it starts in the memory.
    at: usize,
    /// The screen is still showing it.
    busy: bool,
}
pub struct Sheet {
    pub surface: WlSurface,
    pub layer: ZwlrLayerSurfaceV1,
    viewport: WpViewport,
    fraction: WpFractionalScaleV1,
    id: u32,
    /// Size in points, and pixels per point.
    pub w: f64,
    pub h: f64,
    pub scale: f64,
    /// Size of the pictures there are now.
    pixels: (u32, u32),
    /// Memory shared with the screen, both pictures behind each other.
    map: *mut u8,
    len: usize,
    pictures: Vec<Picture>,
    /// Asked to be told when the next picture is due.
    pub waiting: bool,
    /// The screen has given it a place; drawing is allowed.
    pub ready: bool,
    /// Wanted to draw while both pictures were in use.
    starved: bool,
    /// Counts sizes, so news about pictures of an old size is ignored.
    turn: u32,
}

impl Sheet {
    pub fn new(t: &Tools, qh: &QueueHandle<App>, id: u32, name: &str, w: f64, h: f64, scale: f64) -> Self {
        let surface = t.compositor.create_surface(qh, id);
        let layer = t.shell.get_layer_surface(&surface, None, Layer::Overlay, name.into(), qh, id);
        let viewport = t.viewports.get_viewport(&surface, qh, ());
        let fraction = t.scales.get_fractional_scale(&surface, qh, id);
        layer.set_size(w as u32, h as u32);
        layer.set_anchor(Anchor::Top | Anchor::Left);
        layer.set_exclusive_zone(-1);
        viewport.set_destination(w as i32, h as i32);
        Sheet {
            surface,
            layer,
            viewport,
            fraction,
            id,
            w,
            h,
            scale,
            pixels: (0, 0),
            map: std::ptr::null_mut(),
            len: 0,
            pictures: vec![],
            waiting: false,
            ready: false,
            starved: false,
            turn: 0,
        }
    }
    /// Take clicks only inside `shape`. None lets all of them through to what is below.
    pub fn accept_input(&self, t: &Tools, qh: &QueueHandle<App>, shape: Option<crate::view::Shape>) {
        let region = t.compositor.create_region(qh, ());
        if let Some(s) = shape {
            region.add(s.x as i32, s.y as i32, s.width as i32, s.height as i32);
        }
        self.surface.set_input_region(Some(&region));
        region.destroy();
    }
    /// Another size, in points. The next picture has it.
    pub fn resize(&mut self, w: f64, h: f64) {
        (self.w, self.h) = (w, h);
        self.layer.set_size(w as u32, h as u32);
        self.viewport.set_destination(w as i32, h as i32);
    }
    /// Make pictures of the right size, if they are not there yet.
    fn fit(&mut self, t: &Tools, qh: &QueueHandle<App>) -> std::io::Result<()> {
        let (w, h) = ((self.w * self.scale).round() as u32, (self.h * self.scale).round() as u32);
        if self.pixels == (w, h) {
            return Ok(());
        }
        let fail = std::io::Error::last_os_error;
        self.drop_pictures();
        let one = (w * h * 4) as usize;
        let len = one * 2;
        self.turn += 1;
        // SAFETY: a fresh file in memory of exactly `len` bytes, mapped once, unmapped only in drop_pictures.
        unsafe {
            let fd = libc::memfd_create(c"island".as_ptr(), libc::MFD_CLOEXEC);
            if fd < 0 {
                return Err(fail());
            }
            let fd = OwnedFd::from_raw_fd(fd);
            if libc::ftruncate(fd.as_raw_fd(), len as i64) != 0 {
                return Err(fail());
            }
            let m = libc::mmap(
                std::ptr::null_mut(),
                len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd.as_raw_fd(),
                0,
            );
            if m == libc::MAP_FAILED {
                return Err(fail());
            }
            (self.map, self.len, self.pixels) = (m.cast(), len, (w, h));
            let pool = t.shm.create_pool(fd.as_fd(), len as i32, qh, ());
            for i in 0..2 {
                self.pictures.push(Picture {
                    buffer: pool.create_buffer(
                        (i * one) as i32,
                        w as i32,
                        h as i32,
                        w as i32 * 4,
                        wl_shm::Format::Argb8888,
                        qh,
                        (self.id, self.turn, i),
                    ),
                    at: i * one,
                    busy: false,
                });
            }
            pool.destroy();
        }
        Ok(())
    }
    fn drop_pictures(&mut self) {
        for p in self.pictures.drain(..) {
            p.buffer.destroy();
        }
        if self.len > 0 {
            // SAFETY: mapped in `fit` with this length, and nothing points into it any more.
            unsafe {
                libc::munmap(self.map.cast(), self.len);
            }
            self.len = 0;
        }
        self.pixels = (0, 0);
    }
    /// The screen gave a picture back. True if something waited for it.
    pub fn freed(&mut self, turn: u32, i: usize) -> bool {
        if turn == self.turn
            && let Some(p) = self.pictures.get_mut(i)
        {
            p.busy = false;
        }
        std::mem::take(&mut self.starved)
    }
    /// Draw with `f` and show it. `again`: ask to be told when the next picture is due. False if it has to wait.
    pub fn show(
        &mut self,
        t: &Tools,
        qh: &QueueHandle<App>,
        again: bool,
        f: impl FnOnce(&mut Canvas),
    ) -> bool {
        if let Err(e) = self.fit(t, qh) {
            eprintln!("island: no memory for a picture: {e}");
            return false;
        }
        let Some(p) = self.pictures.iter_mut().find(|p| !p.busy) else {
            self.starved = true;
            return false;
        };
        // SAFETY: inside the mapping, and the screen has given this half back.
        let bytes = unsafe {
            std::slice::from_raw_parts_mut(self.map.add(p.at), (self.pixels.0 * self.pixels.1 * 4) as usize)
        };
        let mut c = Canvas { bytes, w: self.pixels.0, h: self.pixels.1, scale: self.scale };
        c.clear();
        f(&mut c);
        if again {
            self.surface.frame(qh, self.id);
            self.waiting = true;
        }
        self.surface.attach(Some(&p.buffer), 0, 0);
        self.surface.damage_buffer(0, 0, self.pixels.0 as i32, self.pixels.1 as i32);
        self.surface.commit();
        p.busy = true;
        true
    }
}
impl Drop for Sheet {
    fn drop(&mut self) {
        self.layer.destroy();
        self.fraction.destroy();
        self.viewport.destroy();
        self.surface.destroy();
        self.drop_pictures();
    }
}
