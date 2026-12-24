//! The sound at the end of a timer: two soft notes, a few times, until somebody has seen the message.
//!
//! The notes are made here, so no file is needed. They go to the sound server on a connection and a thread
//! that only live as long as it rings. Making a bell in code was learned from Ripple, ringing until it is
//! seen from omarchy-dynamic-island, see THIRD-PARTY.md.

use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use std::{fs, io, thread};

use crate::sound::Server;

/// From the beginning of one to the beginning of the next.
const EVERY: Duration = Duration::from_millis(2500);
/// Silence after a longer sound of your own.
const BREATH: Duration = Duration::from_millis(500);
/// Then it gives up. The message stays.
pub const TIMES: u32 = 5;
/// A sound of your own is a bell, not an album: about half a minute at the best quality.
const LARGEST: u64 = 6 << 20;

/// Sound as the server takes it: 16 bits, little end first, one channel after the other.
#[derive(Clone, Debug, PartialEq)]
pub struct Wave {
    pub rate: u32,
    pub channels: u8,
    pub samples: Vec<u8>,
}

impl Wave {
    fn length(&self) -> Duration {
        let second = self.rate as f64 * self.channels as f64 * 2.0;
        Duration::from_secs_f64(self.samples.len() as f64 / second)
    }

    /// E and the B above it, each with a quiet octave, dying away like a bell.
    fn chime() -> Wave {
        const RATE: u32 = 44_100;
        const LENGTH: f64 = 1.8;
        // How high in Hz, and when it begins.
        const NOTES: [(f64, f64); 2] = [(659.3, 0.0), (987.8, 0.22)];
        let at = |t: f64| -> f64 {
            let note = |&(pitch, from): &(f64, f64)| {
                let t = t - from;
                if t < 0.0 {
                    return 0.0;
                }
                let turn = std::f64::consts::TAU * pitch * t;
                // It swells for 8 ms: a wave that starts at once clicks.
                (turn.sin() + 0.2 * (turn * 2.0).sin()) * (t / 0.008).min(1.0) * (-3.5 * t).exp()
            };
            let fade = ((LENGTH - t) / 0.1).min(1.0);
            NOTES.iter().map(note).sum::<f64>() * 0.3 * fade
        };
        let count = (LENGTH * RATE as f64) as u32;
        let samples = (0..count).flat_map(|n| ((at(n as f64 / RATE as f64) * 32767.0) as i16).to_le_bytes());
        Wave { rate: RATE, channels: 1, samples: samples.collect() }
    }

    /// The common kind of WAV file, with 16 bits. The others are refused with a reason.
    fn read(bytes: &[u8]) -> Result<Wave, &'static str> {
        let number = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
        let short = |at: usize| Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?));
        if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
            return Err("it is not a WAV file");
        }
        let (mut at, mut kind) = (12, None);
        while let (Some(name), Some(size)) = (bytes.get(at..at + 4), number(at + 4)) {
            let body = at + 8;
            if name == b"fmt " {
                kind = Some((short(body + 2), number(body + 4), short(body + 14)));
                // 0xFFFE says that the kind stands further behind. With 16 bits it is the same.
                if !matches!(short(body), Some(1 | 0xFFFE)) {
                    return Err("only plain WAV files are understood");
                }
            } else if name == b"data" {
                let Some((Some(channels @ 1..=2), Some(rate @ 8_000..=192_000), Some(16))) = kind else {
                    return Err("it has to have 16 bits and one or two channels");
                };
                // Some programs do not go back to write the true size.
                let rest = &bytes[body..];
                let whole = rest.len().min(size as usize) / (channels as usize * 2) * (channels as usize * 2);
                if whole == 0 {
                    return Err("it is empty");
                }
                return Ok(Wave { rate, channels: channels as u8, samples: rest[..whole].to_vec() });
            }
            // Pieces begin at even places.
            at = body.saturating_add(size as usize).saturating_add(size as usize % 2);
        }
        Err("there is no sound in it")
    }

    fn open(file: &Path) -> Result<Wave, String> {
        let about = fs::metadata(file).map_err(|e| e.to_string())?;
        // Not a pipe or a device: reading one may never end.
        if !about.is_file() || about.len() > LARGEST {
            return Err("it is too large, or no file".into());
        }
        Ok(Wave::read(&fs::read(file).map_err(|e| e.to_string())?)?)
    }
}

