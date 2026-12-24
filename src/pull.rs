//! Fingers that pull the island open or push it shut, and follow it while they do.

/// What a flick adds: this many seconds of its speed.
const FLICK: f64 = 0.12;
/// Only the last moment of a movement counts as its speed.
const RECENT: f64 = 0.09;
/// Fingers that rest this long before lifting have stopped.
const STILL: f64 = 0.06;
/// Movement before it is clear which way the fingers go.
const UNDECIDED: f64 = 6.0;

pub struct Pull {
    /// How open the island was, 0 to 1.
    start: f64,
    /// Travel down and sideways.
    down: f64,
    side: f64,
    /// It is clear that this movement is ours.
    decided: bool,
    /// Time and `down` of the last moment.
    trail: Vec<(f64, f64)>,
    /// Finger travel from closed to open.
    distance: f64,
}

/// What a movement turned out to be.
#[derive(Debug, PartialEq)]
pub enum Verdict {
    Undecided,
    /// Follow it: the island should be this far open (may be past either end).
    Ours(f64),
    /// Sideways, or up from a closed island: not for us.
    NotOurs,
}

impl Pull {
    /// A swipe on the touchpad. Its direction is not known yet.
    pub fn swipe(start: f64, distance: f64) -> Pull {
        Pull { start, down: 0.0, side: 0.0, decided: false, trail: vec![], distance }
    }

    /// Two fingers on the open panel. They came for us.
    pub fn scroll(start: f64, distance: f64) -> Pull {
        Pull { decided: true, ..Pull::swipe(start, distance) }
    }

    /// The fingers moved. `open` is how open the island is now.
    pub fn add(&mut self, time: f64, side: f64, down: f64, open: f64) -> Verdict {
        self.side += side;
        self.down += down;
        self.trail.push((time, self.down));
        self.trail.retain(|p| time - p.0 < RECENT);
        if !self.decided {
            if self.down.hypot(self.side) < UNDECIDED {
                return Verdict::Undecided;
            }
            if self.side.abs() > self.down.abs() || (self.down < 0.0 && open < 0.02) {
                return Verdict::NotOurs;
            }
            (self.decided, self.start) = (true, open);
        }
        Verdict::Ours(self.start + self.down / self.distance)
    }

    /// Speed in openings per second.
    pub fn speed(&self, now: f64) -> f64 {
        let (Some(first), Some(last)) = (self.trail.first(), self.trail.last()) else { return 0.0 };
        if now - last.0 > STILL || last.0 - first.0 < 0.001 {
            return 0.0;
        }
        (last.1 - first.1) / (last.0 - first.0) / self.distance
    }

    /// The fingers let go at `open`: should the island open? None if the movement was never ours.
    pub fn end(&self, now: f64, open: f64, cancelled: bool) -> Option<(bool, f64)> {
        let speed = self.speed(now);
        let yes = if cancelled { self.start > 0.5 } else { open + speed * FLICK > 0.5 };
        self.decided.then_some((yes, speed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_pull_lands_on_the_nearest_side() {
        for (way, opens) in [(100.0, false), (200.0, true)] {
            let mut p = Pull::swipe(0.0, 300.0);
            let last = (1..=20).map(|i| p.add(i as f64 * 0.05, 0.0, way / 20.0, 0.0)).last();
            assert_eq!(last, Some(Verdict::Ours(way / 300.0)));
            assert_eq!(p.end(9.0, way / 300.0, false), Some((opens, 0.0)));
        }
    }

    #[test]
    fn a_flick_opens_it_early() {
        let mut p = Pull::swipe(0.0, 300.0);
        for i in 0..6 {
            p.add(i as f64 * 0.008, 0.0, 15.0, 0.0);
        }
        assert!(p.end(0.045, 0.3, false).unwrap().0);
        assert!(!p.end(0.045, 0.3, true).unwrap().0, "a cancelled one goes back");
    }

    #[test]
    fn sideways_and_up_are_not_ours() {
        assert_eq!(Pull::swipe(0.0, 300.0).add(0.0, 9.0, 1.0, 0.0), Verdict::NotOurs);
        assert_eq!(Pull::swipe(0.0, 300.0).add(0.0, 0.0, -9.0, 0.0), Verdict::NotOurs);
        assert_eq!(Pull::swipe(0.0, 300.0).add(0.0, 0.0, 2.0, 0.0), Verdict::Undecided);
        assert_eq!(Pull::swipe(0.0, 300.0).end(1.0, 0.0, false), None);
    }
}
