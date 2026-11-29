//! The save of a removal and of a delta (stories 3.1 and 3.3), and migration 2. They run on a real
//! store in a temporary folder, with batches built by hand. None of these tests has been run.

mod common;

use jira::issue::Issue;
use jira::store::save::{STEPS, save};
use jira::store::{Store, StoreError, read, schema};
use jira::sync::kind::{Kind, Settings, needs_full};
use serde_json::{Value, json};

use common::batch::*;

const T1: &str = "2027-01-15T10:00:00Z";
const T2: &str = "2027-01-15T11:00:00Z";

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), "test.sqlite").unwrap();
    (dir, store)
}

fn one(value: &Value) -> Issue {
    parse(value, Some(START))
}

fn child_of(id: &str, key: &str, parent: &str, parent_key: &str) -> Issue {
    let mut v = json_issue(id, key);
    v["fields"]["parent"] = reference(parent, parent_key);
    one(&v)
}

fn count(store: &Store, sql: &str) -> i64 {
    store
        .read(|tx| Ok(tx.query_row(sql, [], |r| r.get(0))?))
        .unwrap()
}

// ---- migration 2 -------------------------------------------------------------------------------

#[test]
fn migration_2_keeps_a_version_1_file_and_asks_for_a_full_sync() {
    let dir = tempfile::tempdir().unwrap();
    let old = Store::open_with(
        dir.path(),
        "v1.sqlite",
        &schema::MIGRATIONS[..1],
        &mut |_| {},
    )
    .unwrap();
    old.write(|tx| {
        tx.execute(
            "UPDATE sync_state SET revision = 3, account_id = 'acc-1', last_started_at = ?1,
                 last_finished_at = ?1, issue_count = 1, context_count = 0, project_count = 1",
            [T1],
        )?;
        tx.execute(
            "INSERT INTO issues (id, key, fetched_at) VALUES ('1', 'APP-1', ?1)",
            [T1],
        )?;
        Ok(())
    })
    .unwrap();
    let version: i64 = old
        .read(|tx| Ok(tx.pragma_query_value(None, "user_version", |r| r.get(0))?))
        .unwrap();
    assert_eq!(version, 1);
    drop(old);

    let migrated = Store::open(dir.path(), "v1.sqlite").unwrap();
    let version: i64 = migrated
        .read(|tx| Ok(tx.pragma_query_value(None, "user_version", |r| r.get(0))?))
        .unwrap();
    assert_eq!(version, schema::LATEST);
    assert_eq!(schema::LATEST, 2);
    let state = read::state(&migrated).unwrap();
    assert_eq!(
        (state.revision, state.issue_count),
        (3, Some(1)),
        "the data is kept"
    );
    assert_eq!(
        (
            state.last_full_finished_at.clone(),
            state.full_projects.clone()
        ),
        (None, None)
    );
    assert_eq!(count(&migrated, "SELECT count(*) FROM issues"), 1);
    // An old file has no list of the projects of its last full sync, so it needs a full sync, however
    // recent its last sync is.
    let settings = Settings {
        projects: vec!["APP".to_owned()],
        ..Settings::default()
    };
    assert!(needs_full(&state, &settings));
    // Opening again changes nothing.
    drop(migrated);
    assert!(Store::open(dir.path(), "v1.sqlite").is_ok());
}