/// It rings for as long as this exists, at most `TIMES`. The last note may die away.
pub struct Ringing {
    /// The messages it rings for.
    pub ids: Vec<u32>,
    _until: Sender<()>,
}

impl Ringing {
    /// `file` is a sound of your own. When it is of no use, the built-in one plays: silence would say nothing.
    pub fn start(ids: Vec<u32>, file: Option<&Path>, times: u32) -> io::Result<Ringing> {
        let (until, seen) = channel();
        let file = file.map(Path::to_path_buf);
        thread::Builder::new().name("chime".into()).spawn(move || {
            let own = file.and_then(|file| {
                Wave::open(&file).map_err(|e| eprintln!("island: timer sound {}: {e}", file.display())).ok()
            });
            if let Err(e) = ring(&own.unwrap_or_else(Wave::chime), times, &seen) {
                eprintln!("island: the timer cannot ring: {e}");
            }
        })?;
        Ok(Ringing { ids, _until: until })
    }
}

fn ring(wave: &Wave, times: u32, seen: &Receiver<()>) -> Result<(), Box<dyn std::error::Error>> {
    let mut server = Server::connect()?;
    let stream = server.play(wave)?;
    let next = EVERY.max(wave.length() + BREATH);
    for _ in 0..times {
        let began = Instant::now();
        server.write(stream, &wave.samples)?;
        if seen.recv_timeout(next) != Err(RecvTimeoutError::Timeout) {
            // Cut off in the middle a note clicks. A long sound of your own is cut all the same.
            thread::sleep((wave.length() + BREATH).min(EVERY).saturating_sub(began.elapsed()));
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loudness(wave: &Wave) -> Vec<i32> {
        wave.samples.chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as i32).collect()
    }

    #[test]
    fn the_chime_neither_clicks_nor_breaks_up() {
        let all = loudness(&Wave::chime());
        let most = all.iter().map(|s| s.abs()).max().unwrap();
        assert!((6_000..26_000).contains(&most), "{most}");
        assert!(all[0].abs() < 50 && all.last().unwrap().abs() < 50);
        // The steepest a wave of this loudness and pitch can be, and nothing steeper.
        assert!(all.windows(2).all(|w| (w[1] - w[0]).abs() < 4_500));
    }

    fn file(kind: u16, channels: u16, bits: u16, samples: &[u8], size: u32) -> Vec<u8> {
        let mut all = b"RIFF\0\0\0\0WAVE".to_vec();
        all.extend(b"odd \x03\0\0\0abc\0"); // a piece nobody knows, filled up to an even place
        all.extend(b"fmt \x10\0\0\0");
        all.extend([kind.to_le_bytes(), channels.to_le_bytes()].concat());
        all.extend([22_050u32.to_le_bytes(), 0u32.to_le_bytes()].concat());
        all.extend([0u16.to_le_bytes(), bits.to_le_bytes()].concat());
        all.extend(b"data");
        all.extend(size.to_le_bytes());
        all.extend(samples);
        all
    }

    #[test]
    fn a_file_of_your_own() {
        let good = Wave { rate: 22_050, channels: 2, samples: vec![1, 2, 3, 4] };
        assert_eq!(Wave::read(&file(1, 2, 16, &[1, 2, 3, 4], 4)), Ok(good.clone()));
        assert_eq!(Wave::read(&file(1, 2, 16, &[1, 2, 3, 4, 5], u32::MAX)), Ok(good), "a size never written");
        for bad in [file(1, 2, 24, &[0; 6], 6), file(3, 2, 32, &[0; 8], 8), file(1, 9, 16, &[0; 18], 18)] {
            assert!(Wave::read(&bad).is_err());
        }
        assert!(Wave::read(&file(1, 1, 16, &[], 0)).is_err());
        // Cut off anywhere, it is refused or shorter, and never a crash.
        let whole = file(1, 1, 16, &[7; 40], 40);
        (0..whole.len()).for_each(|n| drop(Wave::read(&whole[..n])));
    }
}
