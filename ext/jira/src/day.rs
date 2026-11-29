//! A calendar day, such as `2026-12-01`, with no time and no time zone.
//!
//! Jira sends `duedate` and date custom fields as `YYYY-MM-DD`. The code keeps
//! them as days and never converts them between time zones.

use std::fmt;

/// A day in the proleptic Gregorian calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day {
    /// The year, 1 to 9999.
    pub year: i32,
    /// The month, 1 to 12.
    pub month: u8,
    /// The day of the month, 1 to 31.
    pub day: u8,
}

/// The day number of 0001-01-01, the first day the app can show.
const MIN_DAY_NUMBER: i64 = -719_162;
/// The day number of 9999-12-31, the last day the app can show.
const MAX_DAY_NUMBER: i64 = 2_932_896;

fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(year) => 29,
        _ => 28,
    }
}

impl Day {
    /// Reads exactly `YYYY-MM-DD`. A date with a time, a short year, a space or
    /// a day that does not exist (`2026-02-30`) gives `None`.
    pub fn parse(text: &str) -> Option<Day> {
        let bytes = text.as_bytes();
        if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
            return None;
        }
        let digits = |range: std::ops::Range<usize>| -> Option<u32> {
            let part = &text[range];
            if part.bytes().all(|b| b.is_ascii_digit()) {
                part.parse().ok()
            } else {
                None
            }
        };
        let year = i32::try_from(digits(0..4)?).ok()?;
        let month = u8::try_from(digits(5..7)?).ok()?;
        let day = u8::try_from(digits(8..10)?).ok()?;
        if year < 1 || !(1..=12).contains(&month) || day < 1 || day > days_in(year, month) {
            return None;
        }
        Some(Day { year, month, day })
    }

    /// The day `days` days after 1970-01-01. It is clamped to 0001-01-01 and 9999-12-31.
    pub fn from_days(days: i32) -> Day {
        let (year, month, day) =
            civil_from_days(i64::from(days).clamp(MIN_DAY_NUMBER, MAX_DAY_NUMBER));
        Day { year, month, day }
    }

    /// The day number: the days from 1970-01-01 to this day. A hand-made day outside years 1 to
    /// 9999 is clamped, so this never overflows.
    pub fn days(self) -> i32 {
        let number = days_from_civil(
            i64::from(self.year),
            i64::from(self.month),
            i64::from(self.day),
        );
        let number = number.clamp(MIN_DAY_NUMBER, MAX_DAY_NUMBER);
        i32::try_from(number).unwrap_or(0)
    }

    /// The day `days` days later (negative: earlier), clamped to the ends of the calendar.
    pub fn add_days(self, days: i32) -> Day {
        let number = i64::from(self.days()).saturating_add(i64::from(days));
        let number = number.clamp(MIN_DAY_NUMBER, MAX_DAY_NUMBER);
        Day::from_days(i32::try_from(number).unwrap_or(0))
    }

    /// The day of the week: 0 is Monday and 6 is Sunday. 1970-01-01 was a Thursday.
    pub fn weekday(self) -> u8 {
        u8::try_from((i64::from(self.days()) + 3).rem_euclid(7)).unwrap_or(0)
    }

    /// True on Saturday and Sunday. It says nothing about whether anyone works.
    pub fn is_weekend(self) -> bool {
        self.weekday() >= 5
    }

    /// The first day of this day's month.
    pub fn month_start(self) -> Day {
        Day {
            year: self.year.clamp(1, 9999),
            month: self.month.clamp(1, 12),
            day: 1,
        }
    }

    /// The first day of the month `months` months after this day's month. A negative number goes
    /// back, and the result is clamped to years 1 to 9999.
    pub fn month_start_after(self, months: i32) -> Day {
        let index = i64::from(self.year.clamp(1, 9999)) * 12 + i64::from(self.month.clamp(1, 12))
            - 1
            + i64::from(months);
        let index = index.clamp(12, 9999 * 12 + 11);
        Day {
            year: i32::try_from(index / 12).unwrap_or(9999),
            month: u8::try_from(index % 12 + 1).unwrap_or(1),
            day: 1,
        }
    }

    /// The quarter, 1 to 4, that this day is in.
    pub fn quarter(self) -> u8 {
        (self.month.clamp(1, 12) - 1) / 3 + 1
    }

    /// The first day of this day's quarter.
    pub fn quarter_start(self) -> Day {
        Day {
            year: self.year.clamp(1, 9999),
            month: (self.month.clamp(1, 12) - 1) / 3 * 3 + 1,
            day: 1,
        }
    }
}

/// Days from 1970-01-01 to a day in the proleptic Gregorian calendar (Howard Hinnant's civil-date
/// algorithm). It is used only with real years, months and days of the month, and returns `i64` so
/// that no input can overflow it.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let march_month = (month + 9).rem_euclid(12);
    let day_of_year = (153 * march_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The year, month and day of the month of a day number (the same algorithm, backwards).
fn civil_from_days(days: i64) -> (i32, u8, u8) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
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
    (
        i32::try_from(year).unwrap_or(9999),
        u8::try_from(month).unwrap_or(1),
        u8::try_from(day).unwrap_or(1),
    )
}

