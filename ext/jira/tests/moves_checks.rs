//! The checks before a move is sent (story 8.4, rule 5): fresh reads, complete lists, an open
//! target sprint that the board shows, issues still in the place where they were seen. Every one of
//! them sends nothing and saves nothing. NONE OF THESE TESTS HAS BEEN RUN.

mod common;

use jira::moves_view::{IssueMoveRequest, MoveAnswer, MoveOutcome};
use jira::pending::move_words;
use jira::sync::open::Opened;

use common::block_on;
use common::board_world::{raw, read_now, want};
use common::fake_boards::{BoardFail, FakeBoard, FakeSprint};
use common::fake_moves::*;
use common::world::*;

fn go(opened: &Opened, request: IssueMoveRequest) -> MoveAnswer {
    block_on(opened.engine.move_issues(request))
}

/// What a refusal must not change: the requests sent and the rows saved before it was tried. A
/// test takes one before its first attempt, so that it also works after an earlier move.
fn snapshot(w: &World, opened: &Opened, wire: &Wire) -> (usize, usize) {
    (wire.count(), rows(w, &opened.engine).rows.len())
}

/// A refusal that sent nothing and saved nothing: the counts and rows are as they were before.
fn refused(
    w: &World,
    opened: &Opened,
    wire: &Wire,
    answer: &MoveAnswer,
    words: jira::pending::Words,
    before: (usize, usize),
) {
    assert_eq!(answer.outcome, MoveOutcome::NotSent, "{answer:?}");
    assert_eq!(answer.title, words.title, "{answer:?}");
    assert!(answer.issues.iter().all(|r| r.title == words.title));
    assert!(!answer.unavailable);
    assert_eq!(wire.count(), before.0, "nothing was sent");
    assert_eq!(
        rows(w, &opened.engine).rows.len(),
        before.1,
        "nothing was saved"
    );
}

fn to_sprint(to: &str, issues: &[String], after: Option<&str>) -> IssueMoveRequest {
    ask(1, issues, "backlog", to, None, after)
}

fn world() -> (World, Opened, std::sync::Arc<Wire>) {
    // Backlog 10 11 12 13. Sprint 11 and sprint 12 are empty.
    move_world(options(), 4, 4)
}

#[test]
fn the_account_is_read_again_and_a_different_one_stops_the_move() {
    let (w, opened, wire) = world();
    // The first move works, and `ready` keeps its checked client for five minutes.
    assert_eq!(
        go(&opened, to_sprint("sprint-12", &ids(10, 1), None)).outcome,
        MoveOutcome::Done
    );
    w.fake.with(|s| s.account_id = "acc-other".to_owned());
    let before = wire.count();
    let answer = go(&opened, to_sprint("sprint-12", &ids(11, 1), None));
    assert_eq!(answer.outcome, MoveOutcome::NotSent, "{answer:?}");
    assert_eq!(answer.title, move_words::account_changed().title);
    assert_eq!(wire.count(), before, "nothing was sent");
    assert!(
        opened.engine.status().last_failure.is_some(),
        "it pauses like a sync does"
    );
}

#[test]
fn a_board_that_is_gone_stops_the_move() {
    let (w, opened, wire) = world();
    w.fake.with(|s| s.boards.boards.clear());
    let before = snapshot(&w, &opened, &wire);
    let answer = go(&opened, to_sprint("sprint-12", &ids(10, 1), None));
    refused(
        &w,
        &opened,
        &wire,
        &answer,
        move_words::board_missing(),
        before,
    );
}

#[test]
fn a_sprint_that_is_closed_missing_or_on_another_board_cannot_be_the_target() {
    let (w, opened, wire) = world();
    w.fake.with(|s| {
        let mut other = FakeBoard::scrum(2, "APP");
        other = other.with_sprint(FakeSprint::new(20, "active"), &[]);
        s.boards.boards.push(other);
    });
    let before = snapshot(&w, &opened, &wire);
    for sprint in ["sprint-10", "sprint-99", "sprint-20"] {
        let answer = go(&opened, to_sprint(sprint, &ids(10, 1), None));
        refused(
            &w,
            &opened,
            &wire,
            &answer,
            move_words::sprint_not_open(),
            before,
        );
    }
}

