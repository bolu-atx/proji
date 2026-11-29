//! Day-number arithmetic: leap days, round trips, weekdays and plain `YYYY-MM-DD` text.

use crate::day::{Day, days_in_month, is_leap_year};

#[test]
fn day_zero_is_1970_01_01() {
    assert_eq!(Day::from_ymd(1970, 1, 1), Some(Day::from_days(0)));
    assert_eq!(Day::from_days(0).ymd(), (1970, 1, 1));
    assert_eq!(Day::from_ymd(1970, 1, 2), Some(Day::from_days(1)));
}

#[test]
fn a_known_day_number_matches() {
    // 2000-01-01 is 10,957 days after 1970-01-01.
    assert_eq!(Day::from_ymd(2000, 1, 1), Some(Day::from_days(10_957)));
}

#[test]
fn leap_days_exist_only_in_leap_years() {
    assert!(is_leap_year(2024));
    assert!(is_leap_year(2000));
    assert!(!is_leap_year(1900));
    assert!(!is_leap_year(2023));
    assert_eq!(days_in_month(2024, 2), 29);
    assert_eq!(days_in_month(2023, 2), 28);
    // The leap day is one day after 28 February, and 2024-03-01 follows it.
    let feb28 = Day::from_ymd(2024, 2, 28).expect("a real day");
    let feb29 = Day::from_ymd(2024, 2, 29).expect("a real day");
    let mar1 = Day::from_ymd(2024, 3, 1).expect("a real day");
    assert_eq!(feb28.next(), feb29);
    assert_eq!(feb29.next(), mar1);
    assert_eq!(feb28.until(mar1), 2);
    // A leap day that is not there.
    assert_eq!(Day::from_ymd(2023, 2, 29), None);
}

#[test]
fn every_day_round_trips_through_the_calendar() {
    let mut day = Day::from_ymd(1999, 12, 30).expect("a real day");
    for _ in 0..4_000 {
        let (year, month, day_of_month) = day.ymd();
        assert_eq!(Day::from_ymd(year, month, day_of_month), Some(day));
        day = day.next();
    }
}

#[test]
fn day_text_is_plain_and_has_no_time() {
    let day = Day::from_ymd(2026, 6, 15).expect("a real day");
    assert_eq!(day.format(), "2026-06-15");
    assert_eq!(Day::parse("2026-06-15"), Some(day));
    assert_eq!(Day::parse("2026-6-15"), None);
    assert_eq!(Day::parse("2026-06-15T00:00:00Z"), None);
    assert_eq!(Day::parse("2026-02-30"), None);
    assert_eq!(Day::parse(""), None);
}

#[test]
fn weekdays_start_on_monday() {
    // 1970-01-01 was a Thursday, so its Monday-based weekday is 3.
    assert_eq!(Day::from_days(0).weekday(), 3);
    // 2024-01-01 was a Monday.
    assert_eq!(Day::from_ymd(2024, 1, 1).expect("a real day").weekday(), 0);
    assert!(Day::from_ymd(2026, 6, 13).expect("a real day").is_weekend());
    assert!(!Day::from_ymd(2026, 6, 12).expect("a real day").is_weekend());
}

#[test]
fn month_and_quarter_starts_are_first_days() {
    let day = Day::from_ymd(2026, 6, 15).expect("a real day");
    assert_eq!(day.month_start(), Day::from_ymd(2026, 6, 1).unwrap());
    assert_eq!(day.quarter(), 2);
    assert_eq!(day.quarter_start(), Day::from_ymd(2026, 4, 1).unwrap());
    let december = Day::from_ymd(2026, 12, 31).expect("a real day");
    assert_eq!(december.quarter(), 4);
    assert_eq!(
        december.quarter_start(),
        Day::from_ymd(2026, 10, 1).unwrap()
    );
}

#[test]
fn a_one_day_range_covers_one_day() {
    let day = Day::from_ymd(2026, 6, 15).expect("a real day");
    assert_eq!(day.until(day) + 1, 1);
    assert_eq!(day.until(day.next()) + 1, 2);
}
