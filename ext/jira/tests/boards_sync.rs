//! The board sync end to end (story 7.1), part 1: what is asked for and when, what is saved, limits,
//! lists that move or contradict each other, boards that disappear, and failures at every page and
//! every save step. The engine, the client and the store run against the fake Jira on a local
//! socket (`tests/common/fake_boards.rs`). Written, not run.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use jira::boards_view::{BoardRefreshOutcome, WantedOutcome};
use jira::store::StoreError;
use jira::store::boards::read::{EstimateState, IssueSource, ListState};
use jira::store::boards::{BoardState, BoardStep, DATA_STEPS, LIST_STEPS};

use common::board_world::*;
use common::fake_boards::{BoardFail, FakeBoard};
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

// ---- what is asked for -------------------------------------------------------------------------

#[test]
fn a_full_sync_reads_the_board_list_of_each_project_and_no_board_that_is_not_wanted() {
    let (w, moving) = scene();
    let opened = synced(&w, &moving);
    let paths = board_paths(&w);
    assert_eq!(paths.len(), 1, "{paths:?}");
    assert!(
        paths[0].starts_with("/rest/agile/1.0/board?projectKeyOrId=APP&startAt=0&maxResults=50"),
        "{}",
        paths[0]
    );
    let read = opened.engine.list_boards("APP").unwrap();
    assert_eq!(read.list_state, ListState::Listed);
    assert_eq!(read.wanted_limit, 5);
    let seen: Vec<_> = read
        .boards
        .iter()
        .map(|b| (b.id, b.kind.as_str(), b.state, b.wanted))
        .collect();
    assert_eq!(
        seen,
        [
            (1, "scrum", BoardState::Unknown, false),
            (2, "kanban", BoardState::Unsupported, false),
            (3, "scrum", BoardState::Unknown, false)
        ]
    );
    let kanban = read.boards[1].text.as_deref().unwrap();
    assert!(
        kanban.contains("kanban") && kanban.contains("only boards with sprints"),
        "{kanban}"
    );
    assert_eq!(
        read.boards[0].text, None,
        "nothing to say about a board nobody wants"
    );
    // Nothing of the board data exists yet, and the issue sync is as it was.
    assert_eq!(
        count(opened.engine.store(), "SELECT count(*) FROM board_members"),
        0
    );
    let status = opened.engine.status();
    assert!(status.last_failure.is_none() && !status.paused);
    assert_eq!(status.last_success.unwrap().issues, 4);
}

