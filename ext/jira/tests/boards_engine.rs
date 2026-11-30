//! The board sync end to end (story 7.1), part 2: the rules that the board step shares with the
//! issue sync (hold, pause, retry, stop, account check, one runner), 401, 403 and 404, timing on an
//! injected clock, and a restart with no network and no token. The engine, the client and the store
//! run against the fake Jira on a local socket. Written, not run.

mod common;

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use jira::boards_view::BoardRefreshOutcome;
use jira::store::boards::BoardState;
use jira::sync::engine::{Engine, Start};
use jira::sync::open::{open_with, prepare_with};
use jira::sync::status::SyncState;

use common::assert_clean;
use common::board_world::*;
use common::fake_boards::BoardFail;
use common::world::*;

fn fail_board(contains: &str, remaining: u32, status: u16, retry_after: Option<&str>) -> BoardFail {
    BoardFail {
        contains: contains.to_owned(),
        skip: 0,
        remaining,
        status,
        retry_after: retry_after.map(str::to_owned),
    }
}

/// One schedule step, then waits for the worker.
fn step(engine: &Arc<Engine>) {
    engine.tick();
    engine.join();
}

/// Stops the engine and waits for its threads, so that a test leaves none behind.
fn finish(engine: &Arc<Engine>) {
    engine.stop();
    engine.join_all();
}

/// A world where board 1 is wanted and was read once, at the fixed time. The clock is then moved on
/// by ten minutes, so that the board is due again.
fn read_once() -> (World, Moving, jira::sync::open::Opened, String) {
    let (w, moving) = scene();
    let opened = synced(&w, &moving);
    want(&opened.engine, 1);
    read_now(&opened.engine, 1);
    let clean = data_dump(opened.engine.store());
    advance(&moving, &w.fake, 600);
    (w, moving, opened, clean)
}

// ---- 403 and 404 for a board ---------------------------------------------------------------------

#[test]
fn a_403_or_a_404_for_a_board_makes_it_unavailable_in_words_and_keeps_its_data() {
    let (w, _moving, opened, clean) = read_once();
    let engine = &opened.engine;
    let age = raw(engine, 1).board.unwrap().synced_at;
    for (status, state, word) in [
        (403, BoardState::NotPermitted, "403"),
        (404, BoardState::NotAvailable, "404"),
    ] {
        w.fake.with(|s| {
            s.boards
                .fail
                .push(fail_board("/board/1/configuration", 1, status, None))
        });
        read_now(engine, 1);
        let board = raw(engine, 1).board.unwrap();
        assert_eq!(board.state, state);
        let text = board.text.unwrap();
        assert!(
            text.contains(word) && text.contains("Saved data from"),
            "{text}"
        );
        assert_eq!(board.synced_at, age, "the age of the data does not move");
        assert_eq!(data_dump(engine.store()), clean, "{status}");
        let status = engine.status();
        assert!(
            !status.paused && status.last_failure.is_none(),
            "a board 403 or 404 pauses nothing"
        );
        assert_clean(&text);
    }
    // The other boards are not touched, and the board works again when Jira lets it.
    read_now(engine, 1);
    assert_eq!(raw(engine, 1).board.unwrap().state, BoardState::Ready);
    // The issue sync's numbers count only synced issues, not the board issues around.
    assert_eq!(engine.status().last_success.unwrap().issues, 4);
    assert_eq!(engine.status().last_success.unwrap().context_issues, 0);
}

// ---- 401, holds and pauses ------------------------------------------------------------------------

#[test]
fn a_simple_board_is_read_and_one_with_no_sprints_says_so_and_keeps_its_data() {
    let (w, moving) = scene();
    w.fake
        .with(|s| s.boards.boards[0].kind = "simple".to_owned());
    let opened = synced(&w, &moving);
    let engine = &opened.engine;
    want(engine, 1);
    read_now(engine, 1);
    let board = raw(engine, 1).board.unwrap();
    assert_eq!(board.state, BoardState::Ready);
    let age = board.synced_at;
    assert!(age.is_some());
    advance(&moving, &w.fake, 600);
    w.fake.with(|s| {
        s.boards
            .fail
            .push(fail_board("/board/1/sprint", 1, 400, None))
    });
    read_now(engine, 1);
    let board = raw(engine, 1).board.unwrap();
    assert_eq!(board.problem.as_deref(), Some("no_sprints"));
    assert!(board.text.unwrap().contains("may not use them"));
    assert_eq!(board.synced_at, age, "the saved data and its age stay");
    assert!(engine.status().last_failure.is_none());
    finish(engine);
}

