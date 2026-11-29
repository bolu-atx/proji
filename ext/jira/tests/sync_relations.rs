//! The full sync end to end in Rust, part 2: parents, context issues and a changed start field. None of these tests has been run.

mod common;

use jira::report::ProblemCode;
use jira::store::read;
use serde_json::json;

use common::batch::{ids, row};
use common::fake_jira::*;
use common::world::*;
// ---- parents and context issues --------------------------------------------------------------

fn chain(first_id: u32, length: u32, project: &str) -> Vec<FakeIssue> {
    // first_id is the child, first_id+1 its parent, and so on. The last has no parent.
    (0..length)
        .map(|n| {
            let id = first_id + n;
            let mut issue = FakeIssue::new(&id.to_string(), &format!("{project}-{id}"), project);
            if n + 1 < length {
                issue.parent = Some((id + 1).to_string());
            }
            issue
        })
        .collect()
}

#[test]
fn parents_in_other_projects_are_found_level_by_level_and_saved_as_context() {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP"], None);
    w.fake.with(|s| s.issues = chain(1, 13, "OPS"));
    w.fake.with(|s| {
        // Issue 1 is in the configured project, the rest of the chain is in OPS.
        s.issues[0].project = "APP".to_owned();
        s.issues[0].key = "APP-1".to_owned();
    });
    let opened = w.open(options());
    sync(&opened.engine);
    let mut expected: Vec<String> = vec!["1".to_owned()];
    expected.extend((2..=13).map(|n| format!("{n}*")));
    expected.sort();
    assert_eq!(saved_ids(&opened.engine), expected);
    let state = read::state(opened.engine.store()).unwrap();
    assert_eq!(
        (state.issue_count, state.context_count),
        (Some(1), Some(12))
    );
    let requests = w.fake.with(|s| s.bulk_requests.clone());
    assert_eq!(requests.len(), 12, "one lookup for each level");
    assert!(requests.iter().all(|r| r.len() == 1));
}

#[test]
fn many_missing_parents_are_looked_up_in_batches_of_at_most_100() {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP"], None);
    w.fake.with(|s| {
        for n in 0..250u32 {
            let mut child =
                FakeIssue::new(&(1000 + n).to_string(), &format!("APP-{}", 1000 + n), "APP");
            child.parent = Some((5000 + n).to_string());
            s.issues.push(child);
            s.issues.push(FakeIssue::new(
                &(5000 + n).to_string(),
                &format!("OPS-{}", 5000 + n),
                "OPS",
            ));
        }
    });
    let opened = w.open(options());
    sync(&opened.engine);
    let sizes: Vec<usize> = w
        .fake
        .with(|s| s.bulk_requests.iter().map(Vec::len).collect());
    assert_eq!(sizes, [100, 100, 50]);
    assert_eq!(saved_ids(&opened.engine).len(), 500);
}

#[test]
fn a_loop_of_parents_outside_the_scope_ends() {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP"], None);
    w.fake.with(|s| {
        let mut child = FakeIssue::new("1", "APP-1", "APP");
        child.parent = Some("300".to_owned());
        let mut a = FakeIssue::new("300", "OPS-300", "OPS");
        a.parent = Some("301".to_owned());
        let mut b = FakeIssue::new("301", "OPS-301", "OPS");
        b.parent = Some("300".to_owned());
        s.issues = vec![child, a, b];
    });
    let opened = w.open(options());
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine), ["1", "300*", "301*"]);
}

#[test]
fn a_parent_chain_that_is_too_long_fails_the_sync_and_saves_nothing() {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP"], None);
    w.fake.with(|s| {
        s.issues = chain(1, 70, "OPS");
        s.issues[0].project = "APP".to_owned();
    });
    let opened = w.open(options());
    sync(&opened.engine);
    assert!(
        saved_ids(&opened.engine).is_empty(),
        "the chain is never cut silently"
    );
    assert_eq!(code(&opened.engine), ProblemCode::SyncChainTooDeep);
}

