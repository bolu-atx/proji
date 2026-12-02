//! Open moves put an issue in its new place in the board data (story 8.10, `pending::relocate`).

use std::collections::HashMap;

use super::*;
use crate::agile::assemble::Assembled;
use crate::agile::test_data::{board, issue, sprint};
use crate::boards::SprintState;
use crate::overlay::MoveOver;
use crate::overlay::Overlay;
use crate::pending::PendingState;

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|id| (*id).to_owned()).collect()
}

/// Sprint 1 holds 1 and 2, sprint 2 holds 3, the backlog holds 4. Sprint 9 is closed.
fn board_data() -> Assembled {
    let members = vec![ids(&["1", "2"]), ids(&["3"]), Vec::new()];
    let backlog = ids(&["4"]);
    Assembled {
        settings: board(Vec::new()),
        sprints: vec![
            sprint(1, "Sprint 1", SprintState::Active, None, None),
            sprint(2, "Sprint 2", SprintState::Future, None, None),
            sprint(9, "Sprint 9", SprintState::Closed, None, None),
        ],
        synced_members: members.clone(),
        synced_backlog: backlog.clone(),
        members,
        backlog,
        issues: ["1", "2", "3", "4"].into_iter().map(issue).collect(),
        assignee_ids: HashMap::new(),
        people: HashMap::new(),
        move_waiting: crate::agile::MoveWaiting::default(),
    }
}

fn entry(from: &str, to: &str, state: PendingState, fresh_from: Option<i64>) -> MoveOver {
    MoveOver {
        board: "7".to_owned(),
        to_place: to.to_owned(),
        from_place: from.to_owned(),
        state,
        request_ended: Some(100),
        fresh_from,
        message: None,
        dismissed: false,
        seq: 0,
    }
}

/// Where issue 1 is after one move of it, with a board read that started at 150.
fn after(one: MoveOver) -> (Vec<Vec<String>>, Vec<String>, Assembled) {
    let mut data = board_data();
    let mut table = Overlay::default();
    table.moves.insert("1".to_owned(), vec![one]);
    pending::apply(&mut data, &table, 7, Some(150));
    (data.members.clone(), data.backlog.clone(), data)
}

#[test]
fn an_open_or_unclear_move_shows_the_issue_at_the_end_of_its_new_place() {
    for state in [
        PendingState::Queued,
        PendingState::Saved,
        PendingState::Sending,
        PendingState::Unclear,
    ] {
        let (members, backlog, data) = after(entry("sprint-1", "backlog", state, None));
        assert_eq!(members[0], ids(&["2"]), "{state:?}");
        assert_eq!(backlog, ids(&["4", "1"]), "{state:?}");
        // The synced lists stay for the totals.
        assert_eq!(data.synced_members[0], ids(&["1", "2"]));
        assert_eq!(data.synced_backlog, ids(&["4"]));
        let (members, _, _) = after(entry("sprint-1", "sprint-2", state, None));
        assert_eq!(members[1], ids(&["3", "1"]), "{state:?}");
    }
}

#[test]
fn a_done_move_stays_in_its_new_place_only_until_a_newer_read_of_the_board() {
    // The board read started at 150: before 200, the move still shows; after 120, it has ended.
    let (_, backlog, _) = after(entry("sprint-1", "backlog", PendingState::Done, Some(200)));
    assert_eq!(backlog, ids(&["4", "1"]));
    let (members, backlog, _) = after(entry("sprint-1", "backlog", PendingState::Done, Some(120)));
    assert_eq!(
        (members[0].clone(), backlog),
        (ids(&["1", "2"]), ids(&["4"]))
    );
}

#[test]
fn an_ended_move_a_rank_and_a_closed_target_leave_the_issue_in_its_synced_place() {
    for state in [
        PendingState::Rejected,
        PendingState::NotSent,
        PendingState::NotMade,
        PendingState::ClosedUnknown,
    ] {
        let (members, backlog, _) = after(entry("sprint-1", "backlog", state, None));
        assert_eq!(
            (members[0].clone(), backlog),
            (ids(&["1", "2"]), ids(&["4"])),
            "{state:?}"
        );
    }
    let (members, _, _) = after(entry("sprint-1", "sprint-1", PendingState::Saved, None));
    assert_eq!(
        members[0],
        ids(&["1", "2"]),
        "a new order only moves nothing"
    );
    let (members, _, _) = after(entry("sprint-1", "sprint-77", PendingState::Saved, None));
    assert_eq!(
        members[0],
        ids(&["1", "2"]),
        "a sprint this board does not show"
    );
    // Sprint 9 was closed after the move: Planning shows no closed sprint, so the issue stays.
    let (members, _, _) = after(entry("sprint-1", "sprint-9", PendingState::Unclear, None));
    assert_eq!(members[0], ids(&["1", "2"]), "a closed sprint");
    assert!(members[2].is_empty());
    // A move of another board never shows here.
    let mut other = entry("sprint-1", "backlog", PendingState::Saved, None);
    other.board = "8".to_owned();
    let (members, _, _) = after(other);
    assert_eq!(members[0], ids(&["1", "2"]));
}

