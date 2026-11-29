//! The display rules: what each row shows, calculated parent ranges, descendants outside a
//! parent, loops, deep trees and overdue.

use crate::timeline::display::{build_displays, known_open, status_kind};
use crate::timeline::test_data::{dated, day, family, issue, today, with_dates};
use crate::timeline::{Display, Shape, TimelineIssue};
use crate::views::StatusKind;

fn displays(issues: &[TimelineIssue], children: Vec<Vec<usize>>) -> Vec<Display> {
    build_displays(issues, &children)
}

fn four(dates: [(&str, Option<&str>, Option<&str>); 4]) -> Vec<Display> {
    // A root, two children and a grandchild.
    let issues: Vec<TimelineIssue> = dates
        .iter()
        .map(|(id, start, due)| dated(id, *start, *due))
        .collect();
    displays(&issues, family(&[None, Some(0), Some(0), Some(1)]))
}

#[test]
fn a_start_and_a_due_make_a_bar() {
    let showed = four([
        ("1", Some("2026-01-05"), Some("2026-01-10")),
        ("2", None, None),
        ("3", None, None),
        ("4", None, None),
    ]);
    assert_eq!(showed[0].shape, Shape::Bar);
    assert_eq!(
        showed[0].own_span(),
        Some((day("2026-01-05"), day("2026-01-10")))
    );
    assert_eq!(showed[0].calculated, None);
}

#[test]
fn a_due_only_row_is_a_diamond_on_that_day() {
    let showed = four([
        ("1", None, Some("2026-01-10")),
        ("2", None, None),
        ("3", None, None),
        ("4", None, None),
    ]);
    assert_eq!(showed[0].shape, Shape::DueOnly);
    assert_eq!(
        showed[0].span(),
        Some((day("2026-01-10"), day("2026-01-10")))
    );
}

#[test]
fn a_start_only_row_is_a_marker_on_that_day() {
    let showed = four([
        ("1", Some("2026-01-10"), None),
        ("2", None, None),
        ("3", None, None),
        ("4", None, None),
    ]);
    assert_eq!(showed[0].shape, Shape::StartOnly);
    assert_eq!(
        showed[0].span(),
        Some((day("2026-01-10"), day("2026-01-10")))
    );
}

#[test]
fn neither_date_says_no_dates() {
    let showed = four([
        ("1", None, None),
        ("2", None, None),
        ("3", None, None),
        ("4", None, None),
    ]);
    assert_eq!(showed[0].shape, Shape::NoDates);
    assert!(!showed[0].has_own());
    assert_eq!(showed[0].span(), None);
}

#[test]
fn a_one_day_bar_covers_its_whole_day() {
    let showed = four([
        ("1", Some("2026-01-10"), Some("2026-01-10")),
        ("2", None, None),
        ("3", None, None),
        ("4", None, None),
    ]);
    assert_eq!(showed[0].shape, Shape::Bar);
    assert_eq!(
        showed[0].span(),
        Some((day("2026-01-10"), day("2026-01-10")))
    );
}

#[test]
fn a_start_after_its_due_shows_a_warning_and_no_span() {
    let showed = four([
        ("1", Some("2026-01-10"), Some("2026-01-05")),
        ("2", None, None),
        ("3", None, None),
        ("4", None, None),
    ]);
    assert_eq!(showed[0].shape, Shape::Invalid);
    assert_eq!(
        showed[0].invalid(),
        Some((day("2026-01-10"), day("2026-01-05")))
    );
    assert_eq!(showed[0].own_span(), None);
    assert_eq!(showed[0].span(), None);
    // An invalid pair is still its own dates: no calculated range replaces it.
    assert_eq!(showed[0].calculated, None);
}

#[test]
fn a_parent_with_no_dates_gets_the_range_of_all_its_saved_descendants() {
    let mut issues = vec![
        issue("1"),
        dated("2", Some("2026-01-10"), Some("2026-01-20")),
        dated("3", Some("2026-01-05"), Some("2026-02-02")),
        // Closed and filtered-out issues still count.
        dated("4", Some("2026-03-01"), Some("2026-03-02")),
    ];
    issues[3].open = false;
    issues[3].dimmed = true;
    let showed = displays(&issues, family(&[None, Some(0), Some(0), Some(1)]));
    assert_eq!(
        showed[0].calculated,
        Some((day("2026-01-05"), day("2026-03-02")))
    );
    assert_eq!(showed[0].shape, Shape::Calculated);
}

#[test]
fn a_calculated_range_ignores_an_invalid_descendants_own_dates_but_not_its_children() {
    let issues = vec![
        issue("1"),
        // Start after due: its own dates are ignored.
        dated("2", Some("2026-09-01"), Some("2026-08-01")),
        dated("3", Some("2026-01-05"), Some("2026-02-02")),
        dated("4", Some("2026-05-01"), Some("2026-05-02")),
    ];
    let showed = displays(&issues, family(&[None, Some(0), Some(0), Some(1)]));
    // All saved descendants count, including the invalid issue's own child.
    assert_eq!(
        showed[0].calculated,
        Some((day("2026-01-05"), day("2026-05-02")))
    );
    // The invalid issue itself shows its warning, not a calculated range.
    assert_eq!(showed[1].calculated, None);
}

#[test]
fn a_child_with_its_own_dates_does_not_hide_its_children_from_the_parent_range() {
    let issues = vec![
        issue("1"),
        dated("2", Some("2026-06-05"), Some("2026-06-06")),
        dated("3", Some("2026-06-01"), Some("2026-06-10")),
    ];
    let showed = displays(&issues, family(&[None, Some(0), Some(1)]));
    assert_eq!(
        showed[0].calculated,
        Some((day("2026-06-01"), day("2026-06-10")))
    );
}

