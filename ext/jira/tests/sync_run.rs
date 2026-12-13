//! The full sync end to end in Rust, part 1: the first sync, failures, moves, accounts and settings. The engine, the client and the store run against a fake Jira on a local socket. None of these tests has been run.

mod common;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use jira::report::ProblemCode;
use jira::store::StoreError;
use jira::store::read;
use jira::store::save::Step;
use jira::sync::engine::{Options, SaveHook, Start, Wake};
use jira::sync::status::SyncState;

use common::batch::{dump, row};
use common::fake_jira::*;
use common::world::*;
// ---- the first full sync ---------------------------------------------------------------------

#[test]
fn a_first_sync_reads_every_page_of_every_project_with_no_row_cap() {
    let w = fake_world(
        &[("1", "APP"), ("2", "OPS"), ("3", "WEB")],
        &["APP", "OPS", "WEB"],
        Some(CF1),
    );
    w.fake.with(|s| {
        s.issues.extend(many("APP", 1, 300));
        s.issues.extend(many("OPS", 1001, 250));
        s.issues.extend(many("WEB", 2001, 10));
    });
    let mut opened = w.open(options());
    assert!(opened.engine.needs_full_sync());
    assert_eq!(sync(&opened.engine), Start::Started);
    assert_eq!(
        read::snapshot(opened.engine.store()).unwrap().issues.len(),
        560
    );
    let state = read::state(opened.engine.store()).unwrap();
    assert_eq!(state.issue_count, Some(560));
    assert_eq!(state.project_count, Some(3));
    assert_eq!(
        state.last_started_at.as_deref(),
        Some(utc_stamp(NOW_SECS).as_str())
    );
    assert_eq!(state.account_id.as_deref(), Some("acc-1"));
    let calls = w.fake.with(|s| {
        (
            s.jqls.clone(),
            s.unknown_jql.clone(),
            s.search_fields.clone(),
        )
    });
    assert!(calls.1.is_empty(), "an unexpected JQL: {:?}", calls.1);
    // Pages of 100: 3 + 3 + 1 requests, with the same JQL for every page of a project.
    assert_eq!(calls.0.len(), 7);
    assert_eq!(
        calls.0[0],
        "project = \"APP\" AND (statusCategory != Done OR statusCategoryChangedDate >= \
         \"-129660m\") ORDER BY created ASC, key ASC"
    );
    assert_eq!(calls.0[0], calls.0[1]);
    assert_eq!(calls.0[0], calls.0[2]);
    assert!(calls.0[3].starts_with("project = \"OPS\""));
    for fields in &calls.2 {
        for wanted in [
            "parent",
            "issuelinks",
            "duedate",
            "created",
            "updated",
            "labels",
            "assignee",
            "priority",
            "fixVersions",
            CF1,
        ] {
            assert!(
                fields.iter().any(|f| f == wanted),
                "{wanted} is not requested"
            );
        }
    }
    assert!(
        w.fake.with(|s| s.bulk_requests.is_empty()),
        "the very first sync looks up nothing by ID for dates"
    );
    assert!(
        calls.0.iter().all(|jql| jql.contains("\"-129660m\"")),
        "90 days plus the margin"
    );
    let wakes = drain(&mut opened.wakes);
    assert_eq!(commits(&wakes), 1, "one change event after the commit");
    assert!(wakes.contains(&Wake::Committed(1)));
    assert!(!opened.engine.needs_full_sync());
    assert_files_clean(&w.data_dir());
}