#[test]
fn a_planning_group_shows_the_moved_row_and_keeps_the_synced_totals_with_a_note() {
    let (_, _, data) = after(entry("sprint-1", "backlog", PendingState::Saved, None));
    let planning = planning::Planning::build(planning::PlanningInput {
        board: data.settings.clone(),
        sprints: data.sprints.clone(),
        members: data.members.clone(),
        backlog: data.backlog.clone(),
        synced_members: data.synced_members.clone(),
        synced_backlog: data.synced_backlog.clone(),
        issues: data.issues.clone(),
        below: Vec::new(),
        older_missing: Vec::new(),
        matching: None,
        collapsed: Vec::new(),
        hide: hide::Hide::default(),
        times: crate::agile::test_data::times(),
    });
    let group = |id: &str| planning.groups.iter().find(|g| g.id == id).unwrap();
    let rows = |id: &str| -> Vec<String> {
        group(id)
            .rows
            .iter()
            .map(|row| row.issue_id.clone())
            .collect()
    };
    assert_eq!(rows("sprint:1"), ids(&["2"]));
    assert_eq!(rows("backlog"), ids(&["4", "1"]));
    assert_eq!(
        group("sprint:1").total,
        2,
        "the total is what Jira last said"
    );
    assert_eq!(group("backlog").total, 1);
    assert!(
        group("backlog")
            .meta_text
            .contains(planning::TOTALS_FROM_SYNC)
    );
    assert!(
        group("sprint:1")
            .meta_text
            .contains(planning::TOTALS_FROM_SYNC)
    );
    assert!(
        !group("sprint:2")
            .meta_text
            .contains(planning::TOTALS_FROM_SYNC)
    );
}

#[test]
fn a_done_issue_with_an_open_move_stays_visible_when_completed_work_is_hidden() {
    let (_, _, mut data) = after(entry("sprint-1", "backlog", PendingState::Saved, None));
    for one in &mut data.issues {
        one.status_category = Some("done".to_owned());
    }
    let planning = planning::Planning::build(planning::PlanningInput {
        board: data.settings.clone(),
        sprints: data.sprints.clone(),
        members: data.members.clone(),
        backlog: data.backlog.clone(),
        synced_members: data.synced_members.clone(),
        synced_backlog: data.synced_backlog.clone(),
        issues: data.issues.clone(),
        below: Vec::new(),
        older_missing: Vec::new(),
        matching: None,
        collapsed: Vec::new(),
        hide: hide::Hide {
            issues: true,
            ..hide::Hide::default()
        },
        times: crate::agile::test_data::times(),
    });
    let backlog = planning.groups.iter().find(|g| g.id == "backlog").unwrap();
    let shown: Vec<&str> = backlog
        .rows
        .iter()
        .map(|row| row.issue_id.as_str())
        .collect();
    assert_eq!(
        shown,
        ["1"],
        "4 is done and hidden; 1 is done too, but its move is open"
    );
}

#[test]
fn the_selection_follows_an_issue_that_an_open_move_put_in_another_group() {
    use crate::agile_view::planning::pick;
    let items = ids(&[
        "sprint:1",
        "sprint:1/2",
        "backlog",
        "backlog/4",
        "backlog/1",
    ]);
    let selectable = [false, true, false, true, true];
    // The row `sprint:1/1` is gone: issue 1 is in the backlog now, and stays selected.
    assert_eq!(
        pick(&items, &selectable, Some("sprint:1/1"), Some(1)),
        Some(4)
    );
    // An issue that is gone altogether falls back to the nearest row, as before.
    assert_eq!(
        pick(&items, &selectable, Some("sprint:1/9"), Some(1)),
        Some(1)
    );
}

#[test]
fn an_open_status_change_gives_the_issue_the_lane_of_its_new_status() {
    let mut data = board_data();
    let mut table = Overlay::default();
    table.status.insert(
        "1".to_owned(),
        crate::overlay::StatusOver {
            id: Some("2".to_owned()),
            name: Some("Doing".to_owned()),
            category: Some("indeterminate".to_owned()),
            label: "pending",
        },
    );
    pending::apply(&mut data, &table, 7, Some(150));
    let one = data.issues.iter().find(|i| i.id == "1").unwrap();
    assert_eq!(one.lane_status_id.as_deref(), Some("2"));
    assert_eq!(
        one.status_id.as_deref(),
        Some("1"),
        "the synced status stays"
    );
    let two = data.issues.iter().find(|i| i.id == "2").unwrap();
    assert_eq!(two.lane_status_id, None);
}
