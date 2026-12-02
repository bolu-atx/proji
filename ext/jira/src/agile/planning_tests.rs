//! The Planning view: the groups, the rows, the filters, the points, the epic
//! sidebar and a 2,000-issue backlog.

use super::*;

use crate::agile::days::Dates;
use crate::agile::points::PointsUnit;
use crate::agile::test_data::{board, column, issue, sprint, times};
use crate::agile::{AgileIssue, BoardSettings};
use crate::boards::issues::Estimate;
use crate::boards::{Estimation, EstimationType, Sprint, SprintState};

fn plan_input(
    settings: BoardSettings,
    sprints: Vec<Sprint>,
    members: Vec<Vec<&str>>,
    backlog: &[&str],
    issues: Vec<AgileIssue>,
) -> PlanningInput {
    let members: Vec<Vec<String>> = members
        .into_iter()
        .map(|ids| ids.into_iter().map(str::to_owned).collect())
        .collect();
    let backlog: Vec<String> = backlog.iter().map(|id| (*id).to_owned()).collect();
    PlanningInput {
        board: settings,
        sprints,
        synced_members: members.clone(),
        synced_backlog: backlog.clone(),
        members,
        backlog,
        issues,
        below: Vec::new(),
        older_missing: Vec::new(),
        matching: None,
        collapsed: Vec::new(),
        hide: Hide::default(),
        times: times(),
    }
}

fn settings() -> BoardSettings {
    board(vec![column("To do", &["1"]), column("Done", &["4"])])
}

fn active(id: u64) -> Sprint {
    sprint(
        id,
        &format!("Sprint {id}"),
        SprintState::Active,
        Some("2026-11-19T09:00:00Z"),
        Some("2026-12-02T17:00:00Z"),
    )
}

fn future(id: u64) -> Sprint {
    sprint(
        id,
        &format!("Sprint {id}"),
        SprintState::Future,
        Some("2026-12-03T09:00:00Z"),
        Some("2026-12-16T17:00:00Z"),
    )
}

fn closed(id: u64) -> Sprint {
    sprint(id, &format!("Sprint {id}"), SprintState::Closed, None, None)
}

#[test]
fn groups_are_active_sprints_then_future_ones_then_the_backlog() {
    let input = plan_input(
        settings(),
        vec![future(15), active(16), closed(13), active(14)],
        vec![vec!["2"], vec!["3"], Vec::new(), vec!["1"]],
        &["4"],
        vec![issue("1"), issue("2"), issue("3"), issue("4")],
    );
    let planning = Planning::build(input);
    let ids: Vec<&str> = planning.groups.iter().map(|g| g.id.as_str()).collect();
    assert_eq!(ids, vec!["sprint:16", "sprint:14", "sprint:15", "backlog"]);
    let kinds: Vec<GroupKind> = planning.groups.iter().map(|g| g.kind).collect();
    assert_eq!(
        kinds,
        vec![
            GroupKind::Active,
            GroupKind::Active,
            GroupKind::Future,
            GroupKind::Backlog
        ]
    );
    assert_eq!(
        planning.groups[0].meta_text,
        "Active · Nov 19 – Dec 2 · 1 issue"
    );
    assert_eq!(
        planning.groups[2].meta_text,
        "Planned · Dec 3 – Dec 16 · 1 issue"
    );
    assert_eq!(planning.groups[3].meta_text, "1 issue");
    assert_eq!(planning.groups[3].dates_text, "");
    assert_eq!(planning.groups[0].rows[0].key, "APP-3");
    assert_eq!(planning.groups[3].rows[0].key, "APP-4");
    // The closed sprint is not a group, and its members are not rows.
    assert_eq!(planning.groups.len(), 4);
}

#[test]
fn an_issue_in_two_groups_is_a_row_in_both_with_its_group_in_the_id() {
    let input = plan_input(
        settings(),
        vec![active(14)],
        vec![vec!["1"]],
        &["1"],
        vec![issue("1")],
    );
    let planning = Planning::build(input);
    assert_eq!(planning.groups[0].rows[0].id, "sprint:14/1");
    assert_eq!(planning.groups[1].rows[0].id, "backlog/1");
    assert_eq!(planning.groups[0].rows[0].issue_id, "1");
    assert_eq!(planning.groups[1].rows[0].issue_id, "1");
}

