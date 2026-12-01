//! The safety of the queue of changes (story 8.10): what was refused, paused, stopped or is too old is
//! never sent, also when a save fails, the clock was set back or the thread panics. Each of the
//! first five tests failed on the code before its fix.

mod common;

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use jira::pending::PendingState::{NotSent, Queued, Unclear};
use jira::store::outbox::WriteStep;
use jira::sync::engine::writes_actions::Target;
use jira::sync::engine::{Engine, Options};
use jira::writes_view::AnswerKind;

use common::block_on;
use common::fake_writes::*;
use common::queue::*;
use common::world::*;

#[test]
fn a_refusal_that_cannot_be_saved_is_final_and_asks_jira_nothing_more() {
    let moving = Moving::default();
    let broken = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let fails = broken.clone();
    let (w, opened, wire) = write_world(Options {
        write_hook: Some(Arc::new(move |step| {
            if step == WriteStep::NotSent && fails.load(Ordering::SeqCst) {
                return Err(jira::store::StoreError::Injected("x".to_owned()));
            }
            Ok(())
        })),
        ..moving_options(&moving)
    });
    let engine = &opened.engine;
    let person = |who: Option<(String, String)>| {
        w.fake.with(|s| {
            let issue = s.issues.iter_mut().find(|issue| issue.id == "10");
            issue.unwrap().assignee = who.clone();
        });
    };
    let reads = || {
        let of_issue = |r: &&common::Recorded| r.method == "GET" && r.path.contains("/issue/10");
        w.server.requests().iter().filter(of_issue).count()
    };
    let held = block(engine);
    let answer = assign(engine, "10");
    person(Some(("acc-ana1".to_owned(), "Ana Ruiz".to_owned())));
    broken.store(true, Ordering::SeqCst);
    let before = reads();
    drop(held);
    wait_for("the queue to read the issue", || reads() > before);
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(reads(), before + 1, "it never asks Jira about it again");
    assert_eq!(states(engine), [Queued], "the refusal could not be saved");
    // Jira shows the old value again, and saving works again. The refusal still counts.
    person(None);
    broken.store(false, Ordering::SeqCst);
    poke(engine);
    let ended = settled(engine, answer);
    assert_eq!(ended.kind, AnswerKind::NotSent);
    assert_eq!(ended.title, "The issue changed in Jira", "the first reason");
    assert_eq!(wire.write_count(), 0);
    end(engine);
}

#[test]
fn a_pause_that_ended_before_the_queue_looked_still_stops_what_was_queued() {
    let moving = Moving::default();
    let closed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let inside = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (shut, count) = (closed.clone(), inside.clone());
    let (w, opened, wire) = write_world(Options {
        // The thread asks for this stamp, so the test can hold it in the middle of its work.
        stamp: Some(Arc::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
            while shut.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
            Some("the same".to_owned())
        })),
        ..moving_options(&moving)
    });
    let engine = &opened.engine;
    let held = block(engine);
    let answer = assign(engine, "10");
    closed.store(true, Ordering::SeqCst);
    let seen = inside.load(Ordering::SeqCst);
    wait_for("the thread to be held", || {
        inside.load(Ordering::SeqCst) > seen
    });
    // A sync gets a 401 and pauses. Then a person syncs, and that works.
    w.fake.with(|s| {
        s.fail_next.push(common::fake_jira::FailRule {
            kind: "myself".to_owned(),
            status: 401,
            remaining: 1,
            retry_after: None,
        })
    });
    sync(engine);
    assert!(engine.status().paused, "the 401 paused");
    sync(engine);
    assert!(!engine.status().paused, "the good sync ended the pause");
    drop(held);
    closed.store(false, Ordering::SeqCst);
    let ended = settled(engine, answer);
    assert_eq!(
        (ended.kind, ended.title.as_str()),
        (AnswerKind::NotSent, "Sync is paused")
    );
    assert_eq!(wire.write_count(), 0);
    end(engine);
}

