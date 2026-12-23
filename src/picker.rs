//! Which programs are shown and which one is chosen. No drawing and no screen in here.

use crate::apps::{self, App};
use crate::layout::Places;

pub struct Picker {
    /// What has been typed.
    pub query: String,
    /// All programs. Only filled while the panel is open.
    pub apps: Vec<App>,
    /// Places in `apps` that fit the query, best first.
    pub found: Vec<usize>,
    /// Places in `found`: the chosen one, and the first one shown.
    pub chosen: usize,
    pub first: usize,
    pub places: Places,
}

impl Picker {
    pub fn new(places: Places) -> Picker {
        Picker { query: String::new(), apps: vec![], found: vec![], chosen: 0, first: 0, places }
    }

    /// Start afresh with all programs, except the `hidden` names.
    pub fn fill(&mut self, mut apps: Vec<App>, hidden: &[String]) {
        apps.retain(|a| !hidden.contains(&a.name));
        self.apps = apps;
        self.query.clear();
        self.search();
    }

    pub fn empty(&mut self) {
        (self.apps, self.found) = (vec![], vec![]);
    }

    pub fn search(&mut self) {
        self.found = apps::find(&self.apps, &self.query);
        (self.chosen, self.first) = (0, 0);
    }

    /// Remove the last word, or the last letter.
    pub fn erase(&mut self, word: bool) {
        if word {
            let kept = self.query.trim_end().rfind(' ').map_or(0, |i| i + 1);
            self.query.truncate(kept);
        } else {
            self.query.pop();
        }
        self.search();
    }

    /// Move the choice by this many programs. False if it was already at the end.
    pub fn choose(&mut self, by: isize) -> bool {
        let Some(last) = self.found.len().checked_sub(1) else { return false };
        let before = self.chosen;
        self.chosen = self.chosen.saturating_add_signed(by).min(last);
        self.scroll_to_chosen();
        self.chosen != before
    }

    fn scroll_to_chosen(&mut self) {
        let row = self.chosen / self.places.columns;
        let highest = row.saturating_sub(self.places.rows - 1);
        self.first = (self.first / self.places.columns).clamp(highest, row) * self.places.columns;
    }

    /// Show the same programs in other places.
    pub fn rearrange(&mut self, places: Places) {
        self.places = places;
        self.scroll_to_chosen();
    }

    /// The program at a place on the panel, as a number for `chosen`.
    pub fn at(&self, place: usize) -> Option<usize> {
        Some(self.first + place).filter(|n| *n < self.found.len())
    }

    pub fn chosen_app(&self) -> Option<&App> {
        self.found.get(self.chosen).map(|i| &self.apps[*i])
    }

    /// Column and row of the chosen one, among those shown.
    pub fn position(&self) -> (f64, f64) {
        let n = self.chosen - self.first;
        ((n % self.places.columns) as f64, (n / self.places.columns) as f64)
    }

    /// The programs shown, with their column and row.
    pub fn shown(&self) -> impl Iterator<Item = (usize, usize, &App)> {
        let columns = self.places.columns;
        let shown = self.found.iter().skip(self.first).take(columns * self.places.rows);
        shown.enumerate().map(move |(n, i)| (n % columns, n / columns, &self.apps[*i]))
    }
}

/// Small finger movements add up until they are worth a step. Turning round starts afresh.
pub fn steps(sum: &mut f64, by: f64, step: f64) -> isize {
    if !by.is_finite() {
        return 0;
    }
    if *sum * by < 0.0 {
        *sum = 0.0;
    }
    *sum += by;
    let whole = (*sum / step).trunc();
    *sum -= whole * step;
    whole as isize
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::Config, layout::Layout};

    fn picker(count: usize, icons: bool) -> Picker {
        let apps = (0..count).map(|n| App { name: format!("App {n:02}"), ..Default::default() }).collect();
        let mut p = Picker::new(Layout::new(&Config::default()).places(icons));
        p.fill(apps, &[]);
        p
    }

    #[test]
    fn stops_at_both_ends() {
        let mut p = picker(10, false);
        assert!(!p.choose(-1));
        assert!(p.choose(100) && !p.choose(1));
        assert_eq!((p.chosen, p.first), (9, 4));
        assert!(!picker(0, false).choose(1));
    }

    #[test]
    fn a_grid_scrolls_by_rows() {
        let mut p = picker(26, true);
        p.choose(17);
        assert_eq!((p.first, p.position()), (5, (2.0, 2.0)));
        p.choose(-15);
        assert_eq!((p.chosen, p.first), (2, 0));
    }

    #[test]
    fn the_choice_survives_another_arrangement() {
        let mut p = picker(26, false);
        p.choose(17);
        p.rearrange(Layout::new(&Config::default()).places(true));
        assert_eq!((p.chosen, p.first % 5), (17, 0));
        assert!(p.position().1 < 3.0);
    }

    #[test]
    fn hidden_programs_stay_away() {
        let mut p = picker(0, false);
        let apps = ["A", "B"].map(|n| App { name: n.into(), ..Default::default() }).to_vec();
        p.fill(apps, &["A".into()]);
        assert_eq!(p.shown().map(|s| s.2.name.as_str()).collect::<Vec<_>>(), ["B"]);
    }

    #[test]
    fn erases_letters_and_words() {
        let mut p = picker(1, false);
        p.query = "två ord é".into();
        p.erase(false);
        assert_eq!(p.query, "två ord ");
        p.erase(true);
        assert_eq!(p.query, "två ");
    }

    #[test]
    fn small_finger_movements_add_up_both_ways() {
        let mut sum = 0.0;
        assert_eq!((0..40).map(|_| steps(&mut sum, 1.5, 20.0)).sum::<isize>(), 3);
        sum = 0.0;
        assert_eq!((0..40).map(|_| steps(&mut sum, -1.5, 20.0)).sum::<isize>(), -3);
        sum = 19.0;
        assert_eq!((steps(&mut sum, -1.0, 20.0), sum), (0, -1.0));
        assert_eq!((steps(&mut sum, f64::NAN, 20.0), sum), (0, -1.0));
    }
}