#[test]
fn an_issue_that_is_not_saved_says_so_and_has_no_made_up_data() {
    let input = plan_input(settings(), vec![], vec![], &["404"], vec![]);
    let planning = Planning::build(input);
    let row = &planning.groups[0].rows[0];
    assert!(row.unavailable);
    assert_eq!(row.id, "backlog/404");
    assert_eq!(row.issue_id, "404");
    assert_eq!(row.key, "");
    assert_eq!(row.title, "Not available");
    assert_eq!(row.status, "");
    assert_eq!(row.epic, "");
    assert_eq!(row.points, None);
    assert_eq!(row.name, "An issue that is not available");
    // It counts as an issue of the group, but adds no points.
    assert_eq!(planning.groups[0].count_text, "1 issue");
    assert_eq!(planning.groups[0].points.text, "0 Story Points");
}

#[test]
fn a_filter_shows_matching_rows_and_both_amounts() {
    let mut first = issue("1");
    first.estimate = Estimate::Value(3.0);
    let mut second = issue("2");
    second.estimate = Estimate::Value(5.0);
    let third = issue("3");
    let mut input = plan_input(
        settings(),
        vec![],
        vec![],
        &["1", "2", "3"],
        vec![first, second, third],
    );
    input.matching = Some(vec!["1".to_owned(), "2".to_owned()]);
    let planning = Planning::build(input);
    let group = &planning.groups[0];
    assert_eq!(group.rows.len(), 2);
    assert_eq!(group.count, 2);
    assert_eq!(group.total, 3);
    assert_eq!(group.count_text, "2 of 3 issues");
    assert_eq!(group.points.value_text, "8 of 8");
    assert_eq!(
        group.points.text,
        "8 of 8 Story Points, 1 issue has no estimate"
    );
    assert_eq!(group.meta_text, "2 of 3 issues");
    // A filter with no match keeps the group and its whole amount.
    let mut input = plan_input(settings(), vec![], vec![], &["1"], vec![issue("1")]);
    input.matching = Some(vec!["nope".to_owned()]);
    let planning = Planning::build(input);
    assert_eq!(planning.groups[0].rows.len(), 0);
    assert_eq!(planning.groups[0].count_text, "0 of 1 issue");
    assert_eq!(planning.groups[0].points.value_text, "0 of 0");
}

#[test]
fn points_come_from_the_boards_unit_and_add_without_float_errors() {
    let mut first = issue("1");
    first.estimate = Estimate::Value(0.1);
    let mut second = issue("2");
    second.estimate = Estimate::Value(0.2);
    let third = issue("3");
    let mut fourth = issue("4");
    fourth.estimate = Estimate::Value(2.5);
    let input = plan_input(
        settings(),
        vec![],
        vec![],
        &["1", "2", "3", "4"],
        vec![first, second, third, fourth],
    );
    let planning = Planning::build(input);
    let group = &planning.groups[0];
    assert_eq!(group.points.value_text, "2.8");
    assert_eq!(
        group.points.text,
        "2.8 Story Points, 1 issue has no estimate"
    );
    assert_eq!(group.rows[0].points.as_deref(), Some("0.1"));
    assert_eq!(group.rows[2].points.as_deref(), Some("No estimate"));

    // An issue-count board counts issues and shows no amount per row.
    let mut configured = settings();
    configured.estimation = Estimation {
        kind: EstimationType::IssueCount,
        field_id: None,
        field_name: None,
    };
    let input = plan_input(
        configured,
        vec![],
        vec![],
        &["1", "2"],
        vec![issue("1"), issue("2")],
    );
    let planning = Planning::build(input);
    assert_eq!(planning.groups[0].points.text, "2 issues");
    assert_eq!(planning.groups[0].rows[0].points, None);

    // A board with no estimates shows no points at all.
    let mut configured = settings();
    configured.estimation = Estimation {
        kind: EstimationType::None,
        field_id: None,
        field_name: None,
    };
    let input = plan_input(configured, vec![], vec![], &["1"], vec![issue("1")]);
    let planning = Planning::build(input);
    assert_eq!(
        planning.groups[0].points.text,
        "No points: this board has no estimate field"
    );
    assert_eq!(planning.groups[0].rows[0].points, None);
}

