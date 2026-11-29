//! The delta sync end to end in Rust (story 3.1): what it asks for, what it saves, what it never
//! removes, when the revision stays the same, and what only a full sync can correct. The engine, the
//! client and the store run against a fake Jira on a local socket. NONE of these tests has been run.

mod common;

use jira::report::ProblemCode;
use jira::store::read;
use jira::sync::engine::Start;
use jira::sync::jql;
use serde_json::json;

use common::batch::{dump, row};
use common::fake_jira::*;
use common::world::*;

/// A world with `APP` (ids 1 to `count`) and `OPS` (id 2 for the project), a first full sync done.
fn synced(count: u32) -> (World, jira::sync::open::Opened) {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP"], None);
    w.fake.with(|s| s.issues = many("APP", 1, count));
    let opened = w.open(options());
    assert_eq!(sync(&opened.engine), Start::Started);
    (w, opened)
}

fn recent(secs: u64) -> u64 {
    NOW_SECS - secs
}

#[test]
fn a_delta_sends_the_scope_and_the_updated_window_for_each_project_and_reads_no_project() {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP", "OPS"], None);
    w.fake.with(|s| {
        s.issues = many("APP", 1, 3);
        s.issues.extend(many("OPS", 100, 2));
    });
    let opened = w.open(options());
    sync(&opened.engine);
    let (projects, accounts) = (requests_to(&w, "/project/"), requests_to(&w, "/myself"));
    assert_eq!((projects, accounts), (2, 1));
    assert_eq!(auto(&opened.engine), Start::Started);
    // The same instant, so the window is one minute (at least) plus the overlap and the margin.
    assert_eq!(
        delta_jqls(&w.fake),
        [jql::delta("APP", 129_660, 9), jql::delta("OPS", 129_660, 9)]
    );
    assert_eq!(w.fake.with(|s| s.delta_minutes.clone()), [9, 9]);
    assert!(w.fake.with(|s| s.unknown_jql.is_empty()));
    assert_eq!(
        requests_to(&w, "/project/"),
        projects,
        "a delta reads no project"
    );
    assert_eq!(
        requests_to(&w, "/myself"),
        accounts + 1,
        "the account check stays"
    );
}

#[test]
fn a_delta_saves_an_edit_a_new_issue_a_cleared_date_a_new_parent_and_a_removed_link() {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP"], Some(CF1));
    w.fake.with(|s| {
        s.issues = many("APP", 1, 3);
        for issue in &mut s.issues {
            issue.start.insert(CF1.to_owned(), json!("2027-03-01"));
        }
        s.issues.push(FakeIssue::new("300", "OPS-300", "OPS"));
        s.links.push(FakeLink {
            id: "L1".to_owned(),
            type_name: "Blocks".to_owned(),
            from: "1".to_owned(),
            to: "2".to_owned(),
        });
    });
    let mut opened = w.open(options());
    sync(&opened.engine);
    let _ = drain(&mut opened.wakes);
    assert_eq!(common::batch::links(opened.engine.store()), ["L1:1>2"]);
    w.fake.with(|s| {
        s.links.clear();
        let one = s.issues.iter_mut().find(|i| i.id == "1").unwrap();
        one.summary = "Edited".to_owned();
        one.updated = recent(100);
        one.start.insert(CF1.to_owned(), serde_json::Value::Null);
        let two = s.issues.iter_mut().find(|i| i.id == "2").unwrap();
        two.parent = Some("300".to_owned());
        two.updated = recent(90);
        let mut new = FakeIssue::new("4", "APP-4", "APP");
        new.updated = recent(50);
        s.issues.push(new);
        s.bulk_requests.clear();
    });
    auto(&opened.engine);
    let store = opened.engine.store();
    let one = row(store, "1").unwrap();
    assert_eq!(one.summary.as_deref(), Some("Edited"));
    assert_eq!(
        (one.start_date, one.start_field.as_deref()),
        (None, Some(CF1)),
        "cleared, not kept"
    );
    assert_eq!(row(store, "2").unwrap().parent_id.as_deref(), Some("300"));
    assert!(row(store, "4").is_some(), "the new issue");
    assert_eq!(
        row(store, "3").unwrap().start_date.as_deref(),
        Some("2027-03-01"),
        "not returned: untouched"
    );
    assert!(
        row(store, "300").unwrap().is_context,
        "the new parent is a context issue"
    );
    assert!(
        common::batch::links(store).is_empty(),
        "a complete link list removed the link"
    );
    assert_eq!(
        w.fake.with(|s| s.bulk_requests.clone()),
        [["300"]],
        "only the new parent"
    );
    assert_eq!(commits(&drain(&mut opened.wakes)), 1);
    assert_eq!(read::state(store).unwrap().revision, 2);
}