#[test]
fn an_issue_that_is_not_where_it_was_seen_stops_the_move() {
    let (w, opened, wire) = world();
    let before = snapshot(&w, &opened, &wire);
    // Issue 10 is in the backlog, not in sprint 11.
    let answer = go(
        &opened,
        ask(1, &ids(10, 1), "sprint-11", "sprint-12", None, None),
    );
    refused(
        &w,
        &opened,
        &wire,
        &answer,
        move_words::board_changed(),
        before,
    );
    // It left every list.
    w.fake.with(|s| s.boards.boards[0].backlog.clear());
    let answer = go(&opened, to_sprint("sprint-12", &ids(10, 1), None));
    refused(
        &w,
        &opened,
        &wire,
        &answer,
        move_words::board_changed(),
        before,
    );
    // It came from a sprint that is closed now.
    let answer = go(
        &opened,
        ask(1, &ids(10, 1), "sprint-10", "sprint-12", None, None),
    );
    refused(
        &w,
        &opened,
        &wire,
        &answer,
        move_words::board_changed(),
        before,
    );
}

#[test]
fn an_issue_that_is_in_the_target_place_already_contradicts_the_board() {
    let (w, opened, wire) = world();
    w.fake.with(|s| {
        let board = &mut s.boards.boards[0];
        board
            .sprint_issues
            .insert(12, vec!["10".to_owned(), "11".to_owned()]);
    });
    // Issue 10 is in the backlog AND in sprint 12 (the anchor makes proji read sprint 12).
    let before = snapshot(&w, &opened, &wire);
    let answer = go(&opened, to_sprint("sprint-12", &ids(10, 1), Some("11")));
    refused(
        &w,
        &opened,
        &wire,
        &answer,
        move_words::board_changed(),
        before,
    );
}

#[test]
fn an_anchor_that_is_not_in_the_target_list_stops_the_move() {
    let (w, opened, wire) = world();
    let before = snapshot(&w, &opened, &wire);
    // 99 is nowhere; 13 is in the backlog, not in sprint 12.
    for anchor in ["99", "13"] {
        let answer = go(&opened, to_sprint("sprint-12", &ids(10, 1), Some(anchor)));
        refused(
            &w,
            &opened,
            &wire,
            &answer,
            move_words::anchor_missing(),
            before,
        );
    }
    // A change of order next to an issue of another sprint.
    w.fake.with(|s| {
        let board = &mut s.boards.boards[0];
        board.backlog = ids(10, 2);
        board.sprint_issues.insert(11, ids(12, 2));
    });
    let answer = go(
        &opened,
        ask(1, &ids(12, 1), "sprint-11", "sprint-11", Some("10"), None),
    );
    refused(
        &w,
        &opened,
        &wire,
        &answer,
        move_words::anchor_missing(),
        before,
    );
}

#[test]
fn a_list_that_is_not_complete_sends_nothing() {
    let fail = |contains: &str, status: u16| BoardFail {
        contains: contains.to_owned(),
        skip: 0,
        remaining: 20,
        status,
        retry_after: None,
    };
    // A list of the issues fails.
    let (w, opened, wire) = world();
    w.fake.with(|s| s.boards.fail.push(fail("/backlog", 400)));
    let before = snapshot(&w, &opened, &wire);
    let answer = go(&opened, to_sprint("sprint-12", &ids(10, 1), None));
    refused(&w, &opened, &wire, &answer, move_words::not_read(), before);
    // The second page of a list fails: the first page alone is not the list.
    let (w, opened, wire) = world();
    w.fake.with(|s| {
        s.boards.page_size = 1;
        s.boards.fail.push(fail("nextPageToken", 400));
    });
    let before = snapshot(&w, &opened, &wire);
    let answer = go(&opened, to_sprint("sprint-12", &ids(10, 1), None));
    refused(&w, &opened, &wire, &answer, move_words::not_read(), before);
    // The list of the sprints fails.
    let (w, opened, wire) = world();
    w.fake.with(|s| s.boards.fail.push(fail("/sprint?", 400)));
    let before = snapshot(&w, &opened, &wire);
    let answer = go(&opened, to_sprint("sprint-12", &ids(10, 1), None));
    refused(&w, &opened, &wire, &answer, move_words::not_read(), before);
    // A list that keeps moving while it is read (an item repeats on the second page), also after the
    // two reads again.
    let (w, opened, wire) = world();
    w.fake.with(|s| {
        s.boards.page_size = 1;
        s.boards.repeat_on.insert("/backlog".to_owned());
    });
    let before = snapshot(&w, &opened, &wire);
    let answer = go(&opened, to_sprint("sprint-12", &ids(10, 1), None));
    refused(&w, &opened, &wire, &answer, move_words::not_read(), before);
}

