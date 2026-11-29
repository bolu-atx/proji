//! The save: one transaction, and the rules for dates, parents, links, context issues, moves
//! and accounts. They run on a real store in a temporary folder, with batches built by hand.
//! None of these tests has been run.

mod common;

use jira::day::Day;
use jira::issue::Issue;
use jira::store::save::{Batch, STEPS, Step, save};
use jira::store::{Store, StoreError, read};
use serde_json::{Value, json};

use common::batch::*;

const T1: &str = "2027-01-15T10:00:00Z";
const T2: &str = "2027-01-15T11:00:00Z";
const T3: &str = "2027-01-15T12:00:00Z";

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), "test.sqlite").unwrap();
    (dir, store)
}

fn day(text: &str) -> Value {
    Value::String(text.to_owned())
}

fn with_start(v: Value, start: Value) -> Value {
    with(v, START, start)
}

fn one(value: &Value) -> Issue {
    parse(value, Some(START))
}

// ---- all fields ------------------------------------------------------------------------------

#[test]
fn every_field_is_saved_with_the_ids_and_the_start_field() {
    let (_dir, store) = store();
    let mut value = json_issue("10", "APP-10");
    value["fields"]["labels"] = json!(["backend", "api"]);
    value["fields"]["assignee"] = json!({"accountId": "acc-9", "displayName": "Pat"});
    value["fields"]["duedate"] = day("2027-03-01");
    value["fields"][START] = day("2027-02-01");
    value["fields"]["parent"] = reference("5", "APP-5");
    value["fields"]["issuetype"] =
        json!({"id": "7", "name": "Renamed epic", "hierarchyLevel": 1, "subtask": false});
    let mut b = batch(T1, vec![one(&value)]);
    b.context = vec![issue("5", "APP-5")];
    commit(&store, &b);
    let r = row(&store, "10").unwrap();
    assert_eq!(
        (
            r.key.as_str(),
            r.project_id.as_deref(),
            r.project_key.as_deref()
        ),
        ("APP-10", Some("1"), Some("APP"))
    );
    assert_eq!(r.summary.as_deref(), Some("Summary of APP-10"));
    assert_eq!(
        (r.status_name.as_deref(), r.status_category.as_deref()),
        (Some("In Progress"), Some("indeterminate"))
    );
    assert_eq!(
        (
            r.type_id.as_deref(),
            r.type_name.as_deref(),
            r.type_level,
            r.type_subtask
        ),
        (Some("7"), Some("Renamed epic"), Some(1), Some(false))
    );
    assert_eq!(r.parent_id.as_deref(), Some("5"));
    assert_eq!(r.labels, ["backend", "api"]);
    assert_eq!(
        (r.assignee_account_id.as_deref(), r.assignee_name.as_deref()),
        (Some("acc-9"), Some("Pat"))
    );
    assert_eq!(r.created.as_deref(), Some("2027-01-01T10:00:00Z"));
    assert_eq!(r.updated.as_deref(), Some("2027-01-02T10:00:00Z"));
    assert_eq!(r.due_date.as_deref(), Some("2027-03-01"));
    assert_eq!(
        (r.start_date.as_deref(), r.start_field.as_deref()),
        (Some("2027-02-01"), Some(START))
    );
    assert!(!r.is_context);
}

#[test]
fn the_sync_time_is_the_start_time_and_the_revision_grows_by_one() {
    let (_dir, store) = store();
    let first = commit(&store, &batch(T1, vec![issue("1", "APP-1")]));
    let second = commit(&store, &batch(T2, vec![issue("1", "APP-1")]));
    assert_eq!((first.revision, second.revision), (1, 2));
    let state = read::state(&store).unwrap();
    assert_eq!(state.last_started_at.as_deref(), Some(T2));
    assert_eq!(
        state.last_finished_at.as_deref(),
        Some("2027-01-15T10:05:00Z")
    );
    assert_eq!(state.account_id.as_deref(), Some("acc-1"));
    assert_eq!(state.revision, 2);
}

