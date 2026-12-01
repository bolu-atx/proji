//! The queue of changes (story 8.10) with the real client, the real files in temporary folders, the
//! real thread and a fake local server.

mod common;

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use jira::pending::PendingState::{self, Done, NotSent, Queued, Rejected, Unclear};
use jira::store::outbox::owner::QueueOwner;
use jira::store::outbox::{Outbox, WriteStep};
use jira::sync::engine::writes_actions::Target;
use jira::sync::engine::{Engine, Options};
use jira::sync::lock::{SyncLock, try_lock};
use jira::writes_view::{AnswerKind, WriteAnswer};

use common::block_on;
use common::fake_writes::*;
use common::world::*;

fn file(engine: &Engine) -> (std::path::PathBuf, String) {
    let path = engine.store().path();
    let name = path.file_name().unwrap().to_str().unwrap().to_owned();
    (path.parent().unwrap().to_owned(), name)
}

fn outbox(engine: &Engine) -> Outbox {
    let (dir, name) = file(engine);
    Outbox::open(&dir, &name, None).unwrap()
}

/// The issue, the state and the message's title of each change, oldest first.
fn changes(engine: &Engine) -> Vec<(String, PendingState, String)> {
    let (_, name) = file(engine);
    let loaded = outbox(engine).load(&name, "acc-1").unwrap();
    let row = |row: &jira::store::outbox::Row| {
        let title = row.message.as_ref().map(|m| m.title.clone());
        (
            row.change.issue_id().to_owned(),
            row.change.state(),
            title.unwrap_or_default(),
        )
    };
    loaded.rows.iter().map(row).collect()
}

fn states(engine: &Engine) -> Vec<PendingState> {
    changes(engine).into_iter().map(|change| change.1).collect()
}

/// Another process that sends: while this is held, the queue waits.
fn block(engine: &Engine) -> SyncLock {
    try_lock(outbox(engine).path()).unwrap().expect("free")
}

fn assign(engine: &Arc<Engine>, issue: &str) -> WriteAnswer {
    let answer = block_on(engine.assign(issue.to_owned(), Target::Me));
    assert_eq!(answer.kind, AnswerKind::Queued, "{answer:?}");
    answer
}

/// Makes the thread look at everything again. Cancelling an unknown change changes nothing.
fn poke(engine: &Arc<Engine>) {
    block_on(engine.cancel_change("no-such-change".to_owned()));
}

fn end(engine: &Engine) {
    engine.stop();
    engine.join_all();
}

