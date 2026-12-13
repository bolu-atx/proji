use super::*;
use std::collections::HashSet;
use std::time::{Duration, SystemTime};

use crate::agile::days::Times;
use crate::agile_view::planning;
use crate::overlay::{MoveOver, Overlay};
use crate::pending::PendingState;
use crate::store::boards::BoardState;
use crate::store::boards::read::{
    BoardIssueRaw, BoardRaw, BoardSummary, ColumnRaw, EstimateState, IssueSource, ListRaw,
    MemberRaw, SprintRaw,
};
use crate::store::boards::view::ViewData;
use crate::sync::clock::{Shown, fixed_zone};
use crate::views::filter::Filters;

/// 2026-11-29T12:00:00Z.
const NOW: u64 = 1_795_953_600;

fn times() -> Times {
    Times {
        now: SystemTime::UNIX_EPOCH + Duration::from_secs(NOW),
        zone: fixed_zone(0),
    }
}

fn shown() -> Shown {
    Shown {
        now: SystemTime::UNIX_EPOCH + Duration::from_secs(NOW),
        mono: Duration::ZERO,
        zone: fixed_zone(0),
    }
}

fn summary() -> BoardSummary {
    BoardSummary {
        id: 7,
        name: "App board".to_owned(),
        kind: "simple".to_owned(),
        project_key: Some("APP".to_owned()),
        project_name: Some("App".to_owned()),
        wanted: true,
        state: BoardState::Ready,
        not_listed: false,
        has_data: true,
        synced_at: Some("2026-11-29T11:00:00Z".to_owned()),
        problem: None,
        problem_at: None,
        text: None,
    }
}

fn issue(id: &str, labels: &[&str]) -> BoardIssueRaw {
    BoardIssueRaw {
        id: id.to_owned(),
        key: format!("APP-{id}"),
        source: IssueSource::Synced,
        member: true,
        partial: false,
        unknown_fields: 0,
        project_key: Some("APP".to_owned()),
        summary: Some(format!("Issue {id}")),
        status_id: Some("1".to_owned()),
        status_name: Some("To do".to_owned()),
        status_category: Some("new".to_owned()),
        type_id: None,
        type_name: None,
        type_level: Some(0),
        type_subtask: Some(false),
        parent_id: None,
        labels: labels.iter().map(|label| (*label).to_owned()).collect(),
        assignee_account_id: None,
        assignee_name: None,
        created: None,
        updated: None,
        due_date: None,
        start_date: None,
        pr_state: None,
        pr_count: None,
        pr_open: None,
    }
}

fn member(id: &str, unavailable: bool) -> MemberRaw {
    MemberRaw {
        issue_id: id.to_owned(),
        unavailable,
        estimate_state: EstimateState::Value,
        estimate: Some(2.0),
        text: None,
    }
}

/// A board with sprint 1 (active), sprint 2 (future) and the backlog. `labels` gives each
/// saved issue its labels; every member without a saved issue is not available.
fn data(
    sprint: &[&str],
    future: &[&str],
    backlog: &[&str],
    labels: &[(&str, Vec<&str>)],
    unavailable: &[&str],
    filters: Filters,
) -> (ViewData, crate::agile_view::wire::PlanningQuery) {
    let label_of = |id: &str| {
        labels
            .iter()
            .find(|(one, _)| *one == id)
            .map_or(Vec::new(), |(_, got)| got.clone())
    };
    let mut issues: Vec<BoardIssueRaw> = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for id in sprint
        .iter()
        .chain(future.iter())
        .chain(backlog.iter())
        .chain(unavailable.iter())
    {
        if seen.insert(id) && !unavailable.contains(id) {
            issues.push(issue(id, &label_of(id)));
        }
    }
    let list = |sprint: Option<u32>, ids: &[&str]| ListRaw {
        sprint_id: sprint,
        members: ids
            .iter()
            .map(|id| member(id, unavailable.contains(id)))
            .collect(),
    };
    let data = ViewData {
        account_id: None,
        raw: BoardRaw {
            revision: 5,
            found: true,
            board: Some(summary()),
            constraint_type: Some("issueCount".to_owned()),
            estimation_kind: Some("field".to_owned()),
            estimation_field_id: Some("customfield_1".to_owned()),
            estimation_field_name: Some("Story Points".to_owned()),
            ranking_field_id: None,
            closed_more: false,
            closed_text: None,
            columns: vec![ColumnRaw {
                name: "To do".to_owned(),
                status_ids: vec!["1".to_owned()],
                min: None,
                max: None,
            }],
            sprints: vec![
                SprintRaw {
                    id: 1,
                    name: "Sprint 1".to_owned(),
                    state: "active".to_owned(),
                    start: None,
                    end: None,
                    complete: None,
                    start_text: None,
                    end_text: None,
                    complete_text: None,
                    dates_text: String::new(),
                    goal: None,
                    origin_board_id: None,
                },
                SprintRaw {
                    id: 2,
                    name: "Sprint 2".to_owned(),
                    state: "future".to_owned(),
                    start: None,
                    end: None,
                    complete: None,
                    start_text: None,
                    end_text: None,
                    complete_text: None,
                    dates_text: String::new(),
                    goal: None,
                    origin_board_id: None,
                },
            ],
            lists: vec![
                list(Some(1), sprint),
                list(Some(2), future),
                list(None, backlog),
            ],
            issues,
            links: Vec::new(),
        },
        parent_unavailable: HashSet::new(),
        ends: Vec::new(),
        below: Vec::new(),
        older_missing: Vec::new(),
        overlay: None,
    };
    let query = crate::agile_view::wire::PlanningQuery {
        board: 7,
        filters,
        collapsed: Vec::new(),
        by_person: false,
        hide_issues: false,
        hide_epics: false,
        selected: None,
        selected_index: None,
    };
    (data, query)
}

