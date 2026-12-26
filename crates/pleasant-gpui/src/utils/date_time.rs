//! Zero-dependency civil calendar date, range, and time primitives for date/time controls.
//!
//! # Example
//!
//! ```rust
//! use pleasant_gpui::utils::date_time::{DateRange, PleasantDate, PleasantTime};
//!
//! let d = PleasantDate::new(2025, 2, 15).unwrap();
//! assert_eq!(PleasantDate::days_in_month(2024, 2), 29);
//! let range = DateRange::new(d, d.add_days(5));
//! assert!(range.contains(d.add_days(3)));
//!
//! let t = PleasantTime::hm(14, 30).unwrap();
//! assert_eq!(t.hour_12(), (2, true));
//! ```

#[cfg(not(target_os = "windows"))]
use std::time::{SystemTime, UNIX_EPOCH};
use rust_i18n::t;

/// Column ordering preference for segmented date pickers (`MonthDayYear` vs `DayMonthYear`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DateFieldOrder {
    #[default]
    MonthDayYear,
    DayMonthYear,
}

#[inline]
fn tr_or(translated: std::borrow::Cow<'_, str>, key: &str, fallback: &str) -> String {
    if translated.as_ref() == key {
        fallback.to_string()
    } else {
        translated.into_owned()
    }
}

/// Resolves a `date.*` or `time.*` localization key with an English fallback.
pub fn localized_date_text(key: &str, fallback: &'static str) -> String {
    let translated = match key {
        "date.first-day-of-week" => t!("date.first-day-of-week"),
        "date.order" => t!("date.order"),
        "date.placeholders.day" => t!("date.placeholders.day"),
        "date.placeholders.month" => t!("date.placeholders.month"),
        "date.placeholders.year" => t!("date.placeholders.year"),
        "date.placeholders.select" => t!("date.placeholders.select"),
        "time.am" => t!("time.am"),
        "time.pm" => t!("time.pm"),
        "time.placeholders.hour" => t!("time.placeholders.hour"),
        "time.placeholders.minute" => t!("time.placeholders.minute"),
        "time.placeholders.second" => t!("time.placeholders.second"),
        "time.placeholders.period" => t!("time.placeholders.period"),
        _ => return fallback.to_string(),
    };
    tr_or(translated, key, fallback)
}

#[cfg(target_os = "windows")]
fn local_date_time_parts() -> (i32, u8, u8, u8, u8, u8) {
    let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    (
        st.wYear as i32,
        st.wMonth as u8,
        st.wDay as u8,
        st.wHour as u8,
        st.wMinute as u8,
        st.wSecond as u8,
    )
}

#[cfg(all(unix, target_pointer_width = "64"))]
fn local_date_time_parts() -> (i32, u8, u8, u8, u8, u8) {
    #[repr(C)]
    struct PosixTm {
        tm_sec: i32,
        tm_min: i32,
        tm_hour: i32,
        tm_mday: i32,
        tm_mon: i32,
        tm_year: i32,
        tm_wday: i32,
        tm_yday: i32,
        tm_isdst: i32,
        tm_gmtoff: i64,
        tm_zone: *const u8,
    }
    unsafe extern "C" {
        fn localtime_r(timep: *const i64, result: *mut PosixTm) -> *mut PosixTm;
    }

    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let mut tm = PosixTm {
        tm_sec: 0,
        tm_min: 0,
        tm_hour: 0,
        tm_mday: 1,
        tm_mon: 0,
        tm_year: 70,
        tm_wday: 0,
        tm_yday: 0,
        tm_isdst: -1,
        tm_gmtoff: 0,
        tm_zone: std::ptr::null(),
    };
    let ptr = unsafe { localtime_r(&secs, &mut tm) };
    if ptr.is_null() {
        let d = PleasantDate::civil_from_days(secs.div_euclid(86_400));
        let sod = secs.rem_euclid(86_400);
        return (
            d.year,
            d.month,
            d.day,
            (sod / 3600) as u8,
            ((sod % 3600) / 60) as u8,
            (sod % 60) as u8,
        );
    }
    (
        tm.tm_year + 1900,
        (tm.tm_mon + 1) as u8,
        tm.tm_mday as u8,
        tm.tm_hour.clamp(0, 23) as u8,
        tm.tm_min.clamp(0, 59) as u8,
        tm.tm_sec.clamp(0, 59) as u8,
    )
}