#[test]
fn a_duplicate_id_in_one_batch_is_refused_before_anything_is_written() {
    let (_dir, store) = store();
    commit(&store, &batch(T1, vec![issue("1", "APP-1")]));
    let before = dump(&store);
    let b = batch(T2, vec![issue("2", "APP-2"), issue("2", "APP-2b")]);
    let error = save(&store, &b, &mut |_| Ok(())).unwrap_err();
    assert!(matches!(error, StoreError::BadData { .. }), "{error}");
    assert_eq!(dump(&store), before);
}

// ---- rollback at every step ------------------------------------------------------------------

/// A batch that changes every table: issues, a context issue, links, a start date, a parent that
/// is not available and the account fields.
fn big_batch(started: &str) -> Batch {
    let mut a = json_issue("1", "APP-1");
    a["fields"]["parent"] = reference("50", "APP-50");
    a["fields"]["issuelinks"] = json!([out_link("L1", "2", "APP-2")]);
    a["fields"][START] = day("2027-02-02");
    let mut c = json_issue("2", "APP-2");
    c["fields"]["parent"] = reference("60", "OPS-60");
    let mut b = batch(started, vec![one(&a), one(&c)]);
    b.context = vec![issue("50", "APP-50")];
    b.unavailable = vec!["60".to_owned()];
    b
}

#[test]
fn the_hook_runs_after_every_step_in_order_in_a_good_save() {
    let (_dir, store) = store();
    let mut seen: Vec<Step> = Vec::new();
    save(&store, &big_batch(T1), &mut |step| {
        seen.push(step);
        Ok(())
    })
    .unwrap();
    assert_eq!(seen, STEPS);
}

#[test]
fn a_failure_at_each_step_changes_no_table_and_not_the_sync_time() {
    let (_dir, store) = store();
    // A first good sync gives something to protect.
    let mut first = batch(T1, vec![issue("1", "APP-1"), issue("3", "APP-3")]);
    first.context = vec![issue("70", "APP-70")];
    commit(&store, &first);
    let before = dump(&store);
    let state_before = read::state(&store).unwrap();
    for step in STEPS {
        let error = save(&store, &big_batch(T2), &mut |at| {
            if at == step {
                Err(StoreError::Injected(format!("{step:?}")))
            } else {
                Ok(())
            }
        })
        .unwrap_err();
        assert!(
            matches!(error, StoreError::Injected(_)),
            "{step:?}: {error}"
        );
        assert_eq!(
            dump(&store),
            before,
            "a failure after {step:?} must change nothing"
        );
        let state = read::state(&store).unwrap();
        assert_eq!(
            state, state_before,
            "{step:?}: the sync time and revision are unchanged"
        );
    }
    // The same batch saves fine afterwards, so the failures left no lock or half state behind.
    let saved = commit(&store, &big_batch(T2));
    assert_eq!(saved.revision, 2);
    assert_ne!(dump(&store), before);
}

#[test]
fn a_cancel_at_each_step_rolls_back_too() {
    let (_dir, store) = store();
    commit(&store, &batch(T1, vec![issue("1", "APP-1")]));
    let before = dump(&store);
    for step in STEPS {
        let error = save(&store, &big_batch(T2), &mut |at| {
            if at == step {
                Err(StoreError::Cancelled)
            } else {
                Ok(())
            }
        })
        .unwrap_err();
        assert_eq!(error, StoreError::Cancelled);
        assert_eq!(dump(&store), before, "{step:?}");
    }
}

// ---- accounts --------------------------------------------------------------------------------

#[test]
fn another_account_on_the_same_file_is_refused_and_nothing_changes() {
    let (_dir, store) = store();
    commit(&store, &batch(T1, vec![issue("1", "APP-1")]));
    let before = dump(&store);
    let mut other = batch(T2, vec![issue("2", "APP-2")]);
    other.account.account_id = "acc-OTHER".to_owned();
    let error = save(&store, &other, &mut |_| Ok(())).unwrap_err();
    assert_eq!(error, StoreError::AccountMismatch);
    assert_eq!(dump(&store), before);
    // The same account still saves.
    commit(&store, &batch(T3, vec![issue("2", "APP-2")]));
}

