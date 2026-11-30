//! Crashes, locks and dropped futures during a move (story 8.4). A crash is made by a write hook
//! that fails at one step and then fails every later save: the file stays as the crash left it. A
//! restart is a new engine on the same files. NONE OF THESE TESTS HAS BEEN RUN.

mod common;

use std::future::Future;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::Poll;
use std::time::Duration;

use jira::moves_view::MoveOutcome;
use jira::pending::{PendingState, words};
use jira::store::StoreError;
use jira::store::outbox::WriteStep;
use jira::sync::engine::Options;
use jira::writes_view::AnswerKind;

use common::block_on;
use common::fake_moves::*;
use common::world::*;

use PendingState::{Done as D, NotSent as N, Saved as S, Sending as G, Unclear as U};

/// Fails at the `nth` time that `step` runs, and then fails every later save.
fn crash_at(step: WriteStep, nth: usize) -> Options {
    let seen = Arc::new(Mutex::new(0usize));
    let dead = Arc::new(AtomicBool::new(false));
    Options {
        write_hook: Some(Arc::new(move |at| {
            let saving = matches!(
                at,
                WriteStep::Saved | WriteStep::Sending | WriteStep::NotSent | WriteStep::Result
            );
            if dead.load(Ordering::SeqCst) && saving {
                return Err(StoreError::Injected(format!("after the crash: {at:?}")));
            }
            if at == step {
                let mut count = seen.lock().unwrap();
                *count += 1;
                if *count == nth {
                    dead.store(true, Ordering::SeqCst);
                    return Err(StoreError::Injected(format!("{at:?} {nth}")));
                }
            }
            Ok(())
        })),
        ..options()
    }
}

/// The state of the first part of each of the three groups. Every part of a group must agree.
fn heads(parts: &[PendingState]) -> [PendingState; 3] {
    assert_eq!(parts.len(), 120);
    for (range, name) in [
        (0..50, "group 1"),
        (50..100, "group 2"),
        (100..120, "group 3"),
    ] {
        let first = parts[range.start];
        assert!(
            parts[range].iter().all(|state| *state == first),
            "{name} is not uniform: {parts:?}"
        );
    }
    [parts[0], parts[50], parts[100]]
}

fn the_move(moving: &[String]) -> jira::moves_view::IssueMoveRequest {
    ask(1, moving, "backlog", "sprint-12", None, Some("10"))
}

/// One crash case: the step, which time it fails, the requests that went out, and the state of the
/// first part of each group in the file after the crash and after a restart.
type CrashCase = (
    WriteStep,
    usize,
    usize,
    [PendingState; 3],
    [PendingState; 3],
);

#[test]
fn a_crash_at_each_step_of_each_group_leaves_exactly_the_right_states() {
    let table: [CrashCase; 9] = [
        (WriteStep::Sending, 1, 0, [S, S, S], [N, N, N]),
        (WriteStep::Gate, 1, 0, [G, S, S], [U, N, N]),
        (WriteStep::Result, 1, 1, [G, S, S], [U, N, N]),
        (WriteStep::Sending, 2, 1, [D, S, S], [D, N, N]),
        (WriteStep::Gate, 2, 1, [D, G, S], [D, U, N]),
        (WriteStep::Result, 2, 2, [D, G, S], [D, U, N]),
        (WriteStep::Sending, 3, 2, [D, D, S], [D, D, N]),
        (WriteStep::Gate, 3, 2, [D, D, G], [D, D, U]),
        (WriteStep::Result, 3, 3, [D, D, G], [D, D, U]),
    ];
    let moving = ids(12, 120);
    for (step, nth, sent, crashed, restarted) in table {
        let (w, opened, wire) =
            move_world_lists(crash_at(step, nth), 132, &[], &ids(10, 2), &moving);
        let answer = block_on(opened.engine.move_issues(the_move(&moving)));
        let case = format!("{step:?} #{nth}");
        assert_eq!(wire.count(), sent, "{case}: requests that went out");
        // The answer says that nothing more happened after what it knows.
        assert_ne!(answer.outcome, MoveOutcome::Done, "{case}: {answer:?}");
        assert_eq!(
            heads(&states(&w, &opened.engine)),
            crashed,
            "{case}: the file as the crash left it"
        );
        let again = w.open(options());
        assert_eq!(
            heads(&states(&w, &again.engine)),
            restarted,
            "{case}: after the restart"
        );
        assert_eq!(wire.count(), sent, "{case}: a restart sends nothing");
        // Nothing is open that a restart can leave `Saved` or `Sending`.
        assert!(
            rows(&w, &again.engine).rows[0]
                .change
                .parts()
                .iter()
                .all(|p| p.state != S && p.state != G)
        );
    }
}

