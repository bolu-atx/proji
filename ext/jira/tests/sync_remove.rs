//! Removal in a full sync (story 3.3): a saved issue that the search did not return is only a
//! candidate. It is looked up by ID and goes only if Jira says that it is not available or clearly
//! outside the scope. Every other case keeps it. NONE of these tests has been run.

mod common;

use std::sync::Arc;

use jira::report::ProblemCode;
use jira::store::StoreError;
use jira::store::read;
use jira::store::save::STEPS;
use jira::sync::engine::SaveHook;

use common::batch::{dump, row};
use common::fake_jira::*;
use common::world::*;

fn synced(count: u32) -> (World, jira::sync::open::Opened) {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP"], None);
    w.fake.with(|s| s.issues = many("APP", 1, count));
    let opened = w.open(options());
    sync(&opened.engine);
    (w, opened)
}

fn texts(engine: &jira::sync::engine::Engine) -> String {
    let status = engine.status();
    let mut all = vec![status.summary, status.sidebar_text];
    if let Some(success) = status.last_success {
        all.extend(success.removed_text);
    }
    all.join(" ").to_lowercase()
}

#[test]
fn an_issue_that_jira_does_not_find_goes_and_the_text_never_says_deleted() {
    let (w, opened) = synced(5);
    w.fake.with(|s| {
        s.issues.retain(|i| i.id != "3");
        s.bulk_requests.clear();
    });
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine), ["1", "2", "4", "5"]);
    assert_eq!(w.fake.with(|s| s.bulk_requests.clone()), [["3"]]);
    let status = opened.engine.status();
    assert_eq!(
        status.last_success.unwrap().removed_text.as_deref(),
        Some("1 issue is no longer in scope.")
    );
    let all = texts(&opened.engine);
    assert!(all.contains("no longer in scope"), "{all}");
    assert!(!all.contains("delet"), "{all}");
    // The next full sync removes nothing, so there is nothing to say.
    sync(&opened.engine);
    assert_eq!(
        opened.engine.status().last_success.unwrap().removed_text,
        None
    );
}

#[test]
fn the_count_is_plain_text_with_the_right_plural() {
    let (w, opened) = synced(6);
    w.fake.with(|s| {
        s.issues
            .retain(|i| !["2", "3", "4"].contains(&i.id.as_str()))
    });
    sync(&opened.engine);
    assert_eq!(
        opened
            .engine
            .status()
            .last_success
            .unwrap()
            .removed_text
            .as_deref(),
        Some("3 issues are no longer in scope.")
    );
}

#[test]
fn only_the_removal_lookup_asks_for_the_category_change_time() {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP"], None);
    w.fake.with(|s| {
        s.issues = many("APP", 1, 3);
        s.issues[0].parent = Some("50".to_owned());
        s.issues.push(FakeIssue::new("50", "OPS-50", "OPS"));
    });
    let opened = w.open(options());
    sync(&opened.engine);
    w.fake.with(|s| {
        s.issues.retain(|i| i.id != "3");
        s.bulk_fields.clear();
        s.search_fields.clear();
    });
    sync(&opened.engine);
    let (bulk, search) = w
        .fake
        .with(|s| (s.bulk_fields.clone(), s.search_fields.clone()));
    assert!(
        search
            .iter()
            .all(|f| !f.iter().any(|n| n == "statuscategorychangedate"))
    );
    // The candidate lookup comes first (it asks); the parent refresh after it does not.
    assert!(
        bulk[0].iter().any(|n| n == "statuscategorychangedate"),
        "{bulk:?}"
    );
    assert!(
        bulk[1..]
            .iter()
            .all(|f| !f.iter().any(|n| n == "statuscategorychangedate"))
    );
}

#[test]
fn an_issue_that_moved_to_a_project_the_sync_does_not_read_goes_even_if_it_is_open() {
    let (w, opened) = synced(4);
    w.fake.with(|s| {
        let moved = s.issues.iter_mut().find(|i| i.id == "3").unwrap();
        moved.project = "OPS".to_owned();
        moved.key = "OPS-3".to_owned();
    });
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine), ["1", "2", "4"]);
}