#[test]
fn the_same_issue_on_two_boards_uses_each_boards_own_field_and_estimate() {
    let mut on_first = issue("1");
    on_first.estimate = Estimate::Value(3.0);
    let first = plan_input(settings(), vec![], vec![], &["1"], vec![on_first]);
    let first = Planning::build(first);
    assert_eq!(first.groups[0].points.text, "3 Story Points");

    let mut other = settings();
    other.estimation = Estimation {
        kind: EstimationType::Field,
        field_id: Some("customfield_2".to_owned()),
        field_name: Some("Effort".to_owned()),
    };
    let mut on_other = issue("1");
    on_other.estimate = Estimate::Value(5.5);
    let other = plan_input(other, vec![], vec![], &["1"], vec![on_other]);
    let other = Planning::build(other);
    assert_eq!(other.groups[0].points.text, "5.5 Effort");
    assert_eq!(other.groups[0].rows[0].points.as_deref(), Some("5.5"));
}

#[test]
fn the_epic_sidebar_counts_done_and_unknown_statuses_and_sorts_by_key() {
    let mut alpha = issue("9");
    alpha.type_level = Some(1);
    alpha.title = "Alpha".to_owned();
    let mut beta = issue("10");
    beta.type_level = Some(1);
    beta.title = "Beta".to_owned();
    let mut done = issue("1");
    done.parent = Some("9".to_owned());
    done.status_id = Some("4".to_owned());
    done.status_category = Some("done".to_owned());
    let mut open = issue("2");
    open.parent = Some("9".to_owned());
    let mut unknown_status = issue("3");
    unknown_status.parent = Some("10".to_owned());
    unknown_status.status_id = None;
    unknown_status.status_category = None;
    let no_epic = issue("4");
    let mut unknown_chain = issue("5");
    unknown_chain.parent = Some("404".to_owned());
    let input = plan_input(
        settings(),
        vec![],
        vec![],
        &["1", "2", "3", "4", "5"],
        vec![
            beta,
            alpha,
            done,
            open,
            unknown_status,
            no_epic,
            unknown_chain,
        ],
    );
    let planning = Planning::build(input);
    let titles: Vec<&str> = planning
        .epics
        .iter()
        .map(|item| item.title.as_str())
        .collect();
    assert_eq!(titles, vec!["Alpha", "Beta", "No epic", "Epic not known"]);
    let alpha = &planning.epics[0];
    assert_eq!(alpha.id, "epic:9");
    assert_eq!(alpha.key.as_deref(), Some("APP-9"));
    assert_eq!(alpha.done, 1);
    assert_eq!(alpha.total, 2);
    assert_eq!(alpha.progress_text, "1/2");
    assert_eq!(alpha.name, "Alpha, 1 of 2 done.");
    let beta = &planning.epics[1];
    assert_eq!(beta.done, 0);
    assert_eq!(beta.total, 1);
    assert_eq!(beta.status_unknown, 1);
    assert_eq!(beta.progress_text, "0/1, 1 status not known");
    assert_eq!(beta.name, "Beta, 0 of 1 done, 1 status is not known.");
    assert_eq!(planning.epics[2].id, "epic:none");
    assert_eq!(planning.epics[2].total, 1);
    assert_eq!(planning.epics[3].id, "epic:unknown");
    assert_eq!(planning.epics[3].total, 1);
    // The epics themselves are not members, so they add nothing.
    assert_eq!(
        planning.groups[0].rows.len(),
        5,
        "only the five members are rows"
    );
}