#[test]
fn an_account_without_an_id_is_refused() {
    let (_dir, store) = store();
    let mut b = batch(T1, vec![issue("1", "APP-1")]);
    b.account.account_id = String::new();
    assert!(matches!(
        save(&store, &b, &mut |_| Ok(())).unwrap_err(),
        StoreError::BadData { .. }
    ));
}

// ---- dates -----------------------------------------------------------------------------------

fn dates(store: &Store, id: &str) -> (Option<String>, Option<String>, Option<String>) {
    let r = row(store, id).unwrap();
    (r.due_date, r.start_date, r.start_field)
}

fn s(text: &str) -> Option<String> {
    Some(text.to_owned())
}

#[test]
fn absent_and_invalid_keep_the_saved_date_empty_clears_and_a_day_sets() {
    let (_dir, store) = store();
    let mut full = json_issue("1", "APP-1");
    full["fields"]["duedate"] = day("2027-03-01");
    full["fields"][START] = day("2027-02-01");
    commit(&store, &batch(T1, vec![one(&full)]));
    assert_eq!(
        dates(&store, "1"),
        (s("2027-03-01"), s("2027-02-01"), s(START))
    );

    // Absent: the field is not in the reply. The saved dates stay.
    let absent = without(without(json_issue("1", "APP-1"), "duedate"), START);
    commit(&store, &batch(T2, vec![one(&absent)]));
    assert_eq!(
        dates(&store, "1"),
        (s("2027-03-01"), s("2027-02-01"), s(START))
    );

    // Invalid: there is a time in it. It is never saved, and the saved dates stay.
    let invalid = with_start(
        with(
            json_issue("1", "APP-1"),
            "duedate",
            day("2027-04-01T10:00:00.000+0000"),
        ),
        json!(12345),
    );
    commit(&store, &batch(T2, vec![one(&invalid)]));
    assert_eq!(
        dates(&store, "1"),
        (s("2027-03-01"), s("2027-02-01"), s(START))
    );

    // A new day replaces the old one. No time zone is involved.
    let newer = with_start(
        with(json_issue("1", "APP-1"), "duedate", day("2027-03-02")),
        day("2027-02-28"),
    );
    commit(&store, &batch(T2, vec![one(&newer)]));
    assert_eq!(
        dates(&store, "1"),
        (s("2027-03-02"), s("2027-02-28"), s(START))
    );

    // Empty: null clears. The start field is still the known field.
    let empty = with_start(
        with(json_issue("1", "APP-1"), "duedate", Value::Null),
        Value::Null,
    );
    commit(&store, &batch(T3, vec![one(&empty)]));
    assert_eq!(dates(&store, "1"), (None, None, s(START)));
}

#[test]
fn a_new_issue_with_an_absent_date_has_no_date_and_no_start_field() {
    let (_dir, store) = store();
    commit(&store, &batch(T1, vec![issue("1", "APP-1")]));
    assert_eq!(dates(&store, "1"), (None, None, None));
}

#[test]
fn with_no_start_field_start_is_absent_and_old_start_dates_are_cleared() {
    let (_dir, store) = store();
    let mut full = json_issue("1", "APP-1");
    full["fields"][START] = day("2027-02-01");
    commit(&store, &batch(T1, vec![one(&full)]));
    let mut b = batch(T2, vec![parse(&json_issue("1", "APP-1"), None)]);
    b.start_field = None;
    commit(&store, &b);
    assert_eq!(dates(&store, "1"), (None, None, None));
    assert_eq!(read::state(&store).unwrap().start_field, None);
}