impl fmt::Display for Day {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_day_round_trips() {
        let day = Day::parse("2026-12-01").unwrap();
        assert_eq!(
            day,
            Day {
                year: 2026,
                month: 12,
                day: 1
            }
        );
        assert_eq!(day.to_string(), "2026-12-01");
    }

    #[test]
    fn leap_days_exist_only_in_leap_years() {
        assert!(Day::parse("2024-02-29").is_some());
        assert!(Day::parse("2000-02-29").is_some());
        assert!(Day::parse("2100-02-29").is_none());
        assert!(Day::parse("2026-02-29").is_none());
        assert!(Day::parse("2026-04-31").is_none());
    }

    #[test]
    fn anything_but_a_plain_day_is_refused() {
        for text in [
            "",
            "2026-12-01T10:00:00.000+0000",
            "2026-12-01 ",
            " 2026-12-01",
            "26-12-01",
            "2026-1-01",
            "2026/12/01",
            "2026-13-01",
            "2026-00-10",
            "2026-12-00",
            "0000-01-01",
            "+026-12-01",
            "2026-12-0١",
        ] {
            assert_eq!(Day::parse(text), None, "{text:?}");
        }
    }

    #[test]
    fn days_order_by_the_calendar() {
        assert!(Day::parse("2026-12-31").unwrap() < Day::parse("2027-01-01").unwrap());
    }

    #[test]
    fn day_numbers_count_from_1970() {
        assert_eq!(Day::parse("1970-01-01").unwrap().days(), 0);
        assert_eq!(Day::parse("1970-01-02").unwrap().days(), 1);
        assert_eq!(Day::parse("1969-12-31").unwrap().days(), -1);
        // 2000-01-01 is 10,957 days after 1970-01-01.
        assert_eq!(Day::parse("2000-01-01").unwrap().days(), 10_957);
        assert_eq!(Day::from_days(0), Day::parse("1970-01-01").unwrap());
        assert_eq!(Day::from_days(10_957), Day::parse("2000-01-01").unwrap());
    }

    #[test]
    fn the_calendar_ends_round_trip_and_clamp() {
        let first = Day::parse("0001-01-01").unwrap();
        let last = Day::parse("9999-12-31").unwrap();
        assert_eq!(Day::from_days(first.days()), first);
        assert_eq!(Day::from_days(last.days()), last);
        // Nothing past the ends can be made, and nothing overflows.
        assert_eq!(first.add_days(-1), first);
        assert_eq!(last.add_days(1), last);
        assert_eq!(first.add_days(i32::MIN), first);
        assert_eq!(last.add_days(i32::MAX), last);
        assert_eq!(Day::from_days(i32::MIN), first);
        assert_eq!(Day::from_days(i32::MAX), last);
    }

    #[test]
    fn every_day_round_trips_through_its_number() {
        let mut day = Day::parse("1999-12-30").unwrap();
        for _ in 0..4_000 {
            let number = day.days();
            assert_eq!(Day::from_days(number), day);
            assert_eq!(day.add_days(1), Day::from_days(number + 1));
            day = day.add_days(1);
        }
    }

    #[test]
    fn leap_days_are_one_day_apart() {
        let feb28 = Day::parse("2024-02-28").unwrap();
        let feb29 = Day::parse("2024-02-29").unwrap();
        let mar1 = Day::parse("2024-03-01").unwrap();
        assert_eq!(feb28.add_days(1), feb29);
        assert_eq!(feb29.add_days(1), mar1);
        assert_eq!(feb28.add_days(2), mar1);
        assert_eq!(mar1.add_days(-2), feb28);
    }

    #[test]
    fn weekdays_start_on_monday() {
        assert_eq!(Day::from_days(0).weekday(), 3);
        assert_eq!(Day::parse("2024-01-01").unwrap().weekday(), 0);
        assert_eq!(Day::parse("2026-06-13").unwrap().weekday(), 5);
        assert_eq!(Day::parse("2026-06-14").unwrap().weekday(), 6);
        assert!(Day::parse("2026-06-13").unwrap().is_weekend());
        assert!(!Day::parse("2026-06-12").unwrap().is_weekend());
    }

    #[test]
    fn months_and_quarters_start_on_their_first_day() {
        let day = Day::parse("2026-06-15").unwrap();
        assert_eq!(day.month_start(), Day::parse("2026-06-01").unwrap());
        assert_eq!(day.quarter(), 2);
        assert_eq!(day.quarter_start(), Day::parse("2026-04-01").unwrap());
        let december = Day::parse("2026-12-31").unwrap();
        assert_eq!(december.quarter(), 4);
        assert_eq!(december.quarter_start(), Day::parse("2026-10-01").unwrap());
        // Moving by months crosses years, both ways.
        assert_eq!(
            december.month_start_after(1),
            Day::parse("2027-01-01").unwrap()
        );
        assert_eq!(
            Day::parse("2026-01-01").unwrap().month_start_after(-1),
            Day::parse("2025-12-01").unwrap()
        );
        assert_eq!(
            Day::parse("0001-01-01").unwrap().month_start_after(-1),
            Day::parse("0001-01-01").unwrap()
        );
        assert_eq!(
            Day::parse("9999-12-31").unwrap().month_start_after(1),
            Day::parse("9999-12-01").unwrap()
        );
    }
}
