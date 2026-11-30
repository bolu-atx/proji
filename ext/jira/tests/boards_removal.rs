//! Board issues and the issue sync's save (story 7.1): every change between a normal issue, a context
//! issue and a board issue; removal and cleanup in a full sync, a delta and a board save, with and
//! without board needs; and the status ID rule. They run on a real store with batches built by
//! hand. Written, not run.

mod common;

use jira::boards::issues::Estimate;
use jira::issue::Issue;
use jira::store::Store;
use jira::store::boards::data::{DataSave, save_data};
use jira::store::boards::read::{self, IssueSource};
use jira::store::save::{STEPS, save};
use jira::sync::kind::Kind;
use serde_json::{Value, json};

use common::batch::*;
use common::board_data::*;

fn child(id: &str, key: &str, parent: &str, parent_key: &str) -> Issue {
    let mut value = json_issue(id, key);
    value["fields"]["parent"] = reference(parent, parent_key);
    parse(&value, None)
}

fn synced(store: &Store, issues: Vec<Issue>) {
    commit(store, &batch(T1, issues));
}

/// A board member that is a synced issue: its data is the sync's.
fn member(id: &str, key: &str) -> jira::boards::issues::BoardIssue {
    entry(issue(id, key), Estimate::Absent)
}

fn on_board(store: &Store, members: Vec<jira::boards::issues::BoardIssue>) {
    list_boards(store, vec![scrum(1)]);
    put(store, &data(1, None, members, vec![], T1));
}

fn pool_ids(store: &Store) -> Vec<String> {
    texts(store, "SELECT id FROM board_issues ORDER BY id")
}

fn full(at: &str, issues: Vec<Issue>, gone: &[&str]) -> jira::store::save::Batch {
    let mut b = batch(at, issues);
    b.gone = gone.iter().map(|id| (*id).to_owned()).collect();
    b
}

fn delta(at: &str, issues: Vec<Issue>) -> jira::store::save::Batch {
    let mut b = batch(at, issues);
    b.kind = Kind::Delta;
    b.projects = Vec::new();
    b
}

#[test]
fn an_issue_that_leaves_the_scope_but_a_board_needs_becomes_a_board_issue() {
    let (_dir, store) = store();
    synced(&store, vec![issue("1", "APP-1"), issue("2", "APP-2")]);
    on_board(&store, vec![member("2", "APP-2")]);
    assert_eq!(
        pool_ids(&store),
        Vec::<String>::new(),
        "a synced issue is only a place"
    );
    // The full sync no longer returns issue 2, and Jira says it is out of scope (still available).
    let saved = commit(&store, &full(T2, vec![issue("1", "APP-1")], &["2"]));
    assert_eq!(saved.removed, Some(1));
    assert_eq!(ids(&store), ["1"], "it is in no other view any more");
    assert_eq!(pool_ids(&store), ["2"], "its data is kept for the board");
    assert_eq!(
        n(
            &store,
            "SELECT count(*) FROM board_members WHERE issue_id = '2'"
        ),
        1
    );
    assert_eq!(
        n(
            &store,
            "SELECT count(*) FROM board_members WHERE unavailable = 1"
        ),
        0
    );
    let raw = read::read_board(&store, 1).unwrap();
    let two = raw.issues.iter().find(|i| i.id == "2").unwrap();
    assert!(two.member && two.source == IssueSource::Board && !two.partial);
    assert_eq!(two.key, "APP-2");
    assert_eq!(
        saved.state.context_count,
        Some(0),
        "it is not a context issue in the numbers"
    );
}