#[test]
fn closed_issues_follow_the_90_day_rule_on_each_side_of_the_limit() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        let mut list = many("APP", 1, 7);
        list[1] = list[1].clone().closed_days_ago(89);
        list[2] = list[2].clone().closed_days_ago(91);
        list[3] = list[3].clone().closed_days_ago(90); // exactly on the limit: kept
        list[4] = list[4].clone().closed_days_ago(400);
        list[5].category = "new".to_owned();
        list[5].changed = days_ago(500); // open for a long time: kept
        // Closed long ago but edited yesterday: `updated` must not matter.
        list[6] = list[6].clone().closed_days_ago(200);
        list[6].updated = days_ago(1);
        s.issues = list;
    });
    let opened = w.open(options());
    sync(&opened.engine);
    // Kept: 1 (open), 2 (closed 89 days ago), 4 (closed 90 days ago, on the limit) and 6
    // (open for 500 days). Left out: 3 (91 days), 5 (400 days) and 7 (closed 200 days ago, edited
    // yesterday: `updated` does not matter).
    assert_eq!(saved_ids(&opened.engine), ["1", "2", "4", "6"]);
}

#[test]
fn the_start_time_is_taken_before_the_first_request() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| s.issues = many("APP", 1, 3));
    let first_seen = Arc::new(Mutex::new(None::<usize>));
    let calls = Arc::new(AtomicU64::new(0));
    let (server, seen, counter) = (w.server.clone(), first_seen.clone(), calls.clone());
    let clock: jira::sync::clock::Clock = Arc::new(move || {
        if counter.fetch_add(1, Ordering::SeqCst) == 0 {
            // The field list (story 6.11) reads no issue, so it may come first.
            let reads = server
                .requests()
                .iter()
                .filter(|r| r.path != "/rest/api/3/field")
                .count();
            *seen.lock().unwrap() = Some(reads);
        }
        SystemTime::UNIX_EPOCH + Duration::from_secs(NOW_SECS + counter.load(Ordering::SeqCst))
    });
    let opened = w.open(Options {
        clock: Some(clock),
        save_hook: None,
        ..Default::default()
    });
    // Opening reads the clock once (the outbox recovery stamps its time). Count only the sync's
    // readings, so the first one is the start time.
    calls.store(0, Ordering::SeqCst);
    *first_seen.lock().unwrap() = None;
    sync(&opened.engine);
    assert_eq!(
        *first_seen.lock().unwrap(),
        Some(0),
        "no request before the start time"
    );
    let state = read::state(opened.engine.store()).unwrap();
    let started = state.last_started_at.unwrap();
    let finished = state.last_finished_at.unwrap();
    assert_eq!(
        started,
        utc_stamp(NOW_SECS + 1),
        "the first clock reading is the start time"
    );
    assert!(
        finished > started,
        "the end time is later and is not the sync time"
    );
}

#[test]
fn changes_during_paging_give_one_row_for_each_id() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        s.page_size = 2;
        s.issues = many("APP", 10, 5);
        let done = Arc::new(AtomicBool::new(false));
        s.after_page = Some(Arc::new(move |state, _, _| {
            if !done.swap(true, Ordering::SeqCst) {
                // A new issue appears after page 1, slotting in between two issues that are
                // already read: every later issue moves one place, but the offset pages still
                // cover them all once. (An issue older than page 1 would sit before the pages
                // and no later page could contain it.)
                let mut middle = FakeIssue::new("99", "APP-99", "APP");
                middle.created = days_ago(200) + 11 * 60 + 30;
                state.issues.push(middle);
            }
        }));
    });
    let opened = w.open(options());
    sync(&opened.engine);
    assert_eq!(
        saved_ids(&opened.engine).len(),
        6,
        "5 issues and the new one, no duplicate"
    );
}

// ---- failures change nothing -----------------------------------------------------------------