#[test]
fn a_wanted_board_costs_the_documented_requests_and_is_saved_as_read() {
    let (w, moving) = scene();
    let mut opened = synced(&w, &moving);
    let engine = &opened.engine;
    want(engine, 1);
    let before = (board_paths(&w).len(), requests_to(&w, "/myself"));
    drain(&mut opened.wakes);
    read_now(engine, 1);
    let paths: Vec<String> = board_paths(&w)[before.0..].to_vec();
    let starts = [
        "/rest/agile/1.0/board/1/configuration",
        "/rest/agile/1.0/board/1/sprint?state=active%2Cfuture&",
        "/rest/agile/1.0/board/1/sprint?state=closed&",
        "/rest/software/1.0/board/1/sprint/11/issue?",
        "/rest/software/1.0/board/1/sprint/12/issue?",
        "/rest/software/1.0/board/1/sprint/10/issue?",
        "/rest/software/1.0/board/1/backlog?",
    ];
    assert_eq!(
        paths.len(),
        starts.len(),
        "4 + A + F + C = 7 requests: {paths:?}"
    );
    for (path, start) in paths.iter().zip(starts) {
        assert!(path.starts_with(start), "{path} should start with {start}");
    }
    assert!(
        paths.iter().all(|p| !p.contains("/board/1/issue")),
        "the board-wide list is not read"
    );
    assert_eq!(
        requests_to(&w, "/myself"),
        before.1 + 1,
        "one account check for a step after no sync"
    );
    assert_eq!(
        commits(&drain(&mut opened.wakes)),
        1,
        "one change event after the commit"
    );
    let raw = raw(engine, 1);
    let board = raw.board.clone().unwrap();
    assert_eq!(board.state, BoardState::Ready);
    assert_eq!(
        board.synced_at.as_deref(),
        Some(utc_stamp(NOW_SECS).as_str())
    );
    let sprints: Vec<_> = raw
        .sprints
        .iter()
        .map(|s| (s.id, s.state.as_str()))
        .collect();
    assert_eq!(sprints, [(11, "active"), (12, "future"), (10, "closed")]);
    let lists: Vec<(Option<u32>, Vec<&str>)> = raw
        .lists
        .iter()
        .map(|l| {
            (
                l.sprint_id,
                l.members.iter().map(|m| m.issue_id.as_str()).collect(),
            )
        })
        .collect();
    assert_eq!(
        lists,
        [
            (Some(11), vec!["1", "2", "901"]),
            (Some(12), vec!["3"]),
            (Some(10), vec!["902"]),
            (None, vec!["4", "903"])
        ]
    );
    let source = |id: &str| raw.issues.iter().find(|i| i.id == id).unwrap().source;
    for id in ["1", "2", "3", "4"] {
        assert_eq!(source(id), IssueSource::Synced, "{id}");
    }
    for id in ["901", "902", "903"] {
        assert_eq!(source(id), IssueSource::Board, "{id}");
    }
    // Estimates on this board: every state, and zero is a number.
    let estimate = |id: &str| {
        let member = raw
            .lists
            .iter()
            .flat_map(|l| &l.members)
            .find(|m| m.issue_id == id)
            .unwrap();
        (member.estimate_state, member.estimate)
    };
    assert_eq!(estimate("1"), (EstimateState::Value, Some(3.0)));
    assert_eq!(estimate("2"), (EstimateState::None, None));
    assert_eq!(estimate("901"), (EstimateState::Value, Some(0.0)));
    assert_eq!(estimate("3"), (EstimateState::Invalid, None));
    assert_eq!(estimate("4"), (EstimateState::Unknown, None));
    // The columns keep their order, limits and statuses.
    let columns: Vec<_> = raw
        .columns
        .iter()
        .map(|c| (c.name.as_str(), c.max))
        .collect();
    assert_eq!(
        columns,
        [("To Do", None), ("In Progress", Some(3)), ("Done", None)]
    );
    assert_eq!(raw.columns[0].status_ids, ["10000"]);
    assert_eq!(raw.estimation_field_id.as_deref(), Some(FIELD));
    // The synced issues are untouched, and the board issues are in the list of no view.
    assert_eq!(saved_ids(engine), ["1", "2", "3", "4"]);
    assert_files_clean(&w.data_dir());
}

#[test]
fn with_many_boards_only_the_wanted_ones_are_read_and_at_most_five_can_be_wanted() {
    let (w, moving) = scene();
    w.fake.with(|s| {
        for id in 10..40 {
            s.boards.boards.push(FakeBoard::scrum(id, "APP"));
        }
    });
    let opened = synced(&w, &moving);
    let engine = &opened.engine;
    assert_eq!(board_paths(&w).len(), 1, "33 boards listed, no board read");
    assert_eq!(engine.list_boards("APP").unwrap().boards.len(), 33);
    // A board that nobody wants is never read, also if somebody asks.
    let result = engine.refresh_board(12).unwrap();
    assert_eq!(result.outcome, BoardRefreshOutcome::NotWanted);
    assert!(result.text.is_some());
    engine.join();
    assert_eq!(board_paths(&w).len(), 1);
    // A kanban board cannot be wanted.
    let kanban = engine.set_board_wanted(2, true).unwrap();
    assert_eq!(kanban.outcome, WantedOutcome::Unsupported);
    assert!(kanban.text.unwrap().contains("not supported"));
    for id in 10..15 {
        want(engine, id);
    }
    let sixth = engine.set_board_wanted(15, true).unwrap();
    assert_eq!(sixth.outcome, WantedOutcome::TooMany);
    assert!(sixth.text.unwrap().contains('5'));
    assert_eq!(
        engine.set_board_wanted(999, true).unwrap().outcome,
        WantedOutcome::NoSuchBoard
    );
    // Refreshing a wanted board reads every due board, not only the asked one: the other four
    // wanted boards were never read, so they go at once. Boards nobody wants are never read.
    read_now(engine, 10);
    read_now(engine, 11);
    assert_eq!(board_count(&w, "/configuration"), 6);
    assert_eq!(board_count(&w, "/board/10/configuration"), 1);
    assert_eq!(board_count(&w, "/board/11/configuration"), 2);
    for id in 12..15 {
        assert_eq!(
            board_count(&w, &format!("/board/{id}/configuration")),
            1,
            "board {id} was due once, and not read again"
        );
    }
    assert_eq!(board_count(&w, "/board/16/"), 0);
}

