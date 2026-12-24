//! The bars that move with the music: listens to what the output in use plays, and says how much
//! there is of low to high.
//!
//! It only listens while somebody can see it. Nothing is kept: every bit of sound becomes four numbers.
//! That each bar has a loudest moment of its own is an idea of V-Notch's.

use std::ffi::CString;
use std::io::Write;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use crate::players::quiet;
use crate::sound::Server;

pub const BARS: usize = 4;
/// From 0 to 1, low to high.
pub type Levels = [f64; BARS];

/// Samples a second, which is what sound servers use themselves, and times a second to look.
const RATE: u32 = 48_000;
pub const LOOKS: u32 = 30;
/// The middle of each bar's part of the sound, in hertz: bass, voice, clarity, hiss.
const MIDDLES: [f64; BARS] = [90.0, 400.0, 1500.0, 5500.0];
/// How wide those parts are; lower is wider.
const SHARP: f64 = 0.8;
/// Quieter than this is silence.
const SILENCE: f64 = 0.0015;
/// How much of its loudest moment a bar remembers after one look.
const MEMORY: f64 = 0.994;

pub struct Bars {
    now: Arc<Mutex<Levels>>,
    bell: UnixStream,
    /// What it listens to.
    pub output: CString,
}

impl Bars {
    /// Listen to this output until the `Bars` are dropped.
    pub fn start(output: CString) -> std::io::Result<Bars> {
        let (bell, theirs) = UnixStream::pair()?;
        bell.set_nonblocking(true)?;
        theirs.set_nonblocking(true)?;
        let now = Arc::default();
        let (for_thread, from) = (Arc::clone(&now), output.clone());
        thread::Builder::new().name("bars".into()).spawn(move || {
            if let Err(e) = listen(&from, &for_thread, &theirs) {
                eprintln!("island: the bars cannot hear the music: {e}");
            }
        })?;
        Ok(Bars { now, bell, output })
    }

    pub fn fd(&self) -> RawFd {
        self.bell.as_raw_fd()
    }

    /// None when it stopped listening.
    pub fn read(&self) -> Option<Levels> {
        quiet(&self.bell).then(|| *self.now.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

fn listen(
    output: &CString,
    shared: &Mutex<Levels>,
    bell: &UnixStream,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut server = Server::connect()?;
    let channel = server.record(output, RATE, RATE / LOOKS)?;
    let mut meter = Meter::new();
    let mut heard = vec![];
    loop {
        // Silence is news too: the server may send nothing at all then.
        if let Some(bytes) = server.sound(channel)? {
            heard.extend(bytes.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b) as f64 / 32768.0));
        }
        // The server sends pieces of any size.
        let look = (RATE / LOOKS) as usize;
        let ready = heard.len() / look * look;
        for piece in heard[..ready].chunks(look) {
            *shared.lock().unwrap_or_else(PoisonError::into_inner) = meter.look(piece);
        }
        heard.drain(..ready);
        if ready == 0 && !heard.is_empty() {
            continue;
        }
        if (&*bell).write(&[1]).is_err_and(|e| e.kind() != std::io::ErrorKind::WouldBlock) {
            return Ok(()); // nobody looks any more
        }
    }
}

/// Lets one part of the sound through. Numbers from the "Audio EQ Cookbook" by Robert Bristow-Johnson.
struct Filter {
    b: f64,
    a: [f64; 2],
    before: [f64; 4],
}

impl Filter {
    fn new(middle: f64) -> Filter {
        let turn = std::f64::consts::TAU * middle / RATE as f64;
        let alpha = turn.sin() / (2.0 * SHARP);
        let whole = 1.0 + alpha;
        Filter { b: alpha / whole, a: [-2.0 * turn.cos() / whole, (1.0 - alpha) / whole], before: [0.0; 4] }
    }

    fn pass(&mut self, x: f64) -> f64 {
        let [x1, x2, y1, y2] = self.before;
        let y = self.b * (x - x2) - self.a[0] * y1 - self.a[1] * y2;
        // Numbers next to nothing make processors slow.
        let y = if y.abs() < 1e-12 { 0.0 } else { y };
        self.before = [x, x1, y, y1];
        y
    }
}

struct Meter {
    filters: [Filter; BARS],
    /// The loudest of late, for each bar.
    loudest: Levels,
    now: Levels,
}

impl Meter {
    fn new() -> Meter {
        Meter { filters: MIDDLES.map(Filter::new), loudest: [SILENCE; BARS], now: [0.0; BARS] }
    }

    fn look(&mut self, piece: &[f64]) -> Levels {
        for (n, filter) in self.filters.iter_mut().enumerate() {
            let power: f64 = piece.iter().map(|x| filter.pass(*x).powi(2)).sum();
            let loud = (power / piece.len().max(1) as f64).sqrt();
            self.loudest[n] = (self.loudest[n] * MEMORY).max(loud).max(SILENCE);
            // Quiet parts lower than they are, so the beat is seen.
            let level = if loud < SILENCE { 0.0 } else { (loud / self.loudest[n]).powf(1.4) };
            // Up at once, down slowly, as the needle of a meter.
            let part = if level > self.now[n] { 0.75 } else { 0.3 };
            self.now[n] += (level - self.now[n]) * part;
            if self.now[n] < 0.004 {
                self.now[n] = 0.0;
            }
        }
        self.now
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hertz: f64, loud: f64, looks: usize) -> Levels {
        let mut meter = Meter::new();
        let look = (RATE / LOOKS) as usize;
        let wave: Vec<f64> = (0..look * looks)
            .map(|n| (std::f64::consts::TAU * hertz * n as f64 / RATE as f64).sin() * loud)
            .collect();
        wave.chunks(look).map(|piece| meter.look(piece)).last().unwrap()
    }

    #[test]
    fn every_part_moves_its_own_bar() {
        // What the filters let through, without each bar's own measure.
        for (n, middle) in MIDDLES.into_iter().enumerate() {
            let mut filters = MIDDLES.map(Filter::new);
            let mut power = [0.0; BARS];
            for t in 0..RATE / 4 {
                let x = (std::f64::consts::TAU * middle * t as f64 / RATE as f64).sin();
                filters.iter_mut().zip(&mut power).for_each(|(f, p)| *p += f.pass(x).powi(2));
            }
            let most = (0..BARS).max_by(|a, b| power[*a].total_cmp(&power[*b]));
            assert_eq!(most, Some(n), "{middle} Hz: {power:?}");
        }
    }

    #[test]
    fn loud_and_soft_music_both_move() {
        for loud in [1.0, 0.05] {
            assert!(tone(400.0, loud, 30)[1] > 0.9, "{loud}");
        }
        assert_eq!(tone(400.0, 0.0, 30), [0.0; BARS]);
        assert_eq!(tone(400.0, 0.0001, 30), [0.0; BARS], "noise is not music");
    }

    #[test]
    fn they_fall_to_nothing() {
        let mut meter = Meter::new();
        meter.look(&[0.5, -0.5].repeat(800));
        let mut last = [1.0; BARS];
        (0..60).for_each(|_| last = meter.look(&[0.0; 1600]));
        assert_eq!(last, [0.0; BARS]);
    }
}