fn plan(
    sprint: &[&str],
    future: &[&str],
    backlog: &[&str],
    labels: &[(&str, Vec<&str>)],
    unavailable: &[&str],
    filters: Filters,
) -> PreparedPlanning {
    let (data, query) = data(sprint, future, backlog, labels, unavailable, filters);
    planning::build(&data, &query, &times(), &shown(), 1)
}

fn ask(
    prepared: &PreparedPlanning,
    rows: &[&str],
    kind: PlanningMoveKind,
    to_place: Option<&str>,
) -> PlanningMove {
    request(
        prepared,
        &PlanningMoveRequest {
            prepared: prepared.id,
            revision: prepared.read.revision,
            rows: rows.iter().map(|row| (*row).to_owned()).collect(),
            kind,
            to_place: to_place.map(str::to_owned),
        },
    )
}

fn labels_filter(label: &str) -> Filters {
    Filters {
        labels: vec![format!("label:{label}")],
        ..Filters::default()
    }
}

fn move_entry(
    board: &str,
    from: &str,
    to: &str,
    state: PendingState,
    fresh_from: Option<i64>,
) -> MoveOver {
    MoveOver {
        board: board.to_owned(),
        to_place: to.to_owned(),
        from_place: from.to_owned(),
        state,
        request_ended: None,
        fresh_from,
        message: None,
        dismissed: false,
        seq: 0,
    }
}

/// Like `plan`, but with an open-changes overlay of move entries by issue ID.
fn plan_moves(
    sprint: &[&str],
    future: &[&str],
    backlog: &[&str],
    moves: &[(&str, MoveOver)],
) -> PreparedPlanning {
    let (mut data, query) = data(sprint, future, backlog, &[], &[], Filters::default());
    let mut table = Overlay::default();
    for (id, entry) in moves {
        table.moves.insert((*id).to_owned(), vec![entry.clone()]);
    }
    data.overlay = Some(table);
    planning::build(&data, &query, &times(), &shown(), 1)
}

/// Like `plan`, but with the sprint group closed: it shows no rows.
fn plan_closed(sprint: &[&str], backlog: &[&str]) -> PreparedPlanning {
    let (data, mut query) = data(sprint, &[], backlog, &[], &[], Filters::default());
    query.collapsed = vec!["sprint:1".to_owned()];
    planning::build(&data, &query, &times(), &shown(), 1)
}

#[test]
fn up_moves_past_the_visible_issue_above() {
    let prepared = plan(&["1", "2", "3"], &[], &[], &[], &[], Filters::default());
    let got = ask(&prepared, &["sprint:1/2"], PlanningMoveKind::Up, None);
    let request = got.request.expect("a request is built");
    assert_eq!(request.issues, vec!["2".to_owned()]);
    assert_eq!(request.from_places, vec!["sprint-1".to_owned()]);
    assert_eq!(request.to_place, "sprint-1");
    assert_eq!(request.before, Some("1".to_owned()));
    assert_eq!(request.after, None);
    assert_eq!(request.board, 7);
}

#[test]
fn down_moves_past_the_visible_issue_below() {
    let prepared = plan(&["1", "2", "3"], &[], &[], &[], &[], Filters::default());
    let got = ask(&prepared, &["sprint:1/2"], PlanningMoveKind::Down, None);
    let request = got.request.expect("a request is built");
    assert_eq!(request.issues, vec!["2".to_owned()]);
    assert_eq!(request.before, None);
    assert_eq!(request.after, Some("3".to_owned()));
}

