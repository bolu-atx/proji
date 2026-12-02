//! What Planning hides, and what never changes when it does.

use super::*;

use crate::agile::planning::{Planning, PlanningInput};
use crate::agile::test_data::{board, column, issue, sprint, times};
use crate::boards::SprintState;
use crate::boards::issues::Estimate;

fn with(id: &str, category: Option<&str>, level: Option<i32>, parent: Option<&str>) -> AgileIssue {
    let mut one = issue(id);
    one.status_category = category.map(str::to_owned);
    one.type_level = level;
    one.parent = parent.map(str::to_owned);
    one.estimate = Estimate::Value(1.0);
    one
}

/// Epic 10 is done and has an open and a done child. Epic 20 is open, and both of its children are
/// done. Issue 5 has no known category. Issue 99 is not saved.
fn input(hide: Hide) -> PlanningInput {
    let done = Some("done");
    let ids = |list: &[&str]| list.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
    PlanningInput {
        board: board(vec![column("To do", &["1"])]),
        sprints: vec![sprint(1, "Sprint 1", SprintState::Active, None, None)],
        members: vec![ids(&["1", "2", "10", "99"])],
        backlog: ids(&["3", "4", "5", "20"]),
        synced_members: vec![ids(&["1", "2", "10", "99"])],
        synced_backlog: ids(&["3", "4", "5", "20"]),
        issues: vec![
            with("10", done, Some(1), None),
            with("20", Some("new"), Some(1), None),
            with("1", Some("new"), Some(0), Some("10")),
            with("2", done, Some(0), Some("10")),
            with("3", done, Some(0), Some("20")),
            with("4", done, Some(0), Some("20")),
            with("5", None, Some(0), None),
        ],
        below: Vec::new(),
        older_missing: Vec::new(),
        matching: None,
        collapsed: Vec::new(),
        hide,
        times: times(),
    }
}

fn hide(issues: bool, epics: bool) -> Hide {
    Hide {
        issues,
        epics,
        chosen: Vec::new(),
    }
}

fn rows(planning: &Planning) -> Vec<Vec<&str>> {
    planning
        .groups
        .iter()
        .map(|group| group.rows.iter().map(|row| row.issue_id.as_str()).collect())
        .collect()
}

fn epic_ids(planning: &Planning) -> Vec<&str> {
    planning.epics.iter().map(|epic| epic.id.as_str()).collect()
}

#[test]
fn the_two_choices_work_apart_and_unknown_or_unavailable_issues_stay() {
    let off = Planning::build(input(hide(false, false)));
    assert_eq!(
        rows(&off),
        [vec!["1", "2", "10", "99"], vec!["3", "4", "5", "20"]]
    );
    assert_eq!((off.groups[0].hidden, off.epics_hidden), (0, 0));

    let issues = Planning::build(input(hide(true, false)));
    assert_eq!(rows(&issues), [vec!["1", "10", "99"], vec!["5", "20"]]);
    assert_eq!((issues.groups[0].hidden, issues.groups[1].hidden), (1, 2));
    assert_eq!(epic_ids(&issues), epic_ids(&off));

    // The done epic goes by its own status. Its children stay, and the open one still shows it.
    let epics = Planning::build(input(hide(false, true)));
    assert_eq!(
        rows(&epics),
        [vec!["1", "2", "99"], vec!["3", "4", "5", "20"]]
    );
    assert_eq!(epics.groups[0].rows[0].epic, "Issue 10");
    // Every child of epic 20 is done, but the epic itself is not.
    assert_eq!(epic_ids(&epics), ["epic:20", "epic:none"]);
    assert_eq!(epics.epics_hidden, 1);

    let both = Planning::build(input(hide(true, true)));
    assert_eq!(rows(&both), [vec!["1", "99"], vec!["5", "20"]]);
}

