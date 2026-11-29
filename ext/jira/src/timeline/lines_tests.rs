//! Blocker lines and markers: directions, what is not drawn, reasons, date conflicts and the cap.

use crate::blockers::{DateConflictState, UNSAVED_ISSUE};
use crate::timeline::lines::{MAX_LINES, MAX_MARKERS, MarkerReason};
use crate::timeline::test_data::{dated, day, frame_query, input, issue, link, other};
use crate::timeline::{FrameQuery, Timeline};

fn with_others(
    issues: Vec<crate::timeline::TimelineIssue>,
    children: Vec<Vec<usize>>,
    links: Vec<crate::blockers::LinkInput>,
    others: Vec<crate::blockers::IssueInput>,
) -> Timeline {
    let today = crate::timeline::test_data::today();
    let mut built = input(issues, children);
    built.links = links;
    built.others = others;
    Timeline::build(built, today)
}

fn with_links(
    issues: Vec<crate::timeline::TimelineIssue>,
    children: Vec<Vec<usize>>,
    links: Vec<crate::blockers::LinkInput>,
) -> Timeline {
    with_others(issues, children, links, Vec::new())
}

fn all(timeline: &Timeline) -> FrameQuery {
    let mut query = frame_query(timeline);
    query.show_all_blockers = true;
    query
}

fn two_dated() -> Vec<crate::timeline::TimelineIssue> {
    vec![
        dated("1", Some("2026-03-01"), Some("2026-03-10")),
        dated("2", Some("2026-03-20"), Some("2026-03-25")),
    ]
}

#[test]
fn a_line_goes_from_the_blockers_last_day_to_the_blocked_start() {
    let timeline = with_links(two_dated(), vec![Vec::new(); 2], vec![link("L1", "1", "2")]);
    let frame = timeline.frame(&all(&timeline));
    assert_eq!(frame.lines.len(), 1);
    let line = &frame.lines[0];
    assert_eq!(line.from_row, 0);
    assert_eq!(line.to_row, 1);
    assert_eq!(line.from_key, "APP-1");
    assert_eq!(line.to_key, "APP-2");
    // The end of 10 March is the first point of 11 March.
    let first = f64::from(timeline.range().first.days());
    assert!((line.from_x - (f64::from(day("2026-03-11").days()) - first) * 8.0).abs() < 1e-9);
    assert!((line.to_x - (f64::from(day("2026-03-20").days()) - first) * 8.0).abs() < 1e-9);
}

#[test]
fn a_link_is_drawn_once_whichever_end_is_selected() {
    for selected in ["1", "2"] {
        let timeline = with_links(two_dated(), vec![Vec::new(); 2], vec![link("L1", "1", "2")]);
        let mut query = frame_query(&timeline);
        query.selected = Some(selected.to_owned());
        let frame = timeline.frame(&query);
        assert_eq!(frame.lines.len(), 1, "{selected}");
        assert_eq!(frame.lines[0].from_row, 0, "{selected}");
    }
}

#[test]
fn only_the_selected_issues_links_show_by_default() {
    let issues = vec![
        dated("1", Some("2026-03-01"), Some("2026-03-02")),
        dated("2", Some("2026-03-03"), Some("2026-03-04")),
        dated("3", Some("2026-03-05"), Some("2026-03-06")),
    ];
    let timeline = with_links(
        issues,
        vec![Vec::new(); 3],
        vec![link("L1", "1", "3"), link("L2", "2", "3")],
    );
    let mut query = frame_query(&timeline);
    query.selected = Some("1".to_owned());
    assert_eq!(timeline.frame(&query).lines.len(), 1);
    query.selected = Some("3".to_owned());
    assert_eq!(timeline.frame(&query).lines.len(), 2);
    query.selected = None;
    assert!(timeline.frame(&query).lines.is_empty());
    assert!(timeline.frame(&query).markers.is_empty());
}

#[test]
fn every_visible_rows_links_show_when_asked() {
    let issues = vec![
        dated("1", Some("2026-03-01"), Some("2026-03-02")),
        dated("2", Some("2026-03-03"), Some("2026-03-04")),
        dated("3", Some("2026-03-05"), Some("2026-03-06")),
    ];
    let timeline = with_links(
        issues,
        vec![Vec::new(); 3],
        vec![link("L1", "1", "3"), link("L2", "2", "3")],
    );
    assert_eq!(timeline.frame(&all(&timeline)).lines.len(), 2);
}