#[test]
fn a_parent_with_its_own_dates_never_shows_a_calculated_range() {
    let issues = vec![
        dated("1", Some("2026-06-01"), Some("2026-06-30")),
        dated("2", Some("2026-07-01"), Some("2026-07-02")),
        issue("3"),
    ];
    let showed = displays(&issues, family(&[None, Some(0), Some(0)]));
    assert_eq!(showed[0].calculated, None);
    assert_eq!(showed[0].shape, Shape::Bar);
    assert!(showed[0].outside);
}

#[test]
fn a_descendant_outside_the_parent_dates_sets_the_marker_and_changes_no_date() {
    let issues = vec![
        dated("1", Some("2026-06-01"), Some("2026-06-30")),
        dated("2", Some("2026-07-01"), Some("2026-07-02")),
    ];
    let showed = displays(&issues, family(&[None, Some(0)]));
    assert!(showed[0].outside);
    assert_eq!(
        showed[0].span(),
        Some((day("2026-06-01"), day("2026-06-30")))
    );
    assert_eq!(
        showed[1].span(),
        Some((day("2026-07-01"), day("2026-07-02")))
    );
    assert!(!showed[1].outside);
}

#[test]
fn one_known_date_from_a_descendant_is_enough() {
    let issues = vec![issue("1"), dated("2", Some("2026-01-10"), None)];
    let showed = displays(&issues, family(&[None, Some(0)]));
    assert_eq!(
        showed[0].calculated,
        Some((day("2026-01-10"), day("2026-01-10")))
    );
}

#[test]
fn nothing_dated_below_stays_no_dates() {
    let issues = vec![issue("1"), issue("2")];
    let showed = displays(&issues, family(&[None, Some(0)]));
    assert_eq!(showed[0].calculated, None);
    assert_eq!(showed[0].shape, Shape::NoDates);
}

#[test]
fn an_index_that_is_not_an_issue_or_points_to_itself_is_ignored() {
    let mut issues = vec![dated("1", Some("2026-01-01"), Some("2026-01-02"))];
    issues.push(issue("2"));
    let children = vec![vec![0, 1, 99], vec![1, 5], vec![1]];
    let showed = displays(&issues, children);
    assert_eq!(showed.len(), 2);
    // Issue 1 points to itself and to 99: neither blows up or hides issue 2.
    assert_eq!(showed[1].shape, Shape::NoDates);
}

#[test]
fn a_loop_of_parents_stops_and_keeps_every_date() {
    let issues = vec![
        dated("1", Some("2026-01-01"), Some("2026-01-02")),
        dated("2", Some("2026-01-03"), Some("2026-01-04")),
        dated("3", Some("2026-01-05"), Some("2026-01-06")),
    ];
    // 1 -> 2 -> 3 -> 1, and issue 2's child 3.
    let children = vec![vec![1], vec![2], vec![0]];
    let showed = displays(&issues, children);
    assert_eq!(showed.len(), 3);
    for display in &showed {
        assert!(display.has_own());
    }
}

#[test]
fn a_deep_tree_does_not_overflow_the_stack() {
    const DEPTH: usize = 10_000;
    let mut issues = vec![issue("0")];
    for at in 1..DEPTH {
        issues.push(issue(&at.to_string()));
    }
    // A chain, with a date only at the bottom.
    issues[DEPTH - 1].start = Some(day("2026-02-01"));
    issues[DEPTH - 1].due = Some(day("2026-02-03"));
    let mut children = vec![Vec::new(); DEPTH];
    for (at, kids) in children.iter_mut().enumerate().take(DEPTH - 1) {
        kids.push(at + 1);
    }
    let showed = displays(&issues, children);
    assert_eq!(
        showed[0].calculated,
        Some((day("2026-02-01"), day("2026-02-03")))
    );
    assert_eq!(showed[DEPTH - 2].calculated, showed[0].calculated);
}

#[test]
fn overdue_needs_a_due_before_today_and_a_status_known_to_be_open() {
    let fixed = today();
    let open = with_dates(issue("1"), Some("2026-01-01"), Some("2026-01-02"));
    let done = {
        let mut issue = with_dates(issue("2"), Some("2026-01-01"), Some("2026-01-02"));
        issue.status_category = Some("done".to_owned());
        issue.done = true;
        issue
    };
    let unknown = {
        let mut issue = with_dates(issue("3"), Some("2026-01-01"), Some("2026-01-02"));
        issue.status_category = None;
        issue
    };
    let today_due = with_dates(issue("4"), None, Some("2026-06-15"));
    let later = with_dates(issue("5"), None, Some("2026-06-16"));
    let (open_known, done_known, unknown_known) =
        (known_open(&open), known_open(&done), known_open(&unknown));
    let showed = displays(
        &[open, done, unknown, today_due, later],
        vec![Vec::new(); 5],
    );
    assert!(showed[0].overdue(fixed, open_known));
    assert!(!showed[1].overdue(fixed, done_known));
    // An unknown status is not known to be open, so it is never late.
    assert!(!showed[2].overdue(fixed, unknown_known));
    assert!(!showed[3].overdue(fixed, true));
    assert!(!showed[4].overdue(fixed, true));
}

#[test]
fn the_bar_color_follows_the_status_category() {
    assert_eq!(status_kind(Some("new")), StatusKind::Todo);
    assert_eq!(status_kind(Some("indeterminate")), StatusKind::Progress);
    assert_eq!(status_kind(Some("done")), StatusKind::Done);
    assert_eq!(status_kind(None), StatusKind::Unknown);
    assert_eq!(status_kind(Some("To do")), StatusKind::Unknown);
}
