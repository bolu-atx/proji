//! The schedule, the retries as the engine sees them, pauses, holds and the queue for "sync now"
//! (stories 3.1, 3.2 and 3.4). A clock that the test moves drives the schedule (`tick`), so nothing
//! waits for real. A few tests start the real schedule thread. NONE of these tests has been run.

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use jira::report::ProblemCode;
use jira::sync::engine::{Engine, Start};
use jira::sync::kind::Kind;
use jira::sync::open::{open_with, prepare_with};
use jira::sync::schedule::{Decision, Origin};
use jira::sync::status::SyncState;

use common::fake_jira::*;
use common::world::*;

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

fn world(count: u32) -> (World, Moving) {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| s.issues = many("APP", 1, count));
    (w, Moving::default())
}

/// One schedule step, then waits for the sync that it started, if any.
fn step(engine: &Arc<Engine>) -> Decision {
    let decision = engine.tick();
    engine.join();
    decision
}

/// Stops the engine and waits for its threads, so that a test leaves none behind.
fn finish(engine: &Arc<Engine>) {
    engine.stop();
    engine.join_all();
}

fn searches(w: &World) -> usize {
    w.fake.with(|s| s.searches)
}

fn full_jqls(w: &World) -> usize {
    w.fake.with(|s| {
        s.jqls
            .iter()
            .filter(|j| !j.contains(" AND updated >= "))
            .count()
    })
}

fn fail(kind: &str, remaining: u32, status: u16, retry_after: Option<&str>) -> FailRule {
    FailRule {
        kind: kind.to_owned(),
        remaining,
        status,
        retry_after: retry_after.map(str::to_owned),
    }
}

// ---- the schedule ------------------------------------------------------------------------------

#[test]
fn nothing_starts_by_itself_until_the_schedule_is_on() {
    let (w, moving) = world(3);
    let opened = w.open(moving_options(&moving));
    assert_eq!(opened.engine.tick(), Decision::Idle);
    assert_eq!(searches(&w), 0);
    assert!(opened.engine.enable_schedule());
    assert!(
        !opened.engine.enable_schedule(),
        "the second call changes nothing"
    );
}

#[test]
fn the_launch_sync_is_full_then_a_delta_comes_after_the_interval_from_the_end_of_the_last_sync() {
    let (w, moving) = world(3);
    let opened = w.open(moving_options(&moving));
    let engine = &opened.engine;
    engine.enable_schedule();
    assert_eq!(step(engine), Decision::Run(Origin::Launch));
    assert_eq!(
        full_jqls(&w),
        1,
        "no sync yet, so the launch sync is a full one"
    );
    assert_eq!(step(engine), Decision::Wait(secs(30)));
    advance(&moving, &w.fake, 29);
    assert_eq!(step(engine), Decision::Wait(secs(1)));
    assert_eq!(searches(&w), 1, "nothing was sent while it waited");
    advance(&moving, &w.fake, 1);
    assert_eq!(step(engine), Decision::Run(Origin::Auto));
    assert_eq!(delta_jqls(&w.fake).len(), 1);
    // The next wait counts from the end of THIS sync.
    assert_eq!(step(engine), Decision::Wait(secs(30)));
}

#[test]
fn a_launch_after_a_recent_sync_is_a_delta() {
    let (w, moving) = world(3);
    let first = w.open(moving_options(&moving));
    sync(&first.engine);
    drop(first);
    advance(&moving, &w.fake, 60);
    let again = w.open(moving_options(&moving));
    again.engine.enable_schedule();
    assert_eq!(step(&again.engine), Decision::Run(Origin::Launch));
    assert_eq!(delta_jqls(&w.fake).len(), 1);
}

