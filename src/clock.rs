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

const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const MONTHS: [&str; 12] = [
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
    let mut seconds = 0;
    // SAFETY: both calls only write to the two variables they are given.
    let t = unsafe {
        let mut t: libc::tm = std::mem::zeroed();
        libc::time(&mut seconds);
        libc::localtime_r(&seconds, &mut t);
        t
    };
    Now {
        hour: shown_hour(t.tm_hour as u32, hours),
        minute: t.tm_min as u32,
        day: DAYS[t.tm_wday as usize % 7],
        date: format!("{} {}", t.tm_mday, MONTHS[t.tm_mon as usize % 12]),
    }
}

/// Counts minutes. Another number means that the clock shows another time.
pub fn minute() -> i64 {
    // SAFETY: without a pointer, time() only returns a number.
    unsafe { libc::time(std::ptr::null_mut()) }.div_euclid(60)
}

/// Seconds until the next minute begins.
pub fn until_next_minute() -> f64 {
    // SAFETY: without a pointer, time() only returns a number.
    (60 - unsafe { libc::time(std::ptr::null_mut()) } % 60) as f64
}

fn shown_hour(hour: u32, hours: u32) -> u32 {
    if hours == 12 { (hour + 11) % 12 + 1 } else { hour }
}

#[test]
fn twelve_hour_clock() {
    assert_eq!([0, 1, 12, 13, 23].map(|h| shown_hour(h, 12)), [12, 1, 12, 1, 11]);
    assert_eq!(shown_hour(0, 24), 0);
}