#[test]
fn a_closed_issue_goes_only_beyond_the_widest_window_of_a_search() {
    let (w, opened) = synced(4);
    let widest = 90 * DAY + 61 * 60;
    w.fake.with(|s| {
        // The search shows none of them, so each one is a candidate. Jira finds all four.
        for id in ["1", "2", "3", "4"] {
            s.hidden.insert(id.to_owned());
        }
        let ages = [89 * DAY, widest - 60, widest + 60, 400 * DAY];
        for (issue, age) in s.issues.iter_mut().zip(ages) {
            issue.category = "done".to_owned();
            issue.changed = NOW_SECS - age;
        }
    });
    sync(&opened.engine);
    assert_eq!(
        saved_ids(&opened.engine),
        ["1", "2"],
        "only the two inside the window stay"
    );
}

#[test]
fn an_in_scope_issue_that_the_search_missed_stays_and_is_saved_fresh() {
    let (w, opened) = synced(4);
    w.fake.with(|s| {
        s.hidden.insert("2".to_owned());
        s.issues[1].summary = "Fresh title".to_owned();
    });
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine), ["1", "2", "3", "4"]);
    assert_eq!(
        row(opened.engine.store(), "2").unwrap().summary.as_deref(),
        Some("Fresh title")
    );
    assert_eq!(
        opened.engine.status().last_success.unwrap().removed_text,
        None
    );
}

#[test]
fn an_issue_with_a_lookup_error_is_kept_exactly_as_it_was() {
    let (w, opened) = synced(3);
    let before = row(opened.engine.store(), "3").unwrap();
    w.fake.with(|s| {
        s.hidden.insert("3".to_owned());
        s.bulk_failed.insert("3".to_owned());
        s.issues[2].summary = "Changed".to_owned();
    });
    sync(&opened.engine);
    assert!(
        opened.engine.status().last_failure.is_none(),
        "an error for one ID is no failure"
    );
    assert_eq!(row(opened.engine.store(), "3").unwrap(), before);
}

#[test]
fn a_missing_project_category_or_date_keeps_the_issue() {
    let (w, opened) = synced(4);
    w.fake.with(|s| {
        // 3 has no project in the reply. 4 is closed long ago, but the reply has no change time.
        s.hidden.insert("3".to_owned());
        s.hidden.insert("4".to_owned());
        s.omit_project.insert("3".to_owned());
        s.omit_category_date = true;
        s.issues[2].summary = "Third".to_owned();
        s.issues[3].category = "done".to_owned();
        s.issues[3].changed = days_ago(400);
    });
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine), ["1", "2", "3", "4"]);
    let three = row(opened.engine.store(), "3").unwrap();
    assert_eq!(
        three.summary.as_deref(),
        Some("Third"),
        "a fresh copy is safe to save"
    );
    assert_eq!(
        three.project_key.as_deref(),
        Some("APP"),
        "the saved project is kept"
    );
}

#[test]
fn a_lookup_request_that_fails_fails_the_whole_sync_and_saves_nothing() {
    let (w, mut opened) = synced(4);
    w.fake.with(|s| {
        s.issues.retain(|i| i.id != "2");
        s.fail_next.push(FailRule {
            kind: "bulk".to_owned(),
            remaining: 1,
            status: 500,
            retry_after: None,
        });
    });
    let before = dump(opened.engine.store());
    let _ = drain(&mut opened.wakes);
    sync(&opened.engine);
    assert_eq!(dump(opened.engine.store()), before);
    assert_eq!(code(&opened.engine), ProblemCode::UnexpectedReply);
    assert_eq!(commits(&drain(&mut opened.wakes)), 0);
    // The failure goes away: the next sync removes the issue.
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine), ["1", "3", "4"]);
}

#[test]
fn a_reply_that_names_an_id_that_was_not_asked_for_is_a_bad_reply() {
    for (issue, error) in [(Some("1"), None), (None, Some("4"))] {
        let (w, opened) = synced(4);
        w.fake.with(|s| {
            s.issues.retain(|i| i.id != "2");
            s.bulk_extra_issue = issue.map(str::to_owned);
            s.bulk_extra_error = error.map(str::to_owned);
        });
        let before = dump(opened.engine.store());
        sync(&opened.engine);
        assert_eq!(dump(opened.engine.store()), before, "{issue:?} {error:?}");
        assert_eq!(code(&opened.engine), ProblemCode::UnexpectedReply);
    }
}

