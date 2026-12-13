//! Story 6.11 end to end in Rust: every full sync finds the Development field by its schema, every issue read asks for
//! it, the summary is saved, a delta never reads the field list, a site with no such field gets no markers and no extra
//! search field, and a stale cached value never undoes a details read. Made-up values in the shape a real site sent (as
//! a string, JSON after `json=`).

mod common;

use std::time::{Duration, Instant};

use jira::store::Store;
use jira::sync::engine::Start;
use jira::sync::engine::details::Mode;
use jira::sync::status::SyncState;
use serde_json::{Value, json};

use common::details::refresh;
use common::fake_devstatus::pull;
use common::fake_jira::*;
use common::world::*;

const DEV: &str = "customfield_10000";

fn dev_text(count: u32, state: &str, open: bool) -> Value {
    dev_text_at(count, state, open, "2026-12-01T10:00:00.000+0000")
}

/// The field's text with Jira's `lastUpdated`. The tests' clock is at `NOW_SECS` (2027-01-15).
fn dev_text_at(count: u32, state: &str, open: bool, at: &str) -> Value {
    json!(format!(
        "{{pullrequest={{dataType=pullrequest, state={state}, stateCount={count}}}, json={{\"cachedValue\":{{\"errors\":[],\
         \"summary\":{{\"pullrequest\":{{\"overall\":{{\"count\":{count},\"lastUpdated\":\"{at}\",\"state\":\"{state}\",\
         \"open\":{open}}}}}}}}},\"isStale\":true}}}}"
    ))
}

fn fields_asked(w: &World) -> u32 {
    w.fake.with(|s| s.fields_asked)
}

fn site_fields(with_dev: bool) -> Value {
    let mut list = vec![json!({"id": "duedate", "name": "Due date", "schema": {"type": "date"}})];
    if with_dev {
        list.push(json!({"id": DEV, "name": "Development", "schema": {"type": "any",
            "custom": "com.atlassian.jira.plugins.jira-development-integration-plugin:devsummarycf"}}));
    }
    Value::Array(list)
}

fn pulls(store: &Store, id: &str) -> (Option<String>, Option<i64>, Option<i64>) {
    store
        .read(|tx| {
            Ok(tx.query_row(
                "SELECT pr_state, pr_count, pr_open FROM issues WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?)
        })
        .unwrap()
}

#[test]
fn every_full_sync_reads_the_field_list_a_delta_never_and_every_search_asks_for_it() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        s.fields = site_fields(true);
        s.issues = many("APP", 1, 4);
        s.issues[0]
            .start
            .insert(DEV.to_owned(), dev_text(1, "DECLINED", false));
        s.issues[1]
            .start
            .insert(DEV.to_owned(), dev_text(3, "OPEN", true));
        s.issues[2]
            .start
            .insert(DEV.to_owned(), json!("{pullrequest={state=OPEN}}"));
        // Issue 4 has no value: Jira leaves the field out.
    });
    let opened = w.open(options());
    assert_eq!(sync(&opened.engine), Start::Started);
    let store = opened.engine.store();
    assert_eq!(
        pulls(store, "1"),
        (Some("declined".into()), Some(1), Some(0))
    );
    assert_eq!(pulls(store, "2"), (Some("open".into()), Some(3), Some(1)));
    assert_eq!(pulls(store, "3"), (Some("unknown".into()), None, None));
    assert_eq!(pulls(store, "4"), (Some("none".into()), None, None));
    assert!(
        w.fake
            .with(|s| s.search_fields.iter().all(|f| f.iter().any(|n| n == DEV))),
        "every search asks for the field"
    );
    assert_eq!(fields_asked(&w), 1);

    // A delta uses the saved field: no field list, and a changed summary arrives with `updated`.
    w.fake.with(|s| {
        s.issues[3]
            .start
            .insert(DEV.to_owned(), dev_text(1, "MERGED", false));
        s.issues[3].updated = NOW_SECS - 60;
    });
    assert_eq!(auto(&opened.engine), Start::Started);
    assert_eq!(pulls(store, "4"), (Some("merged".into()), Some(1), Some(0)));
    assert_eq!(fields_asked(&w), 1, "a delta never reads the field list");
    sync(&opened.engine);
    assert_eq!(fields_asked(&w), 2, "a full sync reads it again");
}

#[test]
fn a_delta_misses_a_new_pull_request_that_did_not_change_updated() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        s.fields = site_fields(true);
        s.issues = many("APP", 1, 2);
    });
    let opened = w.open(options());
    sync(&opened.engine);
    // A pull request is linked, but Jira's `updated` stays old: the delta's window does not see it.
    w.fake.with(|s| {
        s.issues[0]
            .start
            .insert(DEV.to_owned(), dev_text(1, "OPEN", true));
    });
    auto(&opened.engine);
    assert_eq!(pulls(opened.engine.store(), "1").0.as_deref(), Some("none"));
    sync(&opened.engine);
    assert_eq!(pulls(opened.engine.store(), "1").0.as_deref(), Some("open"));
}

#[test]
fn a_site_with_no_field_gets_no_marker_and_no_extra_search_field_until_a_full_sync_finds_one() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        s.fields = site_fields(false);
        s.issues = many("APP", 1, 2);
    });
    let opened = w.open(options());
    sync(&opened.engine);
    assert_eq!(pulls(opened.engine.store(), "1"), (None, None, None));
    assert!(
        w.fake
            .with(|s| s.search_fields.iter().all(|f| f.iter().all(|n| n != DEV)))
    );
    // The field is made later: the next full sync finds it.
    w.fake.with(|s| {
        s.fields = site_fields(true);
        s.issues[0]
            .start
            .insert(DEV.to_owned(), dev_text(1, "OPEN", true));
    });
    sync(&opened.engine);
    assert_eq!(fields_asked(&w), 2);
    assert_eq!(pulls(opened.engine.store(), "1").0.as_deref(), Some("open"));
}