#[test]
fn a_changed_start_field_never_mixes_dates_of_two_fields() {
    let (_dir, store) = store();
    let old = "customfield_10015";
    let new = "customfield_10099";
    let mk = |id: &str, key: &str, value: &str| {
        let mut v = json_issue(id, key);
        v["fields"][old] = day(value);
        parse(&v, Some(old))
    };
    let mut first = batch(
        T1,
        vec![
            mk("1", "APP-1", "2027-02-01"),
            mk("2", "APP-2", "2027-02-02"),
            mk("3", "APP-3", "2027-02-03"),
            mk("4", "APP-4", "2027-02-04"),
        ],
    );
    first.start_field = Some(old.to_owned());
    commit(&store, &first);

    // The new sync returns issue 1 with no readable date in the new field, and issue 2 with a
    // day. Issue 3 was not returned, and its lookup found a day. Issue 4 was not returned, and
    // its lookup found nothing (or a date that is absent or invalid).
    let mut a = json_issue("1", "APP-1");
    a["fields"][new] = json!({"not": "a date"});
    let mut b2 = json_issue("2", "APP-2");
    b2["fields"][new] = day("2027-05-02");
    let mut second = batch(T2, vec![parse(&a, Some(new)), parse(&b2, Some(new))]);
    second.start_field = Some(new.to_owned());
    second.start_dates = vec![(
        "3".to_owned(),
        Some(Day {
            year: 2027,
            month: 5,
            day: 3,
        }),
    )];
    commit(&store, &second);

    assert_eq!(
        dates(&store, "1"),
        (None, None, None),
        "invalid in the new field: the old date goes"
    );
    assert_eq!(dates(&store, "2"), (None, s("2027-05-02"), s(new)));
    assert_eq!(
        dates(&store, "3"),
        (None, s("2027-05-03"), s(new)),
        "a known lookup result replaces it"
    );
    assert_eq!(
        dates(&store, "4"),
        (None, None, None),
        "no known result: the old date is cleared"
    );
    let mixed: i64 = store
        .read(|tx| {
            Ok(tx.query_row(
                "SELECT count(*) FROM issues WHERE start_field IS NOT NULL AND start_field != ?1",
                [new],
                |r| r.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(mixed, 0, "no row keeps a date from the old field");
    assert_eq!(
        read::state(&store).unwrap().start_field.as_deref(),
        Some(new)
    );
}

#[test]
fn an_empty_lookup_result_clears_the_date_and_marks_the_new_field() {
    let (_dir, store) = store();
    let old = "customfield_10015";
    let mut v = json_issue("1", "APP-1");
    v["fields"][old] = day("2027-02-01");
    let mut first = batch(T1, vec![parse(&v, Some(old))]);
    first.start_field = Some(old.to_owned());
    commit(&store, &first);
    let mut second = batch(T2, vec![]);
    second.start_field = Some("customfield_10099".to_owned());
    second.start_dates = vec![("1".to_owned(), None)];
    commit(&store, &second);
    assert_eq!(dates(&store, "1"), (None, None, s("customfield_10099")));
}

#[test]
fn the_project_count_is_this_syncs_and_old_project_rows_stay() {
    let (_dir, store) = store();
    let mut first = batch(
        T1,
        vec![
            issue("1", "APP-1"),
            issue("2", "APP-2"),
            issue("3", "APP-3"),
        ],
    );
    first.projects.push(jira::account::ProjectInfo {
        id: "2".to_owned(),
        key: "OPS".to_owned(),
        name: None,
    });
    commit(&store, &first);
    assert_eq!(read::state(&store).unwrap().project_count, Some(2));
    // The next sync has one project and one issue. The project count is its own. The issue count is
    // the saved total (story 3.1): the save itself removes nothing, so issues 2 and 3 are still there.
    let saved = commit(&store, &batch(T2, vec![issue("1", "APP-1")]));
    let state = read::state(&store).unwrap();
    assert_eq!((state.project_count, state.issue_count), (Some(1), Some(3)));
    assert_eq!(saved.state, state, "what a save reports is what it wrote");
    let rows: i64 = store
        .read(|tx| Ok(tx.query_row("SELECT count(*) FROM projects", [], |r| r.get(0))?))
        .unwrap();
    assert_eq!(
        rows, 1,
        "the row of a project that left the settings goes with the full sync that did not read it"
    );
    assert_eq!(
        read::snapshot(&store).unwrap().issues.len(),
        3,
        "no issue is removed"
    );
}