#[test]
fn a_full_sync_comes_30_minutes_after_the_last_full_sync_and_alone_when_both_are_due() {
    let (w, moving) = world(3);
    let opened = w.open(moving_options(&moving));
    let engine = &opened.engine;
    engine.enable_schedule();
    step(engine);
    // 30 minutes later both are due: one sync runs, the full one.
    advance(&moving, &w.fake, 1800);
    let before = searches(&w);
    assert_eq!(step(engine), Decision::Run(Origin::Auto));
    assert_eq!(searches(&w) - before, 1, "one sync, not two");
    assert_eq!(full_jqls(&w), 2);
    // A delta at t = 1830, then another sync just before the next full sync is due (3600).
    advance(&moving, &w.fake, 30);
    step(engine);
    assert_eq!(delta_jqls(&w.fake).len(), 1);
    advance(&moving, &w.fake, 3599 - 1830);
    assert_eq!(step(engine), Decision::Run(Origin::Auto));
    assert_eq!(
        delta_jqls(&w.fake).len(),
        2,
        "29 minutes 59 seconds after the last full sync"
    );
    // The delta is not due for 30 seconds, but the full sync is, in one second.
    assert_eq!(step(engine), Decision::Wait(secs(1)));
    advance(&moving, &w.fake, 1);
    assert_eq!(step(engine), Decision::Run(Origin::Auto));
    assert_eq!(full_jqls(&w), 3);
}

#[test]
fn a_restart_does_not_skip_an_overdue_full_sync() {
    let (w, moving) = world(3);
    let first = w.open(moving_options(&moving));
    sync(&first.engine);
    drop(first);
    advance(&moving, &w.fake, 31 * 60);
    let again = w.open(moving_options(&moving));
    again.engine.enable_schedule();
    let seen = full_jqls(&w);
    assert_eq!(step(&again.engine), Decision::Run(Origin::Launch));
    assert_eq!(
        full_jqls(&w),
        seen + 1,
        "the saved time says the full sync is overdue"
    );
}

#[test]
fn after_a_long_sleep_one_sync_runs_and_not_a_burst() {
    let (w, moving) = world(3);
    let opened = w.open(moving_options(&moving));
    let engine = &opened.engine;
    engine.enable_schedule();
    step(engine);
    advance(&moving, &w.fake, 3 * 3600);
    let before = searches(&w);
    assert_eq!(step(engine), Decision::Run(Origin::Auto));
    assert_eq!(searches(&w) - before, 1);
    assert_eq!(
        step(engine),
        Decision::Wait(secs(30)),
        "the next time counts from the end"
    );
    assert_eq!(searches(&w) - before, 1);
}

#[test]
fn a_saved_time_in_the_future_gives_a_full_sync_at_launch() {
    let (w, moving) = world(3);
    advance(&moving, &w.fake, 10_000);
    let first = w.open(moving_options(&moving));
    sync(&first.engine);
    drop(first);
    let back = Moving::default();
    w.fake.with(|s| s.now_secs = NOW_SECS);
    let again = w.open(moving_options(&back));
    again.engine.enable_schedule();
    let seen = full_jqls(&w);
    step(&again.engine);
    assert_eq!(full_jqls(&w), seen + 1);
}

#[test]
fn the_interval_comes_from_the_settings() {
    let (w, moving) = world(3);
    let path = w.config_dir().join("config.toml");
    let mut text = std::fs::read_to_string(&path).unwrap();
    text.push_str("sync_interval_seconds = 120\n");
    std::fs::write(&path, text).unwrap();
    let opened = w.open(moving_options(&moving));
    opened.engine.enable_schedule();
    step(&opened.engine);
    assert_eq!(step(&opened.engine), Decision::Wait(secs(120)));
}

// ---- failures, pauses and holds ----------------------------------------------------------------

