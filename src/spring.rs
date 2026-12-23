//! Springs as Umbriel writes them (damping, stiffness), solved exactly from the clock, so a late
//! frame still lands right. They can be caught, thrown and sent elsewhere at any moment.

/// Damping (1 does not bounce, less does) and stiffness (higher is faster).
pub type Feel = (f64, f64);
#[cfg(test)]
const BOUNCE: Feel = (0.62, 420.0);
const CALM: Feel = (1.0, 800.0);

#[derive(Clone, Debug)]
pub struct Spring {
    /// Where it is, as of the last `tick`.
    pub value: f64,
    /// Per second.
    pub speed: f64,
    pub target: f64,
    pub moving: bool,
    /// Distance from the target, speed and time when this movement began.
    x0: f64,
    v0: f64,
    from: f64,
    feel: Feel,
    /// This close to the target counts as there.
    near: f64,
}

impl Spring {
    /// `near`: this close to the target is there.
    pub fn new(value: f64, near: f64) -> Self {
        Spring {
            value,
            speed: 0.0,
            target: value,
            moving: false,
            x0: 0.0,
            v0: 0.0,
            from: 0.0,
            feel: CALM,
            near,
        }
    }
    /// Go to `to` from wherever it is, keeping its speed.
    pub fn go(&mut self, to: f64, feel: Feel, now: f64) {
        if to == self.target && (self.moving || self.value == to) && self.speed == 0.0 {
            return;
        }
        self.tick(now);
        (self.x0, self.v0, self.target, self.feel, self.from, self.moving) =
            (self.value - to, self.speed, to, feel, now, true);
    }
    /// Under the fingers: exactly here.
    pub fn hold(&mut self, at: f64) {
        (self.value, self.target, self.speed, self.moving) = (at, at, 0.0, false);
    }
    /// Be within `reach` of `to` at once and spring onto it: it comes to meet you, it never trails behind.
    pub fn hop(&mut self, to: f64, reach: f64, feel: Feel, now: f64) {
        self.tick(now);
        let from = to + (self.value - to).clamp(-reach, reach);
        if from != self.value {
            self.speed = 0.0;
        }
        self.value = from;
        (self.x0, self.v0, self.target, self.feel, self.from, self.moving) =
            (from - to, self.speed, to, feel, now, true);
    }
    /// A push that ends where it began.
    pub fn kick(&mut self, speed: f64, feel: Feel, now: f64) {
        self.tick(now);
        self.speed += speed;
        let to = self.target;
        (self.x0, self.v0, self.feel, self.from, self.moving) =
            (self.value - to, self.speed, feel, now, true);
    }
    /// Move on to this moment. Solved from the start of the movement, not from the last frame.
    pub fn tick(&mut self, now: f64) {
        if !self.moving {
            return;
        }
        let (z, w, t) = (self.feel.0, self.feel.1.sqrt(), (now - self.from).max(0.0));
        let e = (-z * w * t).exp();
        let (x, v) = if z > 0.999 {
            let b = self.v0 + w * self.x0;
            ((self.x0 + b * t) * e, (b - w * (self.x0 + b * t)) * e)
        } else {
            let d = w * (1.0 - z * z).sqrt();
            let b = (self.v0 + z * w * self.x0) / d;
            let (n, c) = (d * t).sin_cos();
            (e * (self.x0 * c + b * n), e * ((b * d - z * w * self.x0) * c - (self.x0 * d + z * w * b) * n))
        };
        if x.abs() < self.near && v.abs() / w < self.near {
            (self.value, self.speed, self.moving) = (self.target, 0.0, false);
        } else {
            (self.value, self.speed) = (self.target + x, v);
        }
    }
}

/// Past either end the thing keeps moving under the fingers but lags more and more, as Umbriel does it.
pub fn rubber(p: f64) -> f64 {
    let over = if p < 0.0 { -p } else { (p - 1.0).max(0.0) };
    let extra = 0.05 * (1.0 - 1.0 / (1.0 + 0.5 * over / 0.05));
    if p < 0.0 {
        -extra
    } else if p > 1.0 {
        1.0 + extra
    } else {
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(s: &mut Spring, from: f64, secs: f64) -> (f64, f64) {
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for i in 0..=(secs * 1000.0) as i32 {
            s.tick(from + i as f64 / 1000.0);
            lo = lo.min(s.value);
            hi = hi.max(s.value);
        }
        (lo, hi)
    }
    #[test]
    fn bounce_passes_its_spot_by_eight_percent_and_lands() {
        let mut s = Spring::new(0.0, 0.001);
        s.go(1.0, BOUNCE, 0.0);
        let (_, hi) = run(&mut s, 0.0, 1.0);
        assert!((hi - 1.0837).abs() < 0.002, "{hi}");
        assert_eq!((s.value, s.moving), (1.0, false));
    }
    #[test]
    fn calm_never_passes() {
        let mut s = Spring::new(1.0, 0.001);
        s.go(0.0, CALM, 0.0);
        let (lo, _) = run(&mut s, 0.0, 1.0);
        assert!(lo >= 0.0);
        assert_eq!(s.value, 0.0);
    }
    #[test]
    fn turning_round_keeps_place_and_speed() {
        let mut s = Spring::new(0.0, 0.001);
        s.go(1.0, BOUNCE, 0.0);
        s.tick(0.08);
        let (x, v) = (s.value, s.speed);
        s.go(0.0, CALM, 0.08);
        s.tick(0.0801);
        assert!((s.value - x).abs() < 0.002 && (s.speed - v).abs() < v * 0.05, "{} {}", s.speed, v);
    }
    #[test]
    fn a_late_frame_lands_where_it_should() {
        let mut a = Spring::new(0.0, 0.001);
        let mut b = a.clone();
        a.go(1.0, BOUNCE, 0.0);
        b.go(1.0, BOUNCE, 0.0);
        for i in 0..20 {
            a.tick(i as f64 * 0.01);
        }
        b.tick(0.19);
        assert!((a.value - b.value).abs() < 1e-9);
    }
    #[test]
    fn a_push_comes_back() {
        let mut s = Spring::new(0.0, 0.01);
        s.kick(100.0, BOUNCE, 0.0);
        let (_, hi) = run(&mut s, 0.0, 1.5);
        assert!(hi > 1.0);
        assert_eq!((s.value, s.moving), (0.0, false));
    }
    #[test]
    fn ends_are_damped() {
        assert_eq!(rubber(0.4), 0.4);
        assert!(rubber(3.0) > 1.0 && rubber(3.0) < 1.05);
        assert!(rubber(-3.0) > -0.05 && rubber(-3.0) < 0.0);
    }
    #[test]
    fn a_hop_never_trails() {
        let mut s = Spring::new(0.0, 0.002);
        s.hop(5.0, 0.5, (0.5, 2400.0), 0.0);
        assert_eq!(s.value, 4.5);
        s.tick(0.05);
        assert!(s.value > 4.99, "there within three frames, {}", s.value);
        let mut top: f64 = 0.0;
        for i in 0..60 {
            s.tick(i as f64 / 120.0);
            top = top.max(s.value);
        }
        assert!((5.03..5.12).contains(&top), "{top}");
        assert!(!s.moving && s.value == 5.0);
        s.hop(4.0, 0.5, (0.5, 2400.0), 1.0);
        s.tick(1.01);
        s.hop(0.0, 0.5, (0.5, 2400.0), 1.01);
        assert_eq!(s.value, 0.5);
    }
}