#[test]
fn a_link_to_a_closed_row_is_a_marker_with_the_reason() {
    let mut issues = two_dated();
    issues[1].open = false;
    let timeline = with_links(issues, vec![Vec::new(); 2], vec![link("L1", "1", "2")]);
    let frame = timeline.frame(&all(&timeline));
    assert!(frame.lines.is_empty());
    assert_eq!(frame.markers.len(), 1);
    let marker = &frame.markers[0];
    assert_eq!(marker.row, 0);
    assert_eq!(marker.key, "APP-2");
    assert_eq!(marker.reason, MarkerReason::NotInRows);
    assert_eq!(marker.text, "APP-2 is not in these rows");
    assert!(marker.x.is_some());
}

#[test]
fn a_link_to_another_project_is_a_marker() {
    // Another project's issue is not a row of this timeline. If it were a row, rule 3 would draw
    // a line between the two rows instead.
    let mut issues = two_dated();
    issues[1].key = "OPS-2".to_owned();
    issues[1].open = false;
    let timeline = with_links(issues, vec![Vec::new(); 2], vec![link("L1", "1", "2")]);
    let frame = timeline.frame(&all(&timeline));
    assert!(frame.lines.is_empty());
    assert_eq!(frame.markers[0].reason, MarkerReason::AnotherProject);
    assert_eq!(frame.markers[0].text, "OPS-2 is in another project");
}

#[test]
fn a_link_to_an_issue_without_dates_is_a_marker() {
    let issues = vec![
        dated("1", Some("2026-03-01"), Some("2026-03-02")),
        issue("2"),
    ];
    let timeline = with_links(issues, vec![Vec::new(); 2], vec![link("L1", "1", "2")]);
    let frame = timeline.frame(&all(&timeline));
    assert!(frame.lines.is_empty());
    assert_eq!(frame.markers.len(), 1);
    assert_eq!(frame.markers[0].reason, MarkerReason::NoDates);
    assert_eq!(frame.markers[0].key, "APP-2");
    assert!(
        frame.markers[0].text.contains("APP-2"),
        "{:?}",
        frame.markers[0]
    );
    // The marker sits on the row that can be drawn, at its own date.
    assert_eq!(frame.markers[0].row, 0);
    assert!(frame.markers[0].x.is_some());
}

#[test]
fn a_link_to_an_issue_outside_the_range_is_a_marker() {
    let issues = vec![
        dated("1", Some("2026-03-01"), Some("2026-03-02")),
        dated("2", Some("2999-01-01"), Some("2999-01-02")),
    ];
    let timeline = with_links(issues, vec![Vec::new(); 2], vec![link("L1", "1", "2")]);
    let frame = timeline.frame(&all(&timeline));
    assert!(frame.lines.is_empty());
    assert_eq!(frame.markers[0].reason, MarkerReason::OutsideRange);
    assert_eq!(frame.markers[0].key, "APP-2");
    assert!(frame.markers[0].x.is_some());
}

#[test]
fn an_issue_that_is_not_saved_is_a_marker_without_a_key() {
    let timeline = with_links(
        two_dated(),
        vec![Vec::new(); 2],
        vec![link("L1", "1", "999")],
    );
    let frame = timeline.frame(&all(&timeline));
    assert!(frame.lines.is_empty());
    assert_eq!(frame.markers[0].key, "");
    assert_eq!(frame.markers[0].reason, MarkerReason::NotInRows);
    assert!(frame.markers[0].text.contains(UNSAVED_ISSUE));
}

#[test]
fn a_marker_on_a_row_with_no_dates_has_no_place() {
    let mut issues = vec![
        issue("1"),
        dated("2", Some("2026-03-01"), Some("2026-03-02")),
    ];
    issues[1].open = false;
    let timeline = with_links(issues, vec![Vec::new(); 2], vec![link("L1", "1", "2")]);
    let frame = timeline.frame(&all(&timeline));
    assert_eq!(frame.markers.len(), 1);
    assert_eq!(frame.markers[0].row, 0);
    assert_eq!(frame.markers[0].x, None);
}