#[test]
fn a_delta_looks_up_only_new_parents_and_refreshes_no_context_issue() {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP"], None);
    w.fake.with(|s| {
        s.issues = many("APP", 1, 4);
        s.issues[0].parent = Some("300".to_owned());
        s.issues.push(FakeIssue::new("300", "OPS-300", "OPS"));
        s.issues.push(FakeIssue::new("301", "OPS-301", "OPS"));
        s.bulk_not_found.insert("301".to_owned());
        s.issues[1].parent = Some("301".to_owned());
    });
    let opened = w.open(options());
    sync(&opened.engine);
    assert_eq!(
        common::world::saved_ids(&opened.engine),
        ["1", "2", "3", "300*", "4"]
    );
    w.fake.with(|s| {
        s.bulk_requests.clear();
        // The saved context parent changed in Jira: a delta does not refresh it.
        s.issues.iter_mut().find(|i| i.id == "300").unwrap().summary = "New title".to_owned();
        // A returned issue with the saved context parent, and one with the unavailable parent.
        for (id, parent) in [("3", "300"), ("4", "301")] {
            let issue = s.issues.iter_mut().find(|i| i.id == id).unwrap();
            issue.parent = Some(parent.to_owned());
            issue.updated = recent(60);
        }
    });
    auto(&opened.engine);
    assert!(
        w.fake.with(|s| s.bulk_requests.is_empty()),
        "no lookup at all"
    );
    let parent = row(opened.engine.store(), "300").unwrap();
    assert_ne!(parent.summary.as_deref(), Some("New title"));
    assert_eq!(
        row(opened.engine.store(), "3")
            .unwrap()
            .parent_id
            .as_deref(),
        Some("300")
    );
}

#[test]
fn a_delta_removes_nothing_not_an_issue_and_not_a_context_issue() {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP"], None);
    w.fake.with(|s| {
        s.issues = many("APP", 1, 5);
        s.issues[0].parent = Some("300".to_owned());
        s.issues.push(FakeIssue::new("300", "OPS-300", "OPS"));
    });
    let opened = w.open(options());
    sync(&opened.engine);
    let before = saved_ids(&opened.engine);
    assert_eq!(before, ["1", "2", "3", "300*", "4", "5"]);
    w.fake.with(|s| {
        s.bulk_requests.clear();
        // Issue 5 is gone for Jira. Issue 1 loses its parent, so 300 is not needed any more.
        s.issues.retain(|i| i.id != "5");
        let one = s.issues.iter_mut().find(|i| i.id == "1").unwrap();
        one.parent = None;
        one.updated = recent(60);
    });
    auto(&opened.engine);
    assert_eq!(
        saved_ids(&opened.engine),
        before,
        "both stay until the next full sync"
    );
    assert_eq!(row(opened.engine.store(), "1").unwrap().parent_id, None);
    assert!(
        w.fake.with(|s| s.bulk_requests.is_empty()),
        "no lookup of candidates in a delta"
    );
    // The next full sync takes both out.
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine), ["1", "2", "3", "4"]);
}

#[test]
fn a_delta_that_changes_nothing_saves_the_time_but_keeps_the_revision_and_sends_no_commit() {
    let moving = Moving::default();
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        s.issues = many("APP", 1, 3);
        // Updated a minute ago: every delta returns it again (the overlap).
        s.issues[0].updated = recent(60);
    });
    let mut opened = w.open(moving_options(&moving));
    sync(&opened.engine);
    let _ = drain(&mut opened.wakes);
    advance(&moving, &w.fake, 30);
    auto(&opened.engine);
    let state = read::state(opened.engine.store()).unwrap();
    assert_eq!(state.revision, 1, "nothing changed: the same revision");
    assert_eq!(
        state.last_started_at.as_deref(),
        Some(utc_stamp(NOW_SECS + 30).as_str())
    );
    assert_eq!(
        commits(&drain(&mut opened.wakes)),
        0,
        "the screen is not told to read again"
    );
    assert!(opened.engine.status().last_success.is_some());
    // A real change in the overlap does bump the revision and tells the screen.
    w.fake.with(|s| s.issues[0].summary = "Changed".to_owned());
    advance(&moving, &w.fake, 30);
    auto(&opened.engine);
    assert_eq!(read::state(opened.engine.store()).unwrap().revision, 2);
    assert_eq!(commits(&drain(&mut opened.wakes)), 1);
}

