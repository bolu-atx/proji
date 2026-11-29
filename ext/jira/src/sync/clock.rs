//! Time for a sync. The clock is a function, so tests control it.

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use chrono::{DateTime, Utc};

/// Returns "now".
pub type Clock = Arc<dyn Fn() -> SystemTime + Send + Sync>;

/// A clock that cannot go backwards: the time since it was made. Unlike [`Clock`], a change of the
/// system time (a user, NTP, sleep) does not move it. The sync times its reads with it.
pub type Mono = Arc<dyn Fn() -> Duration + Send + Sync>;

/// The real monotonic clock, built on `Instant`.
pub fn monotonic() -> Mono {
    let base = Instant::now();
    Arc::new(move || base.elapsed())
}

/// The real clock.
pub fn system() -> Clock {
    Arc::new(SystemTime::now)
}

/// UTC, as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn stamp(at: SystemTime) -> String {
    DateTime::<Utc>::from(at)
        .format("%Y-%m-%dT%H:%M:%SZ")
        .to_string()
}

/// The time as `YYYY-MM-DDTHH:MM:SSZ` read back, or `None` if the text is not that.
pub fn parse_stamp(text: &str) -> Option<SystemTime> {
    DateTime::parse_from_rfc3339(text)
        .ok()
        .map(SystemTime::from)
}

/// The offset of the local time zone from UTC, in seconds east, at one moment. The data stays in UTC:
/// this is only for the words that people read.
pub type Zone = Arc<dyn Fn(SystemTime) -> i32 + Send + Sync>;

/// The time zone of this Mac.
pub fn local_zone() -> Zone {
    use chrono::{Local, Offset, TimeZone};
    Arc::new(|at| {
        Local
            .offset_from_utc_datetime(&DateTime::<Utc>::from(at).naive_utc())
            .fix()
            .local_minus_utc()
    })
}

/// A zone with a fixed offset, for tests.
pub fn fixed_zone(seconds_east: i32) -> Zone {
    Arc::new(move |_| seconds_east)
}

/// What the words about time need: now, the monotonic clock and the zone.
#[derive(Clone)]
pub struct Shown {
    /// The wall clock now.
    pub now: SystemTime,
    /// The monotonic clock now.
    pub mono: Duration,
    /// The zone.
    pub zone: Zone,
}

/// A time that people can read: `10:32` if it is today in the zone, else `Nov 28, 10:32`, and with
/// the year if the year is not this year (`Nov 28, 2025, 10:32`).
pub fn readable(at: SystemTime, now: SystemTime, zone: &Zone) -> String {
    use chrono::{Datelike, FixedOffset};
    let local = |time: SystemTime| {
        let offset = FixedOffset::east_opt(zone(time)).unwrap_or(FixedOffset::east_opt(0).unwrap());
        DateTime::<Utc>::from(time).with_timezone(&offset)
    };
    let (then, today) = (local(at), local(now));
    let clock = then.format("%H:%M");
    if then.date_naive() == today.date_naive() {
        clock.to_string()
    } else if then.year() == today.year() {
        format!("{}, {clock}", then.format("%b %-d"))
    } else {
        format!("{}, {clock}", then.format("%b %-d, %Y"))
    }
}

/// [`readable`] for a saved UTC stamp. Text that cannot be read is shown as it is.
pub fn readable_stamp(stamp: &str, shown: &Shown) -> String {
    parse_stamp(stamp).map_or_else(
        || stamp.to_owned(),
        |at| readable(at, shown.now, &shown.zone),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
    }

    // 2027-01-15T08:00:00Z
    const NOW: u64 = 1_800_000_000;

    #[test]
    fn a_stamp_is_read_back_and_a_bad_one_is_not() {
        assert_eq!(parse_stamp(&stamp(at(NOW))), Some(at(NOW)));
        assert_eq!(parse_stamp("yesterday"), None);
    }

    #[test]
    fn today_shows_only_the_clock_in_the_zone() {
        let plus_two = fixed_zone(2 * 3600);
        assert_eq!(readable(at(NOW - 600), at(NOW), &plus_two), "09:50");
        let minus_five = fixed_zone(-5 * 3600);
        assert_eq!(readable(at(NOW), at(NOW), &minus_five), "03:00");
    }

    #[test]
    fn another_day_shows_the_date_and_another_year_shows_the_year() {
        let utc = fixed_zone(0);
        assert_eq!(readable(at(NOW - 86_400), at(NOW), &utc), "Jan 14, 08:00");
        assert_eq!(
            readable(at(NOW - 400 * 86_400), at(NOW), &utc),
            "Dec 11, 2025, 08:00"
        );
        // Midnight is decided in the zone, not in UTC: 08:00Z is the next day at +17.
        assert_eq!(
            readable(at(NOW), at(NOW - 7 * 3600), &fixed_zone(17 * 3600)),
            "Jan 16, 01:00"
        );
    }

    #[test]
    fn a_stamp_that_cannot_be_read_is_shown_as_it_is() {
        let shown = Shown {
            now: at(NOW),
            mono: Duration::ZERO,
            zone: fixed_zone(0),
        };
        assert_eq!(readable_stamp("not a time", &shown), "not a time");
        assert_eq!(readable_stamp(&stamp(at(NOW)), &shown), "08:00");
    }
}