#[test]
fn quick_changes_do_not_wait_and_go_out_in_order_and_one_failure_stops_nothing() {
    let moving = Moving::default();
    let (_w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    wire.script(Rule::ok().slow(Duration::from_millis(1200)));
    wire.script(Rule::refuse(400));
    let began = Instant::now();
    let answers = ["12", "10", "11"].map(|issue| assign(engine, issue));
    assert!(
        began.elapsed() < Duration::from_millis(1000),
        "no answer waits for Jira: {:?}",
        began.elapsed()
    );
    let kinds = answers.map(|answer| settled(engine, answer).kind);
    assert_eq!(
        kinds,
        [AnswerKind::Done, AnswerKind::Rejected, AnswerKind::Done]
    );
    let path = |issue: &str| format!("PUT /rest/api/3/issue/{issue}/assignee");
    assert_eq!(wire.writes(), [path("12"), path("10"), path("11")]);
    assert_eq!(states(engine), [Done, Rejected, Done]);
    end(engine);
}

#[test]
fn a_second_change_of_the_field_waits_but_another_field_does_not() {
    let moving = Moving::default();
    let (_w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    let held = block(engine);
    let first = assign(engine, "10");
    let nobody = block_on(engine.assign("10".to_owned(), Target::Nobody));
    assert_eq!(nobody.kind, AnswerKind::NotSent);
    let label = block_on(engine.change_label("10".to_owned(), "new".to_owned(), true));
    assert_eq!(label.kind, AnswerKind::Queued);
    assert_eq!(wire.write_count(), 0);
    drop(held);
    assert_eq!(settled(engine, first).kind, AnswerKind::Done);
    assert_eq!(settled(engine, label).kind, AnswerKind::Done);
    // It is based on what the screen shows, not on the last sync, which still says "unassigned".
    let next = block_on(engine.assign("10".to_owned(), Target::Nobody));
    assert_eq!(settled(engine, next).kind, AnswerKind::Done);
    assert_eq!(wire.write_count(), 3);
    end(engine);
}

#[test]
fn a_comment_waits_for_this_sessions_queue_but_not_for_another_process() {
    let moving = Moving::default();
    let (_w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    let draft = block_on(engine.save_draft("11".to_owned(), "made up".to_owned(), 1));
    assert!(draft.saved);
    let held = block(engine);
    let refused = block_on(engine.post_comment("11".to_owned(), false, false));
    assert_eq!(refused.title, "Another change is being sent");
    drop(held);
    wire.script(Rule::ok().slow(Duration::from_millis(900)));
    let first = assign(engine, "10");
    wait_for("the queue to send", || wire.write_count() == 1);
    assert!(engine.quit_question().is_some());
    let posted = block_on(engine.post_comment("11".to_owned(), false, false));
    assert_eq!(posted.kind, AnswerKind::Done, "{posted:?}");
    assert_eq!(settled(engine, first).kind, AnswerKind::Done);
    assert_eq!(wire.write_count(), 2);
    end(engine);
}

#[test]
fn quitting_asks_only_while_something_would_be_lost() {
    let moving = Moving::default();
    let (w, opened, _wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    let asks = || engine.quit_question().is_some();
    assert!(!asks());
    let held = block(engine);
    let first = assign(engine, "10");
    assert!(asks());
    // Another copy cancels it. This session's record of it goes too, or it would ask for ever.
    let other = w.open(moving_options(&moving));
    block_on(other.engine.cancel_change(first.local_id.unwrap()));
    wait_for("the record of the cancelled change to go", || !asks());
    let second = assign(engine, "11");
    assert!(asks());
    drop(held);
    assert_eq!(settled(engine, second).kind, AnswerKind::Done);
    wait_for("nothing to be left", || !asks());
    // A person's own cancel leaves no message to dismiss.
    let read = block_on(engine.read_changes(Some("10".to_owned())));
    assert!(read.changes.is_empty(), "{read:?}");
    end(&other.engine);
    end(engine);
}

#[test]
fn a_cancelled_change_is_never_sent_and_the_next_one_is() {
    let moving = Moving::default();
    let (_w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    let held = block(engine);
    let (first, second) = (assign(engine, "10"), assign(engine, "11"));
    let id = first.local_id.clone().unwrap();
    let said = block_on(engine.cancel_change(id.clone()));
    assert_eq!(said.title, "Cancelled");
    let again = block_on(engine.cancel_change(id));
    assert_eq!(again.title, "It is too late to cancel");
    drop(held);
    assert_eq!(settled(engine, second.clone()).kind, AnswerKind::Done);
    let late = block_on(engine.cancel_change(second.local_id.unwrap()));
    assert_eq!(late.title, "It is too late to cancel");
    assert_eq!(states(engine), [NotSent, Done]);
    assert_eq!(wire.writes(), ["PUT /rest/api/3/issue/11/assignee"]);
    end(engine);
}

#[test]
fn a_change_that_someone_else_overtook_is_not_sent() {
    let moving = Moving::default();
    let (w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    let list = block_on(engine.allowed_status_changes("11".to_owned()));
    let held = block(engine);
    let person = assign(engine, "10");
    let status = block_on(engine.change_status("11".to_owned(), list.list, "21".to_owned()));
    let label = block_on(engine.change_label("12".to_owned(), "new".to_owned(), true));
    w.fake.with(|s| {
        for issue in &mut s.issues {
            match issue.id.as_str() {
                "10" => issue.assignee = Some(("acc-ana1".to_owned(), "Ana Ruiz".to_owned())),
                "12" => issue.labels.push("new".to_owned()),
                _ => {}
            }
        }
    });
    // The chosen change is not allowed any more.
    *wire.transitions.lock().unwrap() = Some(serde_json::json!({"transitions": []}));
    drop(held);
    assert_eq!(settled(engine, person).title, "The issue changed in Jira");
    assert_eq!(settled(engine, status).title, "Open the issue in Jira");
    assert_eq!(settled(engine, label).title, "Nothing to change");
    assert_eq!(wire.write_count(), 0);
    assert_eq!(states(engine), [NotSent, NotSent, NotSent]);
    end(engine);
}

#[test]
fn a_change_waits_for_a_hold_and_is_not_sent_after_ten_minutes() {
    let moving = Moving::default();
    let (_w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    wire.script(Rule::refuse(429).retry_after("3600"));
    let first = assign(engine, "10");
    assert_eq!(settled(engine, first).kind, AnswerKind::Unclear);
    assign(engine, "11");
    moving.offset.fetch_add(599, Ordering::SeqCst);
    poke(engine);
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(states(engine), [Unclear, Queued], "still in time");
    moving.offset.fetch_add(1, Ordering::SeqCst);
    poke(engine);
    wait_for("the change to be too old", || {
        states(engine) == [Unclear, NotSent]
    });
    assert_eq!(changes(engine)[1].2, "It waited too long");
    assert_eq!(wire.write_count(), 1, "only the first one ever went out");
    end(engine);
}

#[test]
fn a_change_goes_out_after_a_hold_ends_in_time() {
    let moving = Moving::default();
    let (_w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    wire.script(Rule::refuse(429).retry_after("120"));
    let first = assign(engine, "10");
    assert_eq!(settled(engine, first).kind, AnswerKind::Unclear);
    let second = assign(engine, "11");
    moving.offset.fetch_add(121, Ordering::SeqCst);
    poke(engine);
    assert_eq!(settled(engine, second).kind, AnswerKind::Done);
    assert_eq!(
        states(engine),
        [Unclear, Done],
        "the first is never sent again"
    );
    assert_eq!(wire.write_count(), 2);
    end(engine);
}

#[test]
fn a_401_stops_the_queue_and_the_rest_is_not_sent() {
    let moving = Moving::default();
    let (_w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    let held = block(engine);
    // With a wait too: the end of the wait must not start the queue again.
    wire.script(Rule::refuse(401).retry_after("60"));
    let answers = ["10", "11", "12"].map(|issue| assign(engine, issue));
    drop(held);
    let ends = answers.map(|answer| settled(engine, answer));
    // The spec lists no 401 for an assignment, so it proves nothing about this one. It still stops
    // the queue.
    assert_eq!(ends[0].kind, AnswerKind::Unclear);
    for end in &ends[1..] {
        assert_eq!(
            (end.kind, end.title.as_str()),
            (AnswerKind::NotSent, "Sync is paused")
        );
    }
    assert_eq!(wire.write_count(), 1);
    let refused = block_on(engine.assign("11".to_owned(), Target::Me));
    assert_eq!(refused.kind, AnswerKind::NotSent);
    end(engine);
}

#[test]
fn closing_settles_what_waits_and_a_new_start_never_sends_it() {
    let moving = Moving::default();
    let (w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    let held = block(engine);
    assign(engine, "10");
    end(engine);
    assert_eq!(states(engine), [NotSent]);
    assert_eq!(changes(engine)[0].2, "proji closed before this was sent");
    let after = block_on(engine.assign("11".to_owned(), Target::Me));
    assert_eq!(
        after.kind,
        AnswerKind::NotSent,
        "nothing is added after the end"
    );
    let owners = |w: &World| {
        let is_owner = |p: &&std::path::PathBuf| p.to_string_lossy().contains(".owner-");
        w.data_files().iter().filter(is_owner).count()
    };
    assert_eq!(owners(&w), 0);
    drop(held);
    let again = w.open(moving_options(&moving));
    // A change ID has the time in it, and this clock stands still.
    moving.offset.fetch_add(1, Ordering::SeqCst);
    let next = assign(&again.engine, "12");
    assert_eq!(settled(&again.engine, next).kind, AnswerKind::Done);
    assert_eq!(states(&again.engine), [NotSent, Done]);
    assert_eq!(wire.writes(), ["PUT /rest/api/3/issue/12/assignee"]);
    end(&again.engine);
}

#[test]
fn an_end_that_cannot_be_saved_leaves_proof_and_the_next_start_settles_it() {
    let moving = Moving::default();
    let (w, opened, wire) = write_world(Options {
        write_hook: Some(Arc::new(|step| match step {
            WriteStep::NotSent => Err(jira::store::StoreError::Injected("x".to_owned())),
            _ => Ok(()),
        })),
        ..moving_options(&moving)
    });
    let held = block(&opened.engine);
    assign(&opened.engine, "10");
    end(&opened.engine);
    assert_eq!(states(&opened.engine), [Queued]);
    drop(held);
    let again = w.open(moving_options(&moving));
    assert_eq!(
        changes(&again.engine),
        [(
            "10".to_owned(),
            NotSent,
            "proji stopped before this was sent".to_owned()
        )]
    );
    assert_eq!(wire.write_count(), 0);
    end(&again.engine);
}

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
fn another_session_never_sends_or_settles_the_changes_of_a_running_one() {
    let moving = Moving::default();
    let (w, first, wire) = write_world(moving_options(&moving));
    let held = block(&first.engine);
    let waits = assign(&first.engine, "10");
    // It opens, adds its own change, and stops again. The first one's change is left alone.
    let second = w.open(moving_options(&moving));
    assert_eq!(states(&second.engine), [Queued]);
    let refused = block_on(second.engine.assign("10".to_owned(), Target::Me));
    assert_eq!(refused.kind, AnswerKind::NotSent, "the same change is open");
    // A change ID has the time in it, and this clock stands still.
    moving.offset.fetch_add(1, Ordering::SeqCst);
    assign(&second.engine, "11");
    end(&second.engine);
    assert_eq!(states(&first.engine), [Queued, NotSent]);
    drop(held);
    assert_eq!(settled(&first.engine, waits).kind, AnswerKind::Done);
    assert_eq!(wire.write_count(), 1);
    // A person can cancel a change of another session.
    let held = block(&first.engine);
    let other = assign(&first.engine, "12");
    let third = w.open(moving_options(&moving));
    let said = block_on(third.engine.cancel_change(other.local_id.unwrap()));
    assert_eq!(said.title, "Cancelled");
    drop(held);
    end(&third.engine);
    end(&first.engine);
    assert_eq!(states(&first.engine), [Done, NotSent, NotSent]);
    assert_eq!(wire.write_count(), 1);
}

#[test]
fn saved_settings_stop_what_was_queued_before_also_when_nothing_could_be_cancelled() {
    for told in [true, false] {
        let moving = Moving::default();
        let (w, opened, wire) = write_world(moving_options(&moving));
        let engine = &opened.engine;
        let held = block(engine);
        let before = assign(engine, "10");
        // The same text in a new file, as each save does. `told` is this session's own save. If not,
        // it is another process: nothing here is told, and nothing is cancelled.
        let config = w.config_dir().join("config.toml");
        let new = w.config_dir().join("new.tmp");
        std::fs::copy(&config, &new).unwrap();
        std::fs::rename(&new, &config).unwrap();
        if told {
            assert!(engine.settings_saved().is_ok());
            assert_eq!(states(engine), [NotSent], "cancelled at once");
        }
        drop(held);
        let ended = settled(engine, before);
        assert_eq!(ended.title, "The settings or permission changed", "{told}");
        assert_eq!(wire.write_count(), 0);
        // A new change is based on the new file.
        let after = assign(engine, "11");
        assert_eq!(settled(engine, after).kind, AnswerKind::Done);
        end(engine);
    }
}

#[test]
fn the_saved_files_are_checked_again_right_before_the_request() {
    let moving = Moving::default();
    let config: Arc<std::sync::OnceLock<std::path::PathBuf>> = Arc::default();
    let dir = config.clone();
    let (w, opened, wire) = write_world(Options {
        write_hook: Some(Arc::new(move |step| {
            // After every check and the claim: "Sending" is being saved.
            if step == WriteStep::Sending
                && let Some(dir) = dir.get()
            {
                let new = dir.join("new.tmp");
                std::fs::copy(dir.join("config.toml"), &new).unwrap();
                std::fs::rename(&new, dir.join("config.toml")).unwrap();
            }
            Ok(())
        })),
        ..moving_options(&moving)
    });
    config.set(w.config_dir()).unwrap();
    let answer = assign(&opened.engine, "10");
    let ended = settled(&opened.engine, answer);
    assert_eq!(ended.kind, AnswerKind::NotSent);
    assert_eq!(ended.title, "The settings or permission changed");
    assert_eq!(wire.write_count(), 0);
    end(&opened.engine);
}

#[test]
fn the_time_is_checked_again_right_before_the_request() {
    let moving = Moving::default();
    let clock = moving.offset.clone();
    let (_w, opened, wire) = write_world(Options {
        write_hook: Some(Arc::new(move |step| {
            if step == WriteStep::Sending {
                clock.fetch_add(600, Ordering::SeqCst);
            }
            Ok(())
        })),
        ..moving_options(&moving)
    });
    let answer = assign(&opened.engine, "10");
    let ended = settled(&opened.engine, answer);
    assert_eq!(ended.kind, AnswerKind::NotSent);
    assert_eq!(ended.title, "It waited too long");
    assert_eq!(wire.write_count(), 0);
    end(&opened.engine);
}

#[test]
fn without_a_stamp_of_the_saved_files_nothing_is_queued() {
    let moving = Moving::default();
    let (_w, opened, wire) = write_world(Options {
        stamp: Some(Arc::new(|| None)),
        ..moving_options(&moving)
    });
    let answer = block_on(opened.engine.assign("10".to_owned(), Target::Me));
    assert_eq!(answer.kind, AnswerKind::NotSent);
    assert_eq!(answer.title, "The settings cannot be checked");
    assert!(changes(&opened.engine).is_empty());
    assert_eq!(wire.write_count(), 0);
}

#[test]
fn an_owner_that_crashed_is_settled_when_the_next_change_is_made() {
    let moving = Moving::default();
    let (_w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    let ob = outbox(engine);
    // Another process queued a change and died.
    let crashed = QueueOwner::start(ob.path()).unwrap();
    let (_, name) = file(engine);
    let change = jira::pending::PendingChange::queued(
        jira::pending::Owner {
            local_id: "theirs",
            site: &name,
            account: "acc-1",
        },
        jira::pending::ChangeKind::Assignee(jira::pending::AssigneeChange {
            issue_id: "10".to_owned(),
            from: None,
            to: Some("acc-1".to_owned()),
        }),
    )
    .unwrap();
    let ticket = jira::store::outbox::queue::Ticket {
        owner: crashed.id().to_owned(),
        queued_at: 1,
        guard: "g".to_owned(),
    };
    let added = ob.enqueue(&change, &Default::default(), None, false, &ticket);
    assert!(added.unwrap().is_ok());
    let blocked = block_on(engine.assign("10".to_owned(), Target::Me));
    assert_eq!(blocked.kind, AnswerKind::NotSent, "its owner still runs");
    drop(crashed);
    let answer = assign(engine, "10");
    assert_eq!(settled(engine, answer).kind, AnswerKind::Done);
    assert_eq!(states(engine), [NotSent, Done]);
    assert_eq!(wire.write_count(), 1);
    end(engine);
}
