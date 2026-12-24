//! The island: one clock that becomes whatever is needed.
//!
//! Start reading here, then `app.rs`. `docs/code.md` has a map of all the files.

mod app;
mod apps;
mod bars;
mod battery;
mod bluetooth;
mod brightness;
mod bus;
mod calendar;
mod card;
mod chime;
mod clock;
mod config;
mod control;
mod cover;
mod fingers;
mod font;
mod icons;
mod layout;
mod levels;
mod message;
mod motion;
mod music;
mod network;
mod notice;
mod notices;
mod outputs;
mod page;
mod paint;
mod picker;
mod pipewire;
mod players;
mod post;
mod pull;
mod radios;
mod screens;
mod seat;
mod session;
mod sheet;
mod sound;
mod spring;
mod text;
mod theme;
mod timer;
mod touch;
mod umbriel;
mod users;
mod view;
mod watch;
mod watched;
mod wayland;
mod whose;

use std::io::{ErrorKind, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::exit;
use std::sync::atomic::{AtomicBool, Ordering};
use std::{env, fs};

use wayland_client::backend::WaylandError;
use wayland_client::globals::{GlobalList, registry_queue_init};
use wayland_client::{Connection, EventQueue, QueueHandle};

use app::{App, MAIN};
use config::Config;
use fingers::Fingers;
use screens::Monitor;
use sheet::{Sheet, Tools};
use watch::Watch;

const USAGE: &str = "\
island                 run it
island msg FUNCTION    call one of its functions; `island msg help` lists them
island config          print all settings with their defaults
island config check    say what is wrong with your settings file";

/// More callers than this at once are turned away.
const CALLERS: usize = 16;

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn stop(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}

fn main() {
    let words: Vec<String> = env::args().skip(1).collect();
    match words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => run(),
        ["msg", ..] => control::message(&words[1..]),
        ["config"] => print!("{}", config::DEFAULT_FILE),
        ["config", "check"] => match Config::load() {
            Ok(_) => println!("{} is fine", config::file().display()),
            Err(problem) => fail(&problem),
        },
        _ => println!("{USAGE}"),
    }
}

fn fail(problem: &str) -> ! {
    eprintln!("island: {problem}");
    exit(1)
}

/// Give large blocks back to the system as soon as they are free, for example a picture that came with a
/// message. Otherwise glibc moves the limit up each time and keeps them. (Learned from kumaUI.)
fn keep_memory_small() {
    const LARGE: libc::c_int = 1 << 20;
    // SAFETY: these set numbers of the allocator, before there is another thread.
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 2);
        libc::mallopt(libc::M_MMAP_THRESHOLD, LARGE);
        libc::mallopt(libc::M_TRIM_THRESHOLD, LARGE);
    }
}

fn run() {
    keep_memory_small();
    if UnixStream::connect(control::socket()).is_ok() {
        fail("one is already running");
    }
    let connection =
        Connection::connect_to_env().unwrap_or_else(|e| fail(&format!("no Wayland screen: {e}")));
    let (globals, mut queue) =
        registry_queue_init::<App>(&connection).unwrap_or_else(|e| fail(&e.to_string()));
    let mut app = start(&globals, &queue.handle());
    let listener = control::listen().unwrap_or_else(|e| fail(&format!("cannot listen for functions: {e}")));
    for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        // SAFETY: the handler only sets a flag.
        unsafe { libc::signal(signal, stop as *const () as libc::sighandler_t) };
    }
    if app.config.behaviour.pour {
        umbriel::pour(true);
    }
    // Hear from Umbriel first, so the island starts in the right place.
    app.umbriel.connect();
    let _ = queue.roundtrip(&mut app);
    if let [only] = &app.monitors[..] {
        app.here = only.name.clone();
    }

    wait_and_act(&mut app, &connection, &mut queue, &listener);

    if app.config.behaviour.pour {
        umbriel::pour(false);
    }
    let _ = fs::remove_file(control::socket());
}

/// Ask the compositor for what the island needs, and make it.
fn start(globals: &GlobalList, qh: &QueueHandle<App>) -> App {
    let tools = || -> Option<Tools> {
        Some(Tools {
            compositor: globals.bind(qh, 4..=5, ()).ok()?,
            shm: globals.bind(qh, 1..=1, ()).ok()?,
            shell: globals.bind(qh, 1..=4, ()).ok()?,
            viewports: globals.bind(qh, 1..=1, ()).ok()?,
            scales: globals.bind(qh, 1..=1, ()).ok()?,
        })
    };
    let Some(tools) = tools() else {
        fail("this compositor lacks something it needs (layer shell, viewporter or fractional scale)")
    };
    let (config, trouble) = match Config::load() {
        Ok(config) => (config, None),
        Err(problem) => {
            eprintln!("island: {problem}; using the defaults");
            (Config::default(), Some(problem))
        }
    };
    let (width, height) = layout::Layout::new(&config).sheet;
    let main = Sheet::new(&tools, qh, (MAIN, "island"), None, (width, height), 1.0);
    main.surface.commit();

    let mut app = App::new(config, trouble, tools, main, qh.clone());
    app.input.cursor_manager = globals.bind(qh, 1..=1, ()).ok();
    let screens = globals.contents().clone_list();
    for screen in screens.iter().filter(|g| g.interface == "wl_output" && g.version >= 4) {
        let output = globals.registry().bind(screen.name, 4, qh, ());
        app.monitors.push(Monitor { number: screen.name, output, name: String::new() });
    }
    app.notices.seat = globals.bind(qh, 1..=5, ()).ok();
    app.notices.idler = globals.bind(qh, 1..=2, ()).ok();
    app
}

