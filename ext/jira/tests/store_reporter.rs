//! Story 7.5: the store keeps each issue's reporter. A reply that does not give it never clears a
//! saved one, and what no reply gave is not known, which is not the same as "no reporter".

mod common;

use jira::issue::unknown::REPORTER;
use jira::issue::{request_fields, unknown};
use jira::store::Store;
use jira::store::schema;
use serde_json::{Value, json};

use common::blocker_data::*;

type Saved = (bool, Option<String>, Option<String>);

/// Whether the reporter is not known, and the saved ID and name.
fn reporter(store: &Store, table: &str, id: &str) -> Saved {
    store
        .read(|tx| {
            Ok(tx.query_row(
                &format!(
                    "SELECT unknown_fields, reporter_account_id, reporter_name
                     FROM {table} WHERE id = ?1"
                ),
                [id],
                |row| {
                    Ok((
                        row.get::<_, u8>(0)? & REPORTER != 0,
                        row.get(1)?,
                        row.get(2)?,
                    ))
                },
            )?)
        })
        .unwrap()
}

fn with(id: &str, value: Value) -> B {
    mk(id, &format!("APP-{id}"), 1).f("reporter", value)
}

fn without(id: &str) -> B {
    let mut issue = mk(id, &format!("APP-{id}"), 1);
    issue.0["fields"]
        .as_object_mut()
        .unwrap()
        .remove("reporter");
    issue
}

fn person() -> Value {
    json!({"accountId": "acc-7", "displayName": "Reporting Person"})
}

fn kept() -> Saved {
    (
        false,
        Some("acc-7".to_owned()),
        Some("Reporting Person".to_owned()),
    )
}

#[test]
fn every_search_asks_for_the_reporter() {
    assert!(request_fields(None).iter().any(|field| field == "reporter"));
}

#[test]
fn a_reporter_is_saved_none_is_known_and_a_missing_field_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), "jira-_test-r.sqlite").unwrap();
    save_all(
        &store,
        &[with("1", person()), with("2", Value::Null), without("3")],
    );
    assert_eq!(reporter(&store, "issues", "1"), kept());
    assert_eq!(reporter(&store, "issues", "2"), (false, None, None));
    assert_eq!(reporter(&store, "issues", "3"), (true, None, None));
}

#[test]
fn a_reply_without_the_reporter_keeps_the_saved_one_and_a_null_one_clears_it() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), "jira-_test-r.sqlite").unwrap();
    save_all(&store, &[with("1", person()), without("2")]);
    delta(&store, T2, &[without("1"), without("2")]);
    assert_eq!(reporter(&store, "issues", "1"), kept());
    assert_eq!(reporter(&store, "issues", "2"), (true, None, None));
    delta(&store, T2, &[with("1", Value::Null), with("2", person())]);
    assert_eq!(reporter(&store, "issues", "1"), (false, None, None));
    assert_eq!(reporter(&store, "issues", "2"), kept());
}

#[test]
fn migration_7_knows_no_reporter_and_asks_for_a_full_sync() {
    let dir = tempfile::tempdir().unwrap();
    let name = "v6.sqlite";
    let old = Store::open_with(dir.path(), name, &schema::MIGRATIONS[..6], &mut |_| {}).unwrap();
    old.write(|tx| {
        tx.execute("UPDATE sync_state SET full_projects = '[\"APP\"]'", [])?;
        for table in ["issues", "board_issues"] {
            tx.execute(
                &format!(
                    "INSERT INTO {table} (id, key, fetched_at, unknown_fields)
                     VALUES ('1', 'APP-1', ?1, ?2)"
                ),
                rusqlite::params![T1, unknown::DUE],
            )?;
        }
        Ok(())
    })
    .unwrap();
    drop(old);
    let store = Store::open_with(dir.path(), name, &schema::MIGRATIONS[..7], &mut |_| {}).unwrap();
    for table in ["issues", "board_issues"] {
        assert_eq!(reporter(&store, table, "1"), (true, None, None), "{table}");
        let bits: u8 = store
            .read(|tx| {
                Ok(
                    tx.query_row(&format!("SELECT unknown_fields FROM {table}"), [], |row| {
                        row.get(0)
                    })?,
                )
            })
            .unwrap();
        assert_eq!(bits, unknown::DUE | REPORTER, "the other bits stay");
    }
    let scope: Option<String> = store
        .read(|tx| Ok(tx.query_row("SELECT full_projects FROM sync_state", [], |row| row.get(0))?))
        .unwrap();
    assert_eq!(scope, None);
}