/// Story 7.4: what is not known stays not known when the issue becomes a board issue.
#[test]
fn a_moved_issue_keeps_which_of_its_fields_are_not_known() {
    let (_dir, store) = store();
    let mut value = json_issue("2", "APP-2");
    let fields = value["fields"].as_object_mut().unwrap();
    for name in ["assignee", "labels", "duedate"] {
        fields.remove(name);
    }
    synced(&store, vec![issue("1", "APP-1"), parse(&value, None)]);
    on_board(&store, vec![member("2", "APP-2")]);
    commit(&store, &full(T2, vec![issue("1", "APP-1")], &["2"]));
    assert_eq!(pool_ids(&store), ["2"]);
    assert_eq!(
        n(
            &store,
            "SELECT unknown_fields FROM board_issues WHERE id = '2'"
        ),
        15
    );
}

/// Story 7.4: a parent that a child named has no assignee, labels or due date saved. A later reply
/// that does not give the due date does not make it "no due date".
#[test]
fn a_parent_that_a_child_named_has_no_field_that_counts_as_none() {
    let (_dir, store) = store();
    on_board(
        &store,
        vec![entry(child("2", "APP-2", "5", "APP-5"), Estimate::Absent)],
    );
    let flags = "SELECT unknown_fields FROM board_issues WHERE id = '5'";
    assert_eq!(n(&store, flags), 15);
    let mut value = json_issue("5", "APP-5");
    value["fields"].as_object_mut().unwrap().remove("duedate");
    value["fields"]["assignee"] = Value::Null;
    value["fields"]["reporter"] = Value::Null;
    value["fields"]["labels"] = json!([]);
    put(
        &store,
        &data(
            1,
            None,
            vec![
                entry(child("2", "APP-2", "5", "APP-5"), Estimate::Absent),
                entry(parse(&value, None), Estimate::Absent),
            ],
            vec![],
            T2,
        ),
    );
    assert_eq!(n(&store, flags), 4, "only the due date");
}

/// A reply that does not give the labels, and one that says there are none. Nothing else differs.
fn not_given_then_none() -> (Issue, Issue) {
    let mut value = json_issue("901", "BRD-1");
    value["fields"].as_object_mut().unwrap().remove("labels");
    let not_given = parse(&value, None);
    value["fields"]["labels"] = json!([]);
    (not_given, parse(&value, None))
}

/// Story 7.4: screens word the two differently, so they must read again.
#[test]
fn the_revision_moves_if_only_what_is_known_changed_in_an_issue_sync() {
    let (_dir, store) = store();
    let (not_given, none) = not_given_then_none();
    synced(&store, vec![none.clone()]);
    assert!(!commit(&store, &delta(T2, vec![none.clone()])).changed);
    assert!(commit(&store, &delta(T2, vec![not_given])).changed);
    assert!(commit(&store, &delta(T2, vec![none])).changed);
}

#[test]
fn the_revision_moves_if_only_what_is_known_changed_in_a_board_save() {
    let (_dir, store) = store();
    let (not_given, none) = not_given_then_none();
    list_boards(&store, vec![scrum(1)]);
    let save = |issue: &Issue| {
        let member = entry(issue.clone(), Estimate::Absent);
        put(&store, &data(1, None, vec![member], vec![], T1))
    };
    assert!(save(&not_given).changed);
    assert!(!save(&not_given).changed);
    assert!(save(&none).changed);
    assert!(save(&not_given).changed);
}

#[test]
fn an_issue_that_leaves_the_scope_and_no_board_needs_is_removed_as_before() {
    let (_dir, store) = store();
    synced(&store, vec![issue("1", "APP-1"), issue("2", "APP-2")]);
    list_boards(&store, vec![scrum(1)]);
    commit(&store, &full(T2, vec![issue("1", "APP-1")], &["2"]));
    assert_eq!(ids(&store), ["1"]);
    assert_eq!(pool_ids(&store), Vec::<String>::new());
}