#[test]
fn a_crash_while_saving_the_first_rows_leaves_nothing_and_sends_nothing() {
    let moving = ids(12, 3);
    let (w, opened, wire) =
        move_world_lists(crash_at(WriteStep::Saved, 1), 15, &[], &ids(10, 2), &moving);
    let answer = block_on(opened.engine.move_issues(the_move(&moving)));
    assert_eq!(answer.outcome, MoveOutcome::NotSent, "{answer:?}");
    assert_eq!(wire.count(), 0);
    assert!(rows(&w, &opened.engine).rows.is_empty());
}

#[test]
fn a_restart_never_sends_an_unclear_group_again_and_it_blocks_the_same_issues() {
    let moving = ids(12, 120);
    let (w, opened, wire) = move_world_lists(
        crash_at(WriteStep::Result, 2),
        132,
        &[],
        &ids(10, 2),
        &moving,
    );
    let _ = block_on(opened.engine.move_issues(the_move(&moving)));
    assert_eq!(wire.count(), 2);
    let again = w.open(options());
    // The same move now: group 2 is unclear, so those issues cannot move again.
    let retry = block_on(again.engine.move_issues(the_move(&moving)));
    assert_eq!(retry.outcome, MoveOutcome::NotSent, "{retry:?}");
    assert_eq!(wire.count(), 2, "nothing is sent again");
}

