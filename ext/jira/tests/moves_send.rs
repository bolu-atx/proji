//! Moving and ranking issues (story 8.4): the send protocol with the real client, the real files in
//! temporary folders and a fake local server. NONE OF THESE TESTS HAS BEEN RUN.
//!
//! The only way to send is `WriteClient::for_test_server`. Every request here goes to 127.0.0.1.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use jira::moves_view::MoveOutcome;
use jira::pending::{PendingState, words};
use jira::store::StoreError;
use jira::store::outbox::{Outbox, WriteStep};
use jira::sync::engine::Options;
use jira::writes_view::AnswerKind;
use serde_json::json;

use common::block_on;
use common::fake_moves::*;
use common::world::*;

fn failing_at(step: WriteStep, nth: usize) -> Options {
    let seen = Arc::new(Mutex::new(0usize));
    Options {
        write_hook: Some(Arc::new(move |at| {
            if at != step {
                return Ok(());
            }
            let mut count = seen.lock().unwrap();
            *count += 1;
            if *count == nth {
                Err(StoreError::Injected(format!("{at:?} {nth}")))
            } else {
                Ok(())
            }
        })),
        ..options()
    }
}

fn paths_after(w: &World, from: usize) -> Vec<String> {
    w.server.requests()[from..]
        .iter()
        .map(|r| r.path.split('?').next().unwrap().to_owned())
        .collect()
}

// ---- the normal path -------------------------------------------------------------------------

#[test]
fn one_issue_goes_to_a_sprint_with_one_move_request_after_the_reads_that_prove_it() {
    let (w, opened, wire) = move_world(options(), 4, 2); // backlog 10 11, sprint 11: 12 13
    let engine = &opened.engine;
    let before = w.server.requests().len();
    let answer =
        block_on(engine.move_issues(ask(1, &ids(10, 1), "backlog", "sprint-12", None, None)));
    assert_eq!(answer.outcome, MoveOutcome::Done, "{answer:?}");
    assert_eq!((answer.issues.len(), answer.requests_sent), (1, 1));
    assert!(!answer.later_not_sent && !answer.unavailable);
    let moves = wire.moves();
    assert_eq!(moves.len(), 1);
    assert_eq!(
        (moves[0].method.as_str(), moves[0].path.as_str()),
        ("POST", "/rest/agile/1.0/sprint/12/issue")
    );
    assert_eq!(moves[0].issues, ["10"]);
    assert!(moves[0].before.is_none() && moves[0].after.is_none());
    assert_eq!(
        moves[0].field,
        Some(json!(10019)),
        "the board's ranking field"
    );
    assert_eq!(list_of(&w, "12"), ["10"]);
    assert_eq!(list_of(&w, "backlog"), ["11"]);
    // The requests: the account twice (the kept check of `ready`, then the fresh read), the board,
    // its open sprints, the one list that the issue came from, and then the move.
    assert_eq!(
        paths_after(&w, before),
        [
            "/rest/api/3/myself",
            "/rest/api/3/myself",
            "/rest/agile/1.0/board/1/configuration",
            "/rest/agile/1.0/board/1/sprint",
            "/rest/software/1.0/board/1/backlog",
            "/rest/agile/1.0/sprint/12/issue",
        ]
    );
    assert_eq!(states(&w, engine), [PendingState::Done]);
    assert_no_secrets(&w);
}