#[test]
fn a_removed_field_is_no_longer_asked_for_and_keeps_every_saved_summary() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        s.fields = site_fields(true);
        s.issues = many("APP", 1, 2);
        s.issues[0]
            .start
            .insert(DEV.to_owned(), dev_text(1, "DECLINED", false));
    });
    let opened = w.open(options());
    sync(&opened.engine);
    w.fake.with(|s| {
        s.fields = site_fields(false);
        s.issues[0].start.remove(DEV);
        s.search_fields.clear();
    });
    sync(&opened.engine);
    let store = opened.engine.store();
    assert_eq!(pulls(store, "1").0.as_deref(), Some("declined"));
    assert_eq!(pulls(store, "2").0.as_deref(), Some("none"));
    assert!(
        w.fake
            .with(|s| s.search_fields.iter().all(|f| f.iter().all(|n| n != DEV)))
    );
}

#[test]
fn a_failed_field_list_never_fails_the_sync_and_is_asked_again_only_by_the_next_full_sync() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        s.fields = json!({"not": "a list"});
        s.issues = many("APP", 1, 2);
    });
    let opened = w.open(options());
    assert_eq!(sync(&opened.engine), Start::Started);
    assert_eq!(
        opened
            .engine
            .store()
            .read(|tx| Ok(tx.query_row("SELECT COUNT(*) FROM issues", [], |r| r.get::<_, i64>(0))?))
            .unwrap(),
        2
    );
    w.fake.with(|s| s.fields = site_fields(true));
    w.fake.with(|s| s.issues[0].updated = NOW_SECS - 60);
    auto(&opened.engine);
    assert_eq!(fields_asked(&w), 1, "a delta does not ask again");
    sync(&opened.engine);
    assert_eq!(fields_asked(&w), 2);
    assert_eq!(pulls(opened.engine.store(), "1").0.as_deref(), Some("none"));
}

#[test]
fn stop_during_the_field_list_stops_at_once() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        s.fields = site_fields(true);
        s.issues = many("APP", 1, 2);
        s.slow_fields = Some(Duration::from_secs(10));
    });
    let opened = w.open(options());
    assert_eq!(opened.engine.start_full_sync().unwrap(), Start::Started);
    let end = Instant::now() + Duration::from_secs(5);
    while fields_asked(&w) == 0 {
        assert!(Instant::now() < end, "the field list request never arrived");
        std::thread::sleep(Duration::from_millis(10));
    }
    let stopped_at = Instant::now();
    opened.engine.stop();
    opened.engine.join();
    assert!(
        stopped_at.elapsed() < Duration::from_secs(3),
        "stop waited for the field list"
    );
    assert_eq!(opened.engine.status().state, SyncState::Idle);
    assert_eq!(w.fake.with(|s| s.searches), 0);
}

#[test]
fn a_stale_cached_value_never_undoes_a_details_read_and_a_newer_one_does() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        s.fields = site_fields(true);
        s.issues = many("APP", 1, 2);
        s.issues[0]
            .start
            .insert(DEV.to_owned(), dev_text(1, "MERGED", false));
    });
    let opened = w.open(options());
    sync(&opened.engine);
    let store = opened.engine.store();
    assert_eq!(pulls(store, "1").0.as_deref(), Some("merged"));
    // The details read Jira's live summary: two, one open.
    w.fake.with(|s| {
        s.pull_requests.insert(
            "1".to_owned(),
            vec![
                pull(1, "MERGED", "2026-12-03T10:00:00.000+0000"),
                pull(2, "OPEN", "2026-12-01T10:00:00.000+0000"),
            ],
        );
    });
    refresh(&opened.engine, "1", Mode::Explicit);
    assert_eq!(pulls(store, "1"), (Some("open".into()), Some(2), Some(1)));
    // The cache is older than the details read: it is kept. So is "none" (no time) and "not known".
    sync(&opened.engine);
    assert_eq!(pulls(store, "1"), (Some("open".into()), Some(2), Some(1)));
    let errors = json!(
        "{json={\"cachedValue\":{\"errors\":[{\"message\":\"made up\"}],\"summary\":{}},\"isStale\":true}}"
    );
    w.fake.with(|s| {
        s.issues[0].start.insert(DEV.to_owned(), errors.clone());
    });
    sync(&opened.engine);
    assert_eq!(pulls(store, "1").0.as_deref(), Some("open"));
    w.fake.with(|s| {
        s.issues[0].start.remove(DEV);
    });
    sync(&opened.engine);
    assert_eq!(pulls(store, "1").0.as_deref(), Some("open"));
    // A cached value updated after the details read replaces it.
    w.fake.with(|s| {
        s.issues[0].start.insert(
            DEV.to_owned(),
            dev_text_at(1, "DECLINED", false, "2027-02-01T00:00:00.000+0000"),
        );
    });
    sync(&opened.engine);
    assert_eq!(
        pulls(store, "1"),
        (Some("declined".into()), Some(1), Some(0))
    );
    // "Not known" never erases a known summary from the cache either.
    w.fake.with(|s| {
        s.issues[0].start.insert(DEV.to_owned(), errors);
    });
    sync(&opened.engine);
    assert_eq!(pulls(store, "1").0.as_deref(), Some("declined"));
}