#[test]
fn a_removed_issue_that_a_saved_issue_needs_as_a_parent_becomes_a_context_issue() {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP"], None);
    w.fake.with(|s| {
        let mut parent = FakeIssue::new("10", "APP-10", "APP");
        parent.created = days_ago(200);
        let mut child = FakeIssue::new("11", "APP-11", "APP");
        child.parent = Some("10".to_owned());
        s.issues = vec![parent, child, FakeIssue::new("50", "OPS-50", "OPS")];
    });
    let opened = w.open(options());
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine), ["10", "11"]);
    w.fake.with(|s| {
        // The parent closed long ago, so the search does not return it. It has a parent of its own.
        let parent = &mut s.issues[0];
        parent.category = "done".to_owned();
        parent.changed = days_ago(400);
        parent.summary = "Parent, closed".to_owned();
        parent.parent = Some("50".to_owned());
    });
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine), ["10*", "11", "50*"]);
    let parent = row(opened.engine.store(), "10").unwrap();
    assert_eq!(
        parent.summary.as_deref(),
        Some("Parent, closed"),
        "fresh data"
    );
    assert_eq!(parent.parent_id.as_deref(), Some("50"));
    assert_eq!(
        row(opened.engine.store(), "11")
            .unwrap()
            .parent_id
            .as_deref(),
        Some("10")
    );
    assert!(!row(opened.engine.store(), "11").unwrap().parent_unavailable);
    assert_eq!(
        opened
            .engine
            .status()
            .last_success
            .unwrap()
            .removed_text
            .as_deref(),
        Some("1 issue is no longer in scope.")
    );
    // Nothing needs it any more: the next full sync takes it and its parent out.
    w.fake.with(|s| s.issues[1].parent = None);
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine), ["11"]);
}

#[test]
fn a_removed_parent_that_is_not_available_cannot_stay_and_its_child_is_marked() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        let mut parent = FakeIssue::new("10", "APP-10", "APP");
        parent.created = days_ago(300);
        let mut child = FakeIssue::new("11", "APP-11", "APP");
        child.parent = Some("10".to_owned());
        s.issues = vec![parent, child];
    });
    let opened = w.open(options());
    sync(&opened.engine);
    w.fake.with(|s| s.issues.retain(|i| i.id != "10"));
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine), ["11"]);
    let child = row(opened.engine.store(), "11").unwrap();
    assert_eq!(
        (child.parent_id.as_deref(), child.parent_unavailable),
        (Some("10"), true)
    );
}

#[test]
fn a_link_stays_if_the_other_end_is_saved_and_goes_if_neither_end_is() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        s.issues = many("APP", 1, 3);
        for (id, from, to) in [("L1", "1", "2"), ("L2", "2", "3")] {
            s.links.push(FakeLink {
                id: id.to_owned(),
                type_name: "Blocks".to_owned(),
                from: from.to_owned(),
                to: to.to_owned(),
            });
        }
    });
    let opened = w.open(options());
    sync(&opened.engine);
    assert_eq!(
        common::batch::links(opened.engine.store()),
        ["L1:1>2", "L2:2>3"]
    );
    // Issue 2 is gone. The link lists of 1 and 3 cannot be read, so they say nothing about the
    // links (a list that is not complete never removes one). L1 and L2 keep their other end.
    w.fake.with(|s| {
        s.issues.retain(|i| i.id != "2");
        for id in ["1", "3"] {
            let issue = s.issues.iter_mut().find(|i| i.id == id).unwrap();
            issue.links_json = Some(serde_json::Value::Null);
        }
    });
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine), ["1", "3"]);
    let snapshot = read::snapshot(opened.engine.store()).unwrap();
    assert_eq!(
        snapshot.links.len(),
        2,
        "both links stay: their other end is saved"
    );
    for link in &snapshot.links {
        let end = if link.source.id == "2" {
            &link.source
        } else {
            &link.target
        };
        assert!(!end.saved, "2 is not a saved issue now");
        assert_eq!(
            end.key.as_deref(),
            Some("APP-2"),
            "the last known key of the removed issue"
        );
        assert!(end.summary.is_some() && end.status_name.is_some());
    }
    // Now 1 and 3 go too: no link has a saved end.
    w.fake.with(|s| s.issues.clear());
    sync(&opened.engine);
    assert!(saved_ids(&opened.engine).is_empty());
    assert!(common::batch::links(opened.engine.store()).is_empty());
}