#[test]
fn at_the_top_up_and_first_say_nothing_would_change() {
    let prepared = plan(&["1", "2", "3"], &[], &[], &[], &[], Filters::default());
    for kind in [PlanningMoveKind::Up, PlanningMoveKind::First] {
        let got = ask(&prepared, &["sprint:1/1"], kind, None);
        assert!(got.request.is_none(), "{kind:?} sends nothing");
        assert!(!got.stale);
        assert_eq!(got.title, "Nothing to change");
    }
}

#[test]
fn at_the_bottom_down_and_last_say_nothing_would_change() {
    let prepared = plan(&["1", "2", "3"], &[], &[], &[], &[], Filters::default());
    for kind in [PlanningMoveKind::Down, PlanningMoveKind::Last] {
        let got = ask(&prepared, &["sprint:1/3"], kind, None);
        assert!(got.request.is_none(), "{kind:?} sends nothing");
        assert_eq!(got.title, "Nothing to change");
    }
}

#[test]
fn several_non_adjacent_issues_move_as_one_block() {
    // The block keeps its synced order, wherever its members stood: [2, 4] goes before 1.
    let prepared = plan(
        &["1", "2", "3", "4", "5"],
        &[],
        &[],
        &[],
        &[],
        Filters::default(),
    );
    let got = ask(
        &prepared,
        &["sprint:1/4", "sprint:1/2"],
        PlanningMoveKind::Up,
        None,
    );
    let request = got.request.expect("a request is built");
    assert_eq!(request.issues, vec!["2".to_owned(), "4".to_owned()]);
    assert_eq!(request.before, Some("1".to_owned()));
    assert_eq!(request.after, None);
    assert!(
        !request.issues.contains(request.before.as_ref().unwrap()),
        "the anchor is never moved"
    );
}

#[test]
fn up_with_a_filter_uses_the_next_visible_anchor() {
    // Full order [1, 2, 3]: only 1 and 3 show. Moving 3 up anchors before 1, so the block
    // lands before 1 and hidden 2 shifts one place down: the full order becomes [3, 1, 2] and
    // 2 ends last. (The hidden issue is not moved by the request; it only keeps its place in the
    // list while the block is put in front of it.)
    let prepared = plan(
        &["1", "2", "3"],
        &[],
        &[],
        &[("1", vec!["keep"]), ("3", vec!["keep"])],
        &[],
        labels_filter("keep"),
    );
    let got = ask(&prepared, &["sprint:1/3"], PlanningMoveKind::Up, None);
    let request = got.request.expect("a request is built");
    assert_eq!(request.issues, vec!["3".to_owned()]);
    assert_eq!(request.before, Some("1".to_owned()));
    assert_eq!(request.after, None);
}

#[test]
fn down_with_a_filter_lands_after_the_next_visible_issue() {
    // Full order [1, 2, 3]: only 1 and 3 show. Moving 1 down anchors after 3, so the block
    // lands after 3 and hidden 2 shifts from second to first: the full order becomes [2, 3, 1].
    let prepared = plan(
        &["1", "2", "3"],
        &[],
        &[],
        &[("1", vec!["keep"]), ("3", vec!["keep"])],
        &[],
        labels_filter("keep"),
    );
    let got = ask(&prepared, &["sprint:1/1"], PlanningMoveKind::Down, None);
    let request = got.request.expect("a request is built");
    assert_eq!(request.after, Some("3".to_owned()));
}

#[test]
fn first_can_anchor_on_a_hidden_issue() {
    // Full order [9, 1, 2]: only 1 and 2 show. Moving 2 first puts the block at the very
    // top, before hidden 9: the anchor is 9, which no filter shows.
    let prepared = plan(
        &["9", "1", "2"],
        &[],
        &[],
        &[("1", vec!["keep"]), ("2", vec!["keep"])],
        &[],
        labels_filter("keep"),
    );
    let got = ask(&prepared, &["sprint:1/2"], PlanningMoveKind::First, None);
    let request = got.request.expect("a request is built");
    assert_eq!(request.issues, vec!["2".to_owned()]);
    assert_eq!(request.before, Some("9".to_owned()));
    assert_eq!(request.after, None);
}