#[test]
fn an_issue_that_jira_says_is_not_available_goes_but_its_place_stays_marked() {
    let (_dir, store) = store();
    synced(&store, vec![issue("1", "APP-1"), issue("2", "APP-2")]);
    on_board(&store, vec![member("1", "APP-1"), member("2", "APP-2")]);
    let mut b = full(T2, vec![issue("1", "APP-1")], &["2"]);
    b.unavailable = vec!["2".to_owned()];
    commit(&store, &b);
    assert_eq!(ids(&store), ["1"]);
    assert_eq!(
        pool_ids(&store),
        Vec::<String>::new(),
        "no data is kept or made up"
    );
    assert_eq!(
        texts(
            &store,
            "SELECT issue_id || ':' || position || ':' || unavailable FROM board_members ORDER BY position"
        ),
        ["1:0:0", "2:1:1"],
        "the place stays, in the same order, marked"
    );
    let raw = read::read_board(&store, 1).unwrap();
    assert!(
        raw.issues.iter().all(|i| i.id != "2"),
        "no issue data for it"
    );
    assert!(raw.lists[0].members[1].unavailable);
    // The board's next sync clears the mark: the place goes if Jira no longer lists the issue.
    put(
        &store,
        &data(1, None, vec![member("1", "APP-1")], vec![], T2),
    );
    assert_eq!(
        n(
            &store,
            "SELECT count(*) FROM board_members WHERE issue_id = '2'"
        ),
        0
    );
}

#[test]
fn a_board_needs_the_parents_of_its_issues_too() {
    let (_dir, store) = store();
    // Issue 1 is a child of the context issue 9. A board lists 9 itself.
    let mut b = batch(T1, vec![child("1", "APP-1", "9", "APP-9")]);
    b.context = vec![issue("9", "APP-9")];
    commit(&store, &b);
    on_board(&store, vec![member("9", "APP-9")]);
    // Issue 1 goes out of scope: 9 is no longer needed as a parent, but the board needs it.
    commit(&store, &full(T2, Vec::new(), &["1"]));
    assert_eq!(ids(&store), Vec::<String>::new());
    assert_eq!(pool_ids(&store), ["9"]);
    assert_eq!(
        read::read_board(&store, 1).unwrap().issues[0].source,
        IssueSource::Board
    );
}

#[test]
fn a_parent_that_only_a_board_issue_needs_is_kept_as_a_board_issue_and_goes_with_it() {
    let (_dir, store) = store();
    // Board issue 902 has the parent 900, which is synced as a context issue for the child 1.
    let mut b = batch(T1, vec![child("1", "APP-1", "900", "BRD-0")]);
    b.context = vec![issue("900", "BRD-0")];
    commit(&store, &b);
    let mut value = board_json("902", "BRD-2");
    value["fields"]["parent"] = reference("900", "BRD-0");
    on_board(&store, vec![entry(parse(&value, None), Estimate::Absent)]);
    assert_eq!(
        pool_ids(&store),
        ["902"],
        "900 is saved as a context issue, so it is not also a board issue"
    );
    // Issue 1 leaves: 900 is not a parent of a synced issue any more. The board needs it.
    commit(&store, &full(T2, Vec::new(), &["1"]));
    assert_eq!(pool_ids(&store), ["900", "902"]);
    assert_eq!(ids(&store), Vec::<String>::new());
    // The board stops listing 902: both go in the board save.
    put(&store, &data(1, None, vec![], vec![], T2));
    assert_eq!(pool_ids(&store), Vec::<String>::new());
}

#[test]
fn a_delta_never_cleans_board_issues_but_a_full_sync_does() {
    let (_dir, store) = store();
    synced(&store, vec![issue("1", "APP-1")]);
    on_board(&store, vec![plain("901", "BRD-1")]);
    // An orphan, as if its board had gone: nothing needs it.
    store
        .write(|tx| {
            tx.execute(
                "INSERT INTO board_issues (id, key, fetched_at) VALUES ('777', 'BRD-7', ?1)",
                [T1],
            )?;
            Ok(())
        })
        .unwrap();
    commit(&store, &delta(T2, vec![issue("1", "APP-1")]));
    assert_eq!(
        pool_ids(&store),
        ["777", "901"],
        "a delta removes no board issue"
    );
    commit(&store, &full(T2, vec![issue("1", "APP-1")], &[]));
    assert_eq!(
        pool_ids(&store),
        ["901"],
        "a full sync removes the one nothing needs"
    );
}

