//! The Sprint board: the columns, the groups, the limits, the cards and the
//! keyboard targets.

use super::*;

use crate::agile::Assignee;
use crate::agile::test_data::{
    blocked, board, column, issue, limited, sprint, times, unknown_block,
};
use crate::boards::ConstraintType;
use crate::boards::SprintState;

fn settings() -> BoardSettings {
    board(vec![
        column("To do", &["1"]),
        column("Doing", &["2"]),
        column("Nothing", &[]),
        column("Done", &["4"]),
    ])
}

fn input(
    settings: BoardSettings,
    members: &[&str],
    issues: Vec<AgileIssue>,
    selected: Option<SelectedCard>,
) -> SprintInput {
    SprintInput {
        board: settings,
        sprint: sprint(
            14,
            "Sprint 14",
            SprintState::Active,
            Some("2026-11-19T09:00:00Z"),
            Some("2026-12-02T17:00:00Z"),
        ),
        members: members.iter().map(|id| (*id).to_owned()).collect(),
        issues,
        selected,
        matching: None,
        people: None,
        times: times(),
    }
}

fn with_status(id: &str, status: &str) -> AgileIssue {
    let mut issue = issue(id);
    issue.status_id = Some(status.to_owned());
    issue
}

#[test]
fn the_columns_keep_the_boards_order_and_the_cards_keep_the_sprints_order() {
    let issues = vec![
        with_status("1", "1"),
        with_status("2", "2"),
        with_status("3", "2"),
        with_status("4", "4"),
    ];
    let board = SprintBoard::build(input(settings(), &["1", "2", "3", "4"], issues, None));
    let names: Vec<&str> = board.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, vec!["To do", "Doing", "Nothing", "Done"]);
    let keys: Vec<&str> = board.columns[1]
        .cards
        .iter()
        .map(|c| c.key.as_str())
        .collect();
    assert_eq!(keys, vec!["APP-2", "APP-3"]);
    assert_eq!(board.columns[0].count, 1);
    assert_eq!(board.columns[0].count_text, "1 issue");
    assert_eq!(
        board.columns[0].cards[0].points.as_deref(),
        Some("No estimate")
    );
    assert_eq!(board.columns[1].count_text, "2 issues");
    assert_eq!(board.columns[2].count, 0);
    assert_eq!(board.columns[2].count_text, "0 issues");
    assert_eq!(board.lanes, 7);
    assert_eq!(board.columns[0].name_text, "To do. 1 issue.");
    // No issue has an estimate.
    assert_eq!(board.header.points.value_text, "0 of 0");
}

#[test]
fn unmapped_and_unknown_statuses_have_their_own_groups() {
    let mut unknown = with_status("3", "x");
    unknown.status_id = None;
    unknown.status_name = None;
    unknown.status_category = None;
    let issues = vec![with_status("1", "7"), unknown];
    let board = SprintBoard::build(input(settings(), &["1", "2", "3"], issues, None));
    assert_eq!(board.unmapped.id, "unmapped");
    assert_eq!(board.unmapped.title, "Not in a column");
    assert_eq!(board.unmapped.count, 1);
    assert_eq!(board.unmapped.cards[0].status, "To do");
    assert_eq!(board.unknown.id, "unknown");
    assert_eq!(board.unknown.title, "Status not known");
    assert_eq!(board.unknown.count, 1);
    assert_eq!(board.unknown.cards[0].status, "No status");
    assert_eq!(board.unavailable.count, 1, "issue 2 is not saved");
    assert_eq!(board.unavailable.cards[0].key, "");
    assert_eq!(board.unavailable.cards[0].title, "Not available");
    assert_eq!(
        board.header.not_available_text.as_deref(),
        Some("1 issue on this sprint is not available")
    );
}

