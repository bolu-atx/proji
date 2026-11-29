//! Checks of unclear moves (story 8.4, rule 7), with the real client, the real files and a fake
//! local server: a read that starts after the request ended proves a place move done, "not made"
//! waits 60 seconds, and an order-only move is never "not made". Every check only reads. NONE OF
//! THESE TESTS HAS BEEN RUN.

mod common;

use jira::moves_view::MoveOutcome;
use jira::pending::PendingState;
use jira::writes_view::AnswerKind;

use common::block_on;
use common::fake_moves::*;
use common::world::*;

fn local_id(w: &World, engine: &jira::sync::engine::Engine) -> String {
    rows(w, engine).rows[0].change.local_id().to_owned()
}

/// A move of `issues` from the backlog to sprint 12.
fn to_sprint(
    engine: &std::sync::Arc<jira::sync::engine::Engine>,
    issues: &[String],
) -> jira::moves_view::MoveAnswer {
    block_on(engine.move_issues(ask(1, issues, "backlog", "sprint-12", None, None)))
}

#[test]
fn a_later_read_that_shows_the_new_place_proves_the_move_done() {
    let moving = Moving::default();
    let (w, opened, wire) = move_world(moving_options(&moving), 12, 12);
    let engine = &opened.engine;
    let issues = ids(10, 3);
    // The server applied the move but the reply was lost.
    wire.script(Rule::applied_but(503));
    let answer = to_sprint(engine, &issues);
    assert_eq!(answer.outcome, MoveOutcome::Unclear, "{answer:?}");
    assert_eq!(
        states(&w, engine),
        [PendingState::Unclear; 3],
        "a lost reply is never done"
    );
    let sent = wire.count();
    // A read in the same second started at the end of the request: it proves nothing.
    let early = block_on(engine.check_change(local_id(&w, engine), true));
    assert_eq!(early.kind, AnswerKind::Unclear, "{early:?}");
    assert_eq!(states(&w, engine), [PendingState::Unclear; 3]);
    advance(&moving, &w.fake, 1);
    let answer = block_on(engine.check_change(local_id(&w, engine), true));
    assert_eq!(answer.kind, AnswerKind::Done, "{answer:?}");
    assert_eq!(states(&w, engine), [PendingState::Done; 3]);
    assert_eq!(wire.count(), sent, "a check only reads");
}

#[test]
fn not_made_none_of_them_needs_the_same_sixty_seconds() {
    let moving = Moving::default();
    let (w, opened, wire) = move_world(moving_options(&moving), 12, 12);
    let engine = &opened.engine;
    let issues = ids(10, 2);
    wire.script(Rule::refuse(503)); // nothing was applied
    assert_eq!(to_sprint(engine, &issues).outcome, MoveOutcome::Unclear);
    let id = local_id(&w, engine);
    advance(&moving, &w.fake, 59);
    assert_eq!(
        block_on(engine.check_change(id.clone(), true)).kind,
        AnswerKind::Unclear,
        "before 60 seconds, nothing can be said"
    );
    assert_eq!(states(&w, engine), [PendingState::Unclear; 2]);
    advance(&moving, &w.fake, 1);
    let answer = block_on(engine.check_change(id, true));
    assert_eq!(answer.kind, AnswerKind::NotMade, "{answer:?}");
    assert_eq!(
        states(&w, engine),
        [PendingState::NotMade; 2],
        "never NotSent"
    );
}

#[test]
fn an_order_only_move_is_never_not_made_however_late_the_check() {
    let moving = Moving::default();
    // Every issue is in sprint 11: ranking 12 and 13 before 10 changes the order only.
    let (w, opened, wire) = move_world(moving_options(&moving), 12, 0);
    let engine = &opened.engine;
    let issues = ids(12, 2);
    wire.script(Rule::partial(1, &reply_207(&[("12", 200), ("13", 503)])));
    let answer =
        block_on(engine.move_issues(ask(1, &issues, "sprint-11", "sprint-11", Some("10"), None)));
    assert_eq!(answer.outcome, MoveOutcome::Partial, "{answer:?}");
    assert_eq!(
        states(&w, engine),
        [PendingState::Done, PendingState::Unclear]
    );
    advance(&moving, &w.fake, 61);
    let answer = block_on(engine.check_change(local_id(&w, engine), true));
    // The place is right for both, but the list does not show the order that was asked for:
    // unclear, never "not made", because other people change orders.
    assert_ne!(answer.kind, AnswerKind::NotMade, "{answer:?}");
    let states = states(&w, engine);
    assert_eq!(
        states[0],
        PendingState::Done,
        "the settled issue stays done"
    );
    assert_ne!(states[1], PendingState::NotSent);
    assert_ne!(states[1], PendingState::NotMade);
}