#[test]
fn the_board_data_that_is_saved_is_never_used_instead_of_a_fresh_read() {
    let (w, opened, wire) = world();
    want(&opened.engine, 1);
    read_now(&opened.engine, 1);
    let saved = raw(&opened.engine, 1);
    assert!(
        saved.board.unwrap().synced_at.is_some(),
        "the board data is saved"
    );
    // Jira changes after that: the saved data still says that issue 10 is in the backlog.
    w.fake.with(|s| s.boards.boards[0].backlog.clear());
    let before = snapshot(&w, &opened, &wire);
    let answer = go(&opened, to_sprint("sprint-12", &ids(10, 1), None));
    refused(
        &w,
        &opened,
        &wire,
        &answer,
        move_words::board_changed(),
        before,
    );
}

#[test]
fn an_unreadable_saved_move_stops_every_new_move_because_its_issues_are_not_known() {
    let (w, opened, wire) = world();
    let engine = &opened.engine;
    // A move of [10, 11] is saved and done.
    assert_eq!(
        go(&opened, to_sprint("sprint-12", &ids(10, 2), None)).outcome,
        MoveOutcome::Done
    );
    // Its row can no longer be read. The row names only its first issue (10), but it may hold any.
    outbox(&w, engine)
        .store()
        .write(|tx| {
            tx.execute("UPDATE changes SET kind = ?1", ["{\"t\":\"nope\"}"])?;
            Ok(())
        })
        .unwrap();
    let loaded = rows(&w, engine);
    assert_eq!(
        (loaded.rows.len(), loaded.unreadable.len()),
        (0, 1),
        "the only row is unreadable"
    );
    assert_eq!(loaded.unreadable[0].field, "move");
    assert_eq!(loaded.unreadable[0].issue_id, "10");
    let before = snapshot(&w, &opened, &wire);
    // [11, 12] shares an issue with the damaged row; [13] shares none. Both are stopped, and the
    // stop comes before any read.
    let request = |issues: &[&str], places: &[&str]| IssueMoveRequest {
        board: 1,
        issues: issues.iter().map(|id| (*id).to_owned()).collect(),
        from_places: places.iter().map(|place| (*place).to_owned()).collect(),
        to_place: "sprint-12".to_owned(),
        before: None,
        after: None,
    };
    for one in [
        request(&["11", "12"], &["sprint-12", "backlog"]),
        request(&["13"], &["backlog"]),
    ] {
        let answer = go(&opened, one);
        refused(
            &w,
            &opened,
            &wire,
            &answer,
            move_words::unreadable_move(),
            before,
        );
    }
}

