//! The Date field's month (the design's cards "Date: picker"): the grid of a month with the
//! week starting on the system's first day, and the day the keys are on. Plain data; the Post
//! panel opens it and `lib.rs` draws it.

use std::sync::OnceLock;

/// The month shown and the day the keys are on in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picker {
    pub year: i32,
    /// 1 to 12.
    pub month: u32,
    pub day: u32,
}

impl Picker {
    /// The month of `iso` (`YYYY-MM-DD`), its day under the keys.
    pub fn at(iso: &str) -> Option<Picker> {
        let mut parts = iso.split('-');
        let year = parts.next()?.parse().ok()?;
        let month = parts.next()?.parse().ok()?;
        let day = parts.next()?.parse().ok()?;
        ((1..=12).contains(&month) && (1..=days_in(year, month)).contains(&day)).then_some(Picker { year, month, day })
    }

    /// The day under the keys, as `YYYY-MM-DD`.
    pub fn iso(&self) -> String {
        iso(self.year, self.month, self.day)
    }

    /// Moves the keys `n` days, into the next or last month when it crosses one.
    pub fn days(&mut self, n: i64) {
        let (y, m, d) = crate::posts::date_from_unix_days(days_from_civil(self.year, self.month, self.day) + n);
        *self = Picker { year: y, month: m, day: d };
    }

    /// Shows the month `n` away, the keys on the same day or the month's last.
    pub fn months(&mut self, n: i32) {
        let total = self.year * 12 + self.month as i32 - 1 + n;
        let (year, month) = (total.div_euclid(12), total.rem_euclid(12) as u32 + 1);
        *self = Picker { year, month, day: self.day.min(days_in(year, month)) };
    }

    /// `June 2026`.
    pub fn title(&self) -> String {
        format!("{} {}", MONTHS[self.month as usize - 1], self.year)
    }
}

const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June",
    "July", "August", "September", "October", "November", "December",
];

/// `YYYY-MM-DD`.
pub fn iso(year: i32, month: u32, day: u32) -> String {
    format!("{year:04}-{month:02}-{day:02}")
}

pub fn days_in(year: i32, month: u32) -> u32 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        2 => 28,
        _ => 31,
    }
}

/// Days from 1970-01-01 (Howard Hinnant's days-from-civil).
pub fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = i64::from(year) - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The day of the week, 0 for Monday to 6 for Sunday.
pub fn weekday(year: i32, month: u32, day: u32) -> u32 {
    // 1970-01-01 was a Thursday.
    (days_from_civil(year, month, day) + 3).rem_euclid(7) as u32
}

/// A month's six weeks, from the week's first day (`start`, 0 for Monday): each cell its day of
/// the month, or none before the first and after the last. Always six rows, so the month keeps
/// its height from one to the next.
pub fn cells(year: i32, month: u32, start: u32) -> [Option<u32>; 42] {
    let lead = (weekday(year, month, 1) + 7 - start) % 7;
    let mut out = [None; 42];
    for d in 1..=days_in(year, month) {
        out[(lead + d - 1) as usize] = Some(d);
    }
    out
}

/// The weekdays' letters in the grid's order.
pub fn letters(start: u32) -> [&'static str; 7] {
    const L: [&str; 7] = ["M", "T", "W", "T", "F", "S", "S"];
    std::array::from_fn(|i| L[(i + start as usize) % 7])
}

/// The week's first day from glibc's `LC_TIME`: `week_1stday` (a day, `YYYYMMDD`, that is day
/// 1) and `first_weekday` (1 for that day, 2 for the next). 0 for Monday.
pub fn week_start_from(first_day: i64, first_weekday: u8) -> Option<u32> {
    let (y, m, d) = (first_day / 10_000, (first_day / 100) % 100, first_day % 100);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || !(1..=7).contains(&first_weekday) {
        return None;
    }
    Some((weekday(y as i32, m as u32, d as u32) + u32::from(first_weekday) - 1) % 7)
}

/// The system's first day of the week, read once: `nl_langinfo(_NL_TIME_FIRST_WEEKDAY)` for the
/// writer's `LC_TIME`; Sunday when it cannot be read.
pub fn week_start() -> u32 {
    static START: OnceLock<u32> = OnceLock::new();
    *START.get_or_init(|| system_week_start().unwrap_or(SUNDAY))
}