#[test]
fn a_move_to_the_backlog_uses_the_board_endpoint_and_a_rank_only_change_uses_rank() {
    let (w, opened, wire) = move_world(options(), 4, 1); // backlog 10, sprint 11: 11 12 13
    let engine = &opened.engine;
    let answer = block_on(engine.move_issues(ask(
        1,
        &ids(11, 1),
        "sprint-11",
        "backlog",
        None,
        Some("10"),
    )));
    assert_eq!(answer.outcome, MoveOutcome::Done, "{answer:?}");
    let first = &wire.moves()[0];
    assert_eq!(
        (first.method.as_str(), first.path.as_str()),
        ("POST", "/rest/agile/1.0/backlog/1/issue")
    );
    assert_eq!(
        (&first.issues[..], first.after.as_deref()),
        (&["11".to_owned()][..], Some("10"))
    );
    assert_eq!(list_of(&w, "backlog"), ["10", "11"]);
    // A new order inside one place.
    let answer = block_on(engine.move_issues(ask(
        1,
        &ids(13, 1),
        "sprint-11",
        "sprint-11",
        Some("12"),
        None,
    )));
    assert_eq!(answer.outcome, MoveOutcome::Done, "{answer:?}");
    let rank = &wire.moves()[1];
    assert_eq!(
        (rank.method.as_str(), rank.path.as_str()),
        ("PUT", "/rest/agile/1.0/issue/rank")
    );
    assert_eq!(
        (&rank.issues[..], rank.before.as_deref()),
        (&["13".to_owned()][..], Some("12"))
    );
    assert_eq!(list_of(&w, "11"), ["13", "12"]);
}

#[test]
fn groups_of_one_fifty_fifty_one_and_one_hundred_twenty_go_in_order_with_chained_anchors() {
    for (count, sizes) in [
        (1usize, vec![1usize]),
        (50, vec![50]),
        (51, vec![50, 1]),
        (120, vec![50, 50, 20]),
    ] {
        let moving = ids(12, count as u32);
        // Issues 10 and 11 are in sprint 12: the moved issues go after 10, in order.
        let (w, opened, wire) =
            move_world_lists(options(), 12 + count as u32, &[], &ids(10, 2), &moving);
        let answer = block_on(opened.engine.move_issues(ask(
            1,
            &moving,
            "backlog",
            "sprint-12",
            None,
            Some("10"),
        )));
        assert_eq!(answer.outcome, MoveOutcome::Done, "{count}: {answer:?}");
        assert_eq!(answer.requests_sent as usize, sizes.len());
        let requests = wire.moves();
        let got: Vec<usize> = requests.iter().map(|m| m.issues.len()).collect();
        assert_eq!(got, sizes, "{count}");
        let flat: Vec<String> = requests.iter().flat_map(|m| m.issues.clone()).collect();
        assert_eq!(flat, moving, "the order across groups");
        for (index, request) in requests.iter().enumerate() {
            let wanted = if index == 0 {
                "10".to_owned()
            } else {
                requests[index - 1].issues.last().unwrap().clone()
            };
            assert_eq!(
                request.after.as_deref(),
                Some(wanted.as_str()),
                "{count} #{index}"
            );
            assert_eq!(request.before, None);
            assert!(!request.issues.contains(&wanted), "an anchor never moves");
        }
        let mut expected = vec!["10".to_owned()];
        expected.extend(moving.clone());
        expected.push("11".to_owned());
        assert_eq!(list_of(&w, "12"), expected, "{count}");
        assert!(
            states(&w, &opened.engine)
                .iter()
                .all(|s| *s == PendingState::Done)
        );
    }
}

