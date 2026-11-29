//! The automatic refresh of the details pane (story 4.1): the 300 ms wait, quick selection, which
//! details count as old, one fetch at a time, and stopping. NONE OF THESE TESTS HAS BEEN RUN.

mod common;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use jira::api::Retry;
use jira::detail_view::RefreshOutcome;
use jira::store::details::Freshness;
use jira::sync::engine::Options;
use jira::sync::engine::details::{AUTO_WAIT, FRESH_FOR, Mode, needs_refresh};
use tokio::sync::Notify;

use common::details::*;
use common::fake_jira::*;
use common::world::*;

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
}

/// A sleeper that records the waits and holds each one until the test lets them go.
fn held_retry() -> (Retry, Arc<Mutex<Vec<Duration>>>, Arc<Notify>) {
    let log: Arc<Mutex<Vec<Duration>>> = Arc::default();
    let gate = Arc::new(Notify::new());
    let mut retry = Retry::standard(Arc::new(now));
    let (seen, open) = (log.clone(), gate.clone());
    retry.sleep = Arc::new(move |wait| {
        seen.lock().unwrap().push(wait);
        let open = open.clone();
        Box::pin(async move { open.notified().await })
    });
    (retry, log, gate)
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn at(secs: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
}

fn fresh(fetched: Option<u64>, issue: Option<u64>, with: Option<u64>) -> Freshness {
    Freshness {
        account_id: Some("acc-1".to_owned()),
        issue_saved: true,
        link_end: false,
        issue_updated: issue.map(utc_stamp),
        fetched_at: fetched.map(utc_stamp),
        details_updated: with.map(utc_stamp),
    }
}

#[test]
fn an_automatic_refresh_waits_300_ms_on_the_sleeper_before_its_first_request() {
    let (options, log) = recording_options();
    let (w, opened) = synced(options);
    log.lock().unwrap().clear();
    let requests = issue_requests(&w);
    let answer = refresh(&opened.engine, "10", Mode::Auto);
    assert_eq!(answer.outcome, RefreshOutcome::Updated, "{answer:?}");
    assert_eq!(
        *log.lock().unwrap(),
        [AUTO_WAIT],
        "one wait of 300 ms, before the request"
    );
    assert_eq!(AUTO_WAIT, Duration::from_millis(300));
    assert_eq!(issue_requests(&w), requests + 1);
}

#[test]
fn an_explicit_refresh_does_not_wait() {
    let (options, log) = recording_options();
    let (_w, opened) = synced(options);
    refresh(&opened.engine, "10", Mode::Explicit);
    assert!(log.lock().unwrap().is_empty());
}

#[test]
fn moving_quickly_over_issues_sends_nothing_for_the_ones_that_were_passed() {
    let (retry, log, gate) = held_retry();
    let (w, opened) = synced(Options {
        retry: Some(retry),
        ..options()
    });
    let engine = opened.engine.clone();
    let rt = runtime();
    // j, j: 10 is selected, then 11, then 12, each before the wait of the one before ended.
    let first = rt.spawn({
        let engine = engine.clone();
        async move { engine.refresh_details("10".to_owned(), Mode::Auto).await }
    });
    until("the first wait", || log.lock().unwrap().len() == 1);
    let second = rt.spawn({
        let engine = engine.clone();
        async move { engine.refresh_details("11".to_owned(), Mode::Auto).await }
    });
    until("the second wait", || log.lock().unwrap().len() == 2);
    let third = rt.spawn({
        let engine = engine.clone();
        async move { engine.refresh_details("12".to_owned(), Mode::Auto).await }
    });
    until("the third wait", || log.lock().unwrap().len() == 3);
    // The first two were replaced while they waited: they end at once and sent nothing.
    let first = rt.block_on(first).unwrap();
    let second = rt.block_on(second).unwrap();
    assert_eq!(
        (first.outcome, first.issue_id.as_str()),
        (RefreshOutcome::Superseded, "10")
    );
    assert_eq!(
        (second.outcome, second.issue_id.as_str()),
        (RefreshOutcome::Superseded, "11")
    );
    assert_eq!(issue_requests(&w), 0, "nothing was sent for a passed issue");
    // The wait of the last one ends: only it asks Jira.
    gate.notify_waiters();
    gate.notify_one();
    let third = rt.block_on(third).unwrap();
    assert_eq!(third.outcome, RefreshOutcome::Updated, "{third:?}");
    assert_eq!(third.issue_id, "12");
    let asked = w.fake.with(|s| s.detail_requests.clone());
    assert_eq!(asked.len(), 1);
    assert!(
        asked[0].starts_with("/rest/api/3/issue/12?"),
        "{}",
        asked[0]
    );
}

#[test]
fn which_details_count_as_old() {
    let now = 1_800_000_000;
    // Missing: old.
    assert!(needs_refresh(&fresh(None, Some(now - 100), None), at(now)));
    // Just fetched, issue not changed since: fresh.
    assert!(!needs_refresh(
        &fresh(Some(now - 10), Some(now - 100), Some(now - 100)),
        at(now)
    ));
    // Exactly 5 minutes: not older than 5 minutes. One second more: old.
    let limit = FRESH_FOR.as_secs();
    assert!(!needs_refresh(
        &fresh(Some(now - limit), Some(now - 9000), Some(now - 9000)),
        at(now)
    ));
    assert!(needs_refresh(
        &fresh(Some(now - limit - 1), Some(now - 9000), Some(now - 9000)),
        at(now)
    ));
    // The saved issue is newer than the one the details were fetched with: old, however young.
    assert!(needs_refresh(
        &fresh(Some(now - 10), Some(now - 5), Some(now - 100)),
        at(now)
    ));
    // The same `updated`, or an older one: fresh.
    assert!(!needs_refresh(
        &fresh(Some(now - 10), Some(now - 100), Some(now - 100)),
        at(now)
    ));
    assert!(!needs_refresh(
        &fresh(Some(now - 10), Some(now - 200), Some(now - 100)),
        at(now)
    ));
    // A fetch time in the future cannot be trusted: old.
    assert!(needs_refresh(
        &fresh(Some(now + 3600), Some(now - 100), Some(now - 100)),
        at(now)
    ));
    // Unknown is never proof of a change.
    assert!(!needs_refresh(
        &fresh(Some(now - 10), None, Some(now - 100)),
        at(now)
    ));
    assert!(!needs_refresh(
        &fresh(Some(now - 10), Some(now - 5), None),
        at(now)
    ));
    // A saved time that cannot be read counts as old.
    let mut bad = fresh(Some(now - 10), None, None);
    bad.fetched_at = Some("yesterday".to_owned());
    assert!(needs_refresh(&bad, at(now)));
}

#[test]
fn an_automatic_refresh_sends_requests_only_for_missing_or_old_details() {
    let moving = Moving::default();
    let (retry, _log) = recording_retry();
    let (w, opened) = synced(Options {
        retry: Some(retry),
        ..moving_options(&moving)
    });
    let engine = &opened.engine;
    // Missing: asks.
    assert_eq!(
        refresh(engine, "10", Mode::Auto).outcome,
        RefreshOutcome::Updated
    );
    assert_eq!(issue_requests(&w), 1);
    // Fresh: no request, outcome `fresh`.
    assert_eq!(
        refresh(engine, "10", Mode::Auto).outcome,
        RefreshOutcome::Fresh
    );
    assert_eq!(issue_requests(&w), 1);
    // Older than 5 minutes: asks again.
    advance(&moving, &w.fake, 301);
    assert_eq!(
        refresh(engine, "10", Mode::Auto).outcome,
        RefreshOutcome::Updated
    );
    assert_eq!(issue_requests(&w), 2);
    // An explicit refresh ignores freshness.
    assert_eq!(
        refresh(engine, "10", Mode::Explicit).outcome,
        RefreshOutcome::Updated
    );
    assert_eq!(issue_requests(&w), 3);
}

#[test]
fn a_newer_saved_issue_makes_young_details_old() {
    let moving = Moving::default();
    let (retry, _log) = recording_retry();
    let (w, opened) = synced(Options {
        retry: Some(retry),
        ..moving_options(&moving)
    });
    let engine = &opened.engine;
    assert_eq!(
        refresh(engine, "10", Mode::Auto).outcome,
        RefreshOutcome::Updated
    );
    assert_eq!(
        refresh(engine, "10", Mode::Auto).outcome,
        RefreshOutcome::Fresh
    );
    // Jira changes the issue; the next sync saves its new `updated`.
    advance(&moving, &w.fake, 30);
    w.fake.with(|s| {
        let issue = s.issues.iter_mut().find(|i| i.id == "10").unwrap();
        issue.updated = NOW_SECS + 20;
        issue.summary = "Changed".to_owned();
    });
    sync(engine);
    let requests = issue_requests(&w);
    assert_eq!(
        refresh(engine, "10", Mode::Auto).outcome,
        RefreshOutcome::Updated
    );
    assert_eq!(
        issue_requests(&w),
        requests + 1,
        "the details were younger than 5 minutes"
    );
    // Now they are fresh again.
    assert_eq!(
        refresh(engine, "10", Mode::Auto).outcome,
        RefreshOutcome::Fresh
    );
}

#[test]
fn a_new_request_cancels_the_old_one_in_the_middle_of_its_request() {
    let (w, opened) = synced(options());
    w.fake
        .with(|s| s.slow_detail = Some(Duration::from_secs(4)));
    let engine = opened.engine.clone();
    let rt = runtime();
    let old = rt.spawn({
        let engine = engine.clone();
        async move {
            engine
                .refresh_details("10".to_owned(), Mode::Explicit)
                .await
        }
    });
    until("the request of the first", || issue_requests(&w) == 1);
    w.fake.with(|s| s.slow_detail = None);
    let started = Instant::now();
    let new = rt.block_on(engine.refresh_details("11".to_owned(), Mode::Explicit));
    assert_eq!(new.outcome, RefreshOutcome::Updated);
    let old = rt.block_on(old).unwrap();
    assert_eq!(
        (old.outcome, old.issue_id.as_str()),
        (RefreshOutcome::Superseded, "10")
    );
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "the old request was not waited for"
    );
    assert_eq!(
        opened.engine.read_details("10").unwrap().details,
        None,
        "nothing of 10 was saved"
    );
    assert!(opened.engine.read_details("11").unwrap().details.is_some());
}