#[test]
fn the_status_counts_are_the_saved_totals_not_the_size_of_the_delta() {
    let (w, opened) = synced(10);
    w.fake.with(|s| {
        s.issues[2].summary = "Edited".to_owned();
        s.issues[2].updated = recent(60);
    });
    auto(&opened.engine);
    let success = opened.engine.status().last_success.unwrap();
    assert_eq!((success.issues, success.context_issues), (10, 0));
    assert_eq!(
        read::state(opened.engine.store()).unwrap().issue_count,
        Some(10)
    );
}

#[test]
fn a_change_that_shows_only_after_the_overlap_is_missed_by_the_delta_and_corrected_by_the_full_sync()
 {
    let (w, opened) = synced(3);
    // Jira's `updated` is an hour old, outside the window of 9 minutes: search shows it too late.
    w.fake.with(|s| {
        s.issues[1].summary = "Late".to_owned();
        s.issues[1].updated = recent(3600);
    });
    auto(&opened.engine);
    assert_ne!(
        row(opened.engine.store(), "2").unwrap().summary.as_deref(),
        Some("Late")
    );
    sync(&opened.engine);
    assert_eq!(
        row(opened.engine.store(), "2").unwrap().summary.as_deref(),
        Some("Late")
    );
}

#[test]
fn a_full_sync_corrects_parent_link_and_date_changes_that_a_delta_missed() {
    let w = fake_world(&[("1", "APP")], &["APP"], Some(CF1));
    w.fake.with(|s| s.issues = many("APP", 1, 4));
    let opened = w.open(options());
    sync(&opened.engine);
    w.fake.with(|s| {
        // Old `updated` times: the delta cannot see these.
        s.issues[2].parent = Some("1".to_owned());
        s.issues[3]
            .start
            .insert(CF1.to_owned(), json!("2027-05-05"));
        s.links.push(FakeLink {
            id: "L9".to_owned(),
            type_name: "Blocks".to_owned(),
            from: "1".to_owned(),
            to: "2".to_owned(),
        });
    });
    auto(&opened.engine);
    let store = opened.engine.store();
    assert_eq!(row(store, "3").unwrap().parent_id, None);
    assert_eq!(row(store, "4").unwrap().start_date, None);
    assert!(common::batch::links(store).is_empty());
    sync(&opened.engine);
    assert_eq!(row(store, "3").unwrap().parent_id.as_deref(), Some("1"));
    assert_eq!(
        row(store, "4").unwrap().start_date.as_deref(),
        Some("2027-05-05")
    );
    assert_eq!(common::batch::links(store), ["L9:1>2"]);
}

#[test]
fn the_minutes_are_worked_out_again_for_each_project_from_the_same_instants() {
    let moving = Moving::default();
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP", "OPS"], None);
    w.fake.with(|s| {
        s.issues = many("APP", 1, 2);
        s.issues.extend(many("OPS", 100, 2));
    });
    let opened = w.open(moving_options(&moving));
    sync(&opened.engine);
    // Reading the first project takes 90 seconds. The second project's window is a minute longer.
    w.fake.with(|s| s.after_page = Some(moving.hook(90, 1)));
    auto(&opened.engine);
    assert_eq!(w.fake.with(|s| s.delta_minutes.clone()), [9, 10]);
    let scope: Vec<u64> = w.fake.with(|s| s.minutes.clone());
    assert_eq!(
        scope[scope.len() - 2..],
        [129_660, 129_660 + 2],
        "the 90-day window moves too"
    );
}

#[test]
fn reading_one_project_for_longer_than_the_delta_margin_fails_and_saves_nothing() {
    let moving = Moving::default();
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        s.page_size = 1;
        s.issues = many("APP", 1, 3);
        for issue in &mut s.issues {
            issue.updated = recent(30);
        }
    });
    let opened = w.open(moving_options(&moving));
    sync(&opened.engine);
    let before = dump(opened.engine.store());
    // 4 minutes for the first page is fine; 6 minutes is past the 5-minute margin.
    w.fake.with(|s| s.after_page = Some(moving.hook(360, 1)));
    auto(&opened.engine);
    assert_eq!(code(&opened.engine), ProblemCode::SyncTooSlow);
    assert_eq!(dump(opened.engine.store()), before);
}

