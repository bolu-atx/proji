//! The drawn range: what it covers, its margin and minimum length, and the limit that stops one
//! odd date from making it huge. Also the marker of a row outside it.

use crate::timeline::display::build_displays;
use crate::timeline::range::{MARGIN_DAYS, MAX_RANGE_DAYS, MIN_RANGE_DAYS, RangeSide, marker, of};
use crate::timeline::test_data::{dated, day, family, issue, today, with_dates};
use crate::timeline::{Display, Range, TimelineIssue};

fn displays(issues: &[TimelineIssue], children: Vec<Vec<usize>>) -> Vec<Display> {
    build_displays(issues, &children)
}

fn range_of(issues: &[TimelineIssue]) -> Range {
    let showed = displays(issues, vec![Vec::new(); issues.len()]);
    of(&showed, today())
}

#[test]
fn the_range_covers_every_dated_issue_and_today_with_a_margin() {
    let issues = [
        dated("1", Some("2026-03-01"), Some("2026-03-10")),
        dated("2", None, Some("2026-09-01")),
    ];
    let range = range_of(&issues);
    assert_eq!(range.first, day("2026-03-01").add_days(-MARGIN_DAYS));
    assert_eq!(range.last, day("2026-09-01").add_days(MARGIN_DAYS));
    assert!(range.contains(today()));
}

#[test]
fn the_range_is_at_least_a_few_months_and_holds_today() {
    let issues = [dated("1", None, Some("2026-06-10"))];
    let range = range_of(&issues);
    assert!(range.days() >= MIN_RANGE_DAYS, "{}", range.days());
    assert!(range.contains(today()));
    // Today is in the middle of the minimum, not at its edge.
    let before = today().days() - range.first.days();
    let after = range.last.days() - today().days();
    assert!(before > MIN_RANGE_DAYS / 4, "{before}");
    assert!(after > MIN_RANGE_DAYS / 4, "{after}");
}

#[test]
fn today_alone_still_gives_a_few_months() {
    let range = range_of(&[]);
    assert!(range.days() >= MIN_RANGE_DAYS);
    assert!(range.contains(today()));
}

#[test]
fn a_calculated_range_counts_for_the_drawn_range() {
    let issues = vec![
        issue("1"),
        dated("2", Some("2025-11-01"), Some("2025-11-02")),
    ];
    let showed = displays(&issues, family(&[None, Some(0)]));
    // Only the parent's display: its calculated range is the only dated input, far enough away
    // that the minimum length does not hide it.
    let range = of(&showed[..1], today());
    assert_eq!(range.first, day("2025-11-01").add_days(-MARGIN_DAYS));
    assert_eq!(range.last, today().add_days(MARGIN_DAYS));
}

#[test]
fn a_date_in_a_far_future_year_is_limited_and_marked() {
    let issues = [dated("1", Some("2999-01-01"), Some("2999-01-02"))];
    let showed = displays(&issues, vec![Vec::new()]);
    let range = of(&showed, today());
    assert!(range.days() <= MAX_RANGE_DAYS + 2 * MARGIN_DAYS);
    let limit = today().add_days(MAX_RANGE_DAYS / 2 + MARGIN_DAYS);
    assert!(range.last <= limit, "{} > {}", range.last, limit);
    let marker = marker(showed[0], range, today().year).expect("a marker");
    assert_eq!(marker.side, RangeSide::After);
    assert!(marker.text.contains("Jan 2, 2999"), "{}", marker.text);
}

#[test]
fn a_date_in_a_very_early_year_is_limited_and_marked() {
    let issues = [dated("1", Some("0001-01-01"), None)];
    let showed = displays(&issues, vec![Vec::new()]);
    let range = of(&showed, today());
    assert!(range.days() <= MAX_RANGE_DAYS + 2 * MARGIN_DAYS);
    let limit = today().add_days(-(MAX_RANGE_DAYS / 2 + MARGIN_DAYS));
    assert!(range.first >= limit, "{} < {}", range.first, limit);
    let marker = marker(showed[0], range, today().year).expect("a marker");
    assert_eq!(marker.side, RangeSide::Before);
    assert!(marker.text.contains("Jan 1, 1"), "{}", marker.text);
}