#[test]
fn a_board_issue_that_enters_the_sync_scope_becomes_a_normal_issue_and_can_go_back() {
    let (_dir, store) = store();
    synced(&store, vec![issue("1", "APP-1")]);
    on_board(&store, vec![plain("901", "BRD-1")]);
    assert_eq!(pool_ids(&store), ["901"]);
    // A delta returns 901 as a normal issue (its project is now synced).
    commit(&store, &delta(T2, vec![issue("901", "APP-901")]));
    assert_eq!(ids(&store), ["1", "901"]);
    assert_eq!(
        pool_ids(&store),
        Vec::<String>::new(),
        "one copy: the normal issue"
    );
    assert_eq!(
        n(
            &store,
            "SELECT count(*) FROM board_members WHERE issue_id = '901'"
        ),
        1
    );
    // A board save later does not turn it back, and does not touch it.
    put(
        &store,
        &data(1, None, vec![plain("901", "BRD-1")], vec![], T2),
    );
    assert_eq!(pool_ids(&store), Vec::<String>::new());
    assert_eq!(
        texts(&store, "SELECT key FROM issues WHERE id = '901'"),
        ["APP-901"]
    );
    // Only a confirmed removal of a full sync turns it into a board issue again.
    commit(&store, &full(T2, vec![issue("1", "APP-1")], &["901"]));
    assert_eq!(ids(&store), ["1"]);
    assert_eq!(pool_ids(&store), ["901"]);
}

#[test]
fn a_board_issue_that_becomes_a_parent_shows_as_a_context_issue_only() {
    let (_dir, store) = store();
    synced(&store, vec![issue("1", "APP-1")]);
    on_board(&store, vec![plain("901", "BRD-1")]);
    // The next sync finds that synced issue 2 has the parent 901, and saves it as context.
    let mut b = batch(
        T2,
        vec![issue("1", "APP-1"), child("2", "APP-2", "901", "BRD-1")],
    );
    b.context = vec![board_issue("901", "BRD-1")];
    commit(&store, &b);
    assert_eq!(ids(&store), ["1", "2", "901*"]);
    assert_eq!(pool_ids(&store), Vec::<String>::new());
    // Issue 2 goes: 901 is no longer a parent, so it goes back to being a board issue.
    commit(&store, &full(T2, vec![issue("1", "APP-1")], &["2"]));
    assert_eq!(ids(&store), ["1"]);
    assert_eq!(pool_ids(&store), ["901"]);
}

#[test]
fn a_board_save_never_writes_issues_even_if_it_names_every_kind() {
    let (_dir, store) = store();
    let mut b = batch(T1, vec![child("1", "APP-1", "9", "APP-9")]);
    b.context = vec![issue("9", "APP-9")];
    commit(&store, &b);
    list_boards(&store, vec![scrum(1)]);
    let before = texts(
        &store,
        "SELECT id || key || COALESCE(summary,'') || is_context || fetched_at FROM issues ORDER BY id",
    );
    let mut changed = json_issue("1", "APP-1");
    changed["fields"]["summary"] = json!("Changed by a board");
    changed["fields"]["updated"] = json!("2030-01-01T00:00:00.000+0000");
    let mut nine = json_issue("9", "APP-9");
    nine["fields"]["summary"] = json!("Changed context");
    let members = [changed, nine]
        .iter()
        .map(|v| entry(parse(v, None), Estimate::Absent))
        .collect();
    put(
        &store,
        &data(1, None, members, vec![plain("901", "BRD-1")], T2),
    );
    assert_eq!(
        texts(
            &store,
            "SELECT id || key || COALESCE(summary,'') || is_context || fetched_at FROM issues ORDER BY id",
        ),
        before
    );
    assert_eq!(pool_ids(&store), ["901"]);
}

