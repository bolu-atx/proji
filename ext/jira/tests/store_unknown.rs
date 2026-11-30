//! Story 7.4: the store keeps which of the assignee, labels and due date are not known. Not known is
//! never "none".

mod common;

use jira::issue::unknown::{ASSIGNEE, DUE, LABELS, REPORTER};
use jira::store::Store;
use jira::store::schema;
use jira::views::Layout;
use serde_json::{Value, json};

use common::blocker_data::*;

/// The fields that migration 6 knows about.
const V6: u8 = ASSIGNEE | LABELS | DUE;
/// Every field that can be not known.
const ALL: u8 = V6 | REPORTER;

fn flags(store: &Store, id: &str) -> (u8, Option<String>) {
    store
        .read(|tx| {
            Ok(tx.query_row(
                "SELECT unknown_fields, due_date FROM issues WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?)
        })
        .unwrap()
}

/// An issue whose reply has no assignee, labels or due date at all.
fn bare(id: &str) -> B {
    let mut issue = mk(id, &format!("APP-{id}"), 1);
    let fields = issue.0["fields"].as_object_mut().unwrap();
    for name in ["assignee", "labels", "duedate", "reporter"] {
        fields.remove(name);
    }
    issue
}

fn with(id: &str, assignee: Value, labels: Value, due: Value) -> B {
    mk(id, &format!("APP-{id}"), 1)
        .f("assignee", assignee)
        .f("labels", labels)
        .f("duedate", due)
        .f("reporter", Value::Null)
}

#[test]
fn a_field_that_the_reply_did_not_give_is_not_known_and_a_null_one_is_none() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), "jira-_test-u.sqlite").unwrap();
    save_all(
        &store,
        &[bare("1"), with("2", Value::Null, json!([]), Value::Null)],
    );
    assert_eq!(flags(&store, "1"), (ALL, None));
    assert_eq!(flags(&store, "2"), (0, None));
}

#[test]
fn a_reply_without_the_due_date_keeps_the_saved_one_and_what_is_known_about_it() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), "jira-_test-u.sqlite").unwrap();
    save_all(
        &store,
        &[
            with("1", Value::Null, json!(["a"]), json!("2027-02-01")),
            bare("2"),
        ],
    );
    delta(&store, T2, &[bare("1"), bare("2")]);
    // The assignee and the labels of this reply replace the saved ones, so they are not known now.
    // The due date is kept: it was known for issue 1 and never known for issue 2.
    assert_eq!(
        flags(&store, "1"),
        (ASSIGNEE | LABELS, Some("2027-02-01".to_owned()))
    );
    assert_eq!(flags(&store, "2"), (ALL, None));
    delta(
        &store,
        T2,
        &[with("2", Value::Null, json!([]), Value::Null)],
    );
    assert_eq!(flags(&store, "2"), (0, None));
}

#[test]
fn after_migration_6_an_empty_saved_field_is_not_known_until_a_reply_says_none() {
    let dir = tempfile::tempdir().unwrap();
    let name = "v5.sqlite";
    let old = Store::open_with(dir.path(), name, &schema::MIGRATIONS[..5], &mut |_| {}).unwrap();
    old.write(|tx| {
        for table in ["issues", "board_issues"] {
            tx.execute(
                &format!(
                    "INSERT INTO {table} (id, key, fetched_at, labels, assignee_account_id,
                         assignee_name, due_date)
                     VALUES ('1', 'APP-1', ?1, '[]', NULL, NULL, NULL),
                            ('2', 'APP-2', ?1, '[\"a\"]', 'acc-2', 'Other Person', '2027-02-01')"
                ),
                [T1],
            )?;
        }
        Ok(())
    })
    .unwrap();
    drop(old);
    let store = Store::open_with(dir.path(), name, &schema::MIGRATIONS[..6], &mut |_| {}).unwrap();
    for table in ["issues", "board_issues"] {
        let bits: Vec<u8> = store
            .read(|tx| {
                let mut read =
                    tx.prepare(&format!("SELECT unknown_fields FROM {table} ORDER BY id"))?;
                let rows = read.query_map([], |row| row.get(0))?;
                Ok(rows.collect::<rusqlite::Result<Vec<u8>>>()?)
            })
            .unwrap();
        assert_eq!(bits, [V6, 0], "{table}");
    }
}

#[test]
fn migration_6_keeps_every_row_and_asks_for_a_full_sync() {
    let dir = tempfile::tempdir().unwrap();
    let name = "v5.sqlite";
    let old = Store::open_with(dir.path(), name, &schema::MIGRATIONS[..5], &mut |_| {}).unwrap();
    old.write(|tx| {
        tx.execute("UPDATE sync_state SET full_projects = '[\"APP\"]'", [])?;
        tx.execute(
            "INSERT INTO issues (id, key, fetched_at) VALUES ('1', 'APP-1', ?1)",
            [T1],
        )?;
        Ok(())
    })
    .unwrap();
    drop(old);
    let store = Store::open_with(dir.path(), name, &schema::MIGRATIONS[..6], &mut |_| {}).unwrap();
    assert_eq!(flags(&store, "1"), (V6, None));
    let scope: Option<String> = store
        .read(|tx| Ok(tx.query_row("SELECT full_projects FROM sync_state", [], |row| row.get(0))?))
        .unwrap();
    assert_eq!(scope, None, "the next sync is a full one");
}

/// A label of an open change on a list that is not known (`overlay.rs` adds it) is not the whole list.
#[test]
fn labels_on_a_list_that_is_not_known_are_never_shown_as_all_of_them() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), "jira-_test-u.sqlite").unwrap();
    save_all(&store, &[bare("1")]);
    store
        .write(|tx| {
            tx.execute("UPDATE issues SET labels = '[\"x\"]'", [])?;
            Ok(())
        })
        .unwrap();
    let shown = read(&store, &query(Layout::Tree));
    let one = row(&shown, "1");
    assert_eq!(one.labels, ["x"]);
    assert_eq!(one.labels_text, "x, others unknown");
    assert_eq!(one.labels_note, "Other labels unknown");
    assert!(
        one.name.contains("Labels: x. Other labels not known."),
        "{}",
        one.name
    );
}

#[test]
fn the_assignee_column_says_unassigned_or_a_name_and_never_empty_for_not_known() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), "jira-_test-u.sqlite").unwrap();
    let named = json!({"accountId": "acc-2", "displayName": "Other Person"});
    save_all(
        &store,
        &[
            with("1", Value::Null, json!([]), Value::Null),
            with("2", named, json!([]), Value::Null),
            bare("3"),
        ],
    );
    let shown = read(&store, &query(Layout::Tree));
    assert_eq!(row(&shown, "1").assignee_text, "Unassigned");
    assert_eq!(row(&shown, "2").assignee_text, "Other Person");
    assert_eq!(row(&shown, "2").assignee_spoken, "Assignee: Other Person.");
    assert_eq!(row(&shown, "3").assignee_text, "Assignee unknown");
    assert_eq!(row(&shown, "3").due_column, "Due unknown");
    assert_eq!(row(&shown, "3").due_text, "Unknown");
    assert_eq!(row(&shown, "3").labels_text, "Unknown");
    assert_eq!(row(&shown, "3").labels_note, "Labels unknown");
    assert!(row(&shown, "3").name.contains("Labels not known."));
}
