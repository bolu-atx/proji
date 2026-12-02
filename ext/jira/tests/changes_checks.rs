//! Checks of unclear changes (stories 8.1 to 8.3): a read that started after the request ended,
//! 59 and 60 seconds, a clock that jumps back, comments, the automatic check, and closing. NONE OF
//! THESE TESTS HAS BEEN RUN.

mod common;

use std::sync::Arc;
use std::sync::atomic::Ordering;

use jira::pending::PendingState;
use jira::store::outbox::Outbox;
use jira::sync::engine::writes_actions::Target;
use jira::sync::engine::{Engine, Options};
use jira::writes_view::{AnswerKind, WriteAnswer};

use common::block_on;
use common::fake_writes::*;
use common::world::*;

fn db_name(engine: &Engine) -> String {
    engine
        .store()
        .path()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned()
}

fn rows(w: &World, engine: &Engine) -> jira::store::outbox::Loaded {
    Outbox::open(&w.data_dir(), &db_name(engine), None)
        .unwrap()
        .load(&db_name(engine), "acc-1")
        .unwrap()
}

fn state_of(w: &World, engine: &Engine, issue: &str) -> PendingState {
    rows(w, engine)
        .rows
        .iter()
        .rev()
        .find(|r| r.change.issue_id() == issue)
        .unwrap()
        .change
        .state()
}

fn change(engine: &Arc<Engine>, issue: &str, transition: &str) -> WriteAnswer {
    let list = block_on(engine.allowed_status_changes(issue.to_owned()));
    settled(
        engine,
        block_on(engine.change_status(issue.to_owned(), list.list, transition.to_owned())),
    )
}

fn local_id(w: &World, engine: &Engine, issue: &str) -> String {
    rows(w, engine)
        .rows
        .iter()
        .rev()
        .find(|r| r.change.issue_id() == issue)
        .unwrap()
        .change
        .local_id()
        .to_owned()
}