#[test]
fn a_row_inside_the_range_has_no_marker() {
    let issues = [dated("1", Some("2026-01-01"), Some("2026-01-02"))];
    let showed = displays(&issues, vec![Vec::new()]);
    let range = of(&showed, today());
    assert_eq!(marker(showed[0], range, today().year), None);
}

#[test]
fn a_row_with_dates_on_both_sides_is_marked_on_both() {
    let issues = [dated("1", Some("0001-01-01"), Some("9999-12-31"))];
    let showed = displays(&issues, vec![Vec::new()]);
    let range = of(&showed, today());
    let marker = marker(showed[0], range, today().year).expect("a marker");
    assert_eq!(marker.side, RangeSide::Both);
    assert!(marker.text.contains("Jan 1, 1"), "{}", marker.text);
    assert!(marker.text.contains("Dec 31, 9999"), "{}", marker.text);
}

#[test]
fn an_invalid_start_and_due_does_not_stretch_the_range() {
    let issues = [
        with_dates(issue("1"), Some("2999-01-01"), Some("2025-12-01")),
        dated("2", Some("2025-12-01"), Some("2026-06-01")),
    ];
    let showed = displays(&issues, vec![Vec::new(); 2]);
    let range = of(&showed, today());
    assert_eq!(range.first, day("2025-12-01").add_days(-MARGIN_DAYS));
    assert_eq!(range.last, today().add_days(MARGIN_DAYS));
    // The invalid row has no place, so it has no marker either.
    assert_eq!(marker(showed[0], range, today().year), None);
}

#[test]
fn the_ends_of_the_calendar_do_not_overflow() {
    let early = day("0001-01-05");
    let issues = [dated("1", Some("0001-01-01"), None)];
    let showed = displays(&issues, vec![Vec::new()]);
    let range = of(&showed, early);
    assert_eq!(range.first, day("0001-01-01"));
    assert!(range.days() > 0);
    let late = day("9999-12-27");
    let issues = [dated("1", None, Some("9999-12-31"))];
    let showed = displays(&issues, vec![Vec::new()]);
    let range = of(&showed, late);
    assert_eq!(range.last, day("9999-12-31"));
    assert!(range.days() > 0);
}

#[test]
fn the_range_length_counts_both_ends() {
    let range = Range {
        first: day("2026-01-01"),
        last: day("2026-01-01"),
    };
    assert_eq!(range.days(), 1);
    let range = Range {
        first: day("2026-01-01"),
        last: day("2026-01-02"),
    };
    assert_eq!(range.days(), 2);
    assert!(range.contains(day("2026-01-01")));
    assert!(!range.contains(day("2026-01-03")));
}

#[test]
fn a_leap_day_is_covered_like_any_other_day() {
    let issues = [
        dated("1", Some("2028-02-29"), Some("2028-02-29")),
        dated("2", Some("2028-03-01"), None),
    ];
    let range = range_of(&issues);
    assert!(range.contains(day("2028-02-29")));
    assert_eq!(range.last, day("2028-03-01").add_days(MARGIN_DAYS));
}

#[test]
fn every_span_is_either_inside_the_range_or_marked() {
    let issues = [
        dated("1", Some("2026-01-01"), Some("2026-01-02")),
        dated("2", Some("2400-05-05"), None),
        dated("3", None, Some("0002-02-02")),
        dated("4", None, Some("2026-06-20")),
    ];
    let showed = displays(&issues, vec![Vec::new(); 4]);
    let range = of(&showed, today());
    for display in &showed {
        match marker(*display, range, today().year) {
            None => {
                let (begin, end) = display.span().expect("dates");
                assert!(range.contains(begin));
                assert!(range.contains(end));
            }
            Some(marker) => {
                let (begin, end) = display.span().expect("dates");
                assert!(begin < range.first || end > range.last);
                assert!(!marker.text.is_empty());
            }
        }
    }
}