#[test]
fn a_date_conflict_is_the_one_from_the_blocker_rules() {
    // The blocked issue starts before the open blocker is due.
    let issues = vec![
        dated("1", Some("2026-03-01"), Some("2026-03-10")),
        dated("2", Some("2026-03-05"), Some("2026-03-20")),
    ];
    let timeline = with_links(issues, vec![Vec::new(); 2], vec![link("L1", "1", "2")]);
    let conflict = timeline.frame(&all(&timeline)).lines[0]
        .conflict
        .clone()
        .expect("a conflict");
    assert_eq!(conflict.state, DateConflictState::Conflict);
    let text = conflict.text.expect("the explanation");
    assert!(text.contains("APP-2"), "{text}");
    assert!(text.contains("APP-1"), "{text}");
    assert!(text.contains("2026-03-10"), "{text}");
}

#[test]
fn starting_on_the_blockers_due_day_is_not_a_conflict() {
    let issues = vec![
        dated("1", Some("2026-03-01"), Some("2026-03-10")),
        dated("2", Some("2026-03-10"), Some("2026-03-20")),
    ];
    let timeline = with_links(issues, vec![Vec::new(); 2], vec![link("L1", "1", "2")]);
    let conflict = timeline.frame(&all(&timeline)).lines[0]
        .conflict
        .clone()
        .expect("a conflict report");
    assert_eq!(conflict.state, DateConflictState::NoConflict);
    assert!(conflict.text.is_none());
}

#[test]
fn a_done_or_unknown_blocker_has_no_conflict() {
    for (category, done, state) in [
        (Some("done"), true, DateConflictState::NoConflict),
        (None, false, DateConflictState::Unknown),
    ] {
        let mut issues = vec![
            dated("1", Some("2026-03-01"), Some("2026-03-10")),
            dated("2", Some("2026-03-05"), Some("2026-03-20")),
        ];
        issues[0].status_category = category.map(str::to_owned);
        issues[0].done = done;
        let timeline = with_links(issues, vec![Vec::new(); 2], vec![link("L1", "1", "2")]);
        let conflict = timeline.frame(&all(&timeline)).lines[0]
            .conflict
            .clone()
            .expect("a conflict report");
        assert_eq!(conflict.state, state, "{category:?}");
        assert!(conflict.text.is_none());
    }
}

#[test]
fn other_link_types_and_links_to_itself_draw_nothing() {
    let mut relate = link("L1", "1", "2");
    relate.type_name = "relates to".to_owned();
    let timeline = with_links(two_dated(), vec![Vec::new(); 2], vec![relate]);
    let frame = timeline.frame(&all(&timeline));
    assert!(frame.lines.is_empty());
    assert!(frame.markers.is_empty());
    let timeline = with_links(two_dated(), vec![Vec::new(); 2], vec![link("L2", "1", "1")]);
    let frame = timeline.frame(&all(&timeline));
    assert!(frame.lines.is_empty());
    assert!(frame.markers.is_empty());
}

#[test]
fn a_repeated_link_id_is_drawn_once() {
    let timeline = with_links(
        two_dated(),
        vec![Vec::new(); 2],
        vec![link("L1", "1", "2"), link("L1", "1", "2")],
    );
    assert_eq!(timeline.frame(&all(&timeline)).lines.len(), 1);
}

#[test]
fn the_cap_draws_a_few_hundred_lines_and_counts_the_rest() {
    let mut issues = vec![dated("0", Some("2026-01-01"), Some("2026-01-02"))];
    let mut links = Vec::new();
    for at in 1..=500 {
        issues.push(dated(
            &at.to_string(),
            Some("2026-02-01"),
            Some("2026-02-02"),
        ));
        links.push(link(&format!("L{at}"), "0", &at.to_string()));
    }
    let timeline = with_links(issues, vec![Vec::new(); 501], links);
    let frame = timeline.frame(&all(&timeline));
    assert_eq!(frame.lines.len(), MAX_LINES);
    assert_eq!(frame.left_out, 300);
    assert!(frame.left_out > 0);
}

