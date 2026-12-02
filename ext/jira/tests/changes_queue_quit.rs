//! The queue of changes (story 8.10), after its second review: what may still go out after the person
//! chose to quit, one change that cannot go on, short rate limits, and a late 401 of a menu. Each of
//! these tests failed on the code before its fix.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use jira::pending::PendingState::Queued;
use jira::store::outbox::WriteStep;
use jira::sync::engine::Options;
use jira::writes_view::AnswerKind;

use common::block_on;
use common::fake_writes::*;
use common::queue::*;
use common::world::*;

/// How many GET requests named issue 10.
fn reads(w: &World) -> usize {
    let of_issue = |r: &&common::Recorded| r.method == "GET" && r.path.contains("/issue/10");
    w.server.requests().iter().filter(of_issue).count()
}

#[test]
fn a_comment_that_waits_behind_the_queue_is_not_sent_after_quit() {
    let moving = Moving::default();
    let (w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    let draft = block_on(engine.save_draft("11".to_owned(), "made up".to_owned(), 1));
    assert!(draft.saved);
    wire.script(Rule::ok().slow(Duration::from_millis(1500)));
    let first = assign(engine, "10");
    wait_for("the queue to send", || wire.write_count() == 1);
    // Story 8.10: the comment is queued behind the change that is out. The person chooses Quit,
    // and the draft is still being saved, so the engine is not stopped yet.
    let queued = block_on(engine.post_comment("11".to_owned(), false, false));
    assert_eq!(queued.kind, AnswerKind::Queued, "{queued:?}");
    engine.stop_queue();
    let posted = settled(engine, queued);
    assert_eq!(posted.kind, AnswerKind::NotSent, "{posted:?}");
    let kept = block_on(engine.read_draft("11".to_owned()));
    assert_eq!(kept.text, "made up", "the draft stays");
    let _ = &w;
    assert_eq!(settled(engine, first).kind, AnswerKind::Done);
    assert_eq!(
        wire.write_count(),
        1,
        "only the request that was already out"
    );
    end(engine);
}

#[test]
fn after_quit_the_queue_starts_no_new_read_either() {
    let moving = Moving::default();
    let (w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    let list = block_on(engine.allowed_status_changes("10".to_owned()));
    let before = reads(&w);
    *wire.next_transitions.lock().unwrap() = Some((0, Duration::from_millis(1000)));
    let answer = block_on(engine.change_status("10".to_owned(), list.list, "21".to_owned()));
    assert_eq!(answer.kind, AnswerKind::Queued);
    wait_for("the first read", || reads(&w) == before + 1);
    engine.stop_queue();
    assert_eq!(settled(engine, answer).kind, AnswerKind::NotSent);
    assert_eq!(reads(&w), before + 1, "no read starts after the quit");
    assert_eq!(wire.write_count(), 0);
    end(engine);
}

#[test]
fn a_change_that_cannot_go_on_does_not_hold_up_another_issue() {
    let moving = Moving::default();
    let failed = Arc::new(AtomicBool::new(false));
    let (_w, opened, wire) = write_world(Options {
        write_hook: Some(Arc::new(move |step| {
            // Only the first claim fails.
            if step == WriteStep::Claimed && !failed.swap(true, Ordering::SeqCst) {
                return Err(jira::store::StoreError::Injected("x".to_owned()));
            }
            Ok(())
        })),
        ..moving_options(&moving)
    });
    let engine = &opened.engine;
    let held = block(engine);
    let (first, second) = (assign(engine, "10"), assign(engine, "11"));
    drop(held);
    assert_eq!(settled(engine, second).kind, AnswerKind::Done);
    assert_eq!(states(engine)[0], Queued, "the first one still waits");
    // Its own next try comes from the steady clock, which stands still in this test.
    moving.offset.fetch_add(10, Ordering::SeqCst);
    poke(engine);
    assert_eq!(settled(engine, first).kind, AnswerKind::Done);
    let path = |issue: &str| format!("PUT /rest/api/3/issue/{issue}/assignee");
    assert_eq!(wire.writes(), [path("11"), path("10")]);
    end(engine);
}

#[test]
fn a_short_rate_limit_before_the_claim_lets_the_change_wait() {
    let moving = Moving::default();
    let (w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    let held = block(engine);
    let answer = assign(engine, "10");
    w.fake.with(|s| {
        s.fail_next.push(common::fake_jira::FailRule {
            kind: "detail".to_owned(),
            status: 429,
            remaining: 3,
            retry_after: Some("0".to_owned()),
        })
    });
    drop(held);
    wait_for("the rate limit to end", || {
        w.fake
            .with(|s| s.fail_next.iter().all(|rule| rule.remaining == 0))
    });
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(states(engine), [Queued]);
    moving.offset.fetch_add(10, Ordering::SeqCst);
    poke(engine);
    assert_eq!(settled(engine, answer).kind, AnswerKind::Done);
    assert_eq!(wire.write_count(), 1);
    end(engine);
}

#[test]
fn a_late_401_of_a_menu_does_not_stop_what_was_queued_after_the_save() {
    let moving = Moving::default();
    let (_w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    *wire.next_transitions.lock().unwrap() = Some((401, Duration::from_millis(1000)));
    let menu = engine.clone();
    let old = std::thread::spawn(move || block_on(menu.allowed_status_changes("10".to_owned())));
    wait_for("the old read", || {
        wire.next_transitions.lock().unwrap().is_none()
    });
    assert!(engine.settings_saved().is_ok());
    let held = block(engine);
    let new = assign(engine, "11");
    assert!(old.join().unwrap().text.is_some(), "the old read failed");
    assert!(!engine.status().paused, "it was the old token's");
    drop(held);
    let ended = settled(engine, new);
    assert_eq!(ended.kind, AnswerKind::Done, "{ended:?}");
    end(engine);
}

#[test]
fn closing_does_not_wait_for_a_read_of_the_queue() {
    let moving = Moving::default();
    let (w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    let list = block_on(engine.allowed_status_changes("10".to_owned()));
    let before = reads(&w);
    *wire.next_transitions.lock().unwrap() = Some((0, Duration::from_millis(3500)));
    let answer = block_on(engine.change_status("10".to_owned(), list.list, "21".to_owned()));
    assert_eq!(answer.kind, AnswerKind::Queued);
    wait_for("the read", || reads(&w) == before + 1);
    let began = std::time::Instant::now();
    end(engine);
    let took = began.elapsed();
    assert!(took < Duration::from_millis(2000), "{took:?}");
    assert_eq!(states(engine), [jira::pending::PendingState::NotSent]);
    assert_eq!(wire.write_count(), 0);
}

#[test]
fn an_assignee_that_changed_while_the_menu_was_open_is_never_replaced_unseen() {
    let moving = Moving::default();
    let (w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    let me = || jira::sync::engine::writes_actions::Target::Me;
    block_on(engine.assignee_menu_opened("10".to_owned()));
    // A sync brings another assignee while the menu is open.
    w.fake.with(|s| {
        let issue = s.issues.iter_mut().find(|issue| issue.id == "10").unwrap();
        issue.assignee = Some(("acc-ana1".to_owned(), "Ana Ruiz".to_owned()));
    });
    advance(&moving, &w.fake, 5);
    sync(engine);
    let refused = block_on(engine.assign("10".to_owned(), me()));
    assert_eq!(refused.title, "The shown assignee changed");
    // Opened again, the menu shows Ana, and the change is based on that.
    block_on(engine.assignee_menu_opened("10".to_owned()));
    let answer = block_on(engine.assign("10".to_owned(), me()));
    assert_eq!(settled(engine, answer).kind, AnswerKind::Done);
    assert_eq!(wire.write_count(), 1);
    end(engine);
}

#[test]
fn a_comment_at_its_last_gate_is_not_sent_after_quit() {
    let moving = Moving::default();
    let quits: Arc<std::sync::OnceLock<std::sync::Weak<jira::sync::engine::Engine>>> =
        Arc::default();
    let engine_of = quits.clone();
    let (_w, opened, wire) = write_world(Options {
        write_hook: Some(Arc::new(move |step| {
            // The last moment: "Sending" is being saved, and only the last gate is left.
            if step == WriteStep::Sending
                && let Some(engine) = engine_of.get().and_then(|engine| engine.upgrade())
            {
                engine.stop_queue();
            }
            Ok(())
        })),
        ..moving_options(&moving)
    });
    let engine = &opened.engine;
    assert!(quits.set(Arc::downgrade(engine)).is_ok());
    let draft = block_on(engine.save_draft("11".to_owned(), "made up".to_owned(), 1));
    assert!(draft.saved);
    let posted = settled(
        engine,
        block_on(engine.post_comment("11".to_owned(), false, false)),
    );
    // The last gate, or the queue's own clean-up at the stop, settles it: both say why.
    assert_eq!(posted.kind, AnswerKind::NotSent, "{posted:?}");
    assert!(
        ["proji is closing", "proji closed before this was sent"].contains(&posted.title.as_str()),
        "{posted:?}"
    );
    assert_eq!(states(engine), [jira::pending::PendingState::NotSent]);
    assert_eq!(wire.write_count(), 0);
    let kept = block_on(engine.read_draft("11".to_owned()));
    assert_eq!(kept.text, "made up", "the draft stays");
}

#[test]
fn no_change_goes_out_before_a_short_rate_limit_ends() {
    let moving = Moving::default();
    let base = moving_options(&moving);
    let mut retry = jira::api::Retry::standard(base.clock.clone().unwrap());
    // The waits between the tries of one read take no time here.
    retry.sleep = Arc::new(|_| Box::pin(std::future::ready(())));
    let (w, opened, wire) = write_world(Options {
        retry: Some(retry),
        ..base
    });
    let engine = &opened.engine;
    let held = block(engine);
    let (first, second) = (assign(engine, "10"), assign(engine, "11"));
    w.fake.with(|s| {
        s.fail_next.push(common::fake_jira::FailRule {
            kind: "detail".to_owned(),
            status: 429,
            remaining: 3,
            retry_after: Some("20".to_owned()),
        })
    });
    drop(held);
    wait_for("the third 429", || {
        w.fake
            .with(|s| s.fail_next.iter().all(|rule| rule.remaining == 0))
    });
    let asked = w.server.requests().len();
    for seconds in [0, 10, 9] {
        moving.offset.fetch_add(seconds, Ordering::SeqCst);
        poke(engine);
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(wire.write_count(), 0, "Jira asked to wait 20 seconds");
        assert_eq!(w.server.requests().len(), asked, "no read either");
    }
    moving.offset.fetch_add(2, Ordering::SeqCst);
    poke(engine);
    for answer in [first, second] {
        assert_eq!(settled(engine, answer).kind, AnswerKind::Done);
    }
    assert_eq!(wire.write_count(), 2);
    end(engine);
}

#[test]
fn two_changes_that_cannot_go_on_do_not_starve_a_third() {
    let moving = Moving::default();
    let clock = moving.offset.clone();
    let claims = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (_w, opened, wire) = write_world(Options {
        write_hook: Some(Arc::new(move |step| {
            // Two tries fail, and each takes longer than the first retry wait. So after the second,
            // the first change is due again.
            if step == WriteStep::Claimed && claims.fetch_add(1, Ordering::SeqCst) < 2 {
                clock.fetch_add(40, Ordering::SeqCst);
                return Err(jira::store::StoreError::Injected("x".to_owned()));
            }
            Ok(())
        })),
        ..moving_options(&moving)
    });
    let engine = &opened.engine;
    let held = block(engine);
    let answers = ["10", "11", "12"].map(|issue| assign(engine, issue));
    drop(held);
    let [_, _, third] = answers;
    assert_eq!(settled(engine, third).kind, AnswerKind::Done);
    let first = wire.writes().first().cloned();
    let path = "PUT /rest/api/3/issue/12/assignee";
    assert_eq!(first.as_deref(), Some(path), "its turn came first");
    end(engine);
}

/// A world whose retries take no time.
fn rate_limited_world(moving: &Moving) -> (World, jira::sync::open::Opened, Arc<Wire>) {
    let base = moving_options(moving);
    let mut retry = jira::api::Retry::standard(base.clock.clone().unwrap());
    retry.sleep = Arc::new(|_| Box::pin(std::future::ready(())));
    write_world(Options {
        retry: Some(retry),
        ..base
    })
}

/// Three tries of `kind` get a 429 that asks for 20 seconds.
fn limit(w: &World, kind: &str) {
    w.fake.with(|s| {
        s.fail_next.push(common::fake_jira::FailRule {
            kind: kind.to_owned(),
            status: 429,
            remaining: 3,
            retry_after: Some("20".to_owned()),
        })
    });
}

/// Nothing is sent before the 20 seconds end, and then it is.
fn sent_only_after_the_wait(
    moving: &Moving,
    engine: &Arc<jira::sync::engine::Engine>,
    wire: &Wire,
    answer: jira::writes_view::WriteAnswer,
) {
    for seconds in [0, 10, 9] {
        moving.offset.fetch_add(seconds, Ordering::SeqCst);
        poke(engine);
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(wire.write_count(), 0, "Jira asked to wait 20 seconds");
    }
    moving.offset.fetch_add(2, Ordering::SeqCst);
    poke(engine);
    assert_eq!(settled(engine, answer).kind, AnswerKind::Done);
}

#[test]
fn a_short_rate_limit_of_the_account_check_holds_the_queue() {
    let moving = Moving::default();
    let (w, opened, wire) = rate_limited_world(&moving);
    let engine = &opened.engine;
    let held = block(engine);
    let answer = assign(engine, "10");
    limit(&w, "myself");
    drop(held);
    wait_for("the third 429", || {
        w.fake
            .with(|s| s.fail_next.iter().all(|rule| rule.remaining == 0))
    });
    sent_only_after_the_wait(&moving, engine, &wire, answer);
    end(engine);
}

#[test]
fn a_short_rate_limit_of_a_sync_holds_the_queue_too() {
    let moving = Moving::default();
    let (w, opened, wire) = rate_limited_world(&moving);
    let engine = &opened.engine;
    limit(&w, "search");
    sync(engine);
    assert!(engine.status().last_failure.is_some(), "the sync failed");
    let answer = assign(engine, "10");
    sent_only_after_the_wait(&moving, engine, &wire, answer);
    end(engine);
}
