//! The dates and the days left of both views, in the time zone that the caller
//! passes (`docs/views.md`: "Show sprint dates in this Mac's time zone").
//!
//! A sprint's dates are saved in UTC. A date is shown as the calendar day that
//! it falls on in the given zone, so an end at `2026-12-02T02:00:00Z` is Dec 1
//! in a zone five hours west of UTC. Days left counts whole calendar days in
//! that zone, with today not counted: the end day itself is zero.

use std::time::SystemTime;

use chrono::{DateTime, Datelike, FixedOffset, Utc};

use crate::day::Day;
use crate::sync::clock::{self, Zone};
use crate::timeline::date_text;

/// What a sprint with no start and no end says.
pub const NO_DATES: &str = "No dates";

/// What the words about dates need: the current moment and the time zone.
#[derive(Clone)]
pub struct Times {
    /// The wall clock now.
    pub now: SystemTime,
    /// The time zone, read at each moment, so a daylight saving change is read
    /// correctly.
    pub zone: Zone,
}

/// The zone is a function, so it is left out of the debug output.
impl std::fmt::Debug for Times {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Times")
            .field("now", &self.now)
            .finish_non_exhaustive()
    }
}

impl Times {
    /// Today in the zone.
    pub fn today(&self) -> Day {
        local_day(self.now, &self.zone)
    }

    /// The year that dates of this year leave out of their words.
    pub fn this_year(&self) -> i32 {
        self.today().year
    }

    /// The day of one UTC stamp in the zone, if the stamp can be read.
    pub fn day(&self, stamp: &str) -> Option<Day> {
        Some(local_day(clock::parse_stamp(stamp)?, &self.zone))
    }

    /// One date as people read it in the zone. Empty when it cannot be read.
    pub fn date(&self, stamp: Option<&str>) -> String {
        stamp
            .and_then(|stamp| self.day(stamp))
            .map_or_else(String::new, |day| date_text(day, self.this_year()))
    }

    /// A sprint's start and end, as a group header and the board show them.
    /// A stamp that cannot be read counts as missing.
    pub fn dates(&self, start: Option<&str>, end: Option<&str>) -> Dates {
        let start = start.and_then(|stamp| self.day(stamp));
        let end = end.and_then(|stamp| self.day(stamp));
        let year = self.this_year();
        let text = match (start, end) {
            (Some(first), Some(last)) => {
                format!("{} – {}", date_text(first, year), date_text(last, year))
            }
            (Some(first), None) => format!("Starts {}", date_text(first, year)),
            (None, Some(last)) => format!("Ends {}", date_text(last, year)),
            (None, None) => NO_DATES.to_owned(),
        };
        Dates { text, start, end }
    }
}

/// The day of one moment in the zone: the calendar day, never a time. A zone
/// offset that is not a valid offset counts as UTC.
pub fn local_day(at: SystemTime, zone: &Zone) -> Day {
    let offset = match FixedOffset::east_opt(zone(at)) {
        Some(offset) => offset,
        None => {
            return Day {
                year: 1,
                month: 1,
                day: 1,
            };
        }
    };
    let local = DateTime::<Utc>::from(at).with_timezone(&offset);
    Day::parse(&local.format("%Y-%m-%d").to_string()).unwrap_or(Day {
        year: local.year(),
        month: 1,
        day: 1,
    })
}

/// A sprint's dates, in the given zone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dates {
    /// `Nov 19 – Dec 2`, `Starts Nov 19`, `Ends Dec 2` or `No dates`.
    pub text: String,
    /// The local start day, if known.
    pub start: Option<Day>,
    /// The local end day, if known.
    pub end: Option<Day>,
}

impl Dates {
    /// A thing with no dates of its own, such as the backlog: no words at all.
    pub fn empty() -> Dates {
        Dates {
            text: String::new(),
            start: None,
            end: None,
        }
    }

    /// True when neither the start nor the end is known.
    pub fn missing(&self) -> bool {
        self.start.is_none() && self.end.is_none()
    }
}

/// How much time a sprint has left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaysLeft {
    /// The end day minus today, in whole days. Zero is the end day, and a
    /// negative number is after it.
    pub days: i64,
    /// `4 days left`, `Last day`, `Ended yesterday` or `Ended 2 days ago`.
    pub text: String,
}

