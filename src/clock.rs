//! The time of day, in the computer's own time zone.

pub struct Now {
    pub hour: u32,
    pub minute: u32,
    /// "Wednesday"
    pub day: &'static str,
    /// "23 December"
    pub date: String,
}

impl Now {
    /// "Wed 23 December"
    pub fn short_date(&self) -> String {
        format!("{} {}", &self.day[..3], self.date)
    }
}

pub const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
pub const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

pub fn now(hours: u32) -> Now {
    let t = local(seconds());
    Now {
        hour: shown_hour(t.tm_hour as u32, hours),
        minute: t.tm_min as u32,
        day: DAYS[t.tm_wday as usize % 7],
        date: format!("{} {}", t.tm_mday, MONTHS[t.tm_mon as usize % 12]),
    }
}

/// Seconds since 1970.
pub fn seconds() -> i64 {
    // SAFETY: without a pointer, time() only returns a number.
    unsafe { libc::time(std::ptr::null_mut()) }
}

/// "14:05" for a moment of today, "Tue 14:05" for one of another day.
pub fn when(at: i64, hours: u32) -> String {
    let (t, today) = (local(at), local(seconds()));
    let time = format!("{:02}:{:02}", shown_hour(t.tm_hour as u32, hours), t.tm_min);
    match (t.tm_yday, t.tm_year) == (today.tm_yday, today.tm_year) {
        true => time,
        false => format!("{} {time}", &DAYS[t.tm_wday as usize % 7][..3]),
    }
}

fn local(at: i64) -> libc::tm {
    // SAFETY: the call only writes to the variable it is given.
    unsafe {
        let mut t: libc::tm = std::mem::zeroed();
        libc::localtime_r(&at, &mut t);
        t
    }
}

/// Counts days since 1 January 1970, as the calendar on the wall does.
pub fn today() -> i64 {
    let now = seconds();
    (now + local(now).tm_gmtoff).div_euclid(86_400)
}

/// Counts minutes. Another number means that the clock shows another time.
pub fn minute() -> i64 {
    seconds().div_euclid(60)
}

/// Seconds until the next minute begins.
pub fn until_next_minute() -> f64 {
    (60 - seconds() % 60) as f64
}

fn shown_hour(hour: u32, hours: u32) -> u32 {
    if hours == 12 { (hour + 11) % 12 + 1 } else { hour }
}

#[test]
fn moments_of_other_days_have_a_name() {
    assert!(!when(seconds(), 24).contains(' '));
    let days_ago = when(seconds() - 3 * 86_400, 24);
    assert!(DAYS.iter().any(|d| days_ago.starts_with(&d[..3])), "{days_ago}");
}

#[test]
fn twelve_hour_clock() {
    assert_eq!([0, 1, 12, 13, 23].map(|h| shown_hour(h, 12)), [12, 1, 12, 1, 11]);
    assert_eq!(shown_hour(0, 24), 0);
}