#[test]
fn each_group_is_saved_as_sending_before_its_request_and_its_result_before_the_next_group() {
    let moving = ids(12, 120);
    let (w, opened, wire) = move_world_lists(options(), 132, &[], &ids(10, 2), &moving);
    let engine = opened.engine.clone();
    let (dir, name) = (w.data_dir(), db_name(&engine));
    let seen: Arc<Mutex<Vec<Vec<PendingState>>>> = Arc::default();
    let sink = seen.clone();
    *wire.spy.lock().unwrap() = Some(Arc::new(move |_| {
        // The request is in flight: read what the file says at this moment.
        let outbox = Outbox::open(&dir, &name, None).unwrap();
        let loaded = outbox.load(&name, "acc-1").unwrap();
        let parts = loaded.rows[0]
            .change
            .parts()
            .iter()
            .map(|p| p.state)
            .collect();
        sink.lock().unwrap().push(parts);
    }));
    let answer =
        block_on(engine.move_issues(ask(1, &moving, "backlog", "sprint-12", None, Some("10"))));
    assert_eq!(answer.outcome, MoveOutcome::Done, "{answer:?}");
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 3);
    let shape = |state: &Vec<PendingState>| {
        let count = |wanted| state.iter().filter(|s| **s == wanted).count();
        (
            count(PendingState::Done),
            count(PendingState::Sending),
            count(PendingState::Saved),
        )
    };
    assert_eq!(
        shape(&seen[0]),
        (0, 50, 70),
        "group 1: exactly its parts are sending"
    );
    assert_eq!(
        shape(&seen[1]),
        (50, 50, 20),
        "group 1 is done before group 2 is marked"
    );
    assert_eq!(shape(&seen[2]), (100, 20, 0));
    assert!(seen[1][..50].iter().all(|s| *s == PendingState::Done));
    assert!(seen[1][50..100].iter().all(|s| *s == PendingState::Sending));
}

// ---- a failure in the middle -----------------------------------------------------------------

#[test]
fn a_rejected_group_two_leaves_group_one_done_and_group_three_not_sent() {
    let moving = ids(12, 120);
    let (w, opened, wire) = move_world_lists(options(), 132, &[], &ids(10, 2), &moving);
    wire.script(Rule::ok());
    wire.script(Rule::refuse(400));
    let answer = block_on(opened.engine.move_issues(ask(
        1,
        &moving,
        "backlog",
        "sprint-12",
        None,
        Some("10"),
    )));
    assert_eq!(wire.count(), 2, "group three is never sent");
    assert_eq!(answer.outcome, MoveOutcome::Partial, "{answer:?}");
    assert!(answer.later_not_sent);
    assert_eq!(answer.requests_sent, 2);
    let kinds: Vec<AnswerKind> = answer.issues.iter().map(|r| r.kind).collect();
    assert!(kinds[..50].iter().all(|k| *k == AnswerKind::Done));
    assert!(kinds[50..100].iter().all(|k| *k == AnswerKind::Rejected));
    assert!(kinds[100..].iter().all(|k| *k == AnswerKind::NotSent));
    assert_eq!(answer.issues[100].title, words::group_held().title);
    let parts = states(&w, &opened.engine);
    assert!(parts[..50].iter().all(|s| *s == PendingState::Done));
    assert!(parts[50..100].iter().all(|s| *s == PendingState::Rejected));
    assert!(parts[100..].iter().all(|s| *s == PendingState::NotSent));
    // Group one stays moved, groups two and three are in their old place.
    assert_eq!(list_of(&w, "12").len(), 2 + 50);
    assert_eq!(list_of(&w, "backlog").len(), 70);
}

#[test]
fn an_unclear_group_two_holds_group_three_and_is_never_undone_or_sent_again() {
    let moving = ids(12, 120);
    let (w, opened, wire) = move_world_lists(options(), 132, &[], &ids(10, 2), &moving);
    wire.script(Rule::ok());
    wire.script(Rule::applied_but(500));
    let engine = &opened.engine;
    let ask_it = || ask(1, &moving, "backlog", "sprint-12", None, Some("10"));
    let answer = block_on(engine.move_issues(ask_it()));
    assert_eq!(wire.count(), 2);
    assert_eq!(answer.outcome, MoveOutcome::Partial, "{answer:?}");
    let parts = states(&w, engine);
    assert!(parts[50..100].iter().all(|s| *s == PendingState::Unclear));
    assert!(parts[100..].iter().all(|s| *s == PendingState::NotSent));
    // The same move again is refused: an unclear issue blocks it. Nothing more is sent.
    let again = block_on(engine.move_issues(ask_it()));
    assert_eq!(again.outcome, MoveOutcome::NotSent);
    assert_eq!(wire.count(), 2, "never sent again");
    assert_eq!(again.title, jira::pending::words::unclear_blocks().title);
}