#[test]
fn a_parent_that_jira_does_not_find_is_not_available_and_the_child_keeps_its_id() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        let mut child = FakeIssue::new("1", "APP-1", "APP");
        child.parent = Some("777".to_owned());
        s.issues = vec![child];
        s.bulk_not_found.insert("777".to_owned());
    });
    let opened = w.open(options());
    sync(&opened.engine);
    assert!(opened.engine.status().last_failure.is_none());
    let r = row(opened.engine.store(), "1").unwrap();
    assert_eq!(
        (r.parent_id.as_deref(), r.parent_unavailable),
        (Some("777"), true)
    );
    assert_eq!(ids(opened.engine.store()), ["1"]);
}

#[test]
fn a_failed_parent_lookup_fails_the_whole_sync() {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP"], None);
    w.fake.with(|s| {
        let mut child = FakeIssue::new("1", "APP-1", "APP");
        child.parent = Some("300".to_owned());
        s.issues = vec![child, FakeIssue::new("300", "OPS-300", "OPS")];
        s.bulk_failed.insert("300".to_owned());
    });
    let opened = w.open(options());
    sync(&opened.engine);
    assert!(saved_ids(&opened.engine).is_empty());
    assert_eq!(code(&opened.engine), ProblemCode::SyncLookupFailed);
}

#[test]
fn a_parent_that_the_sync_returns_is_not_looked_up() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        let mut child = FakeIssue::new("2", "APP-2", "APP");
        child.parent = Some("1".to_owned());
        s.issues = vec![FakeIssue::new("1", "APP-1", "APP"), child];
    });
    let opened = w.open(options());
    sync(&opened.engine);
    assert!(w.fake.with(|s| s.bulk_requests.is_empty()));
    assert_eq!(saved_ids(&opened.engine), ["1", "2"]);
}

#[test]
fn context_issues_are_refreshed_removed_when_unneeded_and_promoted_when_returned() {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP"], None);
    w.fake.with(|s| {
        let mut child = FakeIssue::new("1", "APP-1", "APP");
        child.parent = Some("300".to_owned());
        s.issues = vec![child, FakeIssue::new("300", "OPS-300", "OPS")];
    });
    let opened = w.open(options());
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine), ["1", "300*"]);
    // Refreshed: the parent's title changes in Jira.
    w.fake
        .with(|s| s.issues[1].summary = "New title".to_owned());
    sync(&opened.engine);
    assert_eq!(
        row(opened.engine.store(), "300")
            .unwrap()
            .summary
            .as_deref(),
        Some("New title")
    );
    // No longer needed: the child loses its parent.
    w.fake.with(|s| s.issues[0].parent = None);
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine), ["1"]);
    // Needed again, then returned by the search itself: it becomes a normal issue.
    w.fake.with(|s| {
        s.issues[0].parent = Some("300".to_owned());
        s.issues[1].project = "APP".to_owned();
    });
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine), ["1", "300"]);
}

// ---- the start field changes -----------------------------------------------------------------