#[test]
fn a_wanted_board_is_read_after_a_delta_at_most_every_five_minutes() {
    let (w, moving) = scene();
    let opened = open(&w, &moving);
    let engine = &opened.engine;
    engine.enable_schedule();
    let step = |engine: &Arc<jira::sync::engine::Engine>| {
        engine.tick();
        engine.join();
    };
    step(engine); // the launch sync: full, and the board list
    want(engine, 1);
    assert_eq!(
        board_count(&w, "/configuration"),
        0,
        "wanting a board reads nothing"
    );
    advance(&moving, &w.fake, 30);
    step(engine); // a delta, and the board that was never read
    assert_eq!(delta_jqls(&w.fake).len(), 1);
    assert_eq!(board_count(&w, "/board/1/configuration"), 1);
    advance(&moving, &w.fake, 30);
    step(engine);
    assert_eq!(delta_jqls(&w.fake).len(), 2);
    assert_eq!(
        board_count(&w, "/board/1/configuration"),
        1,
        "30 seconds after: not yet"
    );
    advance(&moving, &w.fake, 240);
    step(engine);
    assert_eq!(
        board_count(&w, "/board/1/configuration"),
        1,
        "270 seconds after: not yet"
    );
    advance(&moving, &w.fake, 30);
    step(engine);
    assert_eq!(
        board_count(&w, "/board/1/configuration"),
        2,
        "300 seconds after: again"
    );
    // A person's request does not wait for the five minutes.
    let before = board_count(&w, "/board/1/configuration");
    read_now(engine, 1);
    assert_eq!(board_count(&w, "/board/1/configuration"), before + 1);
    // A delta that finds nothing due sends no board request at all.
    advance(&moving, &w.fake, 30);
    let total = board_paths(&w).len();
    step(engine);
    assert_eq!(board_paths(&w).len(), total);
    // The list is read after a full sync only.
    let lists = board_count(&w, "board?projectKeyOrId");
    assert_eq!(lists, 1);
    advance(&moving, &w.fake, 1800);
    step(engine);
    assert_eq!(board_count(&w, "board?projectKeyOrId"), 2);
}

// ---- a board failure is the board's, and every failure keeps the old data -----------------------

#[test]
fn a_board_failure_never_fails_or_changes_the_issue_sync() {
    let (w, moving) = scene();
    // The list fails during the first full sync.
    w.fake.with(|s| {
        s.boards
            .fail
            .push(fail_board("board?projectKeyOrId", 0, 500))
    });
    let opened = open(&w, &moving);
    let mut opened = opened;
    sync(&opened.engine);
    let status = opened.engine.status();
    assert!(status.last_failure.is_none(), "{:?}", status.last_failure);
    assert!(!status.paused && !status.queued && status.next_try_text.is_none());
    assert_eq!(status.last_success.as_ref().unwrap().issues, 4);
    assert!(!status.needs_full_sync, "the sync counts as done");
    assert_eq!(saved_ids(&opened.engine), ["1", "2", "3", "4"]);
    assert_eq!(
        commits(&drain(&mut opened.wakes)),
        1,
        "the sync's commit only"
    );
    let read = opened.engine.list_boards("APP").unwrap();
    assert_eq!(read.list_state, ListState::Failed);
    assert!(read.list_text.unwrap().contains("failed"));
    // A failed board read changes the sync's state in no way.
    sync(&opened.engine);
    want(&opened.engine, 1);
    let before = opened.engine.status();
    w.fake
        .with(|s| s.boards.fail.push(fail_board("/configuration", 0, 500)));
    read_now(&opened.engine, 1);
    let after = opened.engine.status();
    assert_eq!(before.last_failure, after.last_failure);
    assert_eq!(before.last_success, after.last_success);
    assert_eq!(
        (before.paused, before.queued, before.next_try_text),
        (after.paused, after.queued, after.next_try_text)
    );
    let board = raw(&opened.engine, 1).board.unwrap();
    assert_eq!(board.problem.as_deref(), Some("status"));
    assert!(board.text.unwrap().contains("failed"));
}