#[test]
fn a_gate_that_closes_between_groups_stops_the_later_groups() {
    // The second time the gate is checked is just before group two.
    let moving = ids(12, 120);
    let (w, opened, wire) = {
        let options = failing_at(WriteStep::Gate, 2);
        move_world_lists(options, 132, &[], &ids(10, 2), &moving)
    };
    let answer = block_on(opened.engine.move_issues(ask(
        1,
        &moving,
        "backlog",
        "sprint-12",
        None,
        Some("10"),
    )));
    assert_eq!(wire.count(), 1);
    assert_eq!(answer.outcome, MoveOutcome::Partial, "{answer:?}");
    assert!(answer.later_not_sent);
    let parts = states(&w, &opened.engine);
    assert!(parts[..50].iter().all(|s| *s == PendingState::Done));
    assert!(parts[50..].iter().all(|s| *s == PendingState::NotSent));
}

#[test]
fn a_stop_between_groups_sends_no_later_group() {
    let moving = ids(12, 120);
    let (w, opened, wire) = move_world_lists(options(), 132, &[], &ids(10, 2), &moving);
    let engine = opened.engine.clone();
    let stopper = engine.clone();
    *wire.spy.lock().unwrap() = Some(Arc::new(move |_| stopper.stop()));
    let answer =
        block_on(engine.move_issues(ask(1, &moving, "backlog", "sprint-12", None, Some("10"))));
    assert_eq!(
        wire.count(),
        1,
        "the request that was out is answered, no other goes"
    );
    assert_eq!(answer.outcome, MoveOutcome::Partial, "{answer:?}");
    let parts = states(&w, &engine);
    assert!(parts[..50].iter().all(|s| *s == PendingState::Done));
    assert!(parts[50..].iter().all(|s| *s == PendingState::NotSent));
}

#[test]
fn a_429_with_retry_after_sets_the_hold_and_no_later_group_or_move_goes_out() {
    let moving = ids(12, 120);
    let (w, opened, wire) = move_world_lists(options(), 132, &[], &ids(10, 2), &moving);
    let engine = &opened.engine;
    wire.script(Rule::refuse(429).retry_after("120"));
    let answer =
        block_on(engine.move_issues(ask(1, &moving, "backlog", "sprint-12", None, Some("10"))));
    assert_eq!(wire.count(), 1);
    assert_eq!(answer.outcome, MoveOutcome::Unclear, "{answer:?}");
    assert!(
        engine.status().last_failure.is_some(),
        "the sidebar shows the hold"
    );
    let parts = states(&w, engine);
    assert!(parts[..50].iter().all(|s| *s == PendingState::Unclear));
    assert!(parts[50..].iter().all(|s| *s == PendingState::NotSent));
    // The hold is shared: another move sends nothing, not even a read.
    let before = w.server.requests().len();
    let next = block_on(engine.move_issues(ask(
        1,
        &ids(10, 1),
        "sprint-12",
        "backlog",
        None,
        Some("99"),
    )));
    assert_eq!(next.outcome, MoveOutcome::NotSent);
    assert_eq!(w.server.requests().len(), before);
}

#[test]
fn a_401_is_a_rejection_that_pauses_like_a_sync() {
    let (_w, opened, wire) = move_world(options(), 3, 3);
    let engine = &opened.engine;
    wire.script(Rule::refuse(401));
    let answer =
        block_on(engine.move_issues(ask(1, &ids(10, 1), "backlog", "sprint-12", None, None)));
    assert_eq!(answer.outcome, MoveOutcome::Rejected, "{answer:?}");
    assert!(engine.status().last_failure.is_some(), "the 401 paused");
}

// ---- what Jira answers to one group -----------------------------------------------------------

