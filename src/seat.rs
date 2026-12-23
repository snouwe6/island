//! Where the island is: hanging at the top, or sitting on a window.
use crate::umbriel::{Screen, Window};

/// Middle of the island, and its top. `hidden` under a fullscreen window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seat {
    pub x: f64,
    pub y: f64,
    pub hidden: bool,
}

/// `focused` is the window in use, `sit_on` the one to sit on, if any.
/// `clock` is the size of the closed island and `top` its place when it hangs.
pub fn seat(
    focused: Option<&Window>,
    sit_on: Option<&Window>,
    screen: &Screen,
    clock: (f64, f64),
    top: f64,
) -> Seat {
    let home = Seat { x: screen.width / 2.0, y: top, hidden: false };
    if focused.is_some_and(|w| w.fullscreen) {
        return Seat { hidden: true, ..home };
    }
    let Some(w) = sit_on else { return home };
    let half = clock.0 / 2.0 + 8.0;
    let (x, y) = (w.x - screen.x + w.w / 2.0, w.y - screen.y - clock.1);
    Seat {
        x: x.clamp(half, (screen.width - half).max(half)),
        y: y.clamp(2.0, (screen.height - clock.1).max(2.0)),
        hidden: false,
    }
}
/// Left edge of the panel, kept on the screen, for an island whose middle is at `x`.
pub fn panel_left(x: f64, width: f64, screen: f64) -> f64 {
    (x - width / 2.0).clamp(8.0, (screen - width - 8.0).max(8.0))
}
/// The falling drop at `t` from 0 to 1: it lets go slowly, then falls.
pub fn fall(from: (f64, f64), to: (f64, f64), t: f64) -> (f64, f64) {
    let t = t.clamp(0.0, 1.0);
    let s = t * t * (3.0 - 2.0 * t);
    (from.0 + (to.0 - from.0) * s, from.1 + (to.1 - from.1) * t * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn seat(sit: bool, (x, y, width, height): (f64, f64, f64, f64), window: Option<&Window>) -> Seat {
        let screen = Screen { x, y, width, height, ..Default::default() };
        super::seat(window, window.filter(|_| sit), &screen, (84.0, 32.0), 6.0)
    }
    const S: (f64, f64, f64, f64) = (0.0, 0.0, 1440.0, 900.0);
    fn w(x: f64, y: f64, w: f64) -> Window {
        Window { x, y, w, h: 800.0, ..Default::default() }
    }
    #[test]
    fn home_is_the_top_middle() {
        assert_eq!(seat(true, S, None), Seat { x: 720.0, y: 6.0, hidden: false });
        assert_eq!(seat(false, S, Some(&w(9.0, 53.0, 706.0))).x, 720.0);
    }
    #[test]
    fn sits_on_the_top_edge() {
        let s = seat(true, S, Some(&w(9.0, 53.0, 706.0)));
        assert_eq!((s.x, s.y), (362.0, 21.0));
    }
    #[test]
    fn never_leaves_the_screen() {
        let s = seat(true, S, Some(&w(-700.0, 0.0, 706.0)));
        assert!(s.x >= 50.0 && s.y >= 2.0);
        let s = seat(true, S, Some(&w(1400.0, 5000.0, 706.0)));
        assert!(s.x <= 1390.0 && s.y <= 868.0);
        assert_eq!(panel_left(100.0, 576.0, 1440.0), 8.0);
        assert_eq!(panel_left(1400.0, 576.0, 1440.0), 856.0);
        assert_eq!(panel_left(720.0, 576.0, 1440.0), 432.0);
    }
    #[test]
    fn a_second_screen_starts_at_zero() {
        let s = seat(true, (1440.0, 0.0, 1920.0, 1080.0), Some(&w(1449.0, 53.0, 946.0)));
        assert_eq!(s.x, 482.0);
    }
    #[test]
    fn gets_out_of_the_way() {
        assert!(seat(true, S, Some(&Window { fullscreen: true, ..w(0.0, 0.0, 1440.0) })).hidden);
    }
    #[test]
    fn a_fall_starts_and_ends_in_place() {
        assert_eq!(fall((1.0, 2.0), (5.0, 9.0), 0.0), (1.0, 2.0));
        assert_eq!(fall((1.0, 2.0), (5.0, 9.0), 1.0), (5.0, 9.0));
    }
}