#[test]
fn the_counts_the_points_and_the_epic_progress_never_change() {
    let off = Planning::build(input(hide(false, false)));
    let on = Planning::build(input(hide(true, true)));
    for (left, right) in off.groups.iter().zip(&on.groups) {
        assert_eq!(
            (left.count, left.total, &left.count_text, &left.points),
            (right.count, right.total, &right.count_text, &right.points)
        );
    }
    for epic in &on.epics {
        assert!(off.epics.contains(epic), "{epic:?}");
    }
    // An open section has a line of its own for it. A closed one has only its header.
    assert_eq!(on.groups[0].meta_text, off.groups[0].meta_text);
    let mut closed = input(hide(true, true));
    closed.collapsed = vec!["sprint:1".to_owned()];
    assert_eq!(
        Planning::build(closed).groups[0].meta_text,
        format!("{} · 2 completed hidden", off.groups[0].meta_text)
    );
    assert!(on.groups[0].name.contains(". 2 completed hidden. "));
}

#[test]
fn with_a_filter_only_its_hidden_matches_count_as_hidden() {
    let mut filtered = input(hide(true, false));
    filtered.matching = Some(vec!["1".to_owned(), "3".to_owned()]);
    let planning = Planning::build(filtered);
    assert_eq!(rows(&planning), [vec!["1"], vec![]]);
    assert_eq!(planning.groups[0].hidden, 0);
    assert_eq!(planning.groups[1].hidden, 1);
    assert_eq!(planning.groups[1].count_text, "1 of 4 issues");
}

#[test]
fn a_done_epic_that_the_filter_names_stays_in_the_sidebar() {
    let mut named = hide(false, true);
    named.chosen = vec!["epic:10".to_owned()];
    let planning = Planning::build(input(named));
    assert_eq!(epic_ids(&planning), ["epic:10", "epic:20", "epic:none"]);
    assert_eq!(planning.epics_hidden, 0);
}

#[test]
fn a_reopened_epic_and_issue_show_and_the_counts_points_and_progress_do_not_change() {
    // Epic 10 and its issue 2 are done, and both were just reopened.
    let reopen = |hide| {
        let mut changed = input(hide);
        for one in &mut changed.issues {
            one.reopened = one.id == "10" || one.id == "2";
        }
        Planning::build(changed)
    };
    let off = Planning::build(input(hide(false, false)));
    let on = reopen(hide(true, true));
    assert_eq!(rows(&on), [vec!["1", "2", "10", "99"], vec!["5", "20"]]);
    assert_eq!(on.epics, off.epics);
    assert_eq!((on.groups[0].hidden, on.epics_hidden), (0, 0));
    for (left, right) in off.groups.iter().zip(&on.groups) {
        assert_eq!(
            (left.count, left.total, &left.count_text, &left.points),
            (right.count, right.total, &right.count_text, &right.points)
        );
    }
}

#[test]
fn an_epic_with_no_known_category_or_no_saved_copy_stays() {
    let mut unknown = input(hide(true, true));
    unknown.issues[0].status_category = None;
    assert_eq!(Planning::build(unknown).epics_hidden, 0);
    let mut missing = input(hide(true, true));
    missing.issues.remove(0);
    assert_eq!(Planning::build(missing).epics_hidden, 0);
}

#[test]
fn with_no_levels_the_top_level_parent_is_hidden_only_as_an_epic() {
    let levels = |hide| {
        let mut plain = input(hide);
        for one in &mut plain.issues {
            one.type_level = None;
        }
        Planning::build(plain)
    };
    assert_eq!(rows(&levels(hide(true, false)))[0], ["1", "10", "99"]);
    assert_eq!(rows(&levels(hide(false, true)))[0], ["1", "2", "99"]);
}

#[test]
fn the_words_say_one_or_more() {
    assert_eq!(rows_text(0), "");
    assert_eq!(rows_text(1), "1 completed hidden");
    assert_eq!(epics_text(0), None);
    assert_eq!(epics_text(1).as_deref(), Some("1 completed epic hidden"));
    assert_eq!(epics_text(2).as_deref(), Some("2 completed epics hidden"));
}