#[test]
fn a_card_has_the_words_of_the_issue_and_nothing_invented_for_one_that_is_gone() {
    let mut epic = issue("2");
    epic.type_level = Some(1);
    epic.title = "Faster sync".to_owned();
    let mut child = issue("1");
    child.parent = Some("2".to_owned());
    child.estimate = crate::boards::issues::Estimate::Value(2.5);
    child.assignee = crate::agile::Assignee::Named("Bo".to_owned());
    child.blockers = blocked();
    let board = SprintBoard::build(input(settings(), &["1"], vec![child, epic], None));
    let card = &board.columns[0].cards[0];
    assert_eq!(card.id, "1");
    assert_eq!(card.key, "APP-1");
    assert_eq!(card.status, "To do");
    assert_eq!(card.epic, "Faster sync");
    assert_eq!(card.points.as_deref(), Some("2.5"));
    assert_eq!(card.assignee, "Bo");
    assert!(card.blocked.is_some());
    assert_eq!(
        card.name,
        "APP-1, Issue 1. Status: To do. Epic: APP-2 Faster sync. 2.5 Story Points. Assignee: Bo. 1 open blocker. Blocked by APP-9."
    );
    assert_eq!(board.header.points_text, "0 of 2.5 Story Points done");
}

#[test]
fn a_limit_uses_every_card_and_respects_the_constraint_type() {
    let mut configured = settings();
    configured.columns = vec![limited("Doing", &["2"], None, Some(1))];
    configured.constraint = Some(ConstraintType::IssueCountExclSubs);
    let mut subtask = with_status("2", "2");
    subtask.type_level = Some(-1);
    let mut unknown_level = with_status("3", "2");
    unknown_level.type_level = None;
    let issues = vec![with_status("1", "2"), subtask.clone(), unknown_level];
    let board = SprintBoard::build(input(configured, &["1", "2", "3"], issues, None));
    let column = &board.columns[0];
    assert_eq!(column.limit_text, "Max 1");
    assert_eq!(column.limit_verdict, LimitVerdict::Unknown);
    assert_eq!(
        column.limit_warning.as_deref(),
        Some("May be over the max of 1: 1 card has no issue type level")
    );
    assert_eq!(column.count, 3, "the count is every card, filter or not");
    assert!(column.name_text.contains("May be over the max of 1"));

    // Without the unknown level, the subtask does not count and the limit holds.
    let mut configured = settings();
    configured.columns = vec![limited("Doing", &["2"], None, Some(1))];
    configured.constraint = Some(ConstraintType::IssueCountExclSubs);
    let board = SprintBoard::build(input(
        configured,
        &["1", "2"],
        vec![with_status("1", "2"), subtask],
        None,
    ));
    assert_eq!(board.columns[0].limit_verdict, LimitVerdict::Passed);
    assert_eq!(board.columns[0].limit_warning, None);
}

#[test]
fn a_selected_card_is_followed_by_id_then_by_a_nearby_one() {
    let configured = settings();
    let issues = vec![with_status("1", "1"), with_status("2", "2")];
    // The selected card moved to the second column.
    let moved = SelectedCard {
        id: "1".to_owned(),
        lane: 1,
        index: 0,
    };
    let board = SprintBoard::build(input(
        configured.clone(),
        &["1", "2"],
        issues.clone(),
        Some(moved),
    ));
    assert_eq!(board.selected.id.as_deref(), Some("1"));
    assert_eq!(board.selected.lane, Some(0));
    // It is gone: the same lane at the same place, or a nearby lane.
    let gone = SelectedCard {
        id: "404".to_owned(),
        lane: 3,
        index: 0,
    };
    let board = SprintBoard::build(input(configured, &["1", "2"], issues, Some(gone)));
    assert_eq!(board.selected.id.as_deref(), Some("2"));
    assert_eq!(board.selected.lane, Some(1));
}

#[test]
fn a_card_says_unassigned_or_that_the_assignee_is_not_known() {
    let mut unassigned = with_status("1", "1");
    unassigned.assignee = Assignee::Unassigned;
    let mut unknown = with_status("2", "1");
    unknown.assignee = Assignee::Unknown;
    let board = SprintBoard::build(input(
        settings(),
        &["1", "2"],
        vec![unassigned, unknown],
        None,
    ));
    assert_eq!(board.columns[0].cards[0].assignee, "Unassigned");
    assert_eq!(board.columns[0].cards[1].assignee, "Assignee not known");
    assert!(
        board.columns[0].cards[1]
            .name
            .contains("Assignee: Assignee not known.")
    );
}

#[test]
fn the_header_counts_blocked_issues_and_names_the_unknown_ones() {
    let mut one = with_status("1", "1");
    one.blockers = blocked();
    let mut two = with_status("2", "1");
    two.blockers = unknown_block();
    let board = SprintBoard::build(input(settings(), &["1", "2"], vec![one, two], None));
    assert_eq!(
        board.header.blocked_text,
        "1 issue blocked; 1 issue's blocked state is not known"
    );
    assert!(
        board
            .header
            .name
            .contains("1 issue blocked; 1 issue's blocked state is not known.")
    );
}