#[test]
fn two_visible_rows_without_dates_get_a_marker_without_a_place() {
    let issues = vec![issue("1"), issue("2")];
    let timeline = with_links(issues, vec![Vec::new(); 2], vec![link("L1", "1", "2")]);
    let frame = timeline.frame(&all(&timeline));
    assert!(frame.lines.is_empty());
    assert_eq!(frame.markers.len(), 1);
    assert_eq!(frame.markers[0].row, 1);
    assert_eq!(frame.markers[0].key, "APP-1");
    assert_eq!(frame.markers[0].reason, MarkerReason::NoDates);
    assert_eq!(frame.markers[0].x, None);
}

#[test]
fn without_a_selection_an_unsaved_end_shows_nothing() {
    let timeline = with_links(
        two_dated(),
        vec![Vec::new(); 2],
        vec![link("L1", "1", "999")],
    );
    let mut query = frame_query(&timeline);
    query.selected = None;
    query.show_all_blockers = false;
    let frame = timeline.frame(&query);
    assert!(frame.lines.is_empty());
    assert!(frame.markers.is_empty());
}

#[test]
fn a_line_to_a_filtered_row_scrolled_out_is_still_a_line() {
    let issues: Vec<_> = (0..20)
        .map(|at| dated(&at.to_string(), Some("2026-03-01"), Some("2026-03-02")))
        .collect();
    let timeline = with_links(issues, vec![Vec::new(); 20], vec![link("L1", "0", "15")]);
    let mut query = all(&timeline);
    query.row_count = 3;
    let frame = timeline.frame(&query);
    assert_eq!(frame.lines.len(), 1);
    assert_eq!(frame.lines[0].to_row, 15);
    assert!(frame.markers.is_empty());
}

#[test]
fn a_blocker_end_outside_the_range_is_a_marker_not_a_made_up_line() {
    let issues = vec![
        dated("1", Some("2026-03-01"), Some("2400-01-01")),
        dated("2", Some("2026-04-01"), Some("2026-04-05")),
    ];
    let timeline = with_links(issues, vec![Vec::new(); 2], vec![link("L1", "1", "2")]);
    let frame = timeline.frame(&all(&timeline));
    assert!(frame.lines.is_empty());
    assert_eq!(frame.markers.len(), 1);
    assert_eq!(frame.markers[0].reason, MarkerReason::OutsideRange);
    assert_eq!(frame.markers[0].key, "APP-1");
}

#[test]
fn a_blocked_start_outside_the_range_is_a_marker_not_a_made_up_line() {
    let issues = vec![
        dated("1", Some("2026-03-01"), Some("2026-03-10")),
        dated("2", Some("0001-01-01"), Some("2026-04-05")),
    ];
    let timeline = with_links(issues, vec![Vec::new(); 2], vec![link("L1", "1", "2")]);
    let frame = timeline.frame(&all(&timeline));
    assert!(frame.lines.is_empty());
    assert_eq!(frame.markers.len(), 1);
    assert_eq!(frame.markers[0].reason, MarkerReason::OutsideRange);
    assert_eq!(frame.markers[0].key, "APP-2");
    assert!(frame.markers[0].x.is_some());
}

#[test]
fn a_marker_on_a_row_with_no_drawn_date_has_no_place() {
    let mut issues = vec![
        dated("1", Some("2999-01-01"), Some("2999-01-02")),
        dated("2", Some("2026-03-01"), Some("2026-03-02")),
    ];
    issues[1].open = false;
    let timeline = with_links(issues, vec![Vec::new(); 2], vec![link("L1", "1", "2")]);
    let frame = timeline.frame(&all(&timeline));
    assert_eq!(frame.markers.len(), 1);
    assert_eq!(frame.markers[0].key, "APP-2");
    assert_eq!(frame.markers[0].x, None);
}

#[test]
fn an_other_issue_supplies_its_key_and_another_project_reason() {
    let timeline = with_others(
        two_dated(),
        vec![Vec::new(); 2],
        vec![link("L1", "1", "999")],
        vec![other(
            "999",
            Some("OPS-999"),
            Some("2026-03-05"),
            Some("2026-03-06"),
        )],
    );
    let frame = timeline.frame(&all(&timeline));
    assert!(frame.lines.is_empty());
    assert_eq!(frame.markers.len(), 1);
    assert_eq!(frame.markers[0].key, "OPS-999");
    assert_eq!(frame.markers[0].reason, MarkerReason::AnotherProject);
    assert!(frame.markers[0].text.contains("OPS-999"));
}