/// The heart: sleep until something happens, then act on it. At rest this uses no processor time.
fn wait_and_act(
    app: &mut App,
    connection: &Connection,
    queue: &mut EventQueue<App>,
    listener: &std::os::unix::net::UnixListener,
) {
    let palette = |app: &App| PathBuf::from(theme::palette_file(&app.config.colours));
    let mut watch = Watch::new(&config::file(), &palette(app));
    let mut fingers = Fingers::new();
    let mut callers: Vec<UnixStream> = vec![];
    let mut tried_umbriel = 0.0;

    while !app.quit && !STOP.load(Ordering::Relaxed) {
        app.read_umbriel();
        app.place_if_needed();
        app.listen_if_seen();
        if app.is_placed() && !app.main.waiting && app.motion.is_moving() {
            app.draw();
        }
        if app.umbriel.fd().is_none() && app.now() - tried_umbriel > 1.0 {
            tried_umbriel = app.now();
            if app.umbriel.connect() && app.config.behaviour.pour {
                umbriel::pour(true); // it restarted and forgot
            }
        }
        let timeout = app.alarms();

        let sent = queue.flush();
        // The compositor is busy and takes no more just now. Go on when it does.
        let full = matches!(&sent, Err(WaylandError::Io(e)) if e.kind() == ErrorKind::WouldBlock);
        if queue.dispatch_pending(app).is_err() || (sent.is_err() && !full) {
            say_why(connection);
            break;
        }
        let Some(screen) = queue.prepare_read() else { continue };
        let [players, cover, bars] = app.music.fds();
        let [network, bluetooth] = app.radios.fds();
        let sources = [
            screen.connection_fd().as_raw_fd(),
            app.umbriel.fd().unwrap_or(-1),
            listener.as_raw_fd(),
            watch.fd(),
            fingers.as_ref().map_or(-1, |f| f.fd()),
            app.sound.as_ref().map_or(-1, |s| s.fd()),
            app.brightness.as_ref().map_or(-1, |b| b.fd()),
            app.battery.as_ref().map_or(-1, |b| b.fd()),
            players,
            cover,
            bars,
            network,
            bluetooth,
            app.notices.fd(),
            app.watched.as_ref().map_or(-1, |w| w.fd()),
            app.session.fd(),
            app.timers.fd(),
        ];
        let known = sources.len();
        let sources = sources.into_iter().chain(callers.iter().map(|c| c.as_raw_fd()));
        let mut polled: Vec<libc::pollfd> =
            sources.map(|fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 }).collect();
        if full {
            polled[0].events |= libc::POLLOUT;
        }
        // SAFETY: `polled` is a list of this length and outlives the call.
        let woken = unsafe { libc::poll(polled.as_mut_ptr(), polled.len() as _, timeout) };
        let has = |i: usize| woken > 0 && polled[i].revents != 0;

        if has(0) {
            let read = screen.read();
            let nothing = matches!(&read, Err(WaylandError::Io(e)) if e.kind() == ErrorKind::WouldBlock);
            if read.is_err() && !nothing {
                say_why(connection);
                break;
            }
        } else {
            drop(screen);
        }
        if app.is_placed() && app.frames.minute != clock::minute() {
            app.draw();
        }
        app.collect_icons();
        app.collect_fonts();
        if has(3) {
            let changed = watch.read();
            if changed.config {
                app.reload_config();
            }
            if changed.palette | (changed.config && watch.follow(&palette(app))) {
                app.reload_theme();
            }
        }
        if has(4)
            && let Some(fingers) = &mut fingers
        {
            fingers.read().iter().for_each(|line| app.finger(line));
        }
        if has(5) {
            app.hear();
        }
        if has(6) {
            app.see();
        }
        if has(7) {
            app.feel();
        }
        if has(8) {
            app.hear_players();
        }
        if has(9) {
            app.collect_cover();
        }
        if has(10) {
            app.move_bars();
        }
        if has(11) {
            app.hear_network();
        }
        if has(13) {
            app.read_post();
        }
        if has(12) {
            app.hear_bluetooth();
        }
        if has(14) {
            app.see_who_watches();
        }
        if has(15) {
            app.hear_session();
        }
        if has(16) {
            app.hear_timers();
        }
        for i in (0..callers.len()).rev().filter(|i| has(known + i)) {
            answer(app, callers.swap_remove(i));
        }
        if has(2) {
            while let Ok((caller, _)) = listener.accept() {
                if callers.len() < CALLERS && caller.set_nonblocking(true).is_ok() {
                    callers.push(caller);
                }
            }
        }
        if queue.dispatch_pending(app).is_err() {
            say_why(connection);
            break;
        }
    }
}

/// The compositor is gone, or did not like something the island asked for.
fn say_why(connection: &Connection) {
    match connection.protocol_error() {
        Some(e) => eprintln!(
            "island: the compositor refused: {} (code {}, {}@{})",
            e.message, e.code, e.object_interface, e.object_id
        ),
        None => eprintln!("island: the compositor is gone"),
    }
}

/// One caller, one line, one answer.
fn answer(app: &mut App, mut caller: UnixStream) {
    let mut line = [0; 2048];
    if let Ok(length @ 1..) = caller.read(&mut line) {
        let answer = app.call(&String::from_utf8_lossy(&line[..length]));
        let _ = caller.write_all(answer.as_bytes());
    }
}