#[test]
fn a_changed_start_field_forces_a_full_sync_and_never_mixes_dates() {
    let w = fake_world(&[("1", "APP")], &["APP"], Some(CF1));
    w.fake.with(|s| {
        s.issues = many("APP", 1, 4);
        for issue in &mut s.issues {
            issue.start.insert(CF1.to_owned(), json!("2027-02-01"));
            issue.start.insert(CF2.to_owned(), json!("2027-06-01"));
        }
    });
    let opened = w.open(options());
    sync(&opened.engine);
    assert_eq!(
        row(opened.engine.store(), "1")
            .unwrap()
            .start_field
            .as_deref(),
        Some(CF1)
    );
    drop(opened);

    // The search does not return issues 3 and 4 any more (it is out of date). Jira finds 3, and it is
    // in scope, so it is saved fresh. Issue 4 cannot be looked up now (an error for that ID): it is
    // kept as it is, and its old date, from the other field, is cleared.
    w.fake.with(|s| {
        for id in ["3", "4"] {
            s.hidden.insert(id.to_owned());
        }
        s.bulk_failed.insert("4".to_owned());
        s.issues[0]
            .start
            .insert(CF2.to_owned(), serde_json::Value::Null);
    });
    // The settings now name the other field. A sync is due.
    w.config(SITE, &["APP"], Some(CF2));
    let opened = w.open(options());
    assert!(opened.engine.needs_full_sync());
    assert_eq!(
        row(opened.engine.store(), "3")
            .unwrap()
            .start_field
            .as_deref(),
        Some(CF1),
        "the old dates stay, marked with their field, until a sync succeeds"
    );

    // A failed sync keeps them.
    w.fake.with(|s| s.fail_page = Some(("APP".to_owned(), 0)));
    sync(&opened.engine);
    assert_eq!(
        row(opened.engine.store(), "3")
            .unwrap()
            .start_date
            .as_deref(),
        Some("2027-02-01")
    );
    assert!(opened.engine.needs_full_sync());

    w.fake.with(|s| s.fail_page = None);
    sync(&opened.engine);
    assert!(!opened.engine.needs_full_sync());
    let store = opened.engine.store();
    let r1 = row(store, "1").unwrap();
    assert_eq!(
        (r1.start_date, r1.start_field.as_deref()),
        (None, Some(CF2)),
        "empty in Jira"
    );
    let r2 = row(store, "2").unwrap();
    assert_eq!(
        (r2.start_date.as_deref(), r2.start_field.as_deref()),
        (Some("2027-06-01"), Some(CF2))
    );
    let r3 = row(store, "3").unwrap();
    assert_eq!(
        (r3.start_date.as_deref(), r3.start_field.as_deref()),
        (Some("2027-06-01"), Some(CF2)),
        "not returned, found by ID"
    );
    let r4 = row(store, "4").unwrap();
    assert_eq!(
        (r4.start_date, r4.start_field),
        (None, None),
        "the lookup gave an error for it: kept, and the old date is cleared"
    );
    let looked_up = w.fake.with(|s| s.bulk_requests.last().cloned().unwrap());
    assert_eq!(
        looked_up,
        ["3", "4"],
        "only the issues that were not returned"
    );
}

// ---- a context parent that Jira no longer finds ----------------------------------------------

#[test]
fn a_saved_context_parent_that_jira_no_longer_finds_is_deleted_and_marked() {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP"], None);
    w.fake.with(|s| {
        let mut child = FakeIssue::new("1", "APP-1", "APP");
        child.parent = Some("300".to_owned());
        let mut a = FakeIssue::new("300", "OPS-300", "OPS");
        a.parent = Some("301".to_owned());
        s.issues = vec![child, a, FakeIssue::new("301", "OPS-301", "OPS")];
    });
    let opened = w.open(options());
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine), ["1", "300*", "301*"]);
    // Jira stops finding 300 (deleted, or access lost). Its row is stale: it goes, the child
    // keeps the ID and is marked, and 301 goes with it because only 300 needed it.
    w.fake.with(|s| {
        s.bulk_not_found.insert("300".to_owned());
    });
    sync(&opened.engine);
    assert!(opened.engine.status().last_failure.is_none());
    assert_eq!(saved_ids(&opened.engine), ["1"]);
    let r = row(opened.engine.store(), "1").unwrap();
    assert_eq!(
        (r.parent_id.as_deref(), r.parent_unavailable),
        (Some("300"), true)
    );
    // Jira finds it again: it is a context issue again, and the mark is gone.
    w.fake.with(|s| s.bulk_not_found.clear());
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine), ["1", "300*", "301*"]);
    assert!(!row(opened.engine.store(), "1").unwrap().parent_unavailable);
}

// ---- the start field is added, or changes ----------------------------------------------------