#[test]
fn a_401_in_a_board_step_pauses_every_automatic_request_until_a_manual_sync_works() {
    let (w, moving, opened, _) = read_once();
    let engine = &opened.engine;
    engine.enable_schedule();
    // Run the overdue delta sync first: while a sync is overdue the board step gives way, so the
    // 401 below would never be seen. The board is read again with the same data, under a new time.
    step(engine);
    let clean = data_dump(engine.store());
    w.fake.with(|s| {
        s.boards
            .fail
            .push(fail_board("/board/1/configuration", 1, 401, None))
    });
    read_now(engine, 1);
    let status = engine.status();
    assert!(status.paused, "401 pauses automatic syncs, as in a sync");
    assert!(status.paused_text.unwrap().contains("Sync now"));
    assert!(
        status.last_failure.is_none(),
        "it is not a failure of the issue sync"
    );
    assert_eq!(data_dump(engine.store()), clean);
    let board = raw(engine, 1).board.unwrap();
    assert_eq!(
        board.problem, None,
        "a sign-in problem is not the board's problem"
    );
    // Nothing runs by itself while paused: no sync and no board request.
    let total = w.server.requests().len();
    advance(&moving, &w.fake, 3600);
    step(engine);
    assert_eq!(w.server.requests().len(), total);
    // A person's request may try.
    read_now(engine, 1);
    assert!(w.server.requests().len() > total);
    // A manual sync that works ends the pause.
    assert_eq!(sync(engine), Start::Started);
    assert!(!engine.status().paused);
}

#[test]
fn a_wait_that_jira_asks_for_holds_every_request_and_the_board_is_read_after_it() {
    let (w, moving, opened, clean) = read_once();
    let engine = &opened.engine;
    w.fake.with(|s| {
        s.boards
            .fail
            .push(fail_board("/board/1/configuration", 1, 429, Some("120")))
    });
    read_now(engine, 1);
    let status = engine.status();
    assert!(status.next_try_text.is_some(), "the hold is shown");
    assert!(
        status.last_failure.is_none(),
        "the board step sets no failure"
    );
    assert_eq!(data_dump(engine.store()), clean);
    // During the hold nothing goes out: not a board, not a sync, not even a manual one.
    let total = w.server.requests().len();
    let asked = engine.refresh_board(1).unwrap();
    assert_eq!(asked.outcome, BoardRefreshOutcome::Queued);
    assert!(asked.text.is_some());
    assert_eq!(engine.start_full_sync().unwrap(), Start::Queued);
    engine.join();
    assert_eq!(
        w.server.requests().len(),
        total,
        "no request during the hold"
    );
    // After the hold the board is read again, and the queued full sync runs by itself.
    // The asks during the hold started the real schedule thread, and it can see the end of the hold
    // before this tick does. So this test checks what happens, whoever starts it.
    advance(&moving, &w.fake, 121);
    engine.tick();
    wait_for(
        "the queued sync to end and the board to be read again",
        || {
            let status = engine.status();
            !status.queued && status.state == SyncState::Idle && data_dump(engine.store()) != clean
        },
    );
    assert!(w.server.requests().len() > total);
    finish(engine);
}