/// An epic with three issues: to do, in progress, and done in the status `done`.
fn epic_progress(columns: Vec<crate::boards::BoardColumn>, done: &str) -> (String, usize) {
    let mut epic = issue("9");
    epic.type_level = Some(1);
    let child = |id: &str, status: &str, category: &str| {
        let mut child = issue(id);
        child.parent = Some("9".to_owned());
        child.status_id = Some(status.to_owned());
        child.status_category = Some(category.to_owned());
        child
    };
    let issues = vec![
        epic,
        child("1", "1", "new"),
        child("2", "2", "indeterminate"),
        child("3", done, "done"),
    ];
    let planning = Planning::build(plan_input(
        board(columns),
        vec![active(1)],
        vec![vec!["1", "2", "3"]],
        &[],
        issues,
    ));
    let epic = &planning.epics[0];
    (epic.progress_text.clone(), epic.status_unknown)
}

#[test]
fn epic_progress_counts_jiras_done_category_whatever_the_columns_are() {
    let open = || vec![column("To do", &["1"]), column("Doing", &["2"])];
    let with = |more: Vec<crate::boards::BoardColumn>| [open(), more].concat();
    for (what, columns, done) in [
        ("the last column", with(vec![column("Done", &["4"])]), "4"),
        (
            "a column after Done",
            with(vec![column("Done", &["4"]), column("Released", &["5"])]),
            "4",
        ),
        (
            "a status in no column",
            with(vec![column("Done", &["4"])]),
            "77",
        ),
        ("no Done column", open(), "77"),
    ] {
        assert_eq!(
            epic_progress(columns, done),
            ("1/3".to_owned(), 0),
            "{what}"
        );
    }
}

#[test]
fn issues_below_an_epic_count_once_never_if_unavailable_and_add_no_epic() {
    let mut epic = issue("9");
    epic.type_level = Some(1);
    let mut open = issue("1");
    open.parent = Some("9".to_owned());
    // "gone" is in the backlog and is not available: it is not in the issues.
    let mut input = plan_input(settings(), vec![], vec![], &["1", "gone"], vec![epic, open]);
    let below = |epic: &str, id: &str, category: Option<&str>| Below {
        epic: epic.to_owned(),
        id: id.to_owned(),
        category: category.map(str::to_owned),
    };
    input.below = vec![
        below("9", "1", Some("done")), // the copy of the list counts, and it is open
        below("9", "gone", Some("done")),
        below("9", "2", Some("done")),
        below("9", "3", None),
        below("77", "4", Some("done")), // an epic with nothing in the lists
    ];
    // A filter hides rows. It does not change the progress.
    input.matching = Some(Vec::new());
    let planning = Planning::build(input);
    let ids: Vec<&str> = planning.epics.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(ids, ["epic:9", "epic:none"]);
    assert_eq!(planning.epics[0].progress_text, "1/3, 1 status not known");
}

#[test]
fn an_issue_in_the_last_column_that_jira_does_not_call_done_is_not_done() {
    let mut epic = issue("9");
    epic.type_level = Some(1);
    let mut review = issue("1");
    review.parent = Some("9".to_owned());
    review.status_id = Some("4".to_owned());
    review.status_category = Some("indeterminate".to_owned());
    let input = plan_input(settings(), vec![], vec![], &["1"], vec![epic, review]);
    assert_eq!(Planning::build(input).epics[0].progress_text, "0/1");
}

#[test]
fn a_group_knows_when_it_is_collapsed_by_its_stable_id() {
    let mut input = plan_input(
        settings(),
        vec![active(14)],
        vec![vec!["1"]],
        &[],
        vec![issue("1")],
    );
    input.collapsed = vec!["sprint:14".to_owned(), "nope".to_owned()];
    let planning = Planning::build(input);
    assert!(planning.groups[0].collapsed);
    assert!(planning.groups[0].name.contains("Collapsed"));
    assert!(!planning.groups[1].collapsed);
    assert!(planning.groups[1].name.contains("Expanded"));
}

#[test]
fn the_epic_of_an_issue_with_no_parent_is_exactly_none() {
    let input = plan_input(settings(), vec![], vec![], &["1"], vec![issue("1")]);
    let planning = Planning::build(input);
    assert_eq!(planning.groups[0].rows[0].epic, "No epic");
    assert_eq!(planning.epics[0].title, "No epic");
    // A row's points unit is the board's, also for a field with no name.
    assert_eq!(PointsUnit::Field(String::new()).label(), "points");
}