#[test]
fn changed_columns_move_a_card_and_never_change_the_points_done() {
    let mut moved = with_status("1", "2");
    moved.status_category = Some("indeterminate".to_owned());
    moved.estimate = crate::boards::issues::Estimate::Value(3.0);
    let build = |doing: &str, last: &str| {
        SprintBoard::build(input(
            board(vec![
                column("To do", &["1"]),
                column("Doing", &[doing]),
                column("Done", &[last]),
            ]),
            &["1"],
            vec![moved.clone()],
            None,
        ))
    };
    let first = build("2", "4");
    assert_eq!(first.columns[1].count, 1);
    assert_eq!(first.header.points.value_text, "0 of 3");
    // The board maps the same status to its last column. Jira still says that it is in progress.
    let second = build("4", "2");
    assert_eq!(second.columns[2].count, 1);
    assert_eq!(second.header.points.value_text, "0 of 3");
}

#[test]
fn the_points_done_follow_jiras_category_in_any_column_and_in_none() {
    let done = |id: &str, status: &str, points: f64| {
        let mut issue = with_status(id, status);
        issue.status_category = Some("done".to_owned());
        issue.estimate = crate::boards::issues::Estimate::Value(points);
        issue
    };
    // A done status before the last column, and one in no column.
    let mut open = done("3", "5", 4.0);
    open.status_category = Some("new".to_owned());
    let columns = vec![
        column("To do", &["1"]),
        column("Done", &["4"]),
        column("Later", &["5"]),
    ];
    let issues = vec![done("1", "4", 1.0), done("2", "9", 2.0), open];
    let board = SprintBoard::build(input(board(columns), &["1", "2", "3"], issues, None));
    assert_eq!(board.unmapped.count, 1);
    assert_eq!(board.header.points.value_text, "3 of 7");
}

#[test]
fn the_header_says_how_many_issues_have_a_status_category_that_is_not_known() {
    let mut issues = vec![with_status("1", "4"), with_status("2", "4")];
    issues[0].status_category = None;
    issues[0].estimate = crate::boards::issues::Estimate::Value(1.0);
    issues[1].status_category = Some("done".to_owned());
    issues[1].estimate = crate::boards::issues::Estimate::Value(2.0);
    let board = SprintBoard::build(input(settings(), &["1", "2"], issues, None));
    assert_eq!(board.header.points.value_text, "2 of 3");
    assert!(
        board.header.points_text.contains("1 status not known"),
        "{}",
        board.header.points_text
    );
}

#[test]
fn a_board_with_no_columns_still_shows_every_card() {
    let mut unknown = with_status("2", "x");
    unknown.status_id = None;
    let board = SprintBoard::build(input(
        board(vec![]),
        &["1", "2"],
        vec![with_status("1", "1"), unknown],
        None,
    ));
    assert!(board.columns.is_empty());
    assert_eq!(board.unmapped.count, 1);
    assert_eq!(board.unknown.count, 1);
    assert_eq!(board.lanes, 3);
    assert_eq!(board.selected.id.as_deref(), Some("1"));
}

#[test]
fn a_repeated_member_counts_once() {
    let issues = vec![with_status("1", "1")];
    let board = SprintBoard::build(input(settings(), &["1", "1", "1"], issues, None));
    assert_eq!(board.columns[0].count, 1);
    assert_eq!(board.header.points.no_estimate, 1);
}

#[test]
fn columns_keep_their_status_ids_for_column_moves() {
    let board = SprintBoard::build(input(
        settings(),
        &["1", "2"],
        vec![with_status("1", "1"), with_status("2", "4")],
        None,
    ));
    assert_eq!(board.columns[0].status_ids, vec!["1".to_owned()]);
    assert_eq!(
        board.columns[3].status_ids,
        vec!["4".to_owned()],
        "the done column keeps its IDs"
    );
    assert!(
        board.columns[2].status_ids.is_empty(),
        "no statuses: none to ask"
    );
}