#[test]
fn a_failure_on_a_later_page_after_a_good_sync_changes_nothing() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| s.issues = many("APP", 1, 250));
    let mut opened = w.open(options());
    sync(&opened.engine);
    let _ = drain(&mut opened.wakes);
    let before = dump(opened.engine.store());
    w.fake.with(|s| {
        s.issues.push(FakeIssue::new("999", "APP-999", "APP"));
        s.fail_page = Some(("APP".to_owned(), 2));
    });
    sync(&opened.engine);
    assert_eq!(
        dump(opened.engine.store()),
        before,
        "no issue and not the sync time changed"
    );
    assert_eq!(
        commits(&drain(&mut opened.wakes)),
        0,
        "no change event after a failure"
    );
    let status = opened.engine.status();
    assert_eq!(status.state, SyncState::Idle);
    assert!(
        status.last_success.is_some(),
        "the old success is still shown"
    );
    assert_eq!(
        status.last_failure.as_ref().unwrap().problem.code,
        ProblemCode::UnexpectedReply
    );
    assert!(status.summary.contains("failed"), "{}", status.summary);
    // Later the failure goes away and the next sync saves everything.
    w.fake.with(|s| s.fail_page = None);
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine).len(), 251);
    assert!(opened.engine.status().last_failure.is_none());
}

#[test]
fn a_failure_on_a_later_project_changes_nothing() {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP", "OPS"], None);
    w.fake.with(|s| {
        s.issues.extend(many("APP", 1, 5));
        s.issues.extend(many("OPS", 100, 5));
    });
    let opened = w.open(options());
    sync(&opened.engine);
    let before = dump(opened.engine.store());
    w.fake.with(|s| {
        s.issues.extend(many("APP", 500, 3));
        s.fail_page = Some(("OPS".to_owned(), 0));
    });
    sync(&opened.engine);
    assert_eq!(dump(opened.engine.store()), before);
}

#[test]
fn a_first_sync_that_fails_leaves_an_empty_store_and_a_sync_is_still_due() {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP", "OPS"], None);
    w.fake.with(|s| {
        s.issues = many("APP", 1, 5);
        s.fail_project = Some("OPS".to_owned());
    });
    let opened = w.open(options());
    sync(&opened.engine);
    assert!(saved_ids(&opened.engine).is_empty());
    assert!(opened.engine.needs_full_sync());
    assert!(opened.engine.status().last_success.is_none());
    assert_eq!(code(&opened.engine), ProblemCode::UnexpectedReply);
}

#[test]
fn a_failure_at_each_step_of_the_save_changes_nothing_and_sends_no_event() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| s.issues = many("APP", 1, 5));
    let fail_at: Arc<Mutex<Option<Step>>> = Arc::default();
    let hook_state = fail_at.clone();
    let hook: SaveHook = Arc::new(move |step| {
        if *hook_state.lock().unwrap() == Some(step) {
            Err(StoreError::Injected(format!("{step:?}")))
        } else {
            Ok(())
        }
    });
    let mut opened = w.open(Options {
        clock: Some(Arc::new(now)),
        save_hook: Some(hook),
        ..Default::default()
    });
    sync(&opened.engine);
    let _ = drain(&mut opened.wakes);
    let before = dump(opened.engine.store());
    w.fake.with(|s| s.issues.extend(many("APP", 50, 5)));
    for step in jira::store::save::STEPS {
        *fail_at.lock().unwrap() = Some(step);
        sync(&opened.engine);
        assert_eq!(dump(opened.engine.store()), before, "{step:?}");
        assert_eq!(commits(&drain(&mut opened.wakes)), 0, "{step:?}");
        assert_eq!(code(&opened.engine), ProblemCode::StoreFailed);
    }
}

// ---- moves, accounts, settings ---------------------------------------------------------------

#[test]
fn a_moved_issue_is_one_row_with_the_new_key_and_project() {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP", "OPS"], None);
    w.fake.with(|s| s.issues = many("APP", 1, 5));
    let opened = w.open(options());
    sync(&opened.engine);
    w.fake.with(|s| {
        let moved = s.issues.iter_mut().find(|i| i.id == "3").unwrap();
        moved.key = "OPS-77".to_owned();
        moved.project = "OPS".to_owned();
    });
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine).len(), 5);
    let r = row(opened.engine.store(), "3").unwrap();
    assert_eq!(
        (
            r.key.as_str(),
            r.project_key.as_deref(),
            r.project_id.as_deref()
        ),
        ("OPS-77", Some("OPS"), Some("2"))
    );
}