#[test]
fn candidates_are_looked_up_in_batches_of_100_and_never_twice_when_the_start_field_changed() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| s.issues = many("APP", 1, 250));
    let opened = w.open(options());
    sync(&opened.engine);
    drop(opened);
    // The settings now name a start field, so every saved issue needs its date. The search does
    // not return 250 issues any more.
    w.config(SITE, &["APP"], Some(CF1));
    w.fake.with(|s| {
        for issue in &mut s.issues {
            issue
                .start
                .insert(CF1.to_owned(), serde_json::json!("2027-06-01"));
            s.hidden.insert(issue.id.clone());
        }
        s.bulk_requests.clear();
    });
    let opened = w.open(options());
    sync(&opened.engine);
    let asked = w.fake.with(|s| s.bulk_requests.clone());
    let sizes: Vec<usize> = asked.iter().map(Vec::len).collect();
    assert_eq!(sizes, [100, 100, 50]);
    let mut all: Vec<&String> = asked.iter().flatten().collect();
    all.sort();
    all.dedup();
    assert_eq!(all.len(), 250, "each ID once");
    assert_eq!(
        row(opened.engine.store(), "7")
            .unwrap()
            .start_date
            .as_deref(),
        Some("2027-06-01")
    );
}

#[test]
fn thousands_of_removals_are_one_save_and_they_all_go() {
    let (w, opened) = synced(2500);
    w.fake
        .with(|s| s.issues.retain(|i| i.id.parse::<u32>().unwrap() <= 5));
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine), ["1", "2", "3", "4", "5"]);
    assert_eq!(w.fake.with(|s| s.bulk_requests.len()), 25);
    assert_eq!(
        opened
            .engine
            .status()
            .last_success
            .unwrap()
            .removed_text
            .as_deref(),
        Some("2495 issues are no longer in scope.")
    );
}

#[test]
fn nothing_is_looked_up_or_removed_when_a_page_fails() {
    let (w, opened) = synced(250);
    w.fake.with(|s| {
        s.issues.retain(|i| i.id != "2");
        s.fail_page = Some(("APP".to_owned(), 1));
        s.bulk_requests.clear();
    });
    let before = dump(opened.engine.store());
    sync(&opened.engine);
    assert_eq!(dump(opened.engine.store()), before);
    assert!(
        w.fake.with(|s| s.bulk_requests.is_empty()),
        "a candidate is never looked up after a failure"
    );
}

#[test]
fn a_failure_or_a_stop_at_any_step_of_a_save_with_removals_changes_nothing() {
    let (w, opened) = synced(5);
    drop(opened);
    for step in STEPS {
        let hook: SaveHook = Arc::new(move |at| {
            if at == step {
                Err(StoreError::Injected(format!("{step:?}")))
            } else {
                Ok(())
            }
        });
        w.fake.with(|s| s.issues.retain(|i| i.id != "3"));
        let mut o = options();
        o.save_hook = Some(hook);
        let mut again = w.open(o);
        let before = dump(again.engine.store());
        let _ = drain(&mut again.wakes);
        sync(&again.engine);
        assert_eq!(dump(again.engine.store()), before, "{step:?}");
        assert_eq!(commits(&drain(&mut again.wakes)), 0, "{step:?}");
        assert!(
            saved_ids(&again.engine).contains(&"3".to_owned()),
            "{step:?}"
        );
    }
    let opened = w.open(options());
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine), ["1", "2", "4", "5"]);
}

#[test]
fn an_unreadable_parent_in_the_lookup_keeps_the_issue_and_never_blocks_a_full_sync() {
    for out_of_scope in [true, false] {
        let (w, opened) = synced(3);
        w.fake.with(|s| {
            let issue = s.issues.iter_mut().find(|i| i.id == "3").unwrap();
            issue.parent_json = Some(serde_json::json!("broken"));
            if out_of_scope {
                issue.project = "OPS".to_owned();
            }
            s.hidden.insert("3".to_owned());
        });
        sync(&opened.engine);
        sync(&opened.engine);
        assert_eq!(saved_ids(&opened.engine), ["1", "2", "3"]);
        assert!(opened.engine.status().last_failure.is_none());
    }
}
