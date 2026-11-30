//! The board sync end to end (story 7.1), part 3: limits, closed sprints, an issue on two boards, and
//! boards that disappear. The engine, the client and the store run against the fake Jira on a local
//! socket (`tests/common/fake_boards.rs`). Written, not run.

mod common;

use jira::store::boards::BoardState;
use jira::store::boards::read::ListState;
use jira::sync::boards::{CLOSED_SPRINTS, MAX_BOARD_ISSUES, MAX_OPEN_SPRINTS};

use common::board_world::*;
use common::fake_boards::{BoardFail, FakeBoard, FakeSprint};
use common::fake_jira::*;
use common::world::*;

fn fail_board(contains: &str, skip: usize, status: u16) -> BoardFail {
    BoardFail {
        contains: contains.to_owned(),
        skip,
        remaining: 1,
        status,
        retry_after: None,
    }
}

// ---- limits, closed sprints, shared issues -----------------------------------------------------

#[test]
fn only_the_newest_closed_sprints_are_kept_and_the_state_says_so() {
    let (w, moving) = scene();
    w.fake.with(|s| {
        let board = &mut s.boards.boards[0];
        for n in 0..8u64 {
            let stamp = format!("2026-12-{:02}T10:00:00.000+0000", n + 1);
            board
                .sprints
                .push(FakeSprint::new(100 + n, "closed").completed(&stamp));
            board.sprint_issues.insert(100 + n, vec!["902".to_owned()]);
        }
    });
    let opened = synced(&w, &moving);
    let engine = &opened.engine;
    want(engine, 1);
    read_now(engine, 1);
    let raw = raw(engine, 1);
    let closed: Vec<u32> = raw
        .sprints
        .iter()
        .filter(|s| s.state == "closed")
        .map(|s| s.id)
        .collect();
    // Sprint 10 was completed on 2027-01-01, so it is the newest. Then 107, 106, 105 and 104.
    assert_eq!(closed, [10, 107, 106, 105, 104]);
    assert_eq!(closed.len(), CLOSED_SPRINTS);
    assert!(raw.closed_more);
    assert!(raw.closed_text.unwrap().contains('5'));
    assert_eq!(
        board_count(&w, "/sprint/103/issue"),
        0,
        "no issue list of an older sprint"
    );
    assert_eq!(board_count(&w, "/sprint/104/issue"), 1);
    // A sprint with no dates says so, and has no made-up days left.
    let active = raw.sprints.iter().find(|s| s.id == 11).unwrap();
    assert_eq!(active.dates_text, "This sprint has no dates.");
    assert!(active.start.is_none() && active.start_text.is_none());
    let done = raw.sprints.iter().find(|s| s.id == 10).unwrap();
    assert!(
        done.complete_text.as_deref().unwrap().starts_with("Jan 1"),
        "{:?}",
        done.complete_text
    );
}

#[test]
fn a_board_with_too_many_sprints_or_issues_is_not_read_and_keeps_its_data() {
    let (w, moving) = scene();
    let opened = synced(&w, &moving);
    let engine = &opened.engine;
    want(engine, 1);
    read_now(engine, 1);
    let clean = data_dump(engine.store());
    advance(&moving, &w.fake, 600);
    w.fake.with(|s| {
        let board = &mut s.boards.boards[0];
        for n in 0..=MAX_OPEN_SPRINTS as u64 {
            board.sprints.push(FakeSprint::new(200 + n, "future"));
            board.sprint_issues.insert(200 + n, Vec::new());
        }
        s.boards.requests.clear();
    });
    read_now(engine, 1);
    assert_eq!(
        raw(engine, 1).board.unwrap().problem.as_deref(),
        Some("too_many_sprints")
    );
    assert_eq!(board_count(&w, "/issue?"), 0, "no issue list is asked for");
    assert_eq!(data_dump(engine.store()), clean);
    // More issues than the limit on the lists.
    advance(&moving, &w.fake, 600);
    w.fake.with(|s| {
        s.boards.boards[0].sprints.retain(|sprint| sprint.id < 200);
        let extra = MAX_BOARD_ISSUES + 1;
        let ids: Vec<String> = (0..extra).map(|n| format!("{}", 10_000 + n)).collect();
        for id in &ids {
            s.issues
                .push(FakeIssue::new(id, &format!("BRD-{id}"), "BRD"));
        }
        s.boards.boards[0].backlog = ids;
    });
    read_now(engine, 1);
    assert_eq!(
        raw(engine, 1).board.unwrap().problem.as_deref(),
        Some("too_big")
    );
    assert_eq!(data_dump(engine.store()), clean);
}

