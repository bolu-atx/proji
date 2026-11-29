//! A save of the settings or the token while the board step runs (story 6.3), against the fake Jira.
//! The save happens INSIDE a request, at an exact index (the fake's `on_request` hook), so no test
//! depends on timing. Rules: no further request with the old token; an answer that comes after the
//! save pauses and notes nothing; nothing it read is saved; a `Retry-After` still counts; the board
//! is read again with the new token, and a person's request is not lost. NONE OF THESE TESTS HAS
//! BEEN RUN.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use jira::store::boards::BoardStep;
use jira::store::save::Step;
use jira::sync::engine::Options;
use jira::sync::open::Opened;

use common::Recorded;
use common::board_world::{board_paths, data_dump, raw, scene, want};
use common::fake_boards::BoardFail;
use common::swap::*;
use common::world::*;

fn is_board(request: &Recorded) -> bool {
    request.path.starts_with("/rest/agile/") || request.path.starts_with("/rest/software/")
}

fn fail(contains: &str, status: u16, retry_after: Option<&str>) -> BoardFail {
    BoardFail {
        contains: contains.to_owned(),
        skip: 0,
        remaining: 1,
        status,
        retry_after: retry_after.map(str::to_owned),
    }
}

/// Board 1 is wanted and saved issues exist. The engine uses the slot's token. Nothing is read yet.
fn ready_with(
    options: impl FnOnce(&Moving) -> Options,
) -> (World, Moving, Slot, EngineSlot, Opened) {
    let (w, moving) = scene();
    let token = slot(OLD);
    let engine = engine_slot();
    let opened = open(&w, &token, options(&moving), &engine);
    sync(&opened.engine);
    want(&opened.engine, 1);
    (w, moving, token, engine, opened)
}

fn ready() -> (World, Moving, Slot, EngineSlot, Opened) {
    ready_with(moving_options)
}

/// From now on the fake saves the settings while its request number `index` (counted from the next
/// board request) is served, and then answers it with `fail`.
fn save_during_request(
    w: &World,
    token: &Slot,
    engine: &EngineSlot,
    index: usize,
    reply: BoardFail,
) {
    let (token, engine) = (token.clone(), engine.clone());
    let fired = Arc::new(AtomicBool::new(false));
    w.fake.with(|s| {
        s.boards.requests.clear();
        s.boards.fail.push(reply);
        s.boards.on_request = Some(Arc::new(move |_, _, at| {
            if at == index && !fired.swap(true, Ordering::SeqCst) {
                save_token(&token, &engine);
            }
        }));
    });
}

#[test]
fn a_save_during_a_board_read_sends_nothing_more_with_the_old_token_and_a_late_401_pauses_nothing()
{
    let (w, _moving, token, engine, opened) = ready();
    let engine_ref = &opened.engine;
    let clean = data_dump(engine_ref.store());
    // Request 0 is the board's configuration, request 1 the sprint list: the save comes while the
    // sprint list is served, and the old token's request then gets its 401.
    save_during_request(&w, &token, &engine, 1, fail("/board/1/sprint", 401, None));
    let before = w.server.requests().len();
    let asked = engine_ref.refresh_board(1).unwrap();
    assert_eq!(
        asked.outcome,
        jira::boards_view::BoardRefreshOutcome::Started
    );
    engine_ref.join();
    let boards: Vec<Recorded> = since(&w, before).into_iter().filter(is_board).collect();
    let old = auth(OLD);
    let used_old = boards.iter().filter(|r| auth_of(r) == old).count();
    assert_eq!(
        used_old, 2,
        "only the two requests that were sent before the save used the old token: {boards:?}"
    );
    assert!(
        boards.iter().skip(2).all(|r| auth_of(r) == auth(NEW)),
        "every request after the save uses the new token"
    );
    let status = engine_ref.status();
    assert!(!status.paused, "a 401 of the old token pauses nothing");
    assert!(status.last_failure.is_none());
    // The person's request was not lost: the board was read again, with the new token.
    let board = raw(engine_ref, 1).board.unwrap();
    assert!(board.synced_at.is_some(), "{board:?}");
    assert_eq!(
        board.problem, None,
        "the old token's 401 is not the board's problem"
    );
    assert_ne!(data_dump(engine_ref.store()), clean);
    engine_ref.stop();
    engine_ref.join_all();
}