#[test]
fn a_move_note_changes_no_lane_count_or_points() {
    let plain = SprintBoard::build(input(
        settings(),
        &["1", "2"],
        vec![with_status("1", "1"), with_status("2", "2")],
        None,
    ));
    let mut moved_issue = with_status("1", "1");
    moved_issue.move_note = Some("Moving to Sprint 14 (pending)".to_owned());
    let moved = SprintBoard::build(input(
        settings(),
        &["1", "2"],
        vec![moved_issue, with_status("2", "2")],
        None,
    ));
    for (left, right) in plain.columns.iter().zip(moved.columns.iter()) {
        assert_eq!(left.index, right.index);
        assert_eq!(left.count, right.count);
        assert_eq!(left.count_text, right.count_text);
        assert_eq!(left.limit_verdict, right.limit_verdict);
        let order: Vec<&str> = left.cards.iter().map(|card| card.id.as_str()).collect();
        let moved_order: Vec<&str> = right.cards.iter().map(|card| card.id.as_str()).collect();
        assert_eq!(order, moved_order, "cards keep the sprint's order");
    }
    assert_eq!(plain.header.points_text, moved.header.points_text);
    assert_eq!(plain.header.blocked_text, moved.header.blocked_text);
    let card = &moved.columns[0].cards[0];
    assert_eq!(
        card.move_note.as_deref(),
        Some("Moving to Sprint 14 (pending)")
    );
    assert!(
        card.name.contains("Moving to Sprint 14 (pending)."),
        "screen reader name holds the same words: {}",
        card.name
    );
}

#[test]
fn a_large_sprint_numbers_its_cards_and_their_targets() {
    let ids: Vec<String> = (1..=500).map(|id| id.to_string()).collect();
    let members: Vec<&str> = ids.iter().map(String::as_str).collect();
    let issues: Vec<AgileIssue> = ids.iter().map(|id| with_status(id, "1")).collect();
    let board = SprintBoard::build(input(settings(), &members, issues, None));
    let cards = &board.columns[0].cards;
    assert_eq!(cards.len(), 500);
    assert_eq!(cards[0].next.as_deref(), Some("2"));
    assert_eq!(cards[499].previous.as_deref(), Some("499"));
    assert_eq!(cards[499].next, None);
    assert_eq!(cards[499].place, 499);
}

#[test]
fn a_card_that_an_open_move_takes_out_leaves_the_synced_numbers_with_a_note() {
    // Story 8.10: issue 2 moves to the backlog. Its card is gone, but the column numbers and the
    // points are what Jira last said, and the header says so.
    let issues = vec![issue("1"), issue("2")];
    let mut shown = SprintBoard::build(input(settings(), &["1"], issues.clone(), None));
    let synced = SprintBoard::build(input(settings(), &["1", "2"], issues, None));
    let synced_todo = synced.columns[0].count_text.clone();
    assert_ne!(
        shown.columns[0].count_text, synced_todo,
        "the numbers differ before"
    );
    shown.take_totals(synced);
    let cards: usize = shown.columns.iter().map(|column| column.cards.len()).sum();
    assert_eq!(cards, 1);
    assert_eq!(shown.columns[0].count_text, synced_todo);
    assert!(
        shown
            .header
            .points_text
            .ends_with(crate::agile::planning::TOTALS_FROM_SYNC)
    );
}

#[test]
fn an_open_status_change_shows_the_card_in_its_new_lane_with_the_synced_numbers() {
    // Story 8.10: issue 1 is To do in Jira, with an open change to Doing (status 2).
    let mut moving = with_status("1", "1");
    moving.lane_status_id = Some("2".to_owned());
    let issues = vec![moving, with_status("2", "1")];
    let mut shown = SprintBoard::build(input(settings(), &["1", "2"], issues.clone(), None));
    let lane = |board: &SprintBoard, column: usize| -> Vec<String> {
        board.columns[column]
            .cards
            .iter()
            .map(|card| card.id.clone())
            .collect()
    };
    assert_eq!(lane(&shown, 0), ["2"]);
    assert_eq!(lane(&shown, 1), ["1"], "the card is in its new lane");
    let synced_issues: Vec<AgileIssue> = issues
        .into_iter()
        .map(|mut one| {
            one.lane_status_id = None;
            one
        })
        .collect();
    let synced = SprintBoard::build(input(settings(), &["1", "2"], synced_issues, None));
    let synced_todo = synced.columns[0].count_text.clone();
    shown.take_totals(synced);
    assert_eq!(
        shown.columns[0].count_text, synced_todo,
        "the counts are what Jira last said"
    );
    assert_eq!(lane(&shown, 1), ["1"]);
}