#[test]
fn an_automatic_sync_is_a_full_sync_when_a_full_sync_is_needed_or_due_and_a_delta_otherwise() {
    let moving = Moving::default();
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP"], None);
    w.fake.with(|s| {
        s.issues = many("APP", 1, 2);
        s.issues.extend(many("OPS", 100, 2));
    });
    let opened = w.open(moving_options(&moving));
    let kinds = |from: usize| -> Vec<bool> {
        w.fake.with(|s| {
            s.jqls[from..]
                .iter()
                .map(|j| j.contains(" AND updated >= "))
                .collect()
        })
    };
    // Nothing saved yet: full.
    let mut seen = 0;
    auto(&opened.engine);
    assert_eq!(kinds(seen), [false]);
    seen += 1;
    // Right after a full sync: delta.
    advance(&moving, &w.fake, 30);
    auto(&opened.engine);
    assert_eq!(kinds(seen), [true]);
    seen += 1;
    // 30 minutes after the last FULL sync: full, although a delta ran in between.
    advance(&moving, &w.fake, 30 * 60);
    auto(&opened.engine);
    assert_eq!(kinds(seen), [false]);
    seen += 1;
    // The projects of the settings changed: full, with both projects.
    advance(&moving, &w.fake, 30);
    w.config(SITE, &["APP", "OPS"], None);
    auto(&opened.engine);
    assert_eq!(kinds(seen), [false, false]);
    seen += 2;
    advance(&moving, &w.fake, 30);
    auto(&opened.engine);
    assert_eq!(kinds(seen), [true, true]);
    seen += 2;
    // More than 24 hours since the last sync: full. Exactly 24 hours: still a delta.
    advance(&moving, &w.fake, 24 * 3600);
    auto(&opened.engine);
    assert_eq!(kinds(seen), [false, false], "the full sync is also overdue");
}

#[test]
fn a_last_sync_in_the_future_or_a_saved_full_time_in_the_future_gives_a_full_sync() {
    let moving = Moving::default();
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| s.issues = many("APP", 1, 2));
    advance(&moving, &w.fake, 5000);
    let first = w.open(moving_options(&moving));
    sync(&first.engine);
    drop(first);
    // The clock goes back: the saved times are in the future now.
    let back = Moving::default();
    w.fake.with(|s| s.now_secs = NOW_SECS);
    let again = w.open(moving_options(&back));
    let seen = w.fake.with(|s| s.jqls.len());
    auto(&again.engine);
    let jqls = w.fake.with(|s| s.jqls[seen..].to_vec());
    assert_eq!(jqls.len(), 1);
    assert!(!jqls[0].contains(" AND updated >= "), "{jqls:?}");
}

#[test]
fn another_account_stops_a_delta_before_the_reads() {
    let (w, opened) = synced(3);
    let searches = w.fake.with(|s| s.searches);
    w.fake.with(|s| s.account_id = "acc-2".to_owned());
    auto(&opened.engine);
    assert_eq!(code(&opened.engine), ProblemCode::AccountChanged);
    assert_eq!(w.fake.with(|s| s.searches), searches);
}

#[test]
fn a_delta_that_fails_on_a_later_page_changes_nothing() {
    let (w, mut opened) = synced(3);
    w.fake.with(|s| {
        s.page_size = 1;
        for issue in &mut s.issues {
            issue.updated = recent(30);
        }
        s.fail_page = Some(("APP".to_owned(), 1));
    });
    let before = dump(opened.engine.store());
    let _ = drain(&mut opened.wakes);
    auto(&opened.engine);
    assert_eq!(
        dump(opened.engine.store()),
        before,
        "not even the sync time"
    );
    assert_eq!(commits(&drain(&mut opened.wakes)), 0);
    assert_eq!(code(&opened.engine), ProblemCode::UnexpectedReply);
}

#[test]
fn a_full_sync_is_needed_when_the_project_keys_differ_as_a_set_as_written() {
    let w = fake_world(
        &[("1", "APP"), ("2", "OPS"), ("3", "WEB")],
        &["APP", "OPS"],
        None,
    );
    w.fake.with(|s| {
        s.issues = many("APP", 1, 2);
        s.issues.extend(many("OPS", 100, 2));
    });
    let opened = w.open(options());
    sync(&opened.engine);
    assert!(!opened.engine.needs_full_sync());
    let needs = |keys: &[&str]| {
        w.config(SITE, keys, None);
        opened.engine.needs_full_sync_now().unwrap()
    };
    assert!(!needs(&["OPS", "APP"]), "the order does not matter");
    assert!(needs(&["APP"]), "a project was taken out");
    assert!(needs(&["APP", "OPS", "WEB"]), "a project was added");
    assert!(needs(&["app", "OPS"]), "a key is compared as written");
    assert!(!needs(&["APP", "OPS"]));
}