#[test]
fn failures_wait_1_2_then_5_minutes_and_a_success_resets_the_wait() {
    let (w, moving) = world(3);
    w.fake
        .with(|s| s.fail_next.push(fail("search", 4, 500, None)));
    let opened = w.open(moving_options(&moving));
    let engine = &opened.engine;
    engine.enable_schedule();
    assert_eq!(step(engine), Decision::Run(Origin::Launch));
    assert!(!engine.status().paused, "a server failure is not a pause");
    assert_eq!(engine.status().next_try_text.as_deref(), Some("08:01"));
    for wait in [60, 120, 300] {
        assert_eq!(step(engine), Decision::Wait(secs(wait)));
        let requests = w.server.requests().len();
        advance(&moving, &w.fake, wait - 1);
        assert_eq!(step(engine), Decision::Wait(secs(1)), "{wait}");
        assert_eq!(
            w.server.requests().len(),
            requests,
            "no request before the wait ends"
        );
        advance(&moving, &w.fake, 1);
        assert_eq!(step(engine), Decision::Run(Origin::Auto));
    }
    // Four failures so far. The fifth try works, and the wait is back to the interval.
    assert_eq!(
        step(engine),
        Decision::Wait(secs(300)),
        "the fourth failure waits 5 minutes"
    );
    advance(&moving, &w.fake, 300);
    assert_eq!(step(engine), Decision::Run(Origin::Auto));
    assert!(engine.status().last_failure.is_none());
    assert_eq!(step(engine), Decision::Wait(secs(30)));
}

#[test]
fn a_401_pauses_automatic_syncs_and_only_a_manual_sync_that_works_ends_the_pause() {
    for status in [401, 403] {
        let (w, moving) = world(3);
        w.fake
            .with(|s| s.fail_next.push(fail("myself", 1, status, None)));
        let opened = w.open(moving_options(&moving));
        let engine = &opened.engine;
        engine.enable_schedule();
        step(engine);
        let requests = w.server.requests().len();
        let report = engine.status();
        assert!(report.paused, "{status}");
        assert!(report.paused_text.unwrap().contains("paused"));
        // Time passes, and nothing is sent.
        advance(&moving, &w.fake, 100_000);
        assert_eq!(step(engine), Decision::Idle);
        assert_eq!(
            w.server.requests().len(),
            requests,
            "{status}: no sign-in is tried again"
        );
        // A manual sync may be tried. It works now, so the pause ends.
        assert_eq!(sync(engine), Start::Started);
        assert!(!engine.status().paused);
        assert!(engine.status().last_failure.is_none());
        assert_eq!(step(engine), Decision::Wait(secs(30)));
    }
}

#[test]
fn a_manual_sync_that_fails_keeps_the_pause() {
    let (w, moving) = world(3);
    w.fake
        .with(|s| s.fail_next.push(fail("myself", 2, 401, None)));
    let opened = w.open(moving_options(&moving));
    opened.engine.enable_schedule();
    step(&opened.engine);
    sync(&opened.engine);
    assert!(opened.engine.status().paused);
    assert_eq!(step(&opened.engine), Decision::Idle);
}

#[test]
fn a_settings_or_token_problem_pauses_and_sends_no_request() {
    let (w, moving) = world(3);
    let env = w.env(false);
    let prepare = prepare_with(env.clone(), None);
    let opened = open_with(env, None, prepare, moving_options(&moving)).unwrap();
    opened.engine.enable_schedule();
    step(&opened.engine);
    assert!(w.server.requests().is_empty());
    assert!(opened.engine.status().paused);
    assert_eq!(common::world::code(&opened.engine), ProblemCode::NoToken);
    assert_eq!(step(&opened.engine), Decision::Idle);
}

#[test]
fn another_account_pauses_the_schedule() {
    let (w, moving) = world(3);
    let opened = w.open(moving_options(&moving));
    sync(&opened.engine);
    w.fake.with(|s| s.account_id = "acc-2".to_owned());
    opened.engine.enable_schedule();
    advance(&moving, &w.fake, 40);
    step(&opened.engine);
    assert!(opened.engine.status().paused);
}

