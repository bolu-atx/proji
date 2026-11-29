//! Calendar days as day numbers since 1970-01-01, with no time zone.
//!
//! The timeline never converts a date through an instant, so daylight saving and the machine's
//! time zone cannot move it. [`Day`] is the only date type the probe uses.

/// A calendar day: a number of days since 1970-01-01, which is day 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day(i32);

const MONTH_DAYS: [u32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

/// Whether `year` is a leap year in the Gregorian calendar.
pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// How many days `month` of `year` has. `month` is 1 to 12.
pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        2 if is_leap_year(year) => 29,
        1..=12 => MONTH_DAYS[(month - 1) as usize],
        _ => 0,
    }
}

impl Day {
    /// The day `days` days after 1970-01-01. It may be before 1970.
    pub const fn from_days(days: i32) -> Self {
        Self(days)
    }

    /// The day number: days since 1970-01-01.
    pub const fn days(self) -> i32 {
        self.0
    }

    /// The day `days` days later (negative: earlier).
    pub const fn add(self, days: i32) -> Self {
        Self::from_days(self.0 + days)
    }

    /// The day after this one.
    pub const fn next(self) -> Self {
        self.add(1)
    }

    /// How many days from `self` to `other` (negative when `other` is earlier).
    pub const fn until(self, other: Self) -> i32 {
        other.0 - self.0
    }

    /// The day for a year, month and day of the month, or nothing when that day does not exist.
    /// `month` is 1 to 12.
    pub fn from_ymd(year: i32, month: u32, day: u32) -> Option<Self> {
        if day < 1 || day > days_in_month(year, month) {
            return None;
        }
        Some(Self(days_from_civil(year, month, day)))
    }

    /// The year, month (1 to 12) and day of the month.
    pub fn ymd(self) -> (i32, u32, u32) {
        civil_from_days(self.0)
    }

    /// Reads a plain `YYYY-MM-DD` day. Anything else, a time included, is `None`.
    #[cfg(test)]
    pub fn parse(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
            return None;
        }
        let digits = |from: usize, to: usize| -> Option<i32> {
            let slice = &text[from..to];
            if !slice.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            slice.parse().ok()
        };
        let year = digits(0, 4)?;
        let month = digits(5, 7)? as u32;
        let day = digits(8, 10)? as u32;
        Self::from_ymd(year, month, day)
    }

    /// The day as `YYYY-MM-DD`.
    pub fn format(self) -> String {
        let (year, month, day) = self.ymd();
        format!("{year:04}-{month:02}-{day:02}")
    }

    /// The day of the week: 0 is Monday, 6 is Sunday. 1970-01-01 was a Thursday.
    pub fn weekday(self) -> u32 {
        (self.0 + 3).rem_euclid(7) as u32
    }

    /// Whether the day is a Saturday or a Sunday. It says nothing about whether anyone works.
    pub fn is_weekend(self) -> bool {
        self.weekday() >= 5
    }

    /// The first day of this day's month.
    pub fn month_start(self) -> Self {
        let (year, month, _) = self.ymd();
        Self::from_ymd(year, month, 1).unwrap_or(self)
    }

    /// The quarter (1 to 4) this day is in.
    pub fn quarter(self) -> u32 {
        (self.ymd().1 - 1) / 3 + 1
    }

    /// The first day of this day's quarter.
    pub fn quarter_start(self) -> Self {
        let (year, month, _) = self.ymd();
        let first = (month - 1) / 3 * 3 + 1;
        Self::from_ymd(year, first, 1).unwrap_or(self)
    }
}

/// Days from 1970-01-01 to `year`-`month`-`day` (Howard Hinnant's civil calendar algorithm).
fn days_from_civil(year: i32, month: u32, day: u32) -> i32 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let march_month = (month as i32 + 9) % 12;
    let day_of_year = (153 * march_month + 2) / 5 + day as i32 - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The date of day number `days` (the same algorithm, backwards).
fn civil_from_days(days: i32) -> (i32, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let march_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * march_month + 2) / 5 + 1;
    let month = if march_month < 10 {
        march_month + 3
    } else {
        march_month - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    (year, month as u32, day as u32)
}