#[cfg(not(any(target_os = "windows", all(unix, target_pointer_width = "64"))))]
fn local_date_time_parts() -> (i32, u8, u8, u8, u8, u8) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let d = PleasantDate::civil_from_days(secs.div_euclid(86_400));
    let sod = secs.rem_euclid(86_400);
    (
        d.year,
        d.month,
        d.day,
        (sod / 3600) as u8,
        ((sod % 3600) / 60) as u8,
        (sod % 60) as u8,
    )
}

/// Gregorian calendar date (`year`, `month` `1..=12`, `day` `1..=31`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PleasantDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

impl PleasantDate {
    pub const fn new(year: i32, month: u8, day: u8) -> Option<Self> {
        if month < 1 || month > 12 {
            return None;
        }
        let max_day = Self::days_in_month(year, month);
        if day < 1 || day > max_day {
            return None;
        }
        Some(Self { year, month, day })
    }

    pub fn clamped(year: i32, month: u8, day: u8) -> Self {
        let month = month.clamp(1, 12);
        let max_day = Self::days_in_month(year, month);
        let day = day.clamp(1, max_day);
        Self { year, month, day }
    }

    /// Returns today's date in the operating system's local timezone.
    pub fn today() -> Self {
        let (y, m, d, _, _, _) = local_date_time_parts();
        Self::clamped(y, m, d)
    }

    pub const fn is_leap_year(year: i32) -> bool {
        (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
    }

    pub const fn days_in_month(year: i32, month: u8) -> u8 {
        match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 => {
                if Self::is_leap_year(year) {
                    29
                } else {
                    28
                }
            }
            _ => 30,
        }
    }

    /// Days since 1970-01-01 using Howard Hinnant's civil-from/to-days algorithm.
    pub const fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
        let y = (year as i64) - if month <= 2 { 1 } else { 0 };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let m = month as i64;
        let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + (day as i64) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    pub const fn civil_from_days(days: i64) -> Self {
        let z = days + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = (doy - (153 * mp + 2) / 5 + 1) as u8;
        let m = (mp + if mp < 10 { 3 } else { -9 }) as u8;
        let year = (y + if m <= 2 { 1 } else { 0 }) as i32;
        Self {
            year,
            month: m,
            day: d,
        }
    }

    /// 0 = Sunday, 1 = Monday, ..., 6 = Saturday.
    pub fn weekday(self) -> u8 {
        let days = Self::days_from_civil(self.year, self.month, self.day);
        (days + 4).rem_euclid(7) as u8
    }

    pub fn add_days(self, delta: i64) -> Self {
        Self::civil_from_days(Self::days_from_civil(self.year, self.month, self.day) + delta)
    }

    pub fn add_months(self, delta: i32) -> Self {
        let total_months = (self.year as i64) * 12 + (self.month as i64 - 1) + delta as i64;
        let next_year = total_months.div_euclid(12) as i32;
        let next_month = (total_months.rem_euclid(12) + 1) as u8;
        Self::clamped(next_year, next_month, self.day)
    }