#[test]
fn a_short_retry_after_is_waited_for_inside_the_request_and_the_board_is_saved() {
    let (w, moving) = scene();
    let waits: Arc<Mutex<Vec<Duration>>> = Arc::default();
    let seen = waits.clone();
    let mut options = moving_options(&moving);
    let mut retry = jira::api::Retry::standard(options.clock.clone().unwrap());
    retry.sleep = Arc::new(move |wait| {
        seen.lock().unwrap().push(wait);
        Box::pin(async {})
    });
    options.retry = Some(retry);
    let opened = w.open(options);
    sync(&opened.engine);
    want(&opened.engine, 1);
    w.fake.with(|s| {
        s.boards
            .fail
            .push(fail_board("/sprint/11/issue", 1, 503, Some("7")))
    });
    read_now(&opened.engine, 1);
    assert_eq!(*waits.lock().unwrap(), [Duration::from_secs(7)]);
    assert_eq!(
        board_count(&w, "/sprint/11/issue?"),
        2,
        "the same request, tried again"
    );
    let board = raw(&opened.engine, 1).board.unwrap();
    assert_eq!((board.state, board.problem), (BoardState::Ready, None));
}

#[test]
fn a_failed_board_is_not_tried_again_for_five_minutes_so_nothing_loops() {
    let (w, moving) = scene();
    let opened = open(&w, &moving);
    let engine = &opened.engine;
    engine.enable_schedule();
    step(engine);
    want(engine, 1);
    w.fake.with(|s| {
        s.boards
            .fail
            .push(fail_board("/board/1/configuration", 1000, 500, None))
    });
    // A delta every 30 seconds for nine and a half minutes: the board is tried twice, not 19 times.
    for _ in 0..19 {
        advance(&moving, &w.fake, 30);
        step(engine);
    }
    assert_eq!(delta_jqls(&w.fake).len(), 19);
    assert_eq!(board_count(&w, "/board/1/configuration"), 2);
    assert!(engine.status().last_failure.is_none());
    assert!(!engine.status().paused);
}

// ---- the account, stop, one runner, timing ------------------------------------------------------------

#[test]
fn another_account_stops_the_step_pauses_and_saves_nothing() {
    let (w, _moving, opened, clean) = read_once();
    let engine = &opened.engine;
    w.fake.with(|s| s.account_id = "acc-OTHER".to_owned());
    let boards = board_paths(&w).len();
    read_now(engine, 1);
    assert_eq!(
        board_paths(&w).len(),
        boards,
        "no board request goes out for another account"
    );
    let status = engine.status();
    assert!(status.paused);
    assert!(status.paused_text.unwrap().contains("another Jira account"));
    assert_eq!(data_dump(engine.store()), clean);
}

#[test]
fn a_stop_during_a_board_read_saves_nothing_and_is_no_failure() {
    let (w, _moving, opened, clean) = read_once();
    let engine = opened.engine.clone();
    let stop: Arc<Mutex<Option<Arc<Engine>>>> = Arc::new(Mutex::new(Some(engine.clone())));
    w.fake.with(|s| {
        s.boards.boards[0]
            .sprint_issues
            .get_mut(&10)
            .unwrap()
            .push("903".to_owned());
        s.boards.requests.clear();
        s.boards.on_request = Some(Arc::new(move |_, _, index| {
            if index == 3
                && let Some(engine) = stop.lock().unwrap().as_ref()
            {
                engine.stop();
            }
        }));
    });
    let result = engine.refresh_board(1).unwrap();
    assert_eq!(result.outcome, BoardRefreshOutcome::Started);
    engine.join_all();
    assert_eq!(data_dump(engine.store()), clean);
    assert_eq!(
        raw(&engine, 1).board.unwrap().problem,
        None,
        "quitting is not a failure"
    );
    assert!(engine.status().last_failure.is_none());
    assert!(board_paths(&w).len() < 7, "the read ended at once");
    // After a stop nothing starts any more.
    assert_eq!(
        engine.refresh_board(1).unwrap().outcome,
        BoardRefreshOutcome::Stopped
    );
}