fn one_group(rule: Rule) -> (jira::moves_view::MoveAnswer, Vec<PendingState>, usize) {
    let (w, opened, wire) = move_world(options(), 3, 3);
    wire.script(rule);
    let answer = block_on(opened.engine.move_issues(ask(
        1,
        &ids(10, 2),
        "backlog",
        "sprint-12",
        None,
        None,
    )));
    let parts = states(&w, &opened.engine);
    (answer, parts, wire.count())
}

#[test]
fn each_status_of_a_sprint_move_maps_to_its_result_with_one_request() {
    use MoveOutcome::{Done, Rejected, Unclear};
    for (status, outcome, state) in [
        (0, Done, PendingState::Done),
        (400, Rejected, PendingState::Rejected),
        (401, Rejected, PendingState::Rejected),
        (403, Rejected, PendingState::Rejected),
        (404, Rejected, PendingState::Rejected),
        (409, Unclear, PendingState::Unclear),
        (500, Unclear, PendingState::Unclear),
        (503, Unclear, PendingState::Unclear),
        // A 207 is not documented for a sprint move: nothing says which issue moved.
        (207, Unclear, PendingState::Unclear),
    ] {
        let rule = match status {
            0 => Rule::ok(),
            207 => Rule::partial(1, &reply_207(&[("10", 200), ("11", 200)])),
            400 | 401 | 403 | 404 => Rule::refuse(status),
            other => Rule::applied_but(other),
        };
        let (answer, parts, count) = one_group(rule);
        assert_eq!(answer.outcome, outcome, "{status}: {answer:?}");
        assert_eq!(parts, [state, state], "{status}");
        assert_eq!(count, 1, "{status}: one request, never a second");
    }
}

#[test]
fn a_redirect_a_timeout_and_a_429_are_unclear_and_each_is_one_request() {
    let (a, parts, count) = one_group(Rule::applied_but(307));
    assert_eq!((a.outcome, count), (MoveOutcome::Unclear, 1));
    assert_eq!(parts, [PendingState::Unclear; 2]);
    // The test timeout is 4 s: a reply after 6 s is "no reply".
    let (a, parts, count) = one_group(Rule::ok().slow(Duration::from_secs(6)));
    assert_eq!((a.outcome, count), (MoveOutcome::Unclear, 1));
    assert_eq!(parts, [PendingState::Unclear; 2]);
    let (a, _, count) = one_group(Rule::applied_but(429).retry_after("30"));
    assert_eq!((a.outcome, count), (MoveOutcome::Unclear, 1));
}

// ---- a 207: a result for each issue ----------------------------------------------------------

fn rank_world() -> (World, jira::sync::open::Opened, Arc<Wire>) {
    // Sprint 11 holds 10 11 12 13: ranking 12 and 13 before 10 is only a new order.
    move_world(options(), 4, 0)
}

fn rank(opened: &jira::sync::open::Opened, issues: &[String]) -> jira::moves_view::MoveAnswer {
    block_on(
        opened
            .engine
            .move_issues(ask(1, issues, "sprint-11", "sprint-11", Some("10"), None)),
    )
}

#[test]
fn a_207_is_read_for_each_issue_and_is_never_done_as_a_whole() {
    let (w, opened, wire) = rank_world();
    wire.script(Rule::partial(1, &reply_207(&[("12", 200), ("13", 503)])));
    let answer = rank(&opened, &ids(12, 2));
    assert_eq!(answer.outcome, MoveOutcome::Partial, "{answer:?}");
    let kinds: Vec<AnswerKind> = answer.issues.iter().map(|r| r.kind).collect();
    assert_eq!(kinds, [AnswerKind::Done, AnswerKind::Unclear]);
    assert_eq!(wire.count(), 1);
    assert_eq!(
        states(&w, &opened.engine),
        [PendingState::Done, PendingState::Unclear]
    );
    // The row as a whole is open (one issue is unclear), so it can be checked and closed.
    let read = block_on(opened.engine.read_changes(None));
    assert_eq!(read.changes.len(), 1);
    assert!(read.changes[0].can_check && read.changes[0].can_close);
}