#[test]
fn a_hidden_row_refuses_the_whole_move() {
    // Full order [1, 2, 3]: only 1 and 3 show. Choosing hidden 2, for a rank or a place
    // move, refuses everything: nothing is sent for the visible rows.
    let prepared = plan(
        &["1", "2", "3"],
        &[],
        &[],
        &[("1", vec!["keep"]), ("3", vec!["keep"])],
        &[],
        labels_filter("keep"),
    );
    let rank = ask(
        &prepared,
        &["sprint:1/3", "sprint:1/2"],
        PlanningMoveKind::Down,
        None,
    );
    assert!(rank.request.is_none(), "nothing is sent");
    assert_eq!(rank.title, "Cannot send this move");
    let place = ask(
        &prepared,
        &["sprint:1/2"],
        PlanningMoveKind::Place,
        Some("backlog"),
    );
    assert!(place.request.is_none(), "nothing is sent");
    assert_eq!(place.title, "Cannot send this move");
}

#[test]
fn a_closed_group_refuses_every_move() {
    // The sprint group is closed: it shows no rows, so nothing of it can move, also to a place.
    let prepared = plan_closed(&["1", "2"], &["3"]);
    let rank = ask(&prepared, &["sprint:1/1"], PlanningMoveKind::Down, None);
    assert!(rank.request.is_none(), "nothing is sent");
    assert_eq!(rank.title, "Cannot send this move");
    let place = ask(
        &prepared,
        &["sprint:1/1"],
        PlanningMoveKind::Place,
        Some("backlog"),
    );
    assert!(place.request.is_none(), "nothing is sent");
    assert_eq!(place.title, "Cannot send this move");
}

#[test]
fn a_rank_is_refused_while_an_issue_of_the_group_waits() {
    // Issue 2 has a saved move: the group's order is old until the next sync.
    let prepared = plan_moves(
        &["1", "2", "3"],
        &[],
        &[],
        &[(
            "2",
            move_entry("7", "sprint-1", "sprint-2", PendingState::Saved, None),
        )],
    );
    let got = ask(&prepared, &["sprint:1/1"], PlanningMoveKind::Down, None);
    assert!(got.request.is_none(), "nothing is sent");
    assert!(!got.stale);
    assert_eq!(got.title, "Wait for the next sync");
}

#[test]
fn a_done_move_that_still_shows_blocks_a_rank_but_an_ended_one_does_not() {
    // The board read at 11:00. A `Done` part with `fresh_from` after that still waits; one
    // from before it ended, and the rank builds.
    let waiting = plan_moves(
        &["1", "2"],
        &[],
        &[],
        &[(
            "2",
            move_entry(
                "7",
                "sprint-1",
                "sprint-2",
                PendingState::Done,
                Some(1_795_950_001),
            ),
        )],
    );
    let got = ask(&waiting, &["sprint:1/1"], PlanningMoveKind::Down, None);
    assert!(got.request.is_none(), "nothing is sent");
    assert_eq!(got.title, "Wait for the next sync");
    let ended = plan_moves(
        &["1", "2"],
        &[],
        &[],
        &[(
            "2",
            move_entry(
                "7",
                "sprint-1",
                "sprint-2",
                PendingState::Done,
                Some(1_795_950_000),
            ),
        )],
    );
    let free = ask(&ended, &["sprint:1/1"], PlanningMoveKind::Down, None);
    free.request.expect("a request is built");
}

#[test]
fn a_move_for_another_board_never_blocks_this_board() {
    // The open move belongs to board 8: this board's order is usable.
    let prepared = plan_moves(
        &["1", "2"],
        &[],
        &[],
        &[(
            "2",
            move_entry("8", "sprint-1", "sprint-2", PendingState::Saved, None),
        )],
    );
    let got = ask(&prepared, &["sprint:1/1"], PlanningMoveKind::Down, None);
    got.request.expect("a request is built");
}

#[test]
fn a_place_move_is_refused_while_a_selected_issue_waits() {
    let prepared = plan_moves(
        &["1", "2"],
        &[],
        &["3"],
        &[(
            "1",
            move_entry("7", "sprint-1", "backlog", PendingState::Sending, None),
        )],
    );
    // The open move shows issue 1 in the backlog already (story 8.10): that is its row now.
    let got = ask(
        &prepared,
        &["backlog/1"],
        PlanningMoveKind::Place,
        Some("sprint-1"),
    );
    assert!(got.request.is_none(), "nothing is sent");
    assert_eq!(got.title, "Wait for the next sync");
    // Another row without an open move still goes.
    let free = ask(
        &prepared,
        &["sprint:1/2"],
        PlanningMoveKind::Place,
        Some("backlog"),
    );
    free.request.expect("a request is built");
}