#[test]
fn a_failure_at_every_page_of_every_list_keeps_the_old_data_with_its_age() {
    let (w, moving) = scene();
    w.fake.with(|s| s.boards.page_size = 1);
    let opened = synced(&w, &moving);
    let engine = &opened.engine;
    want(engine, 1);
    let start = board_paths(&w).len();
    read_now(engine, 1);
    let total = board_paths(&w).len() - start;
    assert!(total > 7, "pages of one item make more requests: {total}");
    let clean = data_dump(engine.store());
    let age = raw(engine, 1).board.unwrap().synced_at;
    advance(&moving, &w.fake, 600);
    for page in 0..total {
        // The data in Jira changed, so a read that worked would save something else.
        w.fake.with(|s| {
            s.boards.boards[0]
                .sprint_issues
                .entry(10)
                .or_default()
                .push("903".to_owned());
            s.boards.fail.push(fail_board("1.0/board/1", page, 500));
        });
        read_now(engine, 1);
        assert_eq!(
            data_dump(engine.store()),
            clean,
            "failure at request {page}"
        );
        let board = raw(engine, 1).board.unwrap();
        assert_eq!(board.problem.as_deref(), Some("status"), "request {page}");
        assert_eq!(board.synced_at, age, "the data keeps its age");
        w.fake.with(|s| {
            s.boards.boards[0]
                .sprint_issues
                .get_mut(&10)
                .unwrap()
                .retain(|id| id != "903");
        });
    }
    // Without a failure the same read works, and the problem goes.
    w.fake.with(|s| {
        s.boards.boards[0]
            .sprint_issues
            .get_mut(&10)
            .unwrap()
            .push("903".to_owned());
    });
    read_now(engine, 1);
    assert_ne!(data_dump(engine.store()), clean);
    assert_eq!(raw(engine, 1).board.unwrap().problem, None);
}

#[test]
fn a_failure_at_every_save_step_changes_nothing() {
    let (w, moving) = scene();
    let target: Arc<Mutex<Option<BoardStep>>> = Arc::default();
    let mut options = moving_options(&moving);
    let seen = target.clone();
    options.board_hook = Some(Arc::new(move |step| {
        if *seen.lock().unwrap() == Some(step) {
            Err(StoreError::Injected(format!("{step:?}")))
        } else {
            Ok(())
        }
    }));
    // The list save fails at each of its steps during a full sync: the sync is not touched.
    for step in LIST_STEPS {
        let opened = w.open(options.clone());
        *target.lock().unwrap() = Some(step);
        sync(&opened.engine);
        assert!(opened.engine.status().last_failure.is_none(), "{step:?}");
        assert_eq!(saved_ids(&opened.engine), ["1", "2", "3", "4"], "{step:?}");
        let read = opened.engine.list_boards("APP").unwrap();
        assert!(
            read.boards.is_empty(),
            "{step:?}: nothing of the list was saved"
        );
        *target.lock().unwrap() = None;
        drop(opened);
    }
    let opened = w.open(options);
    sync(&opened.engine);
    let engine = &opened.engine;
    assert_eq!(engine.list_boards("APP").unwrap().boards.len(), 3);
    want(engine, 1);
    read_now(engine, 1);
    let clean = data_dump(engine.store());
    w.fake.with(|s| {
        s.boards.boards[0]
            .sprint_issues
            .get_mut(&10)
            .unwrap()
            .push("903".to_owned())
    });
    for step in DATA_STEPS {
        *target.lock().unwrap() = Some(step);
        read_now(engine, 1);
        assert_eq!(data_dump(engine.store()), clean, "{step:?}");
        assert_eq!(
            raw(engine, 1).board.unwrap().problem.as_deref(),
            Some("reply"),
            "{step:?}"
        );
    }
    *target.lock().unwrap() = None;
    read_now(engine, 1);
    assert_ne!(data_dump(engine.store()), clean);
}

// ---- lists that move or contradict each other ------------------------------------------------------

