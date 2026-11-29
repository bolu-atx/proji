//! The row text, the one accessible name of each row, and the notice about old closed issues.

use crate::timeline::display::build_displays;
use crate::timeline::test_data::{day, family, issue, today, with_dates};
use crate::timeline::text::{CALCULATED_TIP, NO_DATES, closed_notice, date_text, row_text};
use crate::timeline::{RowText, TimelineIssue};

/// The text of a lone issue, and the issue itself.
fn single(issue: TimelineIssue) -> (TimelineIssue, RowText) {
    let showed = build_displays(std::slice::from_ref(&issue), &[Vec::new()]);
    let text = row_text(&issue, &showed[0], today());
    (issue, text)
}

#[test]
fn a_date_says_its_year_only_when_it_is_not_this_year() {
    assert_eq!(date_text(day("2026-11-30"), 2026), "Nov 30");
    assert_eq!(date_text(day("2025-01-05"), 2026), "Jan 5, 2025");
    assert_eq!(date_text(day("0001-01-01"), 2026), "Jan 1, 1");
    assert_eq!(date_text(day("9999-12-31"), 2026), "Dec 31, 9999");
}

#[test]
fn a_bar_row_says_both_dates_in_its_name() {
    let (issue, text) = single(with_dates(
        issue("120"),
        Some("2026-01-05"),
        Some("2026-02-10"),
    ));
    assert_eq!(text.start_text, "Jan 5");
    assert_eq!(text.due_text, "Feb 10");
    assert_eq!(text.text, "");
    assert!(text.warning.is_none());
    assert!(text.name.contains("APP-120 Issue 120, level 1, To Do"));
    assert!(text.name.contains("start Jan 5"));
    assert!(text.name.contains("due Feb 10"));
    assert!(!text.name.contains("no dates"));
    assert_eq!(issue.level, 1);
}

#[test]
fn a_row_without_dates_says_no_dates() {
    let (_, text) = single(issue("1"));
    assert_eq!(text.text, NO_DATES);
    assert!(text.name.contains(", no dates"));
}

#[test]
fn a_due_only_row_says_only_its_due_date() {
    let (_, text) = single(with_dates(issue("1"), None, Some("2026-01-10")));
    assert_eq!(text.start_text, "");
    assert_eq!(text.due_text, "Jan 10");
    assert!(text.name.contains("due Jan 10"));
    assert!(!text.name.contains("start "));
}

#[test]
fn a_start_after_due_is_a_warning_with_both_dates() {
    let (_, text) = single(with_dates(
        issue("1"),
        Some("2026-01-10"),
        Some("2026-01-05"),
    ));
    assert_eq!(
        text.warning.as_deref(),
        Some("Start after due: Jan 10 is after Jan 5")
    );
    assert_eq!(text.text, "Start after due: Jan 10 is after Jan 5");
    assert!(text.name.contains("start after due: Jan 10 is after Jan 5"));
}

#[test]
fn a_calculated_row_names_the_label_and_says_it_can_be_incomplete() {
    let issues = vec![
        issue("1"),
        with_dates(issue("2"), Some("2026-01-05"), Some("2026-02-10")),
    ];
    let showed = build_displays(&issues, &family(&[None, Some(0)]));
    let text = row_text(&issues[0], &showed[0], today());
    assert!(text.calculated);
    assert_eq!(text.text, "Calculated from children: Jan 5 to Feb 10");
    assert_eq!(text.calculated_tip.as_deref(), Some(CALCULATED_TIP));
    assert!(text.name.contains("calculated from children"));
    assert!(text.name.contains(CALCULATED_TIP));
    assert!(text.name.contains("Jan 5 to Feb 10"));
}

#[test]
fn a_one_known_date_is_shown_as_the_same_day() {
    let issues = vec![issue("1"), with_dates(issue("2"), None, Some("2026-01-05"))];
    let showed = build_displays(&issues, &family(&[None, Some(0)]));
    let text = row_text(&issues[0], &showed[0], today());
    assert_eq!(text.text, "Calculated from children: Jan 5 to Jan 5");
}

#[test]
fn overdue_is_in_the_name_and_a_done_or_unknown_issue_is_not_late() {
    let fixed = today();
    let cases = [
        ("2026-01-01", Some("new"), false, true),
        ("2026-01-01", Some("done"), true, false),
        ("2026-01-01", None, false, false),
        // The due day is today: not before it.
        ("2026-06-15", Some("indeterminate"), false, false),
    ];
    for (due, category, done, late) in cases {
        let mut issue = with_dates(issue("1"), None, Some(due));
        issue.status_category = category.map(str::to_owned);
        issue.done = done;
        let showed = build_displays(&[issue.clone()], &[Vec::new()]);
        let text = row_text(&issue, &showed[0], fixed);
        assert_eq!(text.overdue, late, "{due} {category:?} {done}");
        assert_eq!(text.name.contains(", overdue"), late);
    }
}

#[test]
fn the_outside_marker_is_in_the_name() {
    let issues = vec![
        with_dates(issue("1"), Some("2026-06-01"), Some("2026-06-30")),
        with_dates(issue("2"), Some("2026-07-01"), Some("2026-07-02")),
    ];
    let showed = build_displays(&issues, &family(&[None, Some(0)]));
    let text = row_text(&issues[0], &showed[0], today());
    assert!(text.outside);
    assert!(text.name.contains("a child is outside its dates"));
}

#[test]
fn the_notice_names_the_number_of_days() {
    assert_eq!(
        closed_notice(90),
        "Closed issues older than 90 days are not included"
    );
    assert_eq!(
        closed_notice(1),
        "Closed issues older than 1 day are not included"
    );
    assert_eq!(
        closed_notice(0),
        "Closed issues older than 0 days are not included"
    );
}

#[test]
fn the_level_in_the_name_comes_from_the_data() {
    let mut deep = issue("1");
    deep.level = 4;
    let showed = build_displays(&[deep.clone()], &[Vec::new()]);
    let text = row_text(&deep, &showed[0], today());
    assert_eq!(text.level, 4);
    assert!(text.name.contains(", level 4,"));
}

#[test]
fn the_row_text_is_built_without_any_drawing() {
    // The same issue and dates always give the same text, whatever else is in the display.
    let case = with_dates(issue("7"), Some("2025-12-30"), Some("2026-01-02"));
    let showed = build_displays(std::slice::from_ref(&case), &[Vec::new()]);
    let first = row_text(&case, &showed[0], today());
    let second = row_text(&case, &showed[0], today());
    assert_eq!(first, second);
    assert!(first.start_text.contains("2025"), "{}", first.start_text);
}