#[test]
fn an_issue_on_two_boards_has_its_own_order_and_estimate_on_each() {
    let (w, moving) = scene();
    w.fake.with(|s| {
        let mut two =
            FakeBoard::scrum(3, "APP").with_sprint(FakeSprint::new(31, "active"), &["901", "1"]);
        two.estimate = Some("customfield_10077".to_owned());
        s.boards.boards[2] = two;
        s.boards
            .estimates
            .insert((3, "901".to_owned()), serde_json::json!(8));
    });
    let opened = synced(&w, &moving);
    let engine = &opened.engine;
    want(engine, 1);
    want(engine, 3);
    read_now(engine, 1);
    read_now(engine, 3);
    let order = |board: u32| -> Vec<String> {
        raw(engine, board).lists[0]
            .members
            .iter()
            .map(|m| m.issue_id.clone())
            .collect()
    };
    assert_eq!(order(1), ["1", "2", "901"]);
    assert_eq!(order(3), ["901", "1"]);
    let estimate = |board: u32, id: &str| {
        let raw = raw(engine, board);
        let member = raw
            .lists
            .iter()
            .flat_map(|l| &l.members)
            .find(|m| m.issue_id == id)
            .unwrap();
        member.estimate
    };
    assert_eq!(estimate(1, "901"), Some(0.0));
    assert_eq!(estimate(3, "901"), Some(8.0));
    assert_eq!(estimate(1, "1"), Some(3.0));
    assert_eq!(
        estimate(3, "1"),
        None,
        "this board's field has no value for it"
    );
    assert_eq!(
        count(
            engine.store(),
            "SELECT count(*) FROM board_issues WHERE id = '901'"
        ),
        1
    );
}

// ---- boards that disappear ------------------------------------------------------------------------

#[test]
fn a_board_that_jira_stops_listing_is_kept_with_its_data_and_deleted_after_seven_days() {
    let (w, moving) = scene();
    let opened = synced(&w, &moving);
    let engine = &opened.engine;
    want(engine, 1);
    read_now(engine, 1);
    let clean = data_dump(engine.store());
    // Jira lists only board 3 from now on.
    w.fake.with(|s| s.boards.boards.retain(|b| b.id == 3));
    advance(&moving, &w.fake, 60);
    sync(engine);
    let read = engine.list_boards("APP").unwrap();
    let ids: Vec<_> = read.boards.iter().map(|b| (b.id, b.not_listed)).collect();
    assert_eq!(ids, [(1, true), (2, true), (3, false)]);
    // Board 1 is wanted, so "Sync now" read it at once: Jira says 404, and the words say both.
    let text = read.boards[0].text.as_deref().unwrap();
    assert!(
        text.contains("no longer lists") && text.contains("404"),
        "{text}"
    );
    let text = read.boards[1].text.as_deref().unwrap();
    assert!(
        text.contains("kanban"),
        "an unsupported board says so first: {text}"
    );
    assert_eq!(
        data_dump(engine.store()),
        clean,
        "the data of board 1 is kept"
    );
    // The user wants it: reading it says 404. The data stays, with its age and the reason.
    read_now(engine, 1);
    let board = raw(engine, 1).board.unwrap();
    assert_eq!(board.state, BoardState::NotAvailable);
    assert!(board.text.unwrap().contains("404"));
    assert_eq!(data_dump(engine.store()), clean);
    // Eight days later the board that nobody wants (2) is gone, and the wanted one (1) stays.
    advance(&moving, &w.fake, 8 * 86_400);
    sync(engine);
    let ids: Vec<u32> = engine
        .list_boards("APP")
        .unwrap()
        .boards
        .iter()
        .map(|b| b.id)
        .collect();
    assert_eq!(ids, [1, 3]);
    // Board 2 is gone, so its row is gone too: everything else is unchanged.
    let kept: String = clean
        .lines()
        .filter(|line| *line != "2:-")
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(
        data_dump(engine.store()),
        kept,
        "the wanted board keeps everything"
    );
    // Not wanted any more: the next complete list without it deletes it, with its board issues.
    engine.set_board_wanted(1, false).unwrap();
    sync(engine);
    let ids: Vec<u32> = engine
        .list_boards("APP")
        .unwrap()
        .boards
        .iter()
        .map(|b| b.id)
        .collect();
    assert_eq!(ids, [3]);
    assert_eq!(
        count(engine.store(), "SELECT count(*) FROM board_members"),
        0
    );
    assert_eq!(
        count(engine.store(), "SELECT count(*) FROM board_issues"),
        0
    );
}

#[test]
fn a_list_that_failed_marks_and_deletes_nothing() {
    let (w, moving) = scene();
    let opened = synced(&w, &moving);
    let engine = &opened.engine;
    w.fake.with(|s| {
        s.boards.boards.clear();
        s.boards
            .fail
            .push(fail_board("board?projectKeyOrId", 0, 500));
    });
    advance(&moving, &w.fake, 8 * 86_400);
    sync(engine);
    let read = engine.list_boards("APP").unwrap();
    assert_eq!(read.list_state, ListState::Failed);
    assert_eq!(read.boards.len(), 3);
    assert!(read.boards.iter().all(|b| !b.not_listed));
    // A 403 and a 404 for the list are the same: the boards are kept, with the reason in words.
    for (status, word) in [(403, "403"), (404, "404")] {
        advance(&moving, &w.fake, 60);
        w.fake.with(|s| {
            s.boards
                .fail
                .push(fail_board("board?projectKeyOrId", 0, status))
        });
        sync(engine);
        let read = engine.list_boards("APP").unwrap();
        assert_eq!(read.boards.len(), 3);
        assert!(read.list_text.unwrap().contains(word));
    }
}