#[test]
fn cancel_details_stops_the_refresh_that_runs() {
    let (w, opened) = synced(options());
    w.fake
        .with(|s| s.slow_detail = Some(Duration::from_secs(4)));
    let engine = opened.engine.clone();
    let rt = runtime();
    let running = rt.spawn({
        let engine = engine.clone();
        async move {
            engine
                .refresh_details("10".to_owned(), Mode::Explicit)
                .await
        }
    });
    until("the request", || issue_requests(&w) == 1);
    let started = Instant::now();
    engine.cancel_details();
    let answer = rt.block_on(running).unwrap();
    assert_eq!(answer.outcome, RefreshOutcome::Superseded);
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(engine.read_details("10").unwrap().details, None);
}

#[test]
fn closing_the_engine_cancels_the_wait_the_request_and_the_save_at_once() {
    // In the wait.
    let (retry, log, _gate) = held_retry();
    let (w, opened) = synced(Options {
        retry: Some(retry),
        ..options()
    });
    let engine = opened.engine.clone();
    let rt = runtime();
    let waiting = rt.spawn({
        let engine = engine.clone();
        async move { engine.refresh_details("10".to_owned(), Mode::Auto).await }
    });
    until("the wait", || log.lock().unwrap().len() == 1);
    engine.stop();
    assert_eq!(
        rt.block_on(waiting).unwrap().outcome,
        RefreshOutcome::Stopped
    );
    assert_eq!(issue_requests(&w), 0);
    // After the stop, nothing starts.
    assert_eq!(
        refresh(&engine, "10", Mode::Explicit).outcome,
        RefreshOutcome::Stopped
    );
    assert_eq!(issue_requests(&w), 0);
    engine.join_all();

    // In a request.
    let (w, opened) = synced(options());
    w.fake
        .with(|s| s.slow_detail = Some(Duration::from_secs(10)));
    let engine = opened.engine.clone();
    let running = rt.spawn({
        let engine = engine.clone();
        async move {
            engine
                .refresh_details("10".to_owned(), Mode::Explicit)
                .await
        }
    });
    until("the request", || issue_requests(&w) == 1);
    let started = Instant::now();
    engine.stop();
    assert_eq!(
        rt.block_on(running).unwrap().outcome,
        RefreshOutcome::Stopped
    );
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "stop did not wait for the request"
    );
    assert_eq!(engine.read_details("10").unwrap().details, None);
    engine.join_all();
}

#[test]
fn closing_during_the_save_rolls_it_back() {
    let (entered_tx, entered_rx) = std::sync::mpsc::channel::<()>();
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    let release_rx = Mutex::new(release_rx);
    let entered_tx = Mutex::new(entered_tx);
    let hook: jira::sync::engine::details::DetailsHook = Arc::new(move |step| {
        if step == jira::store::details::DetailStep::Comments {
            let _ = entered_tx.lock().unwrap().send(());
            let _ = release_rx.lock().unwrap().recv();
        }
        Ok(())
    });
    let (_w, opened) = synced(Options {
        details_hook: Some(hook),
        ..options()
    });
    let engine = opened.engine.clone();
    let before = dump_everything(engine.store());
    let rt = runtime();
    let running = rt.spawn({
        let engine = engine.clone();
        async move {
            engine
                .refresh_details("10".to_owned(), Mode::Explicit)
                .await
        }
    });
    entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    engine.stop();
    release_tx.send(()).unwrap();
    assert_eq!(
        rt.block_on(running).unwrap().outcome,
        RefreshOutcome::Stopped
    );
    assert_eq!(
        dump_everything(engine.store()),
        before,
        "the save rolled back"
    );
    engine.join_all();
}