#[test]
fn a_start_field_added_after_a_sync_looks_up_every_saved_issue_that_was_not_returned() {
    // The first sync has no start field: every saved start date is empty, with no field.
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP"], None);
    w.fake.with(|s| {
        let mut child = FakeIssue::new("1", "APP-1", "APP");
        child.parent = Some("300".to_owned());
        s.issues = many("APP", 2, 3);
        s.issues.push(child);
        s.issues.push(FakeIssue::new("300", "OPS-300", "OPS"));
        for issue in &mut s.issues {
            issue.start.insert(CF1.to_owned(), json!("2027-06-01"));
        }
    });
    let opened = w.open(options());
    sync(&opened.engine);
    assert!(
        w.fake.with(|s| s.bulk_requests.len()) == 1,
        "only the parent lookup, no date lookup"
    );
    assert_eq!(row(opened.engine.store(), "3").unwrap().start_field, None);
    drop(opened);

    // The search stops returning issues 3 and 4 (it is out of date). The settings now name a start
    // field.
    w.fake.with(|s| {
        for id in ["3", "4"] {
            s.hidden.insert(id.to_owned());
        }
        s.bulk_failed.insert("4".to_owned());
        s.bulk_requests.clear();
    });
    w.config(SITE, &["APP"], Some(CF1));
    let opened = w.open(options());
    assert!(opened.engine.needs_full_sync());
    sync(&opened.engine);
    let store = opened.engine.store();
    // 3: not returned, found by ID: its date is saved with the new field.
    let r3 = row(store, "3").unwrap();
    assert_eq!(
        (r3.start_date.as_deref(), r3.start_field.as_deref()),
        (Some("2027-06-01"), Some(CF1))
    );
    // 4: its lookup gave an error: it is kept, and nothing is invented.
    let r4 = row(store, "4").unwrap();
    assert_eq!((r4.start_date, r4.start_field), (None, None));
    // The context parent was refreshed through the parent lookup, with the new field.
    let r300 = row(store, "300").unwrap();
    assert_eq!(
        (r300.start_date.as_deref(), r300.start_field.as_deref()),
        (Some("2027-06-01"), Some(CF1))
    );
    let asked: Vec<Vec<String>> = w.fake.with(|s| s.bulk_requests.clone());
    assert!(
        asked
            .iter()
            .any(|ids| ids == &["3".to_owned(), "4".to_owned()]),
        "{asked:?}"
    );
    assert!(!opened.engine.needs_full_sync());
}

#[test]
fn needs_full_sync_follows_the_current_settings_in_both_orders() {
    let w = fake_world(&[("1", "APP")], &["APP"], Some(CF1));
    w.fake.with(|s| s.issues = many("APP", 1, 3));
    let opened = w.open(options());
    assert_eq!(opened.engine.needs_full_sync_now(), Ok(true), "no sync yet");
    sync(&opened.engine);
    assert_eq!(opened.engine.needs_full_sync_now(), Ok(false));
    // The settings change while the app runs: a sync is due. No token, no network is needed.
    let requests = w.server.requests().len();
    w.config(SITE, &["APP"], Some(CF2));
    assert_eq!(opened.engine.needs_full_sync_now(), Ok(true));
    assert!(opened.engine.needs_full_sync(), "the status follows");
    // And back to the saved field: no sync is due.
    w.config(SITE, &["APP"], Some(CF1));
    assert_eq!(opened.engine.needs_full_sync_now(), Ok(false));
    // A field is removed, then added again.
    w.config(SITE, &["APP"], None);
    assert_eq!(opened.engine.needs_full_sync_now(), Ok(true));
    w.config(SITE, &["APP"], Some(CF1));
    assert_eq!(opened.engine.needs_full_sync_now(), Ok(false));
    assert_eq!(
        w.server.requests().len(),
        requests,
        "reading the settings made no request"
    );
    // A settings problem is a problem, never "not needed".
    std::fs::write(w.config_dir().join("config.toml"), "broken = [").unwrap();
    let problem = opened.engine.needs_full_sync_now().unwrap_err();
    assert_eq!(problem.code, ProblemCode::ConfigInvalid);
    // After a sync with the new field the status uses the field that the sync really used.
    w.config(SITE, &["APP"], Some(CF2));
    sync(&opened.engine);
    assert!(!opened.engine.needs_full_sync());
    assert_eq!(
        read::state(opened.engine.store())
            .unwrap()
            .start_field
            .as_deref(),
        Some(CF2)
    );
}