#[test]
fn a_later_read_that_shows_the_new_value_proves_the_change_done() {
    let moving = Moving::default();
    let (w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    // The server applied the change but answered 503.
    wire.script(Rule::applied_but(503));
    assert_eq!(change(engine, "10", "21").kind, AnswerKind::Unclear);
    let id = local_id(&w, engine, "10");
    advance(&moving, &w.fake, 1);
    let answer = block_on(engine.check_change(id, true));
    assert_eq!(answer.kind, AnswerKind::Done, "{answer:?}");
    assert_eq!(state_of(&w, engine, "10"), PendingState::Done);
    assert_eq!(wire.write_count(), 1, "a check only reads");
}

#[test]
fn a_read_before_60_seconds_cannot_say_not_made_and_one_at_60_can() {
    let moving = Moving::default();
    let (w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    wire.script(Rule::refuse(503)); // not applied
    assert_eq!(change(engine, "10", "21").kind, AnswerKind::Unclear);
    let id = local_id(&w, engine, "10");
    advance(&moving, &w.fake, 59);
    assert_eq!(
        block_on(engine.check_change(id.clone(), true)).kind,
        AnswerKind::Unclear
    );
    assert_eq!(state_of(&w, engine, "10"), PendingState::Unclear);
    advance(&moving, &w.fake, 1);
    assert_eq!(
        block_on(engine.check_change(id, true)).kind,
        AnswerKind::NotMade
    );
    assert_eq!(
        state_of(&w, engine, "10"),
        PendingState::NotMade,
        "never NotSent"
    );
}

#[test]
fn a_value_that_is_neither_old_nor_new_closes_it_as_changed_elsewhere() {
    let moving = Moving::default();
    let (w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    wire.script(Rule::refuse(503));
    change(engine, "10", "21");
    // Somebody else moved the issue to "To Do" (10000).
    w.fake
        .with(|s| s.issues.iter_mut().find(|i| i.id == "10").unwrap().category = "new".to_owned());
    advance(&moving, &w.fake, 61);
    let id = local_id(&w, engine, "10");
    assert_eq!(
        block_on(engine.check_change(id, true)).kind,
        AnswerKind::Closed
    );
    assert_eq!(state_of(&w, engine, "10"), PendingState::ClosedUnknown);
}

#[test]
fn a_clock_that_jumps_back_proves_nothing_and_the_change_stays_unclear() {
    let moving = Moving::default();
    let (w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    advance(&moving, &w.fake, 100);
    wire.script(Rule::applied_but(503));
    change(engine, "10", "21");
    let id = local_id(&w, engine, "10");
    moving.offset.store(10, Ordering::SeqCst); // the clock went back
    let answer = block_on(engine.check_change(id, true));
    assert_eq!(answer.kind, AnswerKind::Unclear);
    assert_eq!(state_of(&w, engine, "10"), PendingState::Unclear);
}

#[test]
fn a_check_never_runs_during_a_hold() {
    let moving = Moving::default();
    let (w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    wire.script(Rule::refuse(429).retry_after("1000"));
    change(engine, "10", "21");
    let id = local_id(&w, engine, "10");
    let before = w.server.requests().len();
    advance(&moving, &w.fake, 61);
    assert_eq!(
        block_on(engine.check_change(id, true)).kind,
        AnswerKind::NotSent
    );
    assert_eq!(w.server.requests().len(), before, "no request of any kind");
}

#[test]
fn the_automatic_check_runs_once_after_60_seconds_and_never_in_a_loop() {
    let moving = Moving::default();
    let options = jira::sync::engine::Options {
        retry: Some(common::details::recording_retry().0),
        ..moving_options(&moving)
    };
    let (w, opened, wire) = write_world(options);
    let engine = &opened.engine;
    wire.script(Rule::refuse(503));
    change(engine, "10", "21");
    // The read of the check fails, so it proves nothing and the change stays unclear.
    w.fake.with(|s| {
        s.fail_next.push(common::fake_jira::FailRule {
            kind: "detail".to_owned(),
            status: 500,
            remaining: 100,
            retry_after: None,
        })
    });
    advance(&moving, &w.fake, 30);
    assert_eq!(block_on(engine.check_due()), 0, "too early");
    advance(&moving, &w.fake, 31);
    assert_eq!(block_on(engine.check_due()), 1);
    assert_eq!(state_of(&w, engine, "10"), PendingState::Unclear);
    let requests = w.server.requests().len();
    assert_eq!(
        block_on(engine.check_due()),
        0,
        "once for each run of the app"
    );
    assert_eq!(w.server.requests().len(), requests, "no request at all");
    // A person can still ask.
    w.fake.with(|s| s.fail_next.clear());
    let id = local_id(&w, engine, "10");
    assert_ne!(
        block_on(engine.check_change(id, true)).kind,
        AnswerKind::NotSent
    );
}

#[test]
fn closing_needs_the_warning_and_the_result_stays_not_known() {
    let (w, opened, wire) = write_world(options());
    let engine = &opened.engine;
    wire.script(Rule::refuse(503));
    change(engine, "10", "21");
    let id = local_id(&w, engine, "10");
    let refused = block_on(engine.close_unclear_change(id.clone(), false));
    assert_eq!(refused.kind, AnswerKind::NeedsConfirmation);
    assert_eq!(state_of(&w, engine, "10"), PendingState::Unclear);
    let closed = block_on(engine.close_unclear_change(id, true));
    assert_eq!(closed.kind, AnswerKind::Closed);
    assert_eq!(state_of(&w, engine, "10"), PendingState::ClosedUnknown);
}

fn draft(engine: &Arc<Engine>, issue: &str, text: &str, edit: u32) {
    let saved = block_on(engine.save_draft(issue.to_owned(), text.to_owned(), edit));
    assert!(saved.saved, "{saved:?}");
}

#[test]
fn a_posted_comment_is_proved_by_one_new_comment_and_that_comment_proves_one_draft() {
    let moving = Moving::default();
    // Reads retry with a sleeper that returns at once.
    let options = jira::sync::engine::Options {
        retry: Some(common::details::recording_retry().0),
        ..moving_options(&moving)
    };
    let (w, opened, wire) = write_world(options);
    let engine = &opened.engine;
    draft(engine, "10", "hello world", 1);
    wire.script(Rule::applied_but(503)); // posted, answer lost
    let answer = settled(
        engine,
        settled(
            engine,
            block_on(engine.post_comment("10".to_owned(), false, false)),
        ),
    );
    assert_eq!(answer.kind, AnswerKind::Unclear);
    assert!(
        block_on(engine.read_draft("10".to_owned())).text == "hello world",
        "the draft stays"
    );
    advance(&moving, &w.fake, 1);
    let id = local_id(&w, engine, "10");
    assert_eq!(
        block_on(engine.check_change(id, true)).kind,
        AnswerKind::Done
    );
    assert!(
        block_on(engine.read_draft("10".to_owned())).text.is_empty(),
        "deleted after done"
    );
    let used = Outbox::open(&w.data_dir(), &db_name(engine), None)
        .unwrap()
        .used_comment_ids(&db_name(engine), "acc-1")
        .unwrap();
    assert_eq!(used, vec!["6001".to_owned()]);
    // The same text again, but the list of earlier IDs could not be read: nothing can be proved.
    w.fake.with(|s| {
        s.fail_next.push(common::fake_jira::FailRule {
            kind: "comments".to_owned(),
            status: 500,
            remaining: 50,
            retry_after: None,
        })
    });
    draft(engine, "10", "hello world", 2);
    // Story 8.10: the queue cannot read the list, so it asks first; the yes then posts edit 2.
    let needs = settled(
        engine,
        block_on(engine.post_comment("10".to_owned(), false, false)),
    );
    assert_eq!(needs.kind, AnswerKind::NotSent);
    wire.script(Rule::refuse(503));
    let unchecked = settled(
        engine,
        block_on(engine.post_comment("10".to_owned(), true, false)),
    );
    assert_eq!(unchecked.kind, AnswerKind::Unclear);
    w.fake.with(|s| s.fail_next.clear());
    advance(&moving, &w.fake, 120);
    let second = local_id(&w, engine, "10");
    let answer = block_on(engine.check_change(second, true));
    assert_eq!(
        answer.kind,
        AnswerKind::Unclear,
        "never provable without the earlier IDs"
    );
}

#[test]
fn an_assignment_check_reads_the_assignee_by_id() {
    let moving = Moving::default();
    let (w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    block_on(engine.search_people("10".to_owned(), String::new(), 0));
    wire.script(Rule::applied_but(503));
    let answer = settled(
        engine,
        block_on(engine.assign("10".to_owned(), Target::Person("acc-ana1".to_owned()))),
    );
    assert_eq!(answer.kind, AnswerKind::Unclear);
    advance(&moving, &w.fake, 1);
    let id = local_id(&w, engine, "10");
    assert_eq!(
        block_on(engine.check_change(id, true)).kind,
        AnswerKind::Done
    );
}

// ---- too many events (story 8.3's review) ---------------------------------------------------------------------

/// The "the changes were updated" events: the number of them in the wakes.
fn change_events(wakes: &[jira::sync::engine::Wake]) -> usize {
    wakes
        .iter()
        .filter(|wake| matches!(wake, jira::sync::engine::Wake::Changes(_)))
        .count()
}

#[test]
fn a_check_where_nothing_a_screen_shows_changed_sends_no_event() {
    let moving = Moving::default();
    let (w, mut opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    // A row that ended long ago is still in the outbox: it used to make every check send an event.
    wire.script(Rule::refuse(503));
    change(engine, "10", "21");
    assert_eq!(state_of(&w, engine, "10"), PendingState::Unclear);
    drain(&mut opened.wakes);
    // Too early for the automatic check, so no check runs and nothing can change.
    advance(&moving, &w.fake, 30);
    assert_eq!(block_on(engine.check_due()), 0);
    assert_eq!(change_events(&drain(&mut opened.wakes)), 0);
    // A second check at the same time is the same: still nothing.
    assert_eq!(block_on(engine.check_due()), 0);
    assert_eq!(change_events(&drain(&mut opened.wakes)), 0);
}

#[test]
fn a_done_change_confirmed_with_the_same_values_sends_exactly_one_event() {
    let moving = Moving::default();
    // The change is made, but the read that would confirm it at once fails: the `Done` change then waits for the
    // next sync of the issue to carry the new value. The queue also reads the issue BEFORE the request, so the
    // failure is set only after the request.
    let fake: Arc<std::sync::OnceLock<Arc<std::sync::Mutex<common::fake_jira::State>>>> =
        Arc::default();
    let state = fake.clone();
    let (w, mut opened, wire) = write_world(Options {
        write_hook: Some(Arc::new(move |step| {
            if step == jira::store::outbox::WriteStep::Sent
                && let Some(state) = state.get()
            {
                state
                    .lock()
                    .unwrap()
                    .fail_next
                    .push(common::fake_jira::FailRule {
                        kind: "detail".to_owned(),
                        status: 500,
                        remaining: 1,
                        retry_after: None,
                    });
            }
            Ok(())
        })),
        ..moving_options(&moving)
    });
    assert!(fake.set(w.fake.state.clone()).is_ok());
    let engine = &opened.engine;
    let list = block_on(engine.allowed_status_changes("10".to_owned()));
    drain(&mut opened.wakes);
    wire.script(Rule::ok());
    let answer = settled(
        engine,
        block_on(engine.change_status("10".to_owned(), list.list, "21".to_owned())),
    );
    assert_eq!(answer.kind, AnswerKind::Done);
    assert_eq!(state_of(&w, engine, "10"), PendingState::Done);
    // Queued, claimed, ended, and (last of all) the end of the read after it.
    let mut events = 0;
    wait_for("the events of the change", || {
        events += change_events(&drain(&mut opened.wakes));
        events >= 4
    });
    assert_eq!(events, 4);
    // The next sync reads the issue with the change's own values: the same values as before, no new revision, and
    // the change stops waiting for a read. Exactly one event says so. The sync must start after the
    // request ended: a read from the same second is not newer than the change, so the clock moves on.
    advance(&moving, &w.fake, 1);
    sync(&opened.engine);
    let wakes = drain(&mut opened.wakes);
    assert_eq!(change_events(&wakes), 1, "{wakes:?}");
    // The next check has nothing new to say.
    assert_eq!(block_on(engine.check_due()), 0);
    assert_eq!(change_events(&drain(&mut opened.wakes)), 0);
}
