//! The page Calendar: a month of days, and how far away the chosen one is.
//!
//! Days are counted from 1 January 1970, so going on by a day or a week is an addition. The page is a
//! grid of 42 places like the programs' icons, always six weeks: nothing moves from month to month.

use crate::app::App;
use crate::clock::{self, DAYS, MONTHS};
use crate::config::Week;
use crate::page::{Act, Page, Row};

/// Six weeks hold every month, wherever it begins.
pub const PLACES: i64 = 42;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Calendar {
    /// The chosen day.
    pub day: i64,
    /// The month that shows, in months since the year 0. The chosen day may be one beside it.
    pub month: i64,
}

impl Calendar {
    pub fn at(day: i64) -> Calendar {
        let (year, month, _) = date(day);
        Calendar { day, month: year * 12 + month - 1 }
    }

    /// The same day of another month, or that month's last one.
    fn later(self, months: i64) -> Calendar {
        let month = self.month + months;
        let (year, name) = (month.div_euclid(12), month.rem_euclid(12) + 1);
        let day = date(self.day).2.min(length(year, name));
        Calendar { day: number(year, name, day), month }
    }

    /// The day in the first place.
    pub fn first(self, week: Week) -> i64 {
        let first = number(self.month.div_euclid(12), self.month.rem_euclid(12) + 1, 1);
        first - (weekday(first) - week.begins()).rem_euclid(7)
    }

    fn holds(self, day: i64) -> bool {
        Calendar::at(day).month == self.month
    }
}