#[test]
fn a_long_retry_after_holds_every_request_and_a_manual_sync_waits_in_the_queue() {
    let (w, moving) = world(3);
    w.fake
        .with(|s| s.fail_next.push(fail("search", 1, 429, Some("120"))));
    let opened = w.open(moving_options(&moving));
    let engine = &opened.engine;
    engine.enable_schedule();
    step(engine);
    let status = engine.status();
    let failure = status.last_failure.unwrap();
    assert_eq!(failure.problem.code, ProblemCode::RateLimited);
    assert!(
        failure.problem.fix.contains("tries again at 08:02"),
        "{}",
        failure.problem.fix
    );
    assert!(!status.paused);
    assert_eq!(status.next_try_text.as_deref(), Some("08:02"));
    let requests = w.server.requests().len();
    // The hold blocks the timed syncs.
    assert_eq!(step(engine), Decision::Wait(secs(120)));
    // A manual sync during the hold is queued. One full sync, however often it is asked for.
    assert_eq!(engine.start_full_sync().unwrap(), Start::Queued);
    assert_eq!(engine.start_full_sync().unwrap(), Start::Queued);
    assert!(engine.status().queued);
    assert_eq!(
        w.server.requests().len(),
        requests,
        "no request during the hold"
    );
    advance(&moving, &w.fake, 119);
    assert_eq!(step(engine), Decision::Wait(secs(1)));
    assert_eq!(w.server.requests().len(), requests);
    // The hold ends: the queued full sync runs, once. Asking for it started the real schedule thread too, and that
    // thread can see the end of the hold before this step does. So this test checks what happens, whoever starts it.
    // That the queued sync runs at the exact end of the hold is checked without threads:
    // `a_hold_blocks_everything_and_a_queued_sync_runs_when_it_ends` (schedule.rs).
    let before = full_jqls(&w);
    advance(&moving, &w.fake, 1);
    step(engine);
    wait_for("the queued sync to end", || {
        let status = engine.status();
        !status.queued && status.state == SyncState::Idle && full_jqls(&w) > before
    });
    step(engine);
    assert_eq!(full_jqls(&w) - before, 1, "one full sync, never two");
    assert!(!engine.status().queued);
    assert!(engine.status().last_failure.is_none());
    finish(engine);
}

#[test]
fn a_hold_that_comes_in_the_middle_of_a_queue_keeps_the_queued_sync_until_it_ends() {
    let (w, moving) = world(3);
    let opened = w.open(moving_options(&moving));
    let engine = &opened.engine;
    sync(engine);
    // A delta runs slowly, a manual sync is queued, and the delta is told to wait 10 minutes.
    w.fake.with(|s| {
        s.slow_search = Some(Duration::from_millis(300));
        s.fail_next.push(fail("search", 1, 503, Some("600")));
    });
    assert_eq!(engine.start_auto_sync().unwrap(), Start::Started);
    assert_eq!(engine.start_full_sync().unwrap(), Start::Queued);
    engine.join();
    let status = engine.status();
    assert!(
        status.queued,
        "the hold keeps the queued sync from starting at once"
    );
    assert_eq!(
        status.last_failure.unwrap().problem.code,
        ProblemCode::RateLimited
    );
    assert_eq!(full_jqls(&w), 1, "only the first full sync so far");
    finish(engine);
}

#[test]
fn a_retry_after_up_to_30_seconds_is_waited_for_inside_the_request_and_is_no_failure() {
    let (w, moving) = world(3);
    w.fake
        .with(|s| s.fail_next.push(fail("search", 1, 429, Some("7"))));
    let waits: Arc<std::sync::Mutex<Vec<Duration>>> = Arc::default();
    let seen = waits.clone();
    let mut options = moving_options(&moving);
    let mut retry = jira::api::Retry::standard(options.clock.clone().unwrap());
    retry.sleep = Arc::new(move |wait| {
        seen.lock().unwrap().push(wait);
        Box::pin(async {})
    });
    options.retry = Some(retry);
    let opened = w.open(options);
    assert_eq!(sync(&opened.engine), Start::Started);
    assert!(opened.engine.status().last_failure.is_none());
    assert_eq!(*waits.lock().unwrap(), [secs(7)]);
    assert_eq!(saved_ids(&opened.engine).len(), 3);
}

// ---- the queue for "sync now" ------------------------------------------------------------------