    pub const fn month_name(month: u8) -> &'static str {
        match month {
            1 => "January",
            2 => "February",
            3 => "March",
            4 => "April",
            5 => "May",
            6 => "June",
            7 => "July",
            8 => "August",
            9 => "September",
            10 => "October",
            11 => "November",
            12 => "December",
            _ => "",
        }
    }

    pub const fn month_short_name(month: u8) -> &'static str {
        match month {
            1 => "Jan",
            2 => "Feb",
            3 => "Mar",
            4 => "Apr",
            5 => "May",
            6 => "Jun",
            7 => "Jul",
            8 => "Aug",
            9 => "Sep",
            10 => "Oct",
            11 => "Nov",
            12 => "Dec",
            _ => "",
        }
    }

    /// Returns the localized full month name for `month` (`1..=12`), falling back to English.
    pub fn localized_month_name(month: u8) -> String {
        let fallback = Self::month_name(month);
        match month {
            1 => tr_or(t!("date.months.1"), "date.months.1", fallback),
            2 => tr_or(t!("date.months.2"), "date.months.2", fallback),
            3 => tr_or(t!("date.months.3"), "date.months.3", fallback),
            4 => tr_or(t!("date.months.4"), "date.months.4", fallback),
            5 => tr_or(t!("date.months.5"), "date.months.5", fallback),
            6 => tr_or(t!("date.months.6"), "date.months.6", fallback),
            7 => tr_or(t!("date.months.7"), "date.months.7", fallback),
            8 => tr_or(t!("date.months.8"), "date.months.8", fallback),
            9 => tr_or(t!("date.months.9"), "date.months.9", fallback),
            10 => tr_or(t!("date.months.10"), "date.months.10", fallback),
            11 => tr_or(t!("date.months.11"), "date.months.11", fallback),
            12 => tr_or(t!("date.months.12"), "date.months.12", fallback),
            _ => String::new(),
        }
    }

    /// Returns the localized abbreviated month name for `month` (`1..=12`), falling back to English.
    pub fn localized_month_short_name(month: u8) -> String {
        let fallback = Self::month_short_name(month);
        match month {
            1 => tr_or(t!("date.months-short.1"), "date.months-short.1", fallback),
            2 => tr_or(t!("date.months-short.2"), "date.months-short.2", fallback),
            3 => tr_or(t!("date.months-short.3"), "date.months-short.3", fallback),
            4 => tr_or(t!("date.months-short.4"), "date.months-short.4", fallback),
            5 => tr_or(t!("date.months-short.5"), "date.months-short.5", fallback),
            6 => tr_or(t!("date.months-short.6"), "date.months-short.6", fallback),
            7 => tr_or(t!("date.months-short.7"), "date.months-short.7", fallback),
            8 => tr_or(t!("date.months-short.8"), "date.months-short.8", fallback),
            9 => tr_or(t!("date.months-short.9"), "date.months-short.9", fallback),
            10 => tr_or(t!("date.months-short.10"), "date.months-short.10", fallback),
            11 => tr_or(t!("date.months-short.11"), "date.months-short.11", fallback),
            12 => tr_or(t!("date.months-short.12"), "date.months-short.12", fallback),
            _ => String::new(),
        }
    }

    /// Returns the localized abbreviated weekday labels rotated so `first_day_of_week` (`0..=6`) is first.
    pub fn localized_day_short_names(first_day_of_week: u8) -> [String; 7] {
        let start = (first_day_of_week as usize) % 7;
        std::array::from_fn(|i| {
            let day = (start + i) % 7;
            match day {
                0 => tr_or(t!("date.weekdays-short.0"), "date.weekdays-short.0", "Su"),
                1 => tr_or(t!("date.weekdays-short.1"), "date.weekdays-short.1", "Mo"),
                2 => tr_or(t!("date.weekdays-short.2"), "date.weekdays-short.2", "Tu"),
                3 => tr_or(t!("date.weekdays-short.3"), "date.weekdays-short.3", "We"),
                4 => tr_or(t!("date.weekdays-short.4"), "date.weekdays-short.4", "Th"),
                5 => tr_or(t!("date.weekdays-short.5"), "date.weekdays-short.5", "Fr"),
                _ => tr_or(t!("date.weekdays-short.6"), "date.weekdays-short.6", "Sa"),
            }
        })
    }

    /// Returns the locale's preferred first day of week (`0` = Sunday, `1` = Monday).
    pub fn localized_first_day_of_week() -> u8 {
        localized_date_text("date.first-day-of-week", "0")
            .trim()
            .parse::<u8>()
            .map(|d| d % 7)
            .unwrap_or(0)
    }

    /// Returns the locale's preferred date field order (`MonthDayYear` or `DayMonthYear`).
    pub fn localized_date_order() -> DateFieldOrder {
        match localized_date_text("date.order", "mdy").trim() {
            "dmy" => DateFieldOrder::DayMonthYear,
            _ => DateFieldOrder::MonthDayYear,
        }
    }

    pub fn day_short_names(first_day_of_week: u8) -> [&'static str; 7] {
        const NAMES: [&str; 7] = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];
        let start = (first_day_of_week as usize) % 7;
        std::array::from_fn(|i| NAMES[(start + i) % 7])
    }
}

impl Default for PleasantDate {
    fn default() -> Self {
        Self::today()
    }
}

/// Inclusive calendar range normalized so `start <= end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateRange {
    pub start: PleasantDate,
    pub end: PleasantDate,
}

impl DateRange {
    pub fn new(a: PleasantDate, b: PleasantDate) -> Self {
        if a <= b {
            Self { start: a, end: b }
        } else {
            Self { start: b, end: a }
        }
    }

    pub fn single(date: PleasantDate) -> Self {
        Self {
            start: date,
            end: date,
        }
    }

    pub fn contains(self, date: PleasantDate) -> bool {
        date >= self.start && date <= self.end
    }
}