/// Year, month from 1 and day of the month. After Howard Hinnant's "chrono-compatible low-level date
/// algorithms": years begin in March, so the leap day is the last one.
fn date(day: i64) -> (i64, i64, i64) {
    let day = day + 719_468;
    let era = day.div_euclid(146_097); // 400 years
    let day = day.rem_euclid(146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let of_month = day - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    (year + era * 400 + i64::from(month <= 2), month, of_month)
}

/// The other way round.
fn number(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let (era, year) = (year.div_euclid(400), year.rem_euclid(400));
    let month = if month > 2 { month - 3 } else { month + 9 };
    era * 146_097 + year * 365 + year / 4 - year / 100 + (153 * month + 2) / 5 + day - 1 - 719_468
}

/// Days in a month.
fn length(year: i64, month: i64) -> i64 {
    number(year + month / 12, month % 12 + 1, 1) - number(year, month, 1)
}

/// 0 is Sunday.
fn weekday(day: i64) -> i64 {
    (day + 4).rem_euclid(7)
}

/// "Thursday 24 December 2026, in 12 days"
fn words(day: i64, today: i64) -> String {
    let (year, month, of_month) = date(day);
    let away = match day - today {
        0 => "today".into(),
        1 => "tomorrow".into(),
        -1 => "yesterday".into(),
        n if n > 0 => format!("in {n} days"),
        n => format!("{} days ago", -n),
    };
    format!("{} {of_month} {} {year}, {away}", DAYS[weekday(day) as usize], MONTHS[month as usize - 1])
}

/// The names above the days, two letters each.
pub fn week_names(week: Week) -> [&'static str; 7] {
    std::array::from_fn(|n| &DAYS[(n + week.begins() as usize) % 7][..2])
}

/// 2026-12-24, for scripts.
fn plain(day: i64) -> String {
    let (year, month, day) = date(day);
    format!("{year:04}-{month:02}-{day:02}")
}

impl App {
    /// One row for each of the 42 days. Those of the months beside it are not `bright`.
    pub fn days(&self) -> Vec<Row> {
        let first = self.calendar.first(self.config.clock.week);
        let row = |day: i64| Row {
            name: date(day).2.to_string(),
            bright: self.calendar.holds(day),
            act: Act::Day(day),
            key: day.to_string(),
            ..Default::default()
        };
        (first..first + PLACES).map(row).collect()
    }

    /// The place of the chosen day.
    pub fn day_place(&self) -> usize {
        (self.calendar.day - self.calendar.first(self.config.clock.week)).clamp(0, PLACES - 1) as usize
    }

    /// What the field says about the chosen day, and the same for scripts.
    pub fn day_in_words(&self) -> String {
        words(self.calendar.day, clock::today())
    }

    pub fn day_for_scripts(&self) -> Option<String> {
        (self.page == Page::Calendar).then(|| plain(self.calendar.day))
    }

    /// Show this day and its month.
    pub fn go_to_day(&mut self, day: i64) {
        self.show_days(Calendar::at(day));
    }

    /// Arrows: days and weeks, into the next month where this one ends.
    pub fn move_day(&mut self, by: isize) {
        self.go_to_day(self.calendar.day + by as i64);
    }

    pub fn move_month(&mut self, by: isize) {
        self.show_days(self.calendar.later(by as i64));
    }

    /// The pointer is on a day. The month stays: days must not run away from under it.
    pub fn point_at_day(&mut self, place: usize) {
        let day = self.calendar.first(self.config.clock.week) + place as i64;
        self.show_days(Calendar { day, ..self.calendar });
    }

    fn show_days(&mut self, now: Calendar) {
        if now != self.calendar {
            self.calendar = now;
            self.fill_days();
            let time = self.now();
            self.motion.highlight(self.picker.position(), self.feels.highlight, time);
        }
    }

    /// The days of the month that shows, with the chosen one chosen.
    pub fn fill_days(&mut self) {
        self.rows = self.days();
        self.picker.found = (0..self.rows.len()).collect();
        self.picker.chosen = self.day_place();
    }

    /// Two fingers or a finger over the days: one month for each movement.
    pub fn swipe_month(&mut self, by: f64) {
        let (now, wheel) = (self.now(), self.input.wheel);
        if let Some(way) = self.month_swipe.add(by, wheel, now) {
            self.move_month(way);
            self.draw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_dates_go_both_ways() {
        assert_eq!((date(0), weekday(0)), ((1970, 1, 1), 4));
        assert_eq!((number(2026, 12, 24), weekday(number(2026, 12, 24))), (20_811, 4));
        let mut before = date(-800_000);
        for day in -799_999..800_000 {
            let now = date(day);
            assert_eq!(number(now.0, now.1, now.2), day);
            let next_day = (now.0, now.1) == (before.0, before.1) && now.2 == before.2 + 1;
            assert!(next_day || now.2 == 1 && before.2 == length(before.0, before.1), "{before:?} {now:?}");
            before = now;
        }
        assert_eq!([2000, 2024, 2026, 2100].map(|year| length(year, 2)), [29, 29, 28, 28]);
    }

    #[test]
    fn six_weeks_hold_every_month() {
        for month in 1900 * 12..2300 * 12 {
            for week in [Week::Monday, Week::Sunday] {
                let c = Calendar { day: 0, month };
                let first = c.first(week);
                assert_eq!(weekday(first), week.begins());
                let held = (first..first + PLACES).filter(|day| c.holds(*day)).count();
                assert_eq!(held as i64, length(month / 12, month % 12 + 1));
            }
        }
    }

    #[test]
    fn a_month_later_is_never_the_month_after() {
        let last = Calendar::at(number(2027, 1, 31));
        assert_eq!(date(last.later(1).day), (2027, 2, 28));
        assert_eq!(date(last.later(-2).day), (2026, 11, 30));
        assert_eq!(date(last.later(13).day), (2028, 2, 29));
        assert_eq!(date(last.later(-13).day), (2025, 12, 31));
    }

    #[test]
    fn a_day_says_how_far_it_is() {
        let today = number(2026, 12, 24);
        assert_eq!(words(today, today), "Thursday 24 December 2026, today");
        assert_eq!(words(today + 8, today), "Friday 1 January 2027, in 8 days");
        assert_eq!(words(today - 1, today), "Wednesday 23 December 2026, yesterday");
        assert_eq!(plain(today + 8), "2027-01-01");
        assert_eq!(week_names(Week::Monday)[0], "Mo");
        assert_eq!(week_names(Week::Sunday)[6], "Sa");
    }
}