fn slow_delta_world() -> (World, jira::sync::open::Opened) {
    let (w, moving) = world(3);
    let opened = w.open(moving_options(&moving));
    sync(&opened.engine);
    w.fake
        .with(|s| s.slow_search = Some(Duration::from_millis(400)));
    (w, opened)
}

#[test]
fn a_press_during_a_delta_queues_one_full_sync_and_a_press_during_a_full_sync_does_not() {
    let (w, opened) = slow_delta_world();
    let engine = &opened.engine;
    assert_eq!(engine.start_auto_sync().unwrap(), Start::Started);
    assert_eq!(engine.start_full_sync().unwrap(), Start::Queued);
    assert_eq!(
        engine.start_full_sync().unwrap(),
        Start::Queued,
        "more presses queue nothing more"
    );
    assert!(engine.status().queued);
    // The delta ends and the queued full sync starts at once.
    wait_for("the queued full sync starts", || {
        engine.status().kind == Some(Kind::Full)
    });
    let status = engine.status();
    assert!(status.busy && status.manual && !status.queued);
    assert_eq!(engine.start_full_sync().unwrap(), Start::AlreadyRunning);
    assert!(
        !engine.status().queued,
        "a press during a full sync queues nothing"
    );
    engine.join();
    assert_eq!(delta_jqls(&w.fake).len(), 1);
    assert_eq!(
        full_jqls(&w),
        2,
        "the first full sync and the queued one, no more"
    );
    finish(engine);
}

#[test]
fn the_queued_full_sync_runs_also_after_a_failed_delta() {
    let (w, opened) = slow_delta_world();
    w.fake
        .with(|s| s.fail_next.push(fail("search", 1, 500, None)));
    let engine = &opened.engine;
    engine.start_auto_sync().unwrap();
    assert_eq!(engine.start_full_sync().unwrap(), Start::Queued);
    engine.join();
    assert_eq!(full_jqls(&w), 2);
    assert!(
        engine.status().last_failure.is_none(),
        "the full sync worked"
    );
    finish(engine);
}

#[test]
fn closing_the_session_drops_the_queued_sync() {
    let (w, opened) = slow_delta_world();
    let engine = &opened.engine;
    engine.start_auto_sync().unwrap();
    assert_eq!(engine.start_full_sync().unwrap(), Start::Queued);
    engine.stop();
    engine.join_all();
    assert_eq!(full_jqls(&w), 1, "no full sync started after the stop");
    assert_eq!(engine.start_full_sync().unwrap(), Start::Stopped);
}

#[test]
fn a_sync_in_another_process_is_skipped_by_the_schedule_with_no_error_and_refused_for_a_press() {
    let (w, moving) = world(3);
    let opened = w.open(moving_options(&moving));
    let engine = &opened.engine;
    engine.enable_schedule();
    let held = jira::sync::lock::try_lock(engine.store().path())
        .unwrap()
        .unwrap();
    assert_eq!(step(engine), Decision::Wait(secs(5)));
    assert_eq!(searches(&w), 0);
    assert!(
        engine.status().last_failure.is_none(),
        "not an error to show"
    );
    assert_eq!(engine.start_full_sync().unwrap(), Start::AlreadyRunning);
    drop(held);
    advance(&moving, &w.fake, 31);
    assert_eq!(step(engine), Decision::Run(Origin::Auto));
    assert!(searches(&w) >= 1);
}

#[test]
fn a_quiet_delta_is_running_but_not_busy_and_sends_no_status_until_it_ends() {
    let (w, mut opened) = slow_delta_world();
    let engine = &opened.engine;
    let _ = drain(&mut opened.wakes);
    assert_eq!(engine.start_auto_sync().unwrap(), Start::Started);
    let status = engine.status();
    assert_eq!(status.state, SyncState::Running);
    assert_eq!(
        (status.kind, status.manual, status.busy),
        (Some(Kind::Delta), false, false)
    );
    std::thread::sleep(Duration::from_millis(100));
    assert!(
        drain(&mut opened.wakes).is_empty(),
        "no flicker for a quiet delta"
    );
    engine.join();
    assert!(!drain(&mut opened.wakes).is_empty(), "the end is told");
    assert_eq!(delta_jqls(&w.fake).len(), 1);
    // A manual sync is busy from the start.
    engine.start_full_sync().unwrap();
    let status = engine.status();
    assert_eq!(
        (status.kind, status.manual, status.busy),
        (Some(Kind::Full), true, true)
    );
    engine.join();
}