#[test]
fn a_future_that_is_dropped_in_the_middle_leaves_sending_and_nothing_is_sent_again() {
    let moving = ids(12, 120);
    let (w, opened, wire) = move_world_lists(options(), 132, &[], &ids(10, 2), &moving);
    let engine = opened.engine.clone();
    wire.script(Rule::ok());
    wire.script(Rule::ok().slow(Duration::from_millis(1500)));
    let arrived = Arc::new(AtomicBool::new(false));
    let requests = Arc::new(AtomicUsize::new(0));
    let (flag, counter) = (arrived.clone(), requests.clone());
    *wire.spy.lock().unwrap() = Some(Arc::new(move |_| {
        if counter.fetch_add(1, Ordering::SeqCst) + 1 == 2 {
            flag.store(true, Ordering::SeqCst);
        }
    }));
    let request = the_move(&moving);
    block_on(async {
        let mut future = Box::pin(engine.move_issues(request));
        loop {
            let polled = std::future::poll_fn(|cx| Poll::Ready(future.as_mut().poll(cx))).await;
            assert!(
                polled.is_pending(),
                "the move ended before the request was in flight"
            );
            if arrived.load(Ordering::SeqCst) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        // The second request is out and its reply is slow: drop the future now.
        tokio::time::sleep(Duration::from_millis(100)).await;
        drop(future);
    });
    assert_eq!(wire.count(), 2);
    assert_eq!(
        heads(&states(&w, &engine)),
        [D, G, S],
        "the file says what the last save said"
    );
    // The lock was freed with the future. The next move recovers the orphan and is refused.
    let next = block_on(engine.move_issues(the_move(&moving)));
    assert_eq!(next.outcome, MoveOutcome::NotSent, "{next:?}");
    assert_eq!(next.title, words::unclear_blocks().title);
    assert_eq!(heads(&states(&w, &engine)), [D, U, N]);
    assert_eq!(wire.count(), 2, "never sent again");
}

#[test]
fn the_lock_is_held_across_the_groups_and_a_second_process_neither_sends_nor_recovers() {
    let moving = ids(12, 120);
    let (w, opened, wire) = move_world_lists(options(), 132, &[], &ids(10, 2), &moving);
    wire.script(Rule::ok());
    wire.script(Rule::ok().slow(Duration::from_millis(1500)));
    let (first, second) = (opened.engine.clone(), opened.engine.clone());
    let request = the_move(&moving);
    let seen_open: Arc<Mutex<Vec<PendingState>>> = Arc::default();
    let results = std::thread::scope(|scope| {
        let one = scope.spawn(|| block_on(first.move_issues(request.clone())));
        // Group two is in flight (slow). Another session tries to move and to open.
        let mut waited = 0;
        while wire.count() < 2 && waited < 100 {
            std::thread::sleep(Duration::from_millis(50));
            waited += 1;
        }
        std::thread::sleep(Duration::from_millis(100));
        let busy = block_on(second.move_issues(request.clone()));
        // A second process opens the files: it cannot get the lock, so it recovers nothing.
        let other = w.open(options());
        *seen_open.lock().unwrap() = states(&w, &other.engine);
        (one.join().unwrap(), busy)
    });
    assert_eq!(results.0.outcome, MoveOutcome::Done, "{:?}", results.0);
    assert_eq!(results.1.outcome, MoveOutcome::NotSent, "{:?}", results.1);
    assert_eq!(results.1.title, jira::writes_view::say::busy().title);
    assert_eq!(wire.count(), 3, "one request for each group, no more");
    let seen = seen_open.lock().unwrap();
    assert_eq!(
        heads(&seen),
        [D, G, S],
        "the sender's rows were not recovered under its feet"
    );
}

#[test]
fn a_lock_held_by_another_process_stops_a_move_before_anything_is_saved() {
    let (w, opened, wire) = move_world(options(), 3, 3);
    let engine = &opened.engine;
    let held = jira::sync::lock::try_lock(outbox(&w, engine).path())
        .unwrap()
        .expect("free");
    let answer =
        block_on(engine.move_issues(ask(1, &ids(10, 1), "backlog", "sprint-12", None, None)));
    assert_eq!(answer.outcome, MoveOutcome::NotSent, "{answer:?}");
    assert_eq!(wire.count(), 0);
    assert!(rows(&w, engine).rows.is_empty());
    drop(held);
    let answer =
        block_on(engine.move_issues(ask(1, &ids(10, 1), "backlog", "sprint-12", None, None)));
    assert_eq!(answer.outcome, MoveOutcome::Done, "{answer:?}");
}

#[test]
fn a_failed_result_save_stops_the_later_groups_and_is_not_known() {
    let moving = ids(12, 120);
    let (w, opened, wire) = move_world_lists(
        {
            // Only the result save of group one fails: the file is not frozen.
            let hook: jira::store::outbox::WriteHook = Arc::new(|step| {
                if step == WriteStep::Result {
                    Err(StoreError::Injected("result".to_owned()))
                } else {
                    Ok(())
                }
            });
            Options {
                write_hook: Some(hook),
                ..options()
            }
        },
        132,
        &[],
        &ids(10, 2),
        &moving,
    );
    let answer = block_on(opened.engine.move_issues(the_move(&moving)));
    assert_eq!(wire.count(), 1, "no later group goes out");
    assert_eq!(answer.outcome, MoveOutcome::Unclear, "{answer:?}");
    assert!(answer.later_not_sent);
    assert!(
        answer.issues[..50]
            .iter()
            .all(|r| r.title == "Not known whether the change was made")
    );
    assert_eq!(
        heads(&states(&w, &opened.engine)),
        [G, S, S],
        "the file still says Sending"
    );
    let next = block_on(opened.engine.move_issues(the_move(&moving)));
    assert_eq!(next.outcome, MoveOutcome::NotSent);
    assert_eq!(heads(&states(&w, &opened.engine)), [U, N, N]);
    assert_eq!(wire.count(), 1);
}

/// A world where the FIRST result save of a move fails (and later ones work), with one issue moved
/// to sprint 12: the file is left saying `Sending`, exactly as a failed result save leaves it.
fn sending_move() -> (World, jira::sync::open::Opened, Arc<Wire>, String) {
    let moving = ids(10, 1);
    let seen = Arc::new(AtomicUsize::new(0));
    let hook: jira::store::outbox::WriteHook = Arc::new(move |step| {
        if step == WriteStep::Result && seen.fetch_add(1, Ordering::SeqCst) == 0 {
            Err(StoreError::Injected("result".to_owned()))
        } else {
            Ok(())
        }
    });
    let (w, opened, wire) = move_world_lists(
        Options {
            write_hook: Some(hook),
            ..options()
        },
        1,
        &[],
        &[],
        &moving,
    );
    let answer =
        block_on(
            opened
                .engine
                .move_issues(ask(1, &moving, "backlog", "sprint-12", None, None)),
        );
    assert_eq!(answer.outcome, MoveOutcome::Unclear, "{answer:?}");
    let local = answer.local_id.clone().expect("the change was saved");
    assert_eq!(states(&w, &opened.engine), [G], "the file says Sending");
    (w, opened, wire, local)
}

#[test]
fn a_check_recovers_a_sending_move_under_the_lock_before_it_reads_the_row() {
    // "Check again" on a move whose result could not be saved used to be refused as "not open":
    // the row was still `Sending`. It now runs the SAME recovery as the start and before a send,
    // under the SAME write lock, and only then looks at the row. It never sends.
    let (w, opened, wire, local) = sending_move();
    let before = wire.count();
    let checked = block_on(opened.engine.check_change(local, true));
    assert_ne!(
        checked.kind,
        AnswerKind::NotSent,
        "the row is recovered, not refused: {checked:?}"
    );
    assert_ne!(
        checked.title,
        jira::writes_view::say::no_such_change().title,
        "{checked:?}"
    );
    // The recovery ends the part at the recovery second and the check reads in that same second,
    // so it can prove nothing: the part is `Unclear`, never `Sending`.
    assert_eq!(states(&w, &opened.engine), [U]);
    assert_eq!(checked.kind, AnswerKind::Unclear, "{checked:?}");
    assert_eq!(wire.count(), before, "a check sends no request");
}

#[test]
fn a_check_refuses_while_another_process_may_still_be_sending() {
    // The write lock is what proves that no one is sending. While it is taken, a `Sending` row may
    // still be going out, so the check refuses instead of calling it unclear.
    let (w, opened, wire, local) = sending_move();
    let held = jira::sync::lock::try_lock(outbox(&w, &opened.engine).path())
        .expect("the lock file opens")
        .expect("the lock is free");
    let checked = block_on(opened.engine.check_change(local.clone(), true));
    assert_eq!(checked.kind, AnswerKind::NotSent, "{checked:?}");
    assert_eq!(checked.title, jira::writes_view::say::busy().title);
    assert_eq!(
        states(&w, &opened.engine),
        [G],
        "nothing was recovered under another process's lock"
    );
    assert_eq!(wire.count(), 1, "the check never sent");
    drop(held);
    // With the lock free, the same check recovers the row and reads.
    let again = block_on(opened.engine.check_change(local, true));
    assert_ne!(
        again.title,
        jira::writes_view::say::busy().title,
        "{again:?}"
    );
    assert_eq!(states(&w, &opened.engine), [U]);
}