#[test]
fn a_207_that_leaves_an_issue_out_or_repeats_one_leaves_it_unclear() {
    let (_w, opened, wire) = rank_world();
    wire.script(Rule::partial(2, &reply_207(&[("12", 200)])));
    let missing = rank(&opened, &ids(12, 2));
    let kinds: Vec<AnswerKind> = missing.issues.iter().map(|r| r.kind).collect();
    assert_eq!(kinds, [AnswerKind::Done, AnswerKind::Unclear]);
    let (_w, opened, wire) = rank_world();
    wire.script(Rule::partial(
        2,
        &reply_207(&[("12", 200), ("12", 200), ("13", 200)]),
    ));
    let repeated = rank(&opened, &ids(12, 2));
    let kinds: Vec<AnswerKind> = repeated.issues.iter().map(|r| r.kind).collect();
    assert_eq!(kinds, [AnswerKind::Unclear, AnswerKind::Done]);
}

#[test]
fn a_207_that_names_an_issue_that_was_not_sent_does_not_change_the_asked_ones() {
    let (_w, opened, wire) = rank_world();
    wire.script(Rule::partial(
        2,
        &reply_207(&[("12", 200), ("13", 200), ("99", 200)]),
    ));
    let answer = rank(&opened, &ids(12, 2));
    // Each asked issue has its own entry. The entry for 99 is not any asked issue's result.
    let kinds: Vec<AnswerKind> = answer.issues.iter().map(|r| r.kind).collect();
    assert_eq!(kinds, [AnswerKind::Done, AnswerKind::Done]);
    assert_eq!(answer.requests_sent, 1);
}

#[test]
fn a_207_with_every_issue_rejected_is_rejected_and_an_unreadable_one_is_unclear() {
    let (w, opened, wire) = rank_world();
    wire.script(Rule {
        status: 207,
        apply: Apply::Nothing,
        body: Some(reply_207(&[("12", 400), ("13", 403)])),
        ..Rule::ok()
    });
    let answer = rank(&opened, &ids(12, 2));
    assert_eq!(answer.outcome, MoveOutcome::Rejected, "{answer:?}");
    assert_eq!(
        states(&w, &opened.engine),
        [PendingState::Rejected, PendingState::Rejected]
    );
    let (w, opened, wire) = rank_world();
    wire.script(Rule {
        status: 207,
        apply: Apply::All,
        body: Some("this is not json".to_owned()),
        ..Rule::ok()
    });
    let answer = rank(&opened, &ids(12, 2));
    assert_eq!(answer.outcome, MoveOutcome::Unclear, "{answer:?}");
    assert_eq!(
        states(&w, &opened.engine),
        [PendingState::Unclear, PendingState::Unclear]
    );
}

#[test]
fn a_207_for_a_backlog_move_is_read_for_each_issue_too() {
    let (w, opened, wire) = move_world(options(), 4, 1);
    wire.script(Rule::partial(1, &reply_207(&[("11", 200), ("12", 404)])));
    let answer = block_on(opened.engine.move_issues(ask(
        1,
        &ids(11, 2),
        "sprint-11",
        "backlog",
        None,
        Some("10"),
    )));
    let kinds: Vec<AnswerKind> = answer.issues.iter().map(|r| r.kind).collect();
    assert_eq!(
        kinds,
        [AnswerKind::Done, AnswerKind::Rejected],
        "{answer:?}"
    );
    assert_eq!(answer.outcome, MoveOutcome::Partial);
    assert_eq!(
        states(&w, &opened.engine),
        [PendingState::Done, PendingState::Rejected]
    );
}

