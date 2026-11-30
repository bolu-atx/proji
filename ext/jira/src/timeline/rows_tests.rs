//! The row filters: every open row, and only the issues with no dates of their own plus their
//! parents.

use crate::timeline::rows::{RowFilter, build};
use crate::timeline::test_data::{dated, issue, with_dates};
use crate::timeline::{RowRef, TimelineIssue};

fn indexes(rows: &[RowRef]) -> Vec<usize> {
    rows.iter().map(|row| row.index).collect()
}

#[test]
fn the_all_filter_shows_the_open_rows_in_order() {
    let mut issues = vec![issue("0"), issue("1"), issue("2")];
    issues[2].open = false;
    let rows = build(&issues, RowFilter::All);
    assert_eq!(indexes(&rows), [0, 1]);
    assert!(rows.iter().all(|row| !row.dimmed));
}

#[test]
fn the_no_dates_filter_keeps_the_matches_and_their_parents() {
    let mut issues = vec![
        dated("0", Some("2026-01-01"), Some("2026-01-02")),
        issue("1"),
        dated("2", Some("2026-02-01"), Some("2026-02-02")),
    ];
    issues[1].parent = Some(0);
    let rows = build(&issues, RowFilter::WithoutDates);
    // The root is kept only as a parent, and is dimmed. The dated sibling is not kept.
    assert_eq!(indexes(&rows), [0, 1]);
    assert!(rows[0].dimmed);
    assert!(!rows[1].dimmed);
}

#[test]
fn a_parent_that_matches_the_filter_is_not_dimmed() {
    let issues = vec![issue("0"), issue("1")];
    let rows = build(&issues, RowFilter::WithoutDates);
    assert_eq!(indexes(&rows), [0, 1]);
    assert!(rows.iter().all(|row| !row.dimmed));
}

#[test]
fn a_calculated_range_does_not_count_as_the_issues_own_dates() {
    let issues = vec![
        issue("0"),
        dated("1", Some("2026-01-01"), Some("2026-01-02")),
    ];
    // Issue 0 has no dates of its own, only a calculated range from issue 1, so it still matches
    // and is not dimmed. Issue 1 has its own dates and is not a parent of anything.
    let rows = build(&issues, RowFilter::WithoutDates);
    assert_eq!(indexes(&rows), [0]);
    assert!(!rows[0].dimmed);
}

#[test]
fn a_closed_row_is_never_shown_not_even_as_a_parent() {
    let mut issues = vec![issue("0"), issue("1")];
    issues[0].open = false;
    let rows = build(&issues, RowFilter::WithoutDates);
    // Issue 1 is kept, but its closed parent 0 is not drawn.
    assert_eq!(indexes(&rows), [1]);
}

#[test]
fn a_loop_of_parents_stops() {
    let mut issues = vec![
        with_dates(issue("0"), Some("2026-01-01"), Some("2026-01-02")),
        with_dates(issue("1"), Some("2026-01-03"), Some("2026-01-04")),
        issue("2"),
    ];
    issues[0].parent = Some(1);
    issues[1].parent = Some(0);
    issues[2].parent = Some(0);
    let rows = build(&issues, RowFilter::WithoutDates);
    assert_eq!(indexes(&rows), [0, 1, 2]);
    assert!(rows[0].dimmed);
    assert!(rows[1].dimmed);
    assert!(!rows[2].dimmed);
}

#[test]
fn a_deep_tree_keeps_every_parent_without_recursion() {
    const DEPTH: usize = 10_000;
    let mut issues: Vec<TimelineIssue> = (0..DEPTH).map(|at| issue(&at.to_string())).collect();
    for issue in issues.iter_mut().take(DEPTH - 1) {
        issue.start = Some(crate::timeline::test_data::day("2026-01-01"));
        issue.due = Some(crate::timeline::test_data::day("2026-01-02"));
    }
    for (at, issue) in issues.iter_mut().enumerate().skip(1) {
        issue.parent = Some(at - 1);
    }
    let rows = build(&issues, RowFilter::WithoutDates);
    assert_eq!(rows.len(), DEPTH);
    assert_eq!(rows[0].index, 0);
    assert_eq!(rows[DEPTH - 1].index, DEPTH - 1);
    assert!(rows[0].dimmed);
    assert!(!rows[DEPTH - 1].dimmed);
}

#[test]
fn a_missing_parent_index_ends_the_walk() {
    let mut broken = vec![issue("0")];
    broken[0].parent = Some(99);
    let mut issues = broken;
    issues.extend(vec![issue("1"), issue("2")]);
    let rows = build(&issues, RowFilter::WithoutDates);
    assert_eq!(indexes(&rows), [0, 1, 2]);
}

#[test]
fn the_tree_order_of_the_input_is_kept() {
    let mut issues = vec![dated("0", Some("2026-01-01"), None), issue("1"), issue("2")];
    issues[1].parent = Some(0);
    issues[2].parent = Some(0);
    let rows = build(&issues, RowFilter::WithoutDates);
    assert_eq!(indexes(&rows), [0, 1, 2]);
    assert!(rows[0].dimmed);
}
