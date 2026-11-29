//! Story 4.3: saving an issue's priority and fix versions (four states, full and delta), the order of
//! the priorities, the fingerprint of a delta, and migration 3. Built on the real save code and a
//! real SQLite file. NONE of these tests has been run.

mod common;

use jira::issue::Issue;
use jira::priorities::PriorityInfo;
use jira::store::save::Batch;
use jira::store::schema;
use jira::store::{Store, StoreError, read};
use jira::sync::kind::{Kind, Settings, needs_full};
use serde_json::{Value, json};

use common::batch::*;

const T1: &str = "2027-01-15T10:00:00Z";
const T2: &str = "2027-01-15T10:01:00Z";

fn new_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), "test.sqlite").unwrap();
    (dir, store)
}

fn cols(store: &Store, id: &str) -> (Option<String>, Option<String>, Option<String>) {
    store
        .read(|tx| {
            Ok(tx.query_row(
                "SELECT priority_id, priority_name, fix_versions FROM issues WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?)
        })
        .unwrap()
}

fn count(store: &Store, sql: &str) -> i64 {
    store
        .read(|tx| Ok(tx.query_row(sql, [], |r| r.get(0))?))
        .unwrap()
}

fn issue_with(id: &str, fields: &[(&str, Value)]) -> Issue {
    let mut v = json_issue(id, &format!("APP-{id}"));
    for (name, value) in fields {
        v["fields"][*name] = value.clone();
    }
    parse(&v, Some(START))
}

fn delta(started: &str, issues: Vec<Issue>) -> Batch {
    let mut b = batch(started, issues);
    b.kind = Kind::Delta;
    b.projects = Vec::new();
    b.config_projects = Vec::new();
    b
}

fn version(id: &str, name: &str) -> Value {
    json!({"id": id, "name": name})
}

#[test]
fn the_priority_has_four_states_in_a_full_sync_and_in_a_delta() {
    let (_d, store) = new_store();
    let high = json!({"id": "2", "name": "High"});
    commit(
        &store,
        &batch(T1, vec![issue_with("1", &[("priority", high)])]),
    );
    assert_eq!(cols(&store, "1").0.as_deref(), Some("2"));
    assert_eq!(cols(&store, "1").1.as_deref(), Some("High"));
    // Absent and invalid keep what is saved, in a full sync and in a delta.
    let absent = parse(&without(json_issue("1", "APP-1"), "priority"), Some(START));
    commit(&store, &batch(T2, vec![absent.clone()]));
    commit(&store, &delta("2027-01-15T10:02:00Z", vec![absent]));
    for bad in [json!("High"), json!(7), json!({}), json!([])] {
        let invalid = issue_with("1", &[("priority", bad)]);
        commit(
            &store,
            &delta("2027-01-15T10:03:00Z", vec![invalid.clone()]),
        );
        commit(&store, &batch("2027-01-15T10:04:00Z", vec![invalid]));
        assert_eq!(cols(&store, "1").0.as_deref(), Some("2"), "kept");
    }
    // A change is saved.
    let low = json!({"id": "4", "name": "Low"});
    commit(
        &store,
        &delta(
            "2027-01-15T10:05:00Z",
            vec![issue_with("1", &[("priority", low)])],
        ),
    );
    assert_eq!(cols(&store, "1").1.as_deref(), Some("Low"));
    // Null clears it. A delta clears it too.
    commit(
        &store,
        &delta(
            "2027-01-15T10:06:00Z",
            vec![issue_with("1", &[("priority", Value::Null)])],
        ),
    );
    assert_eq!(cols(&store, "1").0, None);
    assert_eq!(cols(&store, "1").1, None);
    // A priority with a name and no ID is kept as it is.
    commit(
        &store,
        &batch(
            "2027-01-15T10:07:00Z",
            vec![issue_with("1", &[("priority", json!({"name": "Odd"}))])],
        ),
    );
    assert_eq!(cols(&store, "1"), (None, Some("Odd".into()), None));
}

#[test]
fn the_versions_have_four_states_and_an_empty_list_is_not_unknown() {
    let (_d, store) = new_store();
    // Saved before the story: unknown (NULL).
    commit(
        &store,
        &batch(
            T1,
            vec![parse(
                &without(json_issue("1", "APP-1"), "fixVersions"),
                Some(START),
            )],
        ),
    );
    assert_eq!(cols(&store, "1").2, None, "never synced is unknown, not []");
    let two = json!([version("7", "1.0"), version("8", "1.1")]);
    commit(
        &store,
        &batch(T2, vec![issue_with("1", &[("fixVersions", two)])]),
    );
    let saved: Value = serde_json::from_str(&cols(&store, "1").2.unwrap()).unwrap();
    assert_eq!(
        saved,
        json!([{"id": "7", "name": "1.0"}, {"id": "8", "name": "1.1"}])
    );
    // Absent keeps. Unreadable (a string, an entry with no ID) keeps.
    let kept = cols(&store, "1").2;
    commit(
        &store,
        &delta(
            "2027-01-15T10:02:00Z",
            vec![parse(
                &without(json_issue("1", "APP-1"), "fixVersions"),
                Some(START),
            )],
        ),
    );
    for bad in [
        json!("1.0"),
        json!({"id": "7"}),
        json!([{"name": "no id"}]),
        json!([version("7", "1.0"), {"name": "x"}]),
    ] {
        let invalid = issue_with("1", &[("fixVersions", bad)]);
        commit(
            &store,
            &delta("2027-01-15T10:03:00Z", vec![invalid.clone()]),
        );
        commit(&store, &batch("2027-01-15T10:04:00Z", vec![invalid]));
        assert_eq!(cols(&store, "1").2, kept, "kept");
    }
    // An empty list and null both clear: the issue has no version, and that is known.
    commit(
        &store,
        &delta(
            "2027-01-15T10:05:00Z",
            vec![issue_with("1", &[("fixVersions", json!([]))])],
        ),
    );
    assert_eq!(cols(&store, "1").2.as_deref(), Some("[]"));
    commit(
        &store,
        &batch(
            "2027-01-15T10:06:00Z",
            vec![issue_with(
                "1",
                &[("fixVersions", json!([version("9", "2.0")]))],
            )],
        ),
    );
    commit(
        &store,
        &delta(
            "2027-01-15T10:07:00Z",
            vec![issue_with("1", &[("fixVersions", Value::Null)])],
        ),
    );
    assert_eq!(cols(&store, "1").2.as_deref(), Some("[]"));
    // A version listed twice is saved once.
    commit(
        &store,
        &batch(
            "2027-01-15T10:08:00Z",
            vec![issue_with(
                "1",
                &[(
                    "fixVersions",
                    json!([version("7", "1.0"), version("7", "1.0")]),
                )],
            )],
        ),
    );
    let saved: Value = serde_json::from_str(&cols(&store, "1").2.unwrap()).unwrap();
    assert_eq!(saved.as_array().unwrap().len(), 1);
}

#[test]
fn a_removed_issue_leaves_no_priority_or_version_row_behind() {
    let (_d, store) = new_store();
    let versions = json!([version("7", "1.0")]);
    let mut first = batch(
        T1,
        vec![
            issue_with(
                "1",
                &[
                    ("fixVersions", versions.clone()),
                    ("priority", json!({"id": "2", "name": "High"})),
                ],
            ),
            issue_with("2", &[("fixVersions", versions)]),
        ],
    );
    first.priority_order = Some(vec![PriorityInfo {
        id: "2".into(),
        name: Some("High".into()),
    }]);
    commit(&store, &first);
    // A full sync that no longer returns issue 2 and says it is gone. Versions live in the issue's
    // row, so deleting the row deletes them. The order of the priorities has no issue to leave.
    let mut second = batch(T2, vec![issue_with("1", &[])]);
    second.gone = vec!["2".to_owned()];
    commit(&store, &second);
    assert_eq!(
        count(&store, "SELECT count(*) FROM issues WHERE id = '2'"),
        0
    );
    // Issue 2 was the only other row that held version 7. Issue 1 kept its own (absent in the reply).
    assert_eq!(
        count(
            &store,
            "SELECT count(*) FROM issues WHERE fix_versions LIKE '%\"7\"%'"
        ),
        1
    );
    assert_eq!(count(&store, "SELECT count(*) FROM issues"), 1);
}

#[test]
fn a_change_of_a_priority_or_a_version_changes_the_fingerprint_and_the_revision() {
    let (_d, store) = new_store();
    let one = |priority: Value, versions: Value| {
        issue_with("1", &[("priority", priority), ("fixVersions", versions)])
    };
    let p2 = json!({"id": "2", "name": "High"});
    let v7 = json!([version("7", "1.0")]);
    let first = commit(&store, &batch(T1, vec![one(p2.clone(), v7.clone())]));
    // The same data again: the revision stays.
    let same = commit(
        &store,
        &delta("2027-01-15T10:01:00Z", vec![one(p2.clone(), v7.clone())]),
    );
    assert!(!same.changed);
    assert_eq!(same.revision, first.revision);
    // Only the priority changes.
    let p = commit(
        &store,
        &delta(
            "2027-01-15T10:02:00Z",
            vec![one(json!({"id": "3", "name": "Medium"}), v7.clone())],
        ),
    );
    assert!(p.changed);
    assert_eq!(p.revision, first.revision + 1);
    // Only the versions change.
    let v = commit(
        &store,
        &delta(
            "2027-01-15T10:03:00Z",
            vec![one(
                json!({"id": "3", "name": "Medium"}),
                json!([version("7", "1.0"), version("8", "1.1")]),
            )],
        ),
    );
    assert!(v.changed);
    // Only the NAME of a version changes (the ID is the same).
    let n = commit(
        &store,
        &delta(
            "2027-01-15T10:04:00Z",
            vec![one(
                json!({"id": "3", "name": "Medium"}),
                json!([version("7", "1.0 final"), version("8", "1.1")]),
            )],
        ),
    );
    assert!(n.changed);
}

#[test]
fn the_order_of_the_priorities_is_replaced_whole_and_kept_when_there_is_none() {
    let (_d, store) = new_store();
    let list = |ids: &[&str]| {
        Some(
            ids.iter()
                .map(|i| PriorityInfo {
                    id: (*i).to_owned(),
                    name: Some(format!("P{i}")),
                })
                .collect::<Vec<_>>(),
        )
    };
    let order = |store: &Store| -> Vec<String> {
        store
            .read(|tx| {
                let mut s = tx.prepare("SELECT id FROM priorities ORDER BY position")?;
                Ok(s.query_map([], |r| r.get(0))?
                    .collect::<rusqlite::Result<Vec<String>>>()?)
            })
            .unwrap()
    };
    let mut a = batch(T1, vec![issue("1", "APP-1")]);
    a.priority_order = list(&["10", "2", "7"]);
    let first = commit(&store, &a);
    assert_eq!(order(&store), ["10", "2", "7"]);
    // No order (refused read): the saved one stays.
    commit(&store, &batch(T2, vec![issue("1", "APP-1")]));
    assert_eq!(order(&store), ["10", "2", "7"]);
    // A new order replaces it, and a changed order is a change that a screen shows.
    let mut b = batch("2027-01-15T10:02:00Z", vec![issue("1", "APP-1")]);
    b.priority_order = list(&["7", "10"]);
    commit(&store, &b);
    assert_eq!(order(&store), ["7", "10"]);
    assert!(read::state(&store).unwrap().revision > first.revision);
    // A delta that carries an order is a bug: refused, nothing changes.
    let before = dump(&store);
    let mut bad = delta("2027-01-15T10:03:00Z", vec![issue("1", "APP-1")]);
    bad.priority_order = list(&["1"]);
    let error = jira::store::save::save(&store, &bad, &mut |_| Ok(())).unwrap_err();
    assert!(matches!(error, StoreError::BadData { .. }), "{error}");
    assert_eq!(dump(&store), before);
}

#[test]
fn migration_3_keeps_every_row_and_asks_for_a_full_sync() {
    let dir = tempfile::tempdir().unwrap();
    let old = Store::open_with(
        dir.path(),
        "v2.sqlite",
        &schema::MIGRATIONS[..2],
        &mut |_| {},
    )
    .unwrap();
    old.write(|tx| {
        tx.execute(
            "UPDATE sync_state SET revision = 5, account_id = 'acc-1', last_started_at = ?1,
                 last_finished_at = ?1, issue_count = 2, context_count = 0, project_count = 1,
                 last_full_finished_at = ?1, full_projects = '[\"APP\"]'",
            [T1],
        )?;
        for id in ["1", "2"] {
            tx.execute(
                "INSERT INTO issues (id, key, fetched_at) VALUES (?1, ?2, ?3)",
                rusqlite::params![id, format!("APP-{id}"), T1],
            )?;
        }
        Ok(())
    })
    .unwrap();
    let before = read::state(&old).unwrap();
    assert_eq!(before.full_projects, Some(vec!["APP".to_owned()]));
    let settings = Settings {
        projects: vec!["APP".to_owned()],
        ..Settings::default()
    };
    assert!(
        !needs_full(&before, &settings),
        "version 2 trusted this file"
    );
    drop(old);

    let migrated = Store::open(dir.path(), "v2.sqlite").unwrap();
    let state = read::state(&migrated).unwrap();
    assert_eq!(
        (state.revision, state.issue_count),
        (5, Some(2)),
        "the data is kept"
    );
    assert_eq!(state.full_projects, None);
    assert!(needs_full(&state, &settings), "the next sync is a FULL one");
    assert_eq!(
        count(&migrated, "SELECT count(*) FROM issues"),
        2,
        "no row is removed"
    );
    // The new values are unknown, not empty.
    assert_eq!(cols(&migrated, "1"), (None, None, None));
    assert_eq!(count(&migrated, "SELECT count(*) FROM priorities"), 0);
    // Opening again changes nothing.
    drop(migrated);
    assert!(Store::open(dir.path(), "v2.sqlite").is_ok());
}