#[test]
fn a_failed_issue_save_changes_no_board_data_and_a_failed_board_save_no_issue() {
    let (_dir, store) = store();
    synced(&store, vec![issue("1", "APP-1"), issue("2", "APP-2")]);
    on_board(&store, vec![member("2", "APP-2"), plain("901", "BRD-1")]);
    let before = dump(&store);
    let removal = full(T2, vec![issue("1", "APP-1")], &["2"]);
    for step in STEPS {
        let result = save(&store, &removal, &mut |at| {
            if at == step {
                Err(jira::store::StoreError::Cancelled)
            } else {
                Ok(())
            }
        });
        assert!(result.is_err(), "{step:?}");
        assert_eq!(dump(&store), before, "{step:?}");
    }
    let board = data(1, None, vec![plain("902", "BRD-2")], vec![], T2);
    for step in DATA_STEPS_ALL {
        assert!(save_data(&store, &board, &mut failing_at(step)).is_err());
        assert_eq!(dump(&store), before, "{step:?}");
    }
}

#[test]
fn the_status_id_is_saved_with_the_usual_four_state_rule() {
    let (_dir, store) = store();
    let with_status = |id: Option<&str>| {
        let mut value = json_issue("1", "APP-1");
        let mut status = json!({"name": "In Progress", "statusCategory": {"key": "indeterminate"}});
        if let Some(id) = id {
            status["id"] = json!(id);
        }
        value["fields"]["status"] = status;
        parse(&value, Some(START))
    };
    let saved = |store: &Store| texts(store, "SELECT COALESCE(status_id, 'none') FROM issues");
    synced(&store, vec![with_status(None)]);
    assert_eq!(saved(&store), ["none"], "a reply with no ID: unknown");
    synced(&store, vec![with_status(Some("10001"))]);
    assert_eq!(saved(&store), ["10001"]);
    synced(&store, vec![with_status(None)]);
    assert_eq!(saved(&store), ["10001"], "unknown keeps what is saved");
    synced(&store, vec![with_status(Some("10002"))]);
    assert_eq!(saved(&store), ["10002"], "a changed ID is saved");
    // The issue has no `status` at all (an unreadable reply): the ID is kept too.
    let mut value: Value = json_issue("1", "APP-1");
    value["fields"].as_object_mut().unwrap().remove("status");
    synced(&store, vec![parse(&value, Some(START))]);
    assert_eq!(saved(&store), ["10002"]);
}

#[test]
fn board_issue_data_for_two_boards_is_kept_until_neither_board_needs_it() {
    let (_dir, store) = store();
    list_boards(&store, vec![scrum(1), scrum(2)]);
    put(
        &store,
        &data(1, None, vec![plain("901", "BRD-1")], vec![], T1),
    );
    put(
        &store,
        &data(2, None, vec![plain("901", "BRD-1")], vec![], T1),
    );
    put(&store, &data(1, None, vec![], vec![], T2));
    assert_eq!(pool_ids(&store), ["901"], "board 2 still needs it");
    put(&store, &data(2, None, vec![], vec![], T2));
    assert_eq!(pool_ids(&store), Vec::<String>::new());
}

#[test]
fn a_board_issue_in_a_list_that_a_data_save_returns_is_saved_once_with_the_board_data() {
    let (_dir, store) = store();
    list_boards(&store, vec![scrum(1)]);
    let save: DataSave = data(
        1,
        Some(FIELD),
        vec![plain("901", "BRD-1")],
        vec![plain("901", "BRD-1")],
        T1,
    );
    put(&store, &save);
    assert_eq!(pool_ids(&store), ["901"]);
    assert_eq!(
        n(
            &store,
            "SELECT count(*) FROM board_members WHERE issue_id = '901'"
        ),
        2
    );
    assert_eq!(
        n(
            &store,
            "SELECT count(*) FROM board_estimates WHERE issue_id = '901'"
        ),
        1
    );
}