#[test]
fn a_401_inside_a_207_pauses_like_a_sync() {
    let (_w, opened, wire) = rank_world();
    wire.script(Rule::partial(1, &reply_207(&[("12", 200), ("13", 401)])));
    let answer = rank(&opened, &ids(12, 2));
    assert_eq!(answer.outcome, MoveOutcome::Partial);
    assert!(opened.engine.status().last_failure.is_some());
}

// ---- pressed twice ----------------------------------------------------------------------------

#[test]
fn two_presses_at_once_send_one_move_and_the_second_is_busy() {
    let (_w, opened, wire) = move_world(options(), 3, 3);
    wire.script(Rule::ok().slow(Duration::from_millis(800)));
    let (a, b) = (opened.engine.clone(), opened.engine.clone());
    let moved = ids(10, 1);
    let results = std::thread::scope(|scope| {
        let one = scope
            .spawn(|| block_on(a.move_issues(ask(1, &moved, "backlog", "sprint-12", None, None))));
        std::thread::sleep(Duration::from_millis(300));
        let two = scope
            .spawn(|| block_on(b.move_issues(ask(1, &moved, "backlog", "sprint-12", None, None))));
        (one.join().unwrap(), two.join().unwrap())
    });
    assert_eq!(results.0.outcome, MoveOutcome::Done, "{:?}", results.0);
    assert_eq!(results.1.outcome, MoveOutcome::NotSent, "{:?}", results.1);
    assert_eq!(wire.count(), 1);
}

#[test]
fn a_second_press_after_the_move_finds_the_issue_gone_from_its_place_and_sends_nothing() {
    let (_w, opened, wire) = move_world(options(), 3, 3);
    let request = || ask(1, &ids(10, 1), "backlog", "sprint-12", None, None);
    assert_eq!(
        block_on(opened.engine.move_issues(request())).outcome,
        MoveOutcome::Done
    );
    let again = block_on(opened.engine.move_issues(request()));
    assert_eq!(again.outcome, MoveOutcome::NotSent, "{again:?}");
    assert_eq!(
        again.title,
        jira::pending::move_words::board_changed().title
    );
    assert_eq!(wire.count(), 1);
}

#[test]
fn a_second_press_of_a_new_order_that_is_in_place_already_sends_nothing() {
    let (_w, opened, wire) = rank_world();
    assert_eq!(rank(&opened, &ids(12, 2)).outcome, MoveOutcome::Done);
    let again = rank(&opened, &ids(12, 2));
    assert_eq!(again.outcome, MoveOutcome::NotSent, "{again:?}");
    assert_eq!(
        again.title,
        jira::pending::move_words::nothing_to_move().title
    );
    assert_eq!(wire.count(), 1);
}

// ---- quitting (story 8.10) --------------------------------------------------------------------

#[test]
fn a_move_at_its_last_gate_is_not_sent_after_quit() {
    let quits: Arc<std::sync::OnceLock<std::sync::Weak<jira::sync::engine::Engine>>> =
        Arc::default();
    let engine_of = quits.clone();
    let hooked = Options {
        write_hook: Some(Arc::new(move |step| {
            if step == WriteStep::Sending
                && let Some(engine) = engine_of.get().and_then(|engine| engine.upgrade())
            {
                engine.stop_queue();
            }
            Ok(())
        })),
        ..options()
    };
    let (w, opened, wire) = move_world(hooked, 4, 2);
    let engine = &opened.engine;
    assert!(quits.set(Arc::downgrade(engine)).is_ok());
    let answer =
        block_on(engine.move_issues(ask(1, &ids(10, 1), "backlog", "sprint-12", None, None)));
    assert_eq!(answer.requests_sent, 0, "{answer:?}");
    assert!(wire.moves().is_empty());
    assert_eq!(states(&w, engine), [PendingState::NotSent]);
    assert_eq!(list_of(&w, "backlog"), ["10", "11"], "it did not move");
}