#[test]
fn the_quit_question_and_a_stop_never_wait_for_a_save() {
    let moving = Moving::default();
    let closed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let inside = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (shut, reached) = (closed.clone(), inside.clone());
    let (_w, opened, wire) = write_world(Options {
        write_hook: Some(Arc::new(move |step| {
            while step == WriteStep::Queued && shut.load(Ordering::SeqCst) {
                reached.store(true, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(())
        })),
        ..moving_options(&moving)
    });
    let engine = opened.engine.clone();
    closed.store(true, Ordering::SeqCst);
    let adding = engine.clone();
    let add = std::thread::spawn(move || block_on(adding.assign("10".to_owned(), Target::Me)));
    wait_for("the save to be held", || inside.load(Ordering::SeqCst));
    let (done, answered) = std::sync::mpsc::channel();
    let asking = engine.clone();
    std::thread::spawn(move || {
        let asks = asking.quit_question().is_some();
        asking.stop();
        let _ = done.send(asks);
    });
    let quick = answered.recv_timeout(Duration::from_secs(1));
    closed.store(false, Ordering::SeqCst);
    let answer = add.join().unwrap();
    engine.join_all();
    assert_eq!(quick, Ok(true), "it must not wait, and the save counts");
    // Added or refused, it never goes out and never stays queued.
    assert!(matches!(
        answer.kind,
        AnswerKind::Queued | AnswerKind::NotSent
    ));
    assert!(!states(&engine).contains(&Queued));
    assert_eq!(wire.write_count(), 0);
}

#[test]
fn a_panic_of_the_thread_settles_everything_and_nothing_more_is_queued() {
    let moving = Moving::default();
    let (_w, opened, wire) = write_world(Options {
        write_hook: Some(Arc::new(|step| {
            assert!(step != WriteStep::Sent, "a made-up panic of the thread");
            Ok(())
        })),
        ..moving_options(&moving)
    });
    let engine = &opened.engine;
    let held = block(engine);
    assign(engine, "10");
    assign(engine, "11");
    drop(held);
    wait_for("both changes to end", || {
        states(engine) == [Unclear, NotSent]
    });
    assert_eq!(wire.write_count(), 1, "the request went out once");
    let refused = block_on(engine.assign("12".to_owned(), Target::Me));
    assert_eq!(refused.kind, AnswerKind::NotSent);
    assert!(engine.quit_question().is_none());
    end(engine);
}

#[test]
fn a_late_401_of_the_old_token_does_not_stop_what_was_queued_after_the_save() {
    let moving = Moving::default();
    let (_w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    wire.script(Rule::refuse(401).slow(Duration::from_millis(900)));
    let old = assign(engine, "10");
    wait_for("the old request", || wire.write_count() == 1);
    assert!(engine.settings_saved().is_ok());
    let new = assign(engine, "11");
    assert_eq!(settled(engine, old).kind, AnswerKind::Unclear);
    let ended = settled(engine, new);
    assert_eq!(ended.kind, AnswerKind::Done, "{ended:?}");
    assert!(!engine.status().paused);
    end(engine);
}

#[test]
fn sleep_cannot_hide_a_wall_clock_that_was_set_back() {
    // Seconds on each clock: the wall clock, the one that stops during sleep, and the steady one.
    let clocks: Arc<[std::sync::atomic::AtomicU64; 3]> = Arc::default();
    let read = |n: usize| {
        let clocks = clocks.clone();
        move || Duration::from_secs(clocks[n].load(Ordering::SeqCst))
    };
    let wall = read(0);
    let (_w, opened, wire) = write_world(Options {
        clock: Some(Arc::new(move || common::fake_jira::now() + wall())),
        monotonic: Some(Arc::new(read(1))),
        steady: Some(Arc::new(read(2))),
        ..Options::default()
    });
    let engine = &opened.engine;
    let held = block(engine);
    let answer = assign(engine, "10");
    // 1 minute awake and 20 asleep. Then the wall clock is set back by 20 minutes, so the first two
    // clocks agree that only 1 minute passed.
    clocks[2].store(21 * 60, Ordering::SeqCst);
    clocks[1].store(60, Ordering::SeqCst);
    clocks[0].store(60, Ordering::SeqCst);
    drop(held);
    let ended = settled(engine, answer);
    assert_eq!(
        (ended.kind, ended.title.as_str()),
        (AnswerKind::NotSent, "It waited too long")
    );
    // In time, but the wall clock was set back by 5 minutes: nothing is sent either.
    let held = block(engine);
    let second = assign(engine, "11");
    clocks[2].fetch_add(6 * 60, Ordering::SeqCst);
    clocks[1].fetch_add(60, Ordering::SeqCst);
    clocks[0].fetch_add(60, Ordering::SeqCst);
    drop(held);
    let ended = settled(engine, second);
    assert_eq!(
        (ended.kind, ended.title.as_str()),
        (AnswerKind::NotSent, "The clock of this Mac changed")
    );
    assert_eq!(wire.write_count(), 0);
    end(engine);
}

#[test]
fn nothing_goes_out_after_the_person_chose_to_quit() {
    let moving = Moving::default();
    let quits: Arc<std::sync::OnceLock<std::sync::Weak<Engine>>> = Arc::default();
    let (at_sending, engine_of) = (
        Arc::new(std::sync::atomic::AtomicBool::new(false)),
        quits.clone(),
    );
    let armed = at_sending.clone();
    let (_w, opened, wire) = write_world(Options {
        write_hook: Some(Arc::new(move |step| {
            // The person quits after the claim, while "Sending" is being saved.
            if step == WriteStep::Sending
                && armed.load(Ordering::SeqCst)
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
    at_sending.store(true, Ordering::SeqCst);
    let held = block(engine);
    let first = assign(engine, "10");
    let second = assign(engine, "11");
    drop(held);
    for answer in [first, second] {
        let ended = settled(engine, answer);
        assert_eq!(
            (ended.kind, ended.title.as_str()),
            (AnswerKind::NotSent, "proji closed before this was sent")
        );
    }
    let refused = block_on(engine.assign("12".to_owned(), Target::Me));
    assert_eq!(refused.kind, AnswerKind::NotSent);
    // Saving a draft still works: it is saved after the person chose to quit.
    assert!(block_on(engine.save_draft("10".to_owned(), "made up".to_owned(), 1)).saved);
    assert_eq!(wire.write_count(), 0);
    end(engine);
}

#[test]
fn a_claim_that_cannot_be_saved_waits_longer_each_time() {
    let moving = Moving::default();
    let (w, opened, wire) = write_world(Options {
        write_hook: Some(Arc::new(|step| match step {
            WriteStep::Claimed => Err(jira::store::StoreError::Injected("x".to_owned())),
            _ => Ok(()),
        })),
        ..moving_options(&moving)
    });
    let engine = &opened.engine;
    let reads = || {
        let of_issue = |r: &&common::Recorded| r.method == "GET" && r.path.contains("/issue/10");
        w.server.requests().iter().filter(of_issue).count()
    };
    let before = reads();
    assign(engine, "10");
    // The waits are 2 and then 5 seconds: two looks in 4 seconds, not one for each 250 ms.
    std::thread::sleep(Duration::from_secs(4));
    let asked = reads() - before;
    assert!((1..=2).contains(&asked), "{asked} reads");
    assert_eq!(states(engine), [Queued]);
    assert_eq!(wire.write_count(), 0);
    end(engine);
    assert_eq!(states(engine), [NotSent]);
}

#[test]
fn a_finished_change_never_replaces_the_refresh_of_another_issue() {
    let moving = Moving::default();
    let (w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    wire.script(Rule::ok().slow(Duration::from_millis(600)));
    let answer = assign(engine, "10");
    wait_for("the queue to send", || wire.write_count() == 1);
    // The person looks at another issue now, and Jira is slow.
    w.fake
        .with(|s| s.slow_detail = Some(Duration::from_millis(1500)));
    let pane = engine.clone();
    let refresh = std::thread::spawn(move || {
        let mode = jira::sync::engine::details::Mode::Explicit;
        block_on(pane.refresh_details("11".to_owned(), mode)).outcome
    });
    assert_eq!(settled(engine, answer).kind, AnswerKind::Done);
    assert_eq!(
        refresh.join().unwrap(),
        jira::detail_view::RefreshOutcome::Updated
    );
    end(engine);
}

#[test]
fn an_automatic_check_never_waits_for_the_queue() {
    let moving = Moving::default();
    let (_w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    wire.script(Rule::refuse(503));
    let first = assign(engine, "10");
    assert_eq!(settled(engine, first).kind, AnswerKind::Unclear);
    moving.offset.fetch_add(61, Ordering::SeqCst);
    let held = block(engine);
    assign(engine, "11");
    let began = Instant::now();
    block_on(engine.check_due());
    let took = began.elapsed();
    assert!(took < Duration::from_secs(3), "{took:?}");
    drop(held);
    end(engine);
}