#[test]
fn an_other_issue_in_the_same_project_that_is_not_a_row_is_not_in_rows() {
    let timeline = with_others(
        two_dated(),
        vec![Vec::new(); 2],
        vec![link("L1", "1", "999")],
        vec![other(
            "999",
            Some("APP-999"),
            Some("2026-03-05"),
            Some("2026-03-06"),
        )],
    );
    let frame = timeline.frame(&all(&timeline));
    assert_eq!(frame.markers[0].key, "APP-999");
    assert_eq!(frame.markers[0].reason, MarkerReason::NotInRows);
}

#[test]
fn an_other_issue_with_no_dates_or_outside_the_range_says_why() {
    let no_dates = with_others(
        two_dated(),
        vec![Vec::new(); 2],
        vec![link("L1", "1", "999")],
        vec![other("999", Some("APP-999"), None, None)],
    );
    let frame = no_dates.frame(&all(&no_dates));
    assert_eq!(frame.markers[0].reason, MarkerReason::NoDates);

    let outside = with_others(
        two_dated(),
        vec![Vec::new(); 2],
        vec![link("L1", "1", "999")],
        vec![other(
            "999",
            Some("APP-999"),
            Some("2999-01-01"),
            Some("2999-01-02"),
        )],
    );
    let frame = outside.frame(&all(&outside));
    assert_eq!(frame.markers[0].reason, MarkerReason::OutsideRange);
}

#[test]
fn an_other_issue_supplies_the_date_conflict() {
    let timeline = with_others(
        two_dated(),
        vec![Vec::new(); 2],
        vec![link("L1", "1", "999")],
        vec![other(
            "999",
            Some("APP-999"),
            Some("2026-03-05"),
            Some("2026-03-20"),
        )],
    );
    let frame = timeline.frame(&all(&timeline));
    let conflict = frame.markers[0]
        .conflict
        .clone()
        .expect("a conflict report");
    assert_eq!(conflict.state, DateConflictState::Conflict);
    let text = conflict.text.expect("the explanation");
    assert!(text.contains("APP-999"), "{text}");
}

#[test]
fn a_saved_issue_wins_over_an_other_with_the_same_id() {
    let mut issues = two_dated();
    issues[1].key = "APP-2".to_owned();
    issues[1].open = false;
    let timeline = with_others(
        issues,
        vec![Vec::new(); 2],
        vec![link("L1", "1", "2")],
        vec![other(
            "2",
            Some("OPS-2"),
            Some("2026-03-05"),
            Some("2026-03-06"),
        )],
    );
    let frame = timeline.frame(&all(&timeline));
    assert_eq!(frame.markers[0].key, "APP-2");
    assert_eq!(frame.markers[0].reason, MarkerReason::NotInRows);
}

#[test]
fn two_links_with_different_ids_between_the_same_two_issues_draw_once() {
    let timeline = with_links(
        two_dated(),
        vec![Vec::new(); 2],
        vec![link("L1", "1", "2"), link("L2", "1", "2")],
    );
    let frame = timeline.frame(&all(&timeline));
    assert_eq!(frame.lines.len(), 1);
    assert_eq!(frame.left_out, 0);
}

#[test]
fn the_marker_cap_draws_a_few_hundred_markers_and_counts_the_rest() {
    let mut issues = vec![dated("0", Some("2026-01-01"), Some("2026-01-02"))];
    let mut links = Vec::new();
    for at in 1..=500 {
        let mut closed = dated(&at.to_string(), Some("2026-02-01"), Some("2026-02-02"));
        closed.open = false;
        issues.push(closed);
        links.push(link(&format!("L{at}"), "0", &at.to_string()));
    }
    let timeline = with_links(issues, vec![Vec::new(); 501], links);
    let frame = timeline.frame(&all(&timeline));
    assert_eq!(frame.markers.len(), MAX_MARKERS);
    assert_eq!(frame.left_out, 300);
}