#[test]
fn another_account_is_refused_before_the_big_reads_and_nothing_changes() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| s.issues = many("APP", 1, 5));
    let opened = w.open(options());
    sync(&opened.engine);
    let before = dump(opened.engine.store());
    let searches = w.fake.with(|s| {
        s.account_id = "acc-OTHER".to_owned();
        s.searches
    });
    sync(&opened.engine);
    assert_eq!(code(&opened.engine), ProblemCode::AccountChanged);
    assert_eq!(dump(opened.engine.store()), before);
    assert_eq!(w.fake.with(|s| s.searches), searches, "no search was sent");
}

#[test]
fn a_changed_site_after_opening_is_refused_without_a_request() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    let opened = w.open(options());
    w.config("https://another.atlassian.net", &["APP"], None);
    sync(&opened.engine);
    assert_eq!(code(&opened.engine), ProblemCode::SettingsChanged);
    assert!(w.server.requests().is_empty());
}

#[test]
fn each_site_and_each_test_server_has_its_own_file() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| s.issues = many("APP", 1, 3));
    let a = w.open(options());
    sync(&a.engine);
    // Another site, same folder.
    w.config("https://another.atlassian.net", &["APP"], None);
    let b = w.open(options());
    assert!(
        saved_ids(&b.engine).is_empty(),
        "the other site starts empty"
    );
    // Same site, another test server (another port).
    w.config(SITE, &["APP"], None);
    let second = Arc::new(common::Server::start(w.fake.handler()));
    let other_env = w.env_for(&second.base(), true);
    let c = jira::sync::open::open_with(
        other_env.clone(),
        None,
        jira::sync::open::prepare_with(other_env, None),
        options(),
    )
    .unwrap_or_else(|p| panic!("{p:?}"));
    assert!(saved_ids(&c.engine).is_empty());
    let files: Vec<_> = w
        .data_files()
        .into_iter()
        .filter(|f| f.extension().is_some_and(|e| e == "sqlite"))
        // The outbox (`changes-*.sqlite`) is another file for each site (story 8).
        .filter(|f| {
            f.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("jira-"))
        })
        .collect();
    assert_eq!(files.len(), 3, "{files:?}");
}

// ---- the sliding 90-day window ---------------------------------------------------------------

/// Three pages of 2. Issue 9 (the last page) became Done 10 minutes AFTER the cutoff, so it is
/// inside the 90 days when the sync starts. Issue 10 became Done 3 hours before the cutoff and is
/// outside. Issue 11 closed 89 days ago is in, issue 12 closed 91 days ago is out.
fn window_world() -> World {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        s.page_size = 2;
        s.issues = many("APP", 1, 4);
        let cutoff = NOW_SECS - 90 * DAY;
        let mut inside = FakeIssue::new("9", "APP-9", "APP").closed_days_ago(90);
        inside.changed = cutoff + 600;
        inside.created = days_ago(100);
        let mut outside = FakeIssue::new("10", "APP-10", "APP").closed_days_ago(90);
        outside.changed = cutoff - 3 * 3600;
        outside.created = days_ago(99);
        let mut a = FakeIssue::new("11", "APP-11", "APP").closed_days_ago(89);
        a.created = days_ago(98);
        let mut b = FakeIssue::new("12", "APP-12", "APP").closed_days_ago(91);
        b.created = days_ago(97);
        s.issues.extend([inside, outside, a, b]);
        // The `many` issues were created 200 days ago, so the five closed ones are last.
    });
    w
}