/// The days left until the end day. `None` without an end day. Whole calendar
/// days in the zone, with today not counted: on the end day it is zero.
pub fn days_left(end: Option<Day>, today: Day) -> Option<DaysLeft> {
    let end = end?;
    let days = i64::from(end.days()) - i64::from(today.days());
    let text = match days {
        0 => "Last day".to_owned(),
        1 => "1 day left".to_owned(),
        days if days > 1 => format!("{days} days left"),
        -1 => "Ended yesterday".to_owned(),
        days => format!("Ended {} days ago", -days),
    };
    Some(DaysLeft { days, text })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use super::*;

    /// 2026-11-29T12:00:00Z.
    const NOW: u64 = 1_795_953_600;

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
    }

    fn times(now: u64, east: i32) -> Times {
        Times {
            now: at(now),
            zone: clock::fixed_zone(east),
        }
    }

    fn day(text: &str) -> Day {
        Day::parse(text).unwrap()
    }

    #[test]
    fn a_date_is_the_calendar_day_in_the_zone() {
        let utc = times(NOW, 0);
        assert_eq!(utc.date(Some("2026-12-02T17:00:00Z")), "Dec 2");
        // Midnight UTC is the day before in a zone five hours west.
        let west = times(NOW, -5 * 3600);
        assert_eq!(west.date(Some("2026-12-02T02:00:00Z")), "Dec 1");
        // And the next day in a zone ten hours east.
        let east = times(NOW, 10 * 3600);
        assert_eq!(east.date(Some("2026-12-01T20:00:00Z")), "Dec 2");
        assert_eq!(utc.date(None), "");
        assert_eq!(utc.date(Some("not a time")), "");
    }

    #[test]
    fn a_zone_that_changes_with_daylight_saving_is_read_at_that_moment() {
        // 2026-11-01T06:00:00Z is the end of daylight saving in US Eastern.
        let change = at(1_793_512_800);
        let zone: Zone = Arc::new(move |moment| {
            if moment < change {
                -4 * 3600
            } else {
                -5 * 3600
            }
        });
        let times = Times { now: at(NOW), zone };
        // 03:30Z before the change is 23:30 the day before.
        assert_eq!(times.date(Some("2026-11-01T03:30:00Z")), "Oct 31");
        // The same clock time after the change is 22:30 the day before.
        assert_eq!(times.date(Some("2026-11-02T03:30:00Z")), "Nov 1");
        assert_eq!(times.date(Some("2026-11-02T05:00:00Z")), "Nov 2");
    }

    #[test]
    fn dates_say_the_start_the_end_or_that_there_are_none() {
        let utc = times(NOW, 0);
        let both = utc.dates(Some("2026-11-19T09:00:00Z"), Some("2026-12-02T17:00:00Z"));
        assert_eq!(both.text, "Nov 19 – Dec 2");
        assert_eq!(both.start, Some(day("2026-11-19")));
        assert_eq!(both.end, Some(day("2026-12-02")));
        assert_eq!(
            utc.dates(Some("2026-11-19T09:00:00Z"), None).text,
            "Starts Nov 19"
        );
        assert_eq!(
            utc.dates(None, Some("2026-12-02T17:00:00Z")).text,
            "Ends Dec 2"
        );
        let none = utc.dates(None, None);
        assert_eq!(none.text, NO_DATES);
        assert!(none.missing());
        assert_eq!(Dates::empty().text, "");
        assert!(Dates::empty().missing());
    }

    #[test]
    fn a_date_in_another_year_says_its_year() {
        let utc = times(NOW, 0);
        assert_eq!(
            utc.dates(Some("2025-12-30T09:00:00Z"), Some("2026-01-05T09:00:00Z"))
                .text,
            "Dec 30, 2025 – Jan 5"
        );
    }

    #[test]
    fn days_left_counts_whole_days_in_the_zone_with_today_not_counted() {
        let today = day("2026-11-29");
        assert_eq!(
            days_left(Some(day("2026-12-03")), today).unwrap().text,
            "4 days left"
        );
        assert_eq!(
            days_left(Some(day("2026-11-30")), today).unwrap().text,
            "1 day left"
        );
        let last = days_left(Some(today), today).unwrap();
        assert_eq!(last.days, 0);
        assert_eq!(last.text, "Last day");
        let yesterday = days_left(Some(day("2026-11-28")), today).unwrap();
        assert_eq!(yesterday.days, -1);
        assert_eq!(yesterday.text, "Ended yesterday");
        assert_eq!(
            days_left(Some(day("2026-11-25")), today).unwrap().text,
            "Ended 4 days ago"
        );
        assert!(days_left(None, today).is_none());
    }

    #[test]
    fn midnight_decides_days_left_in_the_zone() {
        // 2026-12-02T23:30:00Z is still Dec 2 in UTC, and Dec 3 at +10.
        let utc = times(1_796_212_800, 0);
        let plus_ten = times(1_796_212_800, 10 * 3600);
        assert!(utc.day("2026-12-02T23:30:00Z").is_some());
        assert_eq!(
            days_left(plus_ten.day("2026-12-02T23:30:00Z"), plus_ten.today())
                .unwrap()
                .text,
            "1 day left"
        );
        // In UTC the end is today: the last day.
        assert_eq!(utc.day("2026-12-02T23:30:00Z"), Some(day("2026-12-02")));
        assert_eq!(
            days_left(utc.day("2026-12-02T23:30:00Z"), utc.today())
                .unwrap()
                .text,
            "Last day"
        );
    }
}