#[test]
fn a_manual_sync_pressed_during_a_board_read_waits_for_one_request_not_for_the_board() {
    let (w, _moving, opened, _clean) = read_once();
    let engine = opened.engine.clone();
    let handle = engine.clone();
    let pressed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (flag, answer) = (pressed.clone(), Arc::new(Mutex::new(None)));
    let slot = answer.clone();
    w.fake.with(|s| {
        s.boards.requests.clear();
        s.boards.on_request = Some(Arc::new(move |_, _, index| {
            if index == 2 && !flag.swap(true, Ordering::SeqCst) {
                *slot.lock().unwrap() = Some(handle.start_full_sync().unwrap());
            }
        }));
    });
    let fulls = full_syncs(&w);
    let result = engine.refresh_board(1).unwrap();
    assert_eq!(result.outcome, BoardRefreshOutcome::Started);
    engine.join();
    assert_eq!(
        *answer.lock().unwrap(),
        Some(Start::Queued),
        "one runner at a time: the press is queued"
    );
    // The board read gave way after the press: only the first requests went out before the sync.
    assert_eq!(full_syncs(&w), fulls + 1, "the queued full sync ran");
    let board = raw(&engine, 1).board.unwrap();
    assert_eq!(board.problem, None, "giving way is no failure");
    // The board is read again after that sync: the asked board is not lost.
    assert_eq!(board.state, BoardState::Ready);
    assert!(board_count(&w, "/board/1/configuration") >= 2);
    finish(&engine);
}

fn full_syncs(w: &World) -> usize {
    w.fake.with(|s| {
        s.jqls
            .iter()
            .filter(|j| !j.contains(" AND updated >= "))
            .count()
    })
}

#[test]
fn a_delta_that_is_overdue_by_30_seconds_makes_the_board_step_give_way() {
    let (w, moving) = scene();
    let opened = open(&w, &moving);
    let engine = &opened.engine;
    engine.enable_schedule();
    step(engine);
    want(engine, 1);
    advance(&moving, &w.fake, 30);
    // While the board is read, the clock passes the time at which the delta was due, plus 30 s.
    let offset = moving.offset.clone();
    w.fake.with(|s| {
        s.boards.requests.clear();
        s.boards.on_request = Some(Arc::new(move |_, _, index| {
            if index == 1 {
                offset.fetch_add(61, Ordering::SeqCst);
            }
        }));
    });
    step(engine);
    assert_eq!(delta_jqls(&w.fake).len(), 1, "the delta that came first");
    assert_eq!(
        board_paths(&w).len(),
        2,
        "the board read ended at the next request"
    );
    assert_eq!(
        count(engine.store(), "SELECT count(*) FROM board_members"),
        0
    );
    assert_eq!(raw(engine, 1).board.unwrap().problem, None);
    // The next step: the overdue delta runs first, and its board step reads the board.
    w.fake.with(|s| s.boards.on_request = None);
    step(engine);
    assert_eq!(delta_jqls(&w.fake).len(), 2);
    assert_eq!(raw(engine, 1).board.unwrap().state, BoardState::Ready);
    assert_ne!(
        count(engine.store(), "SELECT count(*) FROM board_members"),
        0
    );
}

// ---- restart: no network, no token -----------------------------------------------------------------------

#[test]
fn a_restart_reads_the_saved_boards_with_no_network_and_no_token_and_a_refresh_changes_nothing() {
    let (w, _moving, opened, clean) = read_once();
    drop(opened);
    let env = w.env(false);
    let again = open_with(env.clone(), None, prepare_with(env, None), options()).unwrap();
    let engine = &again.engine;
    let requests = w.server.requests().len();
    let raw_board = raw(engine, 1);
    assert_eq!(raw_board.board.as_ref().unwrap().state, BoardState::Ready);
    assert_eq!(raw_board.lists.len(), 4);
    assert_eq!(engine.list_boards("APP").unwrap().boards.len(), 3);
    assert_eq!(
        w.server.requests().len(),
        requests,
        "reading needs no network"
    );
    assert_eq!(data_dump(engine.store()), clean);
    assert_clean(&format!("{raw_board:?}"));
    assert!(!format!("{raw_board:?}").contains(common::EMAIL));
    // A refresh with no token cannot read: it pauses, as a sync would, and keeps the data.
    let result = engine.refresh_board(1).unwrap();
    assert_eq!(result.outcome, BoardRefreshOutcome::Started);
    engine.join();
    assert_eq!(
        w.server.requests().len(),
        requests,
        "no request without a token"
    );
    assert!(engine.status().paused);
    assert_eq!(data_dump(engine.store()), clean);
    assert_files_clean(&w.data_dir());
}