/// Wall-clock time (`hour` `0..=23`, `minute` `0..=59`, `second` `0..=59`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PleasantTime {
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl PleasantTime {
    pub const fn new(hour: u8, minute: u8, second: u8) -> Option<Self> {
        if hour > 23 || minute > 59 || second > 59 {
            return None;
        }
        Some(Self {
            hour,
            minute,
            second,
        })
    }

    pub const fn hm(hour: u8, minute: u8) -> Option<Self> {
        Self::new(hour, minute, 0)
    }

    pub const fn hour_12(self) -> (u8, bool) {
        let is_pm = self.hour >= 12;
        let h = match self.hour % 12 {
            0 => 12,
            v => v,
        };
        (h, is_pm)
    }

    /// Returns the current local wall-clock time.
    pub fn now() -> Self {
        let (_, _, _, h, m, s) = local_date_time_parts();
        Self {
            hour: h.min(23),
            minute: m.min(59),
            second: s.min(59),
        }
    }

    pub fn from_12h(hour12: u8, is_pm: bool, minute: u8, second: u8) -> Self {
        let h12 = hour12.clamp(1, 12);
        let hour = match (h12, is_pm) {
            (12, false) => 0,
            (12, true) => 12,
            (h, false) => h,
            (h, true) => h + 12,
        };
        Self {
            hour,
            minute: minute.min(59),
            second: second.min(59),
        }
    }
}

impl Default for PleasantTime {
    fn default() -> Self {
        Self {
            hour: 12,
            minute: 0,
            second: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DateRange, PleasantDate, PleasantTime};

    #[test]
    fn leap_years_and_month_lengths_are_accurate() {
        assert!(PleasantDate::is_leap_year(2000));
        assert!(!PleasantDate::is_leap_year(1900));
        assert!(PleasantDate::is_leap_year(2024));
        assert!(!PleasantDate::is_leap_year(2025));

        assert_eq!(PleasantDate::days_in_month(2024, 2), 29);
        assert_eq!(PleasantDate::days_in_month(2025, 2), 28);
        assert_eq!(PleasantDate::days_in_month(2025, 4), 30);
        assert_eq!(PleasantDate::days_in_month(2025, 1), 31);
    }

    #[test]
    fn civil_roundtrip_and_weekday_match_known_dates() {
        let unix_epoch = PleasantDate::new(1970, 1, 1).unwrap();
        assert_eq!(PleasantDate::days_from_civil(1970, 1, 1), 0);
        assert_eq!(PleasantDate::civil_from_days(0), unix_epoch);
        assert_eq!(unix_epoch.weekday(), 4); // Thursday

        let d = PleasantDate::new(2026, 12, 15).unwrap();
        let days = PleasantDate::days_from_civil(d.year, d.month, d.day);
        assert_eq!(PleasantDate::civil_from_days(days), d);
        assert_eq!(d.weekday(), 2); // Tuesday
    }

    #[test]
    fn add_months_clamps_end_of_month() {
        let jan31 = PleasantDate::new(2024, 1, 31).unwrap();
        assert_eq!(jan31.add_months(1), PleasantDate::new(2024, 2, 29).unwrap());
        assert_eq!(jan31.add_months(13), PleasantDate::new(2025, 2, 28).unwrap());
        assert_eq!(jan31.add_months(-1), PleasantDate::new(2023, 12, 31).unwrap());
    }

    #[test]
    fn date_range_normalizes_and_checks_containment() {
        let a = PleasantDate::new(2026, 5, 10).unwrap();
        let b = PleasantDate::new(2026, 5, 2).unwrap();
        let range = DateRange::new(a, b);
        assert_eq!(range.start, b);
        assert_eq!(range.end, a);
        assert!(range.contains(PleasantDate::new(2026, 5, 5).unwrap()));
        assert!(!range.contains(PleasantDate::new(2026, 5, 11).unwrap()));
    }

    #[test]
    fn time_12h_and_24h_conversions() {
        assert_eq!(PleasantTime::hm(0, 15).unwrap().hour_12(), (12, false));
        assert_eq!(PleasantTime::hm(12, 30).unwrap().hour_12(), (12, true));
        assert_eq!(PleasantTime::hm(15, 45).unwrap().hour_12(), (3, true));

        assert_eq!(
            PleasantTime::from_12h(12, false, 15, 0),
            PleasantTime::hm(0, 15).unwrap()
        );
        assert_eq!(
            PleasantTime::from_12h(12, true, 30, 0),
            PleasantTime::hm(12, 30).unwrap()
        );
        assert_eq!(
            PleasantTime::from_12h(3, true, 45, 10),
            PleasantTime::new(15, 45, 10).unwrap()
        );
    }
}