#[test]
fn the_words_are_local_time_and_the_data_stays_utc() {
    let (w, moving) = world(3);
    let mut options = moving_options(&moving);
    options.zone = Some(jira::sync::clock::fixed_zone(2 * 3600));
    let opened = w.open(options);
    sync(&opened.engine);
    let status = opened.engine.status();
    let success = status.last_success.unwrap();
    assert_eq!(success.started_at, utc_stamp(NOW_SECS));
    assert_eq!(success.started_text, "10:00");
    assert_eq!(status.sidebar_text, "Synced at 10:00.");
    assert!(status.summary.contains("at 10:00."), "{}", status.summary);
    assert!(!status.summary.contains("T08:00"));
}

// ---- the real schedule thread ------------------------------------------------------------------

#[test]
fn the_real_schedule_starts_once_runs_the_launch_sync_and_ends_at_once_when_stopped() {
    let (w, _) = world(3);
    let opened = w.open(options());
    let engine = &opened.engine;
    assert!(engine.start_syncing());
    assert!(!engine.start_syncing(), "a second call changes nothing");
    wait_for("the launch sync", || engine.status().last_success.is_some());
    assert_eq!(full_jqls(&w), 1);
    let started = Instant::now();
    engine.stop();
    engine.join_all();
    assert!(
        started.elapsed() < secs(5),
        "stopping does not wait for the interval"
    );
    let requests = w.server.requests().len();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        w.server.requests().len(),
        requests,
        "nothing runs after the stop"
    );
    assert!(
        !engine.start_syncing(),
        "a stopped engine does not start again"
    );
}

#[test]
fn stopping_during_the_launch_sync_saves_nothing_and_leaves_no_thread() {
    let (w, _) = world(3);
    w.fake
        .with(|s| s.slow_search = Some(Duration::from_secs(10)));
    let opened = w.open(options());
    let engine = &opened.engine;
    assert!(engine.start_syncing());
    wait_for("the sync reaches the search", || searches(&w) >= 1);
    let started = Instant::now();
    engine.stop();
    engine.join_all();
    assert!(started.elapsed() < secs(5));
    assert!(saved_ids(engine).is_empty());
    assert!(
        engine.status().last_failure.is_none(),
        "quitting is not a failure"
    );
}

#[test]
fn a_short_rate_limit_on_the_last_try_still_backs_off_the_schedule() {
    let (w, moving) = world(3);
    let mut options = moving_options(&moving);
    let mut retry = jira::api::Retry::standard(options.clock.clone().unwrap());
    // The waits between the tries take no time here.
    retry.sleep = Arc::new(|_| Box::pin(std::future::ready(())));
    options.retry = Some(retry);
    let opened = w.open(options);
    let engine = &opened.engine;
    // Three tries in a row get a 429 that asks for 1 second.
    w.fake
        .with(|s| s.fail_next.push(fail("search", 3, 429, Some("1"))));
    assert!(engine.enable_schedule());
    step(engine);
    assert!(
        engine.status().last_failure.is_some(),
        "the first sync failed"
    );
    let before = searches(&w);
    // Jira's own wait is over, but the schedule waits after a failure: about a minute the first time.
    advance(&moving, &w.fake, 2);
    let decision = step(engine);
    assert_eq!(searches(&w), before, "no new sync 2 seconds later");
    assert!(
        matches!(decision, Decision::Wait(wait) if wait > secs(30)),
        "{decision:?}"
    );
    finish(engine);
}