#[test]
fn a_filter_with_no_visible_anchor_says_nothing_would_change() {
    // Only 1 shows: it is already at the visible top and bottom.
    let prepared = plan(
        &["1", "2", "3"],
        &[],
        &[],
        &[("1", vec!["keep"])],
        &[],
        labels_filter("keep"),
    );
    let up = ask(&prepared, &["sprint:1/1"], PlanningMoveKind::Up, None);
    assert!(up.request.is_none());
    assert_eq!(up.title, "Nothing to change");
    let down = ask(&prepared, &["sprint:1/1"], PlanningMoveKind::Down, None);
    assert!(down.request.is_none());
    assert_eq!(down.title, "Nothing to change");
}

#[test]
fn a_place_move_has_no_anchor_and_goes_to_the_other_group() {
    let prepared = plan(&["1", "2"], &["3"], &["4"], &[], &[], Filters::default());
    let got = ask(
        &prepared,
        &["sprint:1/2"],
        PlanningMoveKind::Place,
        Some("backlog"),
    );
    let request = got.request.expect("a request is built");
    assert_eq!(request.issues, vec!["2".to_owned()]);
    assert_eq!(request.from_places, vec!["sprint-1".to_owned()]);
    assert_eq!(request.to_place, "backlog");
    assert_eq!(request.before, None);
    assert_eq!(request.after, None);
}

#[test]
fn a_place_move_to_the_same_or_an_unknown_place_is_refused() {
    let prepared = plan(&["1", "2"], &[], &[], &[], &[], Filters::default());
    let same = ask(
        &prepared,
        &["sprint:1/2"],
        PlanningMoveKind::Place,
        Some("sprint-1"),
    );
    assert!(same.request.is_none());
    assert_eq!(same.title, "Cannot send this move");
    let unknown = ask(
        &prepared,
        &["sprint:1/2"],
        PlanningMoveKind::Place,
        Some("sprint-99"),
    );
    assert!(unknown.request.is_none());
    assert_eq!(unknown.title, "Cannot send this move");
}

#[test]
fn rows_of_two_groups_are_refused_and_each_group_moves_on_its_own() {
    // Issue 1 is in two groups. Both rows together are refused …
    let prepared = plan(&["1", "2"], &[], &["1", "3"], &[], &[], Filters::default());
    let both = ask(
        &prepared,
        &["sprint:1/1", "backlog/1"],
        PlanningMoveKind::Down,
        None,
    );
    assert!(both.request.is_none());
    assert_eq!(both.title, "Cannot send this move");
    // … but the row of one group moves with that group.
    let one = ask(&prepared, &["backlog/1"], PlanningMoveKind::Down, None);
    let request = one.request.expect("a request is built");
    assert_eq!(request.issues, vec!["1".to_owned()]);
    assert_eq!(request.from_places, vec!["backlog".to_owned()]);
    assert_eq!(request.after, Some("3".to_owned()));
}

#[test]
fn unavailable_rows_cannot_be_moved() {
    let prepared = plan(&["1", "9"], &[], &[], &[], &["9"], Filters::default());
    let got = ask(&prepared, &["sprint:1/9"], PlanningMoveKind::Down, None);
    assert!(got.request.is_none());
    assert_eq!(got.title, "Cannot send this move");
}

#[test]
fn old_prepared_data_is_refused() {
    let prepared = plan(&["1", "2"], &[], &[], &[], &[], Filters::default());
    let wrong_number = request(
        &prepared,
        &PlanningMoveRequest {
            prepared: prepared.id + 1,
            revision: prepared.read.revision,
            rows: vec!["sprint:1/2".to_owned()],
            kind: PlanningMoveKind::Down,
            to_place: None,
        },
    );
    assert!(wrong_number.request.is_none());
    assert!(wrong_number.stale);
    assert_eq!(wrong_number.title, "The board has changed");
    let wrong_revision = request(
        &prepared,
        &PlanningMoveRequest {
            prepared: prepared.id,
            revision: prepared.read.revision + 1,
            rows: vec!["sprint:1/2".to_owned()],
            kind: PlanningMoveKind::Down,
            to_place: None,
        },
    );
    assert!(wrong_revision.request.is_none());
    assert!(wrong_revision.stale);
}

#[test]
fn more_than_a_thousand_issues_are_refused() {
    let prepared = plan(&["1", "2"], &[], &[], &[], &[], Filters::default());
    let rows: Vec<String> = (0..1001).map(|_| "sprint:1/1".to_owned()).collect();
    let got = request(
        &prepared,
        &PlanningMoveRequest {
            prepared: prepared.id,
            revision: prepared.read.revision,
            rows,
            kind: PlanningMoveKind::Down,
            to_place: None,
        },
    );
    assert!(got.request.is_none());
    assert_eq!(got.title, "Cannot send this move");
}

#[path = "tests/waiting.rs"]
mod waiting;