#[test]
fn a_read_that_ends_after_the_save_saves_nothing_and_the_next_read_saves_it() {
    // Every save of a board's data runs its hook at `BeforeCommit`: count them.
    let saves = Arc::new(AtomicUsize::new(0));
    let counter = saves.clone();
    let (w, _moving, token, engine, opened) = ready_with(|moving| Options {
        board_hook: Some(Arc::new(move |step| {
            if step == BoardStep::BeforeCommit {
                counter.fetch_add(1, Ordering::SeqCst);
            }
            Ok(())
        })),
        ..moving_options(moving)
    });
    let engine_ref = &opened.engine;
    let clean = data_dump(engine_ref.store());
    saves.store(0, Ordering::SeqCst);
    // The save comes while the backlog is served. The old token's reply is good, but it is dropped:
    // its data are not saved. The read runs again, with the new token.
    let marker = Arc::new(AtomicBool::new(false));
    let (flag, tok, eng) = (marker.clone(), token.clone(), engine.clone());
    w.fake.with(|s| {
        s.boards.requests.clear();
        s.boards.on_request = Some(Arc::new(move |_, path, _| {
            if path.contains("/backlog") && !flag.swap(true, Ordering::SeqCst) {
                save_token(&tok, &eng);
            }
        }));
    });
    let before = w.server.requests().len();
    engine_ref.refresh_board(1).unwrap();
    engine_ref.join();
    assert!(marker.load(Ordering::SeqCst), "the save was made");
    assert_eq!(
        saves.load(Ordering::SeqCst),
        1,
        "only the second read was saved: the one that ended after the save was dropped"
    );
    let boards: Vec<Recorded> = since(&w, before).into_iter().filter(is_board).collect();
    let first_new = boards
        .iter()
        .position(|r| auth_of(r) == auth(NEW))
        .expect("the board was read again with the new token");
    assert!(
        boards[..first_new].iter().all(|r| auth_of(r) == auth(OLD))
            && boards[first_new..].iter().all(|r| auth_of(r) == auth(NEW)),
        "no old request after a new one: {boards:?}"
    );
    assert_ne!(
        data_dump(engine_ref.store()),
        clean,
        "the second read was saved"
    );
    assert!(engine_ref.status().last_failure.is_none() && !engine_ref.status().paused);
    engine_ref.stop();
    engine_ref.join_all();
}

#[test]
fn a_retry_after_that_comes_after_the_save_still_holds_every_request_and_the_ask_is_kept() {
    let (w, moving, token, engine, opened) = ready();
    let engine_ref = &opened.engine;
    save_during_request(
        &w,
        &token,
        &engine,
        1,
        fail("/board/1/sprint", 429, Some("120")),
    );
    engine_ref.refresh_board(1).unwrap();
    engine_ref.join();
    let status = engine_ref.status();
    assert!(
        status.next_try_text.is_some(),
        "the wait that Jira asked for counts although the token is new"
    );
    assert!(!status.paused && status.last_failure.is_none());
    // During the hold nothing goes out.
    let total = w.server.requests().len();
    engine_ref.join();
    assert_eq!(w.server.requests().len(), total);
    // After the hold the board that the person asked for is read, with the new token: the ask was
    // not lost. A schedule step starts the sync, and its board step reads the asked board.
    advance(&moving, &w.fake, 121);
    engine_ref.enable_schedule();
    engine_ref.tick();
    engine_ref.join();
    let board = raw(engine_ref, 1).board.unwrap();
    assert!(board.synced_at.is_some(), "{board:?}");
    let later: Vec<Recorded> = since(&w, total).into_iter().filter(is_board).collect();
    assert!(!later.is_empty() && later.iter().all(|r| auth_of(r) == auth(NEW)));
    engine_ref.stop();
    engine_ref.join_all();
}

#[test]
fn a_save_between_the_sync_and_its_board_step_sends_no_board_request_with_the_old_token() {
    // The save is made at the last step of the sync's own save, so the sync ends under an older
    // number than the engine's: its client (and `Context`) is the old one when its board step begins.
    let (w, moving) = scene();
    let token = slot(OLD);
    let engine = engine_slot();
    let fired = Arc::new(AtomicBool::new(false));
    let (tok, eng, flag) = (token.clone(), engine.clone(), fired.clone());
    let mut options = moving_options(&moving);
    options.save_hook = Some(Arc::new(move |step| {
        if step == Step::BeforeCommit && !flag.swap(true, Ordering::SeqCst) {
            save_token(&tok, &eng);
        }
        Ok(())
    }));
    let opened = open(&w, &token, options, &engine);
    sync(&opened.engine);
    assert!(fired.load(Ordering::SeqCst), "the save was made");
    let boards: Vec<Recorded> = since(&w, 0).into_iter().filter(is_board).collect();
    assert!(
        !boards.is_empty(),
        "the queued full sync read the list of boards"
    );
    assert!(
        boards.iter().all(|r| auth_of(r) == auth(NEW)),
        "no board request used the old token: {boards:?}"
    );
    assert!(!board_paths(&w).is_empty());
    let status = opened.engine.status();
    assert!(!status.paused && status.last_failure.is_none());
    opened.engine.stop();
    opened.engine.join_all();
}