#[test]
fn a_list_that_moved_is_read_again_and_a_list_that_keeps_moving_keeps_the_old_data() {
    let (w, moving) = scene();
    w.fake.with(|s| s.boards.page_size = 1);
    let opened = synced(&w, &moving);
    let engine = &opened.engine;
    want(engine, 1);
    read_now(engine, 1);
    let clean = data_dump(engine.store());
    advance(&moving, &w.fake, 600);
    w.fake.with(|s| {
        s.boards.boards[0]
            .sprint_issues
            .get_mut(&10)
            .unwrap()
            .push("903".to_owned())
    });
    // Sprint 11 repeats an item on every page: it moves on the first read and on both re-reads.
    w.fake.with(|s| {
        s.boards.repeat_on.insert("/sprint/11/issue".to_owned());
        s.boards.requests.clear();
    });
    read_now(engine, 1);
    assert_eq!(
        board_count(&w, "/sprint/11/issue?"),
        3 * 3,
        "3 reads of 3 pages: no more than 2 re-reads"
    );
    assert_eq!(
        board_count(&w, "/sprint/12/issue?"),
        0,
        "no later list is asked for"
    );
    assert_eq!(data_dump(engine.store()), clean);
    assert_eq!(
        raw(engine, 1).board.unwrap().problem.as_deref(),
        Some("moved")
    );
    // It settles after the first read: the board is saved.
    advance(&moving, &w.fake, 600);
    w.fake.with(|s| {
        s.boards.requests.clear();
        s.boards.on_request = Some(Arc::new(|state, path, _| {
            if path.contains("/sprint/11/issue") && path.contains("nextPageToken=p2") {
                state.boards.repeat_on.clear();
            }
        }));
    });
    read_now(engine, 1);
    assert_eq!(board_count(&w, "/sprint/11/issue?"), 3 + 3, "one re-read");
    assert_ne!(data_dump(engine.store()), clean);
    assert_eq!(raw(engine, 1).board.unwrap().problem, None);
}

#[test]
fn lists_that_contradict_each_other_are_read_again_once_and_then_keep_the_old_data() {
    let (w, moving) = scene();
    let opened = synced(&w, &moving);
    let engine = &opened.engine;
    want(engine, 1);
    read_now(engine, 1);
    let clean = data_dump(engine.store());
    advance(&moving, &w.fake, 600);
    // Issue 1 is in the active sprint and in the backlog.
    w.fake.with(|s| {
        s.boards.boards[0].backlog.push("1".to_owned());
        s.boards.requests.clear();
    });
    read_now(engine, 1);
    assert_eq!(
        board_count(&w, "/backlog?"),
        2,
        "the lists were read again once"
    );
    assert_eq!(board_count(&w, "/sprint/11/issue?"), 2);
    assert_eq!(data_dump(engine.store()), clean);
    assert_eq!(
        raw(engine, 1).board.unwrap().problem.as_deref(),
        Some("contradiction")
    );
    // Jira settles while the lists are read again: the second read agrees.
    advance(&moving, &w.fake, 600);
    let age = raw(engine, 1).board.unwrap().synced_at;
    let backlog_reads = Arc::new(AtomicUsize::new(0));
    let reads = backlog_reads.clone();
    w.fake.with(|s| {
        s.boards.requests.clear();
        s.boards.on_request = Some(Arc::new(move |state, path, _| {
            if path.contains("/backlog?") && reads.fetch_add(1, Ordering::SeqCst) == 1 {
                state.boards.boards[0].backlog.retain(|id| id != "1");
            }
        }));
    });
    read_now(engine, 1);
    assert_eq!(board_count(&w, "/backlog?"), 2);
    let board = raw(engine, 1).board.unwrap();
    assert_eq!(board.problem, None, "the second read agreed");
    assert_ne!(board.synced_at, age, "and it was saved");
    // An issue that two OPEN sprints both list is a contradiction too.
    advance(&moving, &w.fake, 600);
    w.fake.with(|s| {
        s.boards.on_request = None;
        s.boards.boards[0]
            .sprint_issues
            .get_mut(&12)
            .unwrap()
            .push("2".to_owned());
    });
    let again = data_dump(engine.store());
    read_now(engine, 1);
    assert_eq!(data_dump(engine.store()), again);
    assert_eq!(
        raw(engine, 1).board.unwrap().problem.as_deref(),
        Some("contradiction")
    );
    // A closed sprint may share an issue with the backlog: it is no contradiction.
    advance(&moving, &w.fake, 600);
    w.fake.with(|s| {
        s.boards.boards[0]
            .sprint_issues
            .get_mut(&12)
            .unwrap()
            .retain(|id| id != "2");
    });
    read_now(engine, 1);
    assert_eq!(raw(engine, 1).board.unwrap().problem, None);
}