#[test]
fn a_sliding_window_does_not_lose_an_issue_that_was_inside_90_days_at_the_start() {
    let w = window_world();
    let moving = Moving::default();
    // Time moves 25 minutes after each of the first two pages: the last page is read 50 minutes
    // after the start, inside the 60 minute margin. Without the margin, the cutoff would then
    // have moved 50 minutes forward, past issue 9, and lost it.
    w.fake
        .with(|s| s.after_page = Some(moving.hook(25 * 60, 2)));
    let opened = w.open(moving.options());
    sync(&opened.engine);
    assert!(
        opened.engine.status().last_failure.is_none(),
        "{:?}",
        opened.engine.status().last_failure
    );
    let ids = saved_ids(&opened.engine);
    assert!(
        ids.contains(&"9".to_owned()),
        "inside 90 days at the start: kept, {ids:?}"
    );
    assert!(ids.contains(&"11".to_owned()), "closed 89 days ago: kept");
    assert!(
        !ids.contains(&"10".to_owned()),
        "closed 3 hours before the cutoff: out"
    );
    assert!(!ids.contains(&"12".to_owned()), "closed 91 days ago: out");
    assert_eq!(
        w.fake.with(|s| s.minutes.clone()),
        [129_660, 129_660, 129_660]
    );
}

#[test]
fn reading_a_project_for_longer_than_the_margin_fails_and_saves_nothing() {
    let w = window_world();
    let moving = Moving::default();
    // 40 minutes after each page: after the second page the read has taken 80 minutes, which is
    // more than the 60 minute margin. An issue could have been lost, so nothing is saved.
    w.fake
        .with(|s| s.after_page = Some(moving.hook(40 * 60, 2)));
    let mut opened = w.open(moving.options());
    sync(&opened.engine);
    assert_eq!(code(&opened.engine), ProblemCode::SyncTooSlow);
    assert!(saved_ids(&opened.engine).is_empty());
    assert_eq!(commits(&drain(&mut opened.wakes)), 0);
    assert!(opened.engine.needs_full_sync());
}

// ---- what the status says ---------------------------------------------------------------------

#[test]
fn a_sync_counts_only_its_own_projects_and_issues_and_forgets_a_project_that_left_the_settings() {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP", "OPS"], None);
    w.fake.with(|s| {
        s.issues.extend(many("APP", 1, 5));
        s.issues.extend(many("OPS", 100, 7));
    });
    let opened = w.open(options());
    sync(&opened.engine);
    let first = opened.engine.status().last_success.unwrap();
    assert_eq!((first.projects, first.issues), (2, 12));
    // The settings now name one project. The second sync describes only that one.
    w.config(SITE, &["APP"], None);
    sync(&opened.engine);
    let second = opened.engine.status().last_success.unwrap();
    assert_eq!((second.projects, second.issues), (1, 5));
    let state = read::state(opened.engine.store()).unwrap();
    assert_eq!((state.project_count, state.issue_count), (Some(1), Some(5)));
    assert!(
        opened.engine.status().summary.contains("Synced 5 issues"),
        "{}",
        opened.engine.status().summary
    );
    // Story 3.3: the 7 OPS issues were not returned. Jira finds them, in a project that this sync
    // did not read, so they are outside the scope: they go.
    assert_eq!(
        saved_ids(&opened.engine).len(),
        5,
        "the OPS issues are no longer in scope"
    );
    let rows: i64 = opened
        .engine
        .store()
        .read(|tx| Ok(tx.query_row("SELECT count(*) FROM projects", [], |r| r.get(0))?))
        .unwrap();
    assert_eq!(rows, 1, "a project that left the settings is forgotten");
}

#[test]
fn the_status_after_a_commit_is_what_was_written() {
    let w = fake_world(&[("1", "APP")], &["APP"], Some(CF1));
    w.fake.with(|s| s.issues = many("APP", 1, 5));
    let opened = w.open(options());
    sync(&opened.engine);
    let status = opened.engine.status();
    let stored = read::state(opened.engine.store()).unwrap();
    assert_eq!(u64::from(status.revision), stored.revision as u64);
    let success = status.last_success.unwrap();
    assert_eq!(Some(success.started_at), stored.last_started_at);
    assert_eq!(Some(i64::from(success.issues)), stored.issue_count);
    assert_eq!(status.account_id, stored.account_id);
    assert!(!status.needs_full_sync);
}