#[test]
fn two_thousand_issues_are_counted_without_dropping_any() {
    let issues: Vec<AgileIssue> = (1..=2_000)
        .map(|id| {
            let mut issue = issue(&id.to_string());
            issue.estimate = Estimate::Value(1.0);
            issue
        })
        .collect();
    let ids: Vec<String> = (1..=2_000).map(|id| id.to_string()).collect();
    let backlog: Vec<&str> = ids.iter().map(String::as_str).collect();
    let input = plan_input(settings(), vec![], vec![], &backlog, issues);
    let planning = Planning::build(input);
    let group = &planning.groups[0];
    assert_eq!(group.total, 2_000);
    assert_eq!(group.rows.len(), 2_000);
    assert_eq!(group.count_text, "2000 issues");
    assert_eq!(group.points.counted, 2_000);
    assert_eq!(group.points.value_text, "2000");
    assert_eq!(planning.epics[0].total, 2_000);
    assert_eq!(group.dates_text, "");
    assert_eq!(Dates::empty().text, "");
}

#[test]
fn a_row_says_its_status_epic_and_points() {
    let input = plan_input(settings(), vec![], vec![], &["1"], vec![issue("1")]);
    let planning = Planning::build(input);
    let row = &planning.groups[0].rows[0];
    assert_eq!(row.status, "To do");
    assert_eq!(row.epic, "No epic");
    assert_eq!(row.points.as_deref(), Some("No estimate"));
    assert_eq!(
        row.name,
        "APP-1, Issue 1. Status: To do. No epic. No estimate."
    );
    assert_eq!(row.blocked, None);
}

#[test]
fn a_closed_sprint_is_never_a_group_or_a_target() {
    // Sprint 13 is closed but still holds issue 9: it must not show anywhere.
    let input = plan_input(
        settings(),
        vec![active(16), closed(13)],
        vec![vec!["1"], vec!["9"]],
        &["4"],
        vec![issue("1"), issue("4"), issue("9")],
    );
    let planning = Planning::build(input);
    let ids: Vec<&str> = planning.groups.iter().map(|g| g.id.as_str()).collect();
    assert_eq!(ids, vec!["sprint:16", "backlog"]);
    assert!(
        !planning
            .groups
            .iter()
            .flat_map(|g| &g.rows)
            .any(|row| row.issue_id == "9"),
        "a closed sprint's issues never show"
    );
}

#[test]
fn a_move_note_changes_no_order_count_or_points() {
    let base = || {
        plan_input(
            settings(),
            vec![active(16)],
            vec![vec!["1", "2"]],
            &["4"],
            vec![issue("1"), issue("2"), issue("4")],
        )
    };
    let plain = Planning::build(base());
    let mut moved_issue = issue("1");
    moved_issue.move_note = Some("Moving to Sprint 16 (pending)".to_owned());
    let mut with_move = base();
    with_move.issues = vec![moved_issue, issue("2"), issue("4")];
    let moved = Planning::build(with_move);
    assert_eq!(
        plain.groups.iter().map(|g| &g.id).collect::<Vec<_>>(),
        moved.groups.iter().map(|g| &g.id).collect::<Vec<_>>(),
        "groups keep synced places"
    );
    for (left, right) in plain.groups.iter().zip(moved.groups.iter()) {
        assert_eq!(left.total, right.total);
        assert_eq!(left.count, right.count);
        assert_eq!(left.count_text, right.count_text);
        assert_eq!(left.points, right.points);
        let order: Vec<&str> = left.rows.iter().map(|row| row.id.as_str()).collect();
        let moved_order: Vec<&str> = right.rows.iter().map(|row| row.id.as_str()).collect();
        assert_eq!(order, moved_order, "rows keep Jira's order");
    }
    let row = &moved.groups[0].rows[0];
    assert_eq!(
        row.move_note.as_deref(),
        Some("Moving to Sprint 16 (pending)")
    );
    assert!(
        row.name.contains("Moving to Sprint 16 (pending)."),
        "screen reader name holds the same words: {}",
        row.name
    );
}
