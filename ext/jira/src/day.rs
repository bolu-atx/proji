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
}