#[test]
fn a_migration_2_that_fails_leaves_the_file_at_version_1_and_readable() {
    let dir = tempfile::tempdir().unwrap();
    drop(
        Store::open_with(
            dir.path(),
            "v1.sqlite",
            &schema::MIGRATIONS[..1],
            &mut |_| {},
        )
        .unwrap(),
    );
    let broken = [
        schema::MIGRATIONS[0],
        "ALTER TABLE sync_state ADD COLUMN extra TEXT; NOT SQL;",
    ];
    let error = Store::open_with(dir.path(), "v1.sqlite", &broken, &mut |_| {}).unwrap_err();
    assert!(matches!(error, StoreError::Sqlite { .. }), "{error:?}");
    let again = Store::open_with(
        dir.path(),
        "v1.sqlite",
        &schema::MIGRATIONS[..1],
        &mut |_| {},
    )
    .unwrap();
    let columns: i64 = again
        .read(|tx| {
            Ok(tx.query_row(
                "SELECT count(*) FROM pragma_table_info('sync_state') WHERE name = 'extra'",
                [],
                |r| r.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(
        columns, 0,
        "the failed migration rolled back, the first column too"
    );
}

#[test]
fn a_full_save_writes_the_project_list_as_written_and_the_time_of_the_full_sync() {
    let (_d, store) = store();
    let mut b = batch(T1, vec![issue("1", "APP-1")]);
    b.config_projects = vec!["web".to_owned(), "APP".to_owned()];
    b.finished_at = "2027-01-15T10:05:00Z".to_owned();
    let saved = commit(&store, &b);
    let state = read::state(&store).unwrap();
    // Sorted, so the order in the settings does not matter. Case is kept as written.
    assert_eq!(
        state.full_projects,
        Some(vec!["APP".to_owned(), "web".to_owned()])
    );
    assert_eq!(
        state.last_full_finished_at.as_deref(),
        Some("2027-01-15T10:05:00Z")
    );
    assert_eq!(saved.state, state);
    // A delta keeps both.
    let mut d = batch(T2, vec![issue("1", "APP-1")]);
    d.kind = Kind::Delta;
    d.projects.clear();
    d.config_projects.clear();
    d.finished_at = "2027-01-15T11:05:00Z".to_owned();
    let saved = commit(&store, &d);
    let after = read::state(&store).unwrap();
    assert_eq!(after.full_projects, state.full_projects);
    assert_eq!(after.last_full_finished_at, state.last_full_finished_at);
    assert_eq!(after.project_count, state.project_count);
    assert_eq!(
        after.last_started_at.as_deref(),
        Some(T2),
        "the sync time moves"
    );
    assert_eq!(saved.state, after);
}

// ---- removal -----------------------------------------------------------------------------------

#[test]
fn an_issue_that_goes_stays_as_a_context_issue_only_while_a_saved_issue_needs_it() {
    let (_d, store) = store();
    let mut first = batch(
        T1,
        vec![
            child_of("1", "APP-1", "50", "APP-50"),
            issue("50", "APP-50"),
            issue("2", "APP-2"),
        ],
    );
    first.projects[0].id = "1".to_owned();
    commit(&store, &first);
    assert_eq!(ids(&store), ["1", "2", "50"]);
    // 50 and 2 go. 50 is the parent of 1, so it stays, as a context issue with its fresh data.
    let mut second = batch(T2, vec![child_of("1", "APP-1", "50", "APP-50")]);
    let mut fresh = json_issue("50", "APP-50");
    fresh["fields"]["summary"] = json!("Fresh");
    second.context = vec![one(&fresh)];
    second.gone = vec!["50".to_owned(), "2".to_owned()];
    let saved = commit(&store, &second);
    assert_eq!(ids(&store), ["1", "50*"]);
    assert_eq!(row(&store, "50").unwrap().summary.as_deref(), Some("Fresh"));
    assert_eq!(saved.removed, Some(2), "both are no longer normal issues");
    let state = read::state(&store).unwrap();
    assert_eq!((state.issue_count, state.context_count), (Some(1), Some(1)));
    // Nothing needs 50 now: the next sync that says it goes takes the row.
    let mut third = batch(T2, vec![issue("1", "APP-1")]);
    third.gone = Vec::new();
    commit(&store, &third);
    assert_eq!(
        ids(&store),
        ["1"],
        "the cleanup takes a context issue that nothing needs"
    );
}

#[test]
fn an_issue_that_is_not_available_cannot_stay_and_its_child_follows_the_parent_unavailable_rule() {
    let (_d, store) = store();
    commit(
        &store,
        &batch(
            T1,
            vec![
                child_of("1", "APP-1", "50", "APP-50"),
                issue("50", "APP-50"),
            ],
        ),
    );
    let mut second = batch(T2, vec![child_of("1", "APP-1", "50", "APP-50")]);
    second.gone = vec!["50".to_owned()];
    second.unavailable = vec!["50".to_owned()];
    commit(&store, &second);
    assert_eq!(ids(&store), ["1"]);
    let child = row(&store, "1").unwrap();
    assert_eq!(
        (child.parent_id.as_deref(), child.parent_unavailable),
        (Some("50"), true)
    );
}

#[test]
fn a_removed_issue_that_nothing_needs_leaves_no_note_behind() {
    let (_d, store) = store();
    commit(
        &store,
        &batch(T1, vec![issue("1", "APP-1"), issue("2", "APP-2")]),
    );
    let mut second = batch(T2, vec![issue("1", "APP-1")]);
    second.gone = vec!["2".to_owned()];
    second.unavailable = vec!["2".to_owned()];
    commit(&store, &second);
    assert_eq!(ids(&store), ["1"]);
    assert_eq!(count(&store, "SELECT count(*) FROM parent_unavailable"), 0);
}

#[test]
fn a_link_stays_while_its_other_end_is_saved_and_keeps_the_removed_issues_last_data() {
    let (_d, store) = store();
    let with_link = |key_of_two: &str| {
        let mut one = json_issue("1", "APP-1");
        one["fields"]["issuelinks"] = json!([out_link("L1", "2", key_of_two)]);
        self::one(&one)
    };
    commit(
        &store,
        &batch(T1, vec![with_link("APP-2"), issue("2", "APP-2")]),
    );
    assert_eq!(links(&store), ["L1:1>2"]);
    // 2 goes. The list of 1 is not readable (no `issuelinks`), so it says nothing about links.
    let mut unreadable = json_issue("1", "APP-1");
    unreadable["fields"]
        .as_object_mut()
        .unwrap()
        .remove("issuelinks");
    let mut second = batch(T2, vec![one(&unreadable)]);
    second.gone = vec!["2".to_owned()];
    second.unavailable = vec!["2".to_owned()];
    commit(&store, &second);
    assert_eq!(
        links(&store),
        ["L1:1>2"],
        "the other end, 1, is still saved"
    );
    let snapshot = read::snapshot(&store).unwrap();
    let end = &snapshot.links[0].target;
    assert!(!end.saved);
    // The row of 2 held "Summary of APP-2" and was as new as the note, so the row's data is kept.
    assert_eq!(
        (end.key.as_deref(), end.summary.as_deref()),
        (Some("APP-2"), Some("Summary of APP-2"))
    );
}

#[test]
fn a_newer_copy_of_the_removed_issue_in_link_targets_is_not_replaced() {
    let (_d, store) = store();
    let mut one_json = json_issue("1", "APP-1");
    one_json["fields"]["issuelinks"] = json!([out_link("L1", "2", "APP-2")]);
    commit(
        &store,
        &batch(T1, vec![one(&one_json), issue("2", "APP-2")]),
    );
    // The next sync (T2) sees the link again with newer data about 2, and 2 goes in the same sync.
    let mut newer = json_issue("1", "APP-1");
    let mut other = reference("2", "APP-2");
    other["fields"]["summary"] = json!("Newer note");
    newer["fields"]["issuelinks"] = json!([{"id": "L1", "type": kind(), "outwardIssue": other}]);
    let mut second = batch(T2, vec![one(&newer)]);
    second.gone = vec!["2".to_owned()];
    second.unavailable = vec!["2".to_owned()];
    commit(&store, &second);
    let snapshot = read::snapshot(&store).unwrap();
    assert_eq!(
        snapshot.links[0].target.summary.as_deref(),
        Some("Newer note")
    );
}

#[test]
fn a_link_goes_only_when_neither_end_is_a_saved_issue() {
    let (_d, store) = store();
    let mut one_json = json_issue("1", "APP-1");
    one_json["fields"]["issuelinks"] = json!([out_link("L1", "2", "APP-2")]);
    commit(
        &store,
        &batch(
            T1,
            vec![one(&one_json), issue("2", "APP-2"), issue("3", "APP-3")],
        ),
    );
    let mut second = batch(T2, vec![issue("3", "APP-3")]);
    second.gone = vec!["1".to_owned(), "2".to_owned()];
    second.unavailable = vec!["1".to_owned(), "2".to_owned()];
    commit(&store, &second);
    assert!(links(&store).is_empty());
    assert_eq!(
        count(&store, "SELECT count(*) FROM link_targets"),
        0,
        "no note without a link"
    );
}

#[test]
fn a_batch_cannot_remove_an_issue_it_returns_or_name_one_twice_or_remove_in_a_delta() {
    let (_d, store) = store();
    commit(
        &store,
        &batch(T1, vec![issue("1", "APP-1"), issue("2", "APP-2")]),
    );
    let before = dump(&store);
    let mut returned = batch(T2, vec![issue("1", "APP-1")]);
    returned.gone = vec!["1".to_owned()];
    let mut twice = batch(T2, vec![issue("1", "APP-1")]);
    twice.gone = vec!["2".to_owned(), "2".to_owned()];
    let mut delta = batch(T2, vec![issue("1", "APP-1")]);
    delta.kind = Kind::Delta;
    delta.gone = vec!["2".to_owned()];
    for bad in [returned, twice, delta] {
        let error = save(&store, &bad, &mut |_| Ok(())).unwrap_err();
        assert!(matches!(error, StoreError::BadData { .. }), "{error:?}");
        assert_eq!(dump(&store), before);
    }
}

#[test]
fn a_failure_at_any_step_of_a_removal_changes_nothing() {
    let (_d, store) = store();
    commit(
        &store,
        &batch(
            T1,
            vec![
                child_of("1", "APP-1", "50", "APP-50"),
                issue("50", "APP-50"),
                issue("2", "APP-2"),
            ],
        ),
    );
    let before = dump(&store);
    let mut second = batch(T2, vec![child_of("1", "APP-1", "50", "APP-50")]);
    second.context = vec![issue("50", "APP-50")];
    second.gone = vec!["50".to_owned(), "2".to_owned()];
    second.unavailable = vec!["2".to_owned()];
    for step in STEPS {
        let error = save(&store, &second, &mut |at| {
            if at == step {
                Err(StoreError::Injected(format!("{step:?}")))
            } else {
                Ok(())
            }
        })
        .unwrap_err();
        assert!(matches!(error, StoreError::Injected(_)), "{step:?}");
        assert_eq!(dump(&store), before, "{step:?}");
    }
    commit(&store, &second);
    assert_eq!(ids(&store), ["1", "50*"]);
}

#[test]
fn a_removal_of_thousands_of_issues_with_links_is_correct() {
    let (_d, store) = store();
    let issues: Vec<Issue> = (1..=3000)
        .map(|n| {
            let mut v = json_issue(&n.to_string(), &format!("APP-{n}"));
            if n % 2 == 0 {
                v["fields"]["issuelinks"] = json!([out_link(&format!("L{n}"), "1", "APP-1")]);
            }
            one(&v)
        })
        .collect();
    commit(&store, &batch(T1, issues));
    // The list of links of 1 is not readable, so it says nothing about the links.
    let mut second = batch(
        T2,
        vec![one(&without(json_issue("1", "APP-1"), "issuelinks"))],
    );
    let gone: Vec<String> = (2..=3000).map(|n| n.to_string()).collect();
    second.gone = gone.clone();
    second.unavailable = gone;
    let saved = commit(&store, &second);
    assert_eq!(ids(&store), ["1"]);
    assert_eq!(saved.removed, Some(2999));
    // Each link had 1 at one end, and 1 is still saved: all 1500 stay.
    assert_eq!(links(&store).len(), 1500);
}

// ---- delta -------------------------------------------------------------------------------------

#[test]
fn a_delta_never_deletes_a_context_issue_or_a_row_for_an_unavailable_parent() {
    let (_d, store) = store();
    let mut first = batch(T1, vec![child_of("1", "APP-1", "50", "APP-50")]);
    first.context = vec![issue("50", "APP-50")];
    commit(&store, &first);
    // In a delta the child loses its parent, so 50 is not needed. It stays. A parent that Jira
    // names as not available does not delete a saved context row either.
    let mut delta = batch(T2, vec![issue("1", "APP-1")]);
    delta.kind = Kind::Delta;
    delta.projects.clear();
    delta.unavailable = vec!["50".to_owned()];
    commit(&store, &delta);
    assert_eq!(ids(&store), ["1", "50*"]);
}

#[test]
fn a_delta_with_the_same_data_keeps_the_revision_and_any_change_moves_it() {
    let (_d, store) = store();
    let mut one_json = json_issue("1", "APP-1");
    one_json["fields"]["issuelinks"] = json!([out_link("L1", "2", "APP-2")]);
    commit(
        &store,
        &batch(T1, vec![one(&one_json), issue("2", "APP-2")]),
    );
    let delta = |at: &str, issues: Vec<Issue>| {
        let mut b = batch(at, issues);
        b.kind = Kind::Delta;
        b.projects.clear();
        b
    };
    let same = commit(&store, &delta(T2, vec![one(&one_json)]));
    assert!(!same.changed);
    assert_eq!(same.revision, 1);
    assert_eq!(
        read::state(&store).unwrap().last_started_at.as_deref(),
        Some(T2)
    );
    // The link note about 2 and every field that a screen shows count. A new summary does:
    let mut edited = one_json.clone();
    edited["fields"]["summary"] = json!("Edited");
    let changed = commit(&store, &delta("2027-01-15T12:00:00Z", vec![one(&edited)]));
    assert!(changed.changed);
    assert_eq!(changed.revision, 2);
    // So does a cleared date, a new parent and a removed link.
    let mut no_link = edited.clone();
    no_link["fields"]["issuelinks"] = json!([]);
    let removed = commit(&store, &delta("2027-01-15T13:00:00Z", vec![one(&no_link)]));
    assert!(removed.changed, "a link went");
    let mut dated = no_link.clone();
    dated["fields"][START] = json!("2027-03-01");
    assert!(commit(&store, &delta("2027-01-15T14:00:00Z", vec![one(&dated)])).changed);
    let mut cleared = dated.clone();
    cleared["fields"][START] = Value::Null;
    assert!(commit(&store, &delta("2027-01-15T15:00:00Z", vec![one(&cleared)])).changed);
    let mut parented = cleared.clone();
    parented["fields"]["parent"] = reference("2", "APP-2");
    assert!(commit(&store, &delta("2027-01-15T16:00:00Z", vec![one(&parented)])).changed);
    // A full sync always moves the revision.
    let full = commit(&store, &batch("2027-01-15T17:00:00Z", vec![one(&parented)]));
    assert!(full.changed);
    assert_eq!(full.revision, 7);
}

#[test]
fn a_link_to_a_context_issue_that_nothing_needs_keeps_its_last_key_and_title() {
    let (_d, store) = store();
    let mut holder = json_issue("1", "APP-1");
    holder["fields"]["issuelinks"] = json!([out_link("L1", "50", "OLD-50")]);
    let mut first = batch(
        T1,
        vec![one(&holder), child_of("2", "APP-2", "50", "APP-50")],
    );
    first.context = vec![issue("50", "APP-50")];
    commit(&store, &first);
    // 2 loses its parent, so nothing needs 50. It was never a normal issue.
    // 1 says nothing about its links, so only the saved row of 50 has its current key.
    let silent = one(&without(json_issue("1", "APP-1"), "issuelinks"));
    let second = batch(T2, vec![silent, issue("2", "APP-2")]);
    commit(&store, &second);
    assert_eq!(ids(&store), ["1", "2"]);
    assert_eq!(links(&store).len(), 1);
    assert_eq!(
        count(
            &store,
            "SELECT count(*) FROM link_targets WHERE id = '50' AND key = 'APP-50'"
        ),
        1
    );
}