#[test]
fn the_reads_of_a_move_are_the_account_the_board_the_sprints_and_one_list_for_each_place() {
    let (w, opened, wire) = move_world_lists(options(), 6, &ids(10, 2), &ids(12, 2), &ids(14, 2));
    let reads = |from: usize| -> Vec<String> {
        w.server.requests()[from..]
            .iter()
            .filter(|r| r.method == "GET")
            .map(|r| r.path.split('?').next().unwrap().to_owned())
            .collect()
    };
    // From two places to a third, with an anchor: both old lists and the target's list.
    let start = w.server.requests().len();
    let mixed = IssueMoveRequest {
        board: 1,
        issues: vec!["10".to_owned(), "14".to_owned()],
        from_places: vec!["sprint-11".to_owned(), "backlog".to_owned()],
        to_place: "sprint-12".to_owned(),
        before: None,
        after: Some("12".to_owned()),
    };
    let answer = go(&opened, mixed);
    assert_eq!(answer.outcome, MoveOutcome::Done, "{answer:?}");
    assert_eq!(wire.count(), 1);
    assert_eq!(
        reads(start),
        [
            "/rest/api/3/myself",
            "/rest/api/3/myself",
            "/rest/agile/1.0/board/1/configuration",
            "/rest/agile/1.0/board/1/sprint",
            "/rest/software/1.0/board/1/sprint/11/issue",
            "/rest/software/1.0/board/1/backlog",
            "/rest/software/1.0/board/1/sprint/12/issue",
        ]
    );
    // A change of order in one place reads that one list, and the client is kept: one /myself less.
    let start = w.server.requests().len();
    let answer = go(
        &opened,
        ask(1, &ids(13, 1), "sprint-12", "sprint-12", Some("14"), None),
    );
    assert_eq!(answer.outcome, MoveOutcome::Done, "{answer:?}");
    assert_eq!(
        reads(start),
        [
            "/rest/api/3/myself",
            "/rest/agile/1.0/board/1/configuration",
            "/rest/agile/1.0/board/1/sprint",
            "/rest/software/1.0/board/1/sprint/12/issue",
        ]
    );
}

#[test]
fn a_move_to_a_place_with_nobody_in_the_way_still_names_only_digits_and_issue_ids() {
    let (w, opened, wire) = world();
    let _ = go(&opened, to_sprint("sprint-12", &ids(10, 2), None));
    for request in wire.moves() {
        assert!(
            request
                .issues
                .iter()
                .all(|id| id.bytes().all(|b| b.is_ascii_digit()))
        );
    }
    assert_eq!(list_of(&w, "12"), ["10", "11"]);
}

#[test]
fn a_rank_next_to_an_issue_with_an_unclear_move_follows_that_issue_where_jira_has_it_now() {
    // The anchor is not one of the ranked issues, so `refuse_if_open` lets this request start (it names issue 11 only). What protects it is
    // the fresh read of the board: the anchor must be in the target list now (pending/moves.rs `check_before_send`), and Jira ranks
    // relative to the anchor wherever it is, because its rank is one order for every board.
    // 1. The unclear move of 10 DID apply (a lost reply): 10 is in sprint 12 now, so it is not in the backlog list any more.
    let (w, opened, wire) = world();
    wire.script(Rule::applied_but(503));
    assert_eq!(
        go(&opened, to_sprint("sprint-12", &ids(10, 1), None)).outcome,
        MoveOutcome::Unclear
    );
    let before = snapshot(&w, &opened, &wire);
    let answer = go(
        &opened,
        ask(1, &ids(11, 1), "backlog", "backlog", None, Some("10")),
    );
    refused(
        &w,
        &opened,
        &wire,
        &answer,
        move_words::anchor_missing(),
        before,
    );
    // 2. The unclear move of 10 did NOT apply: 10 is still in the backlog, so the rank goes out next to it, and nothing else is sent for 10.
    let (w, opened, wire) = world();
    wire.script(Rule::refuse(503));
    assert_eq!(
        go(&opened, to_sprint("sprint-12", &ids(10, 1), None)).outcome,
        MoveOutcome::Unclear
    );
    let sent = wire.count();
    let answer = go(
        &opened,
        ask(1, &ids(12, 1), "backlog", "backlog", None, Some("10")),
    );
    assert_eq!(answer.outcome, MoveOutcome::Done, "{answer:?}");
    let moves = wire.moves();
    assert_eq!(
        moves.len(),
        sent + 1,
        "one request for the rank, none for 10"
    );
    let last = moves.last().unwrap();
    assert_eq!(last.issues, ids(12, 1));
    assert_eq!(last.after.as_deref(), Some("10"));
    let _ = (&w, &opened);
}