pub const SUNDAY: u32 = 6;

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn system_week_start() -> Option<u32> {
    // glibc's items, not in the libc crate: `_NL_ITEM(LC_TIME, 102)` and `(LC_TIME, 104)`.
    const WEEK_1STDAY: libc::nl_item = (libc::LC_TIME << 16) | 102;
    const FIRST_WEEKDAY: libc::nl_item = (libc::LC_TIME << 16) | 104;
    // SAFETY: a locale of the writer's `LC_TIME` alone, read and freed here; the global locale is
    // left as it is. `WEEK_1STDAY` answers an integer in the pointer's place, `FIRST_WEEKDAY` a
    // pointer to one byte.
    unsafe {
        let loc = libc::newlocale(libc::LC_TIME_MASK, c"".as_ptr(), std::ptr::null_mut());
        if loc.is_null() {
            return None;
        }
        // A 32-bit word in a union with the pointer: its upper half is not set.
        let first_day = i64::from(libc::nl_langinfo_l(WEEK_1STDAY, loc) as usize as u32);
        let p = libc::nl_langinfo_l(FIRST_WEEKDAY, loc);
        let first = if p.is_null() { 0 } else { *p as u8 };
        libc::freelocale(loc);
        week_start_from(first_day, first)
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn system_week_start() -> Option<u32> {
    None
}

/// Whether `D_FMT` (`%m/%d/%y`, `%d.%m.%Y`, `%D`) puts the month before the day; `None` when it
/// names neither.
pub fn month_first_in(d_fmt: &str) -> Option<bool> {
    let d_fmt = d_fmt.replace("%D", "%m/%d/%y");
    let (m, d) = (d_fmt.find("%m")?, d_fmt.find("%d").or_else(|| d_fmt.find("%e"))?);
    Some(m < d)
}

/// The system's order of day and month numbers, read once from the writer's `LC_TIME`
/// (`nl_langinfo` `D_FMT`); month first when it cannot be read.
pub fn month_first() -> bool {
    static FIRST: OnceLock<bool> = OnceLock::new();
    *FIRST.get_or_init(|| system_d_fmt().as_deref().and_then(month_first_in).unwrap_or(true))
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn system_d_fmt() -> Option<String> {
    // SAFETY: as in `system_week_start`; `D_FMT` answers a string owned by the locale, copied out
    // before it is freed.
    unsafe {
        let loc = libc::newlocale(libc::LC_TIME_MASK, c"".as_ptr(), std::ptr::null_mut());
        if loc.is_null() {
            return None;
        }
        let p = libc::nl_langinfo_l(libc::D_FMT, loc);
        let out = if p.is_null() { None } else { Some(std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned()) };
        libc::freelocale(loc);
        out
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn system_d_fmt() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_month_comes_first_where_d_fmt_puts_it_first() {
        assert_eq!(month_first_in("%m/%d/%y"), Some(true));
        assert_eq!(month_first_in("%D"), Some(true));
        assert_eq!(month_first_in("%d.%m.%Y"), Some(false));
        assert_eq!(month_first_in("%Y-%m-%d"), Some(true));
        assert_eq!(month_first_in("%x"), None);
    }

    #[test]
    fn june_2026_starts_on_a_monday_under_either_first_day() {
        assert_eq!(weekday(2026, 6, 1), 0);
        let monday = cells(2026, 6, 0);
        assert_eq!(monday[0], Some(1));
        let sunday = cells(2026, 6, SUNDAY);
        assert_eq!((sunday[0], sunday[1]), (None, Some(1)), "a blank Sunday, then the 1st");
        assert_eq!(sunday.iter().flatten().count(), 30);
        assert_eq!(letters(SUNDAY)[0], "S");
        assert_eq!(letters(0)[0], "M");
    }

    #[test]
    fn the_first_day_comes_from_glibcs_two_items() {
        // 1997-11-30 was a Sunday: 1 is Sunday (en_US), 2 is Monday (en_GB, de_DE).
        assert_eq!(week_start_from(19_971_130, 1), Some(SUNDAY));
        assert_eq!(week_start_from(19_971_130, 2), Some(0));
        // A locale whose day 1 is a Monday (19971201).
        assert_eq!(week_start_from(19_971_201, 1), Some(0));
        assert_eq!(week_start_from(0, 1), None);
        assert_eq!(week_start_from(19_971_130, 0), None);
    }

    #[test]
    fn keys_cross_months_and_years_and_a_month_keeps_the_day_it_can() {
        let mut p = Picker::at("2026-12-31").unwrap();
        p.days(1);
        assert_eq!(p.iso(), "2027-01-01");
        p.days(-7);
        assert_eq!(p.iso(), "2026-12-25");
        let mut p = Picker::at("2026-01-31").unwrap();
        p.months(1);
        assert_eq!(p.iso(), "2026-02-28");
        p.months(-2);
        assert_eq!(p.iso(), "2025-12-28");
        assert_eq!(Picker::at("2028-02-29").map(|p| p.title()).as_deref(), Some("February 2028"));
        assert_eq!(Picker::at("2026-02-29"), None);
    }
}
