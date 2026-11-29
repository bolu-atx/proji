//! The save, part 2: the rules for parents, context issues, moves and links. They run on a real store in a temporary folder, with batches built by hand.
//! None of these tests has been run.

mod common;

use jira::issue::Issue;
use jira::store::save::save;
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

fn one(value: &Value) -> Issue {
    parse(value, Some(START))
}

// ---- parents ---------------------------------------------------------------------------------

#[test]
fn a_changed_or_removed_parent_replaces_the_saved_one() {
    let (_dir, store) = store();
    let with_parent = |parent: Option<Value>| {
        let mut v = json_issue("1", "APP-1");
        if let Some(parent) = parent {
            v["fields"]["parent"] = parent;
        }
        one(&v)
    };
    let mut b = batch(T1, vec![with_parent(Some(reference("5", "APP-5")))]);
    b.context = vec![issue("5", "APP-5"), issue("6", "APP-6")];
    commit(&store, &b);
    assert_eq!(row(&store, "1").unwrap().parent_id.as_deref(), Some("5"));

    let mut b = batch(T2, vec![with_parent(Some(reference("6", "APP-6")))]);
    b.context = vec![issue("5", "APP-5"), issue("6", "APP-6")];
    commit(&store, &b);
    assert_eq!(row(&store, "1").unwrap().parent_id.as_deref(), Some("6"));
    assert_eq!(
        ids(&store),
        ["1", "6*"],
        "context issue 5 is not needed any more"
    );

    // `parent` left out (what Jira does for an issue with no parent): the parent is cleared.
    commit(&store, &batch(T3, vec![with_parent(None)]));
    assert_eq!(row(&store, "1").unwrap().parent_id, None);
    assert_eq!(ids(&store), ["1"], "context issue 6 is gone too");

    // `parent: null` clears it as well.
    let mut b = batch(T3, vec![with_parent(Some(reference("6", "APP-6")))]);
    b.context = vec![issue("6", "APP-6")];
    commit(&store, &b);
    commit(&store, &batch(T3, vec![with_parent(Some(Value::Null))]));
    assert_eq!(row(&store, "1").unwrap().parent_id, None);
}

#[test]
fn an_unreadable_parent_or_one_without_an_id_saves_nothing() {
    let (_dir, store) = store();
    commit(&store, &batch(T1, vec![issue("1", "APP-1")]));
    let before = dump(&store);
    for parent in [
        json!("a string"),
        json!(7),
        json!({"key": "APP-5"}),
        json!({"summary": "x"}),
    ] {
        let mut v = json_issue("2", "APP-2");
        v["fields"]["parent"] = parent;
        let error = save(&store, &batch(T2, vec![one(&v)]), &mut |_| Ok(())).unwrap_err();
        assert!(matches!(error, StoreError::BadData { .. }), "{error}");
        assert_eq!(dump(&store), before);
    }
}

#[test]
fn a_parent_that_is_not_available_keeps_its_id_on_the_child_and_is_marked() {
    let (_dir, store) = store();
    let mut v = json_issue("1", "APP-1");
    v["fields"]["parent"] = reference("60", "OPS-60");
    let mut b = batch(T1, vec![one(&v)]);
    b.unavailable = vec!["60".to_owned()];
    commit(&store, &b);
    let r = row(&store, "1").unwrap();
    assert_eq!(
        (r.parent_id.as_deref(), r.parent_unavailable),
        (Some("60"), true)
    );
    assert_eq!(
        ids(&store),
        ["1"],
        "the missing parent is not saved as an issue"
    );

    // A later sync that does not look the parent up again keeps the mark.
    commit(&store, &batch(T2, vec![one(&v)]));
    assert!(row(&store, "1").unwrap().parent_unavailable);

    // The parent becomes available: it is returned, and the mark goes.
    commit(&store, &batch(T3, vec![one(&v), issue("60", "OPS-60")]));
    let r = row(&store, "1").unwrap();
    assert_eq!(
        (r.parent_id.as_deref(), r.parent_unavailable),
        (Some("60"), false)
    );
}

#[test]
fn a_mark_that_no_issue_needs_goes_away() {
    let (_dir, store) = store();
    let mut v = json_issue("1", "APP-1");
    v["fields"]["parent"] = reference("60", "OPS-60");
    let mut b = batch(T1, vec![one(&v)]);
    b.unavailable = vec!["60".to_owned()];
    commit(&store, &b);
    commit(&store, &batch(T2, vec![issue("1", "APP-1")]));
    let marks: i64 = store
        .read(|tx| Ok(tx.query_row("SELECT count(*) FROM parent_unavailable", [], |r| r.get(0))?))
        .unwrap();
    assert_eq!(marks, 0);
}

// ---- context issues --------------------------------------------------------------------------

fn child_of(id: &str, key: &str, parent: &str, parent_key: &str) -> Issue {
    let mut v = json_issue(id, key);
    v["fields"]["parent"] = reference(parent, parent_key);
    one(&v)
}

#[test]
fn context_issues_are_flagged_and_not_counted_as_synced_issues() {
    let (_dir, store) = store();
    let mut b = batch(T1, vec![child_of("1", "APP-1", "50", "OPS-50")]);
    b.context = vec![issue("50", "OPS-50")];
    commit(&store, &b);
    assert_eq!(ids(&store), ["1", "50*"]);
    let state = read::state(&store).unwrap();
    assert_eq!((state.issue_count, state.context_count), (Some(1), Some(1)));
}

#[test]
fn a_context_issue_that_a_later_sync_returns_becomes_a_normal_issue() {
    let (_dir, store) = store();
    let mut b = batch(T1, vec![child_of("1", "APP-1", "50", "OPS-50")]);
    b.context = vec![issue("50", "OPS-50")];
    commit(&store, &b);
    commit(
        &store,
        &batch(
            T2,
            vec![
                child_of("1", "APP-1", "50", "OPS-50"),
                issue("50", "OPS-50"),
            ],
        ),
    );
    assert_eq!(ids(&store), ["1", "50"]);
}

#[test]
fn a_normal_issue_stays_normal_when_a_sync_does_not_return_it_or_sees_it_as_context() {
    let (_dir, store) = store();
    commit(
        &store,
        &batch(T1, vec![issue("1", "APP-1"), issue("2", "APP-2")]),
    );
    // The next sync does not return issue 2. It stays, as a normal issue, with its data.
    commit(&store, &batch(T2, vec![issue("1", "APP-1")]));
    assert_eq!(ids(&store), ["1", "2"]);
    // Even if a batch lists it as context, the flag does not change.
    let mut b = batch(T3, vec![issue("1", "APP-1")]);
    b.context = vec![issue("2", "APP-2-renamed")];
    commit(&store, &b);
    assert_eq!(ids(&store), ["1", "2"]);
    assert_eq!(
        row(&store, "2").unwrap().key,
        "APP-2-renamed",
        "its data is refreshed"
    );
}

#[test]
fn a_context_chain_stays_while_a_child_needs_it_and_goes_when_none_does() {
    let (_dir, store) = store();
    // 1 -> 10 -> 11 -> ... -> 40 (a deep chain of context issues).
    let mut chain = Vec::new();
    for n in 10..=40 {
        let mut v = json_issue(&n.to_string(), &format!("OPS-{n}"));
        if n < 40 {
            v["fields"]["parent"] = reference(&(n + 1).to_string(), &format!("OPS-{}", n + 1));
        }
        chain.push(one(&v));
    }
    let mut b = batch(
        T1,
        vec![
            child_of("1", "APP-1", "10", "OPS-10"),
            child_of("2", "APP-2", "10", "OPS-10"),
        ],
    );
    b.context = chain.clone();
    commit(&store, &b);
    assert_eq!(ids(&store).len(), 2 + 31);
    // One child leaves. The shared parent chain stays.
    let mut b = batch(
        T2,
        vec![child_of("1", "APP-1", "10", "OPS-10"), issue("2", "APP-2")],
    );
    b.context = chain.clone();
    commit(&store, &b);
    assert_eq!(
        ids(&store).len(),
        2 + 31,
        "child 1 still needs the whole chain"
    );
    // The last child leaves. Every context issue goes, however long the chain.
    commit(&store, &batch(T3, vec![issue("1", "APP-1")]));
    assert_eq!(ids(&store), ["1", "2"]);
}

#[test]
fn a_loop_of_context_issues_that_nothing_needs_is_removed_and_one_that_is_needed_stays() {
    let (_dir, store) = store();
    let a = child_of("20", "OPS-20", "21", "OPS-21");
    let b = child_of("21", "OPS-21", "20", "OPS-20");
    let mut first = batch(T1, vec![child_of("1", "APP-1", "20", "OPS-20")]);
    first.context = vec![a.clone(), b.clone()];
    commit(&store, &first);
    assert_eq!(
        ids(&store),
        ["1", "20*", "21*"],
        "a loop does not break the save"
    );
    commit(&store, &batch(T2, vec![issue("1", "APP-1")]));
    assert_eq!(
        ids(&store),
        ["1"],
        "nothing needs the loop: both are removed"
    );
}

#[test]
fn the_only_rows_that_a_sync_removes_are_unneeded_context_issues() {
    let (_dir, store) = store();
    let mut b = batch(
        T1,
        vec![
            issue("1", "APP-1"),
            issue("2", "APP-2"),
            child_of("3", "APP-3", "50", "OPS-50"),
        ],
    );
    b.context = vec![issue("50", "OPS-50")];
    commit(&store, &b);
    // A sync that returns only one issue removes no normal issue.
    commit(&store, &batch(T2, vec![issue("1", "APP-1")]));
    assert_eq!(ids(&store), ["1", "2", "3", "50*"]);
}

// ---- moves and duplicates --------------------------------------------------------------------

#[test]
fn a_moved_issue_keeps_its_id_and_has_the_new_key_and_project() {
    let (_dir, store) = store();
    commit(&store, &batch(T1, vec![issue("1", "APP-1")]));
    let mut moved = json_issue("1", "OPS-9");
    moved["fields"]["project"] = json!({"id": "2", "key": "OPS"});
    commit(&store, &batch(T2, vec![one(&moved)]));
    let snapshot = read::snapshot(&store).unwrap();
    assert_eq!(snapshot.issues.len(), 1, "one row, not two");
    let r = &snapshot.issues[0];
    assert_eq!(
        (
            r.id.as_str(),
            r.key.as_str(),
            r.project_id.as_deref(),
            r.project_key.as_deref()
        ),
        ("1", "OPS-9", Some("2"), Some("OPS"))
    );
}

// ---- links -----------------------------------------------------------------------------------

fn issue_with_links(id: &str, key: &str, links: Value) -> Issue {
    one(&with(json_issue(id, key), "issuelinks", links))
}

#[test]
fn a_link_seen_from_both_sides_is_stored_once_with_its_real_source_and_target() {
    let (_dir, store) = store();
    let a = issue_with_links("1", "APP-1", json!([out_link("L1", "2", "APP-2")]));
    let b = issue_with_links("2", "APP-2", json!([in_link("L1", "1", "APP-1")]));
    commit(&store, &batch(T1, vec![a, b]));
    assert_eq!(links(&store), ["L1:1>2"]);
    let l = &read::snapshot(&store).unwrap().links[0];
    assert_eq!(
        (l.type_name.as_str(), l.inward.as_str(), l.outward.as_str()),
        ("Blocks", "is blocked by", "blocks")
    );
}

#[test]
fn a_link_seen_from_one_side_only_is_stored_with_the_same_source_and_target() {
    let (_dir, store) = store();
    let from_target = issue_with_links("2", "APP-2", json!([in_link("L1", "1", "APP-1")]));
    commit(&store, &batch(T1, vec![from_target]));
    assert_eq!(
        links(&store),
        ["L1:1>2"],
        "the inward side still gives source 1, target 2"
    );
}

#[test]
fn the_saved_data_of_a_target_wins_over_the_copy_in_the_link() {
    let (_dir, store) = store();
    let a = issue_with_links(
        "1",
        "APP-1",
        json!([
            out_link("L1", "2", "OLD-KEY"),
            out_link("L2", "99", "FAR-99")
        ]),
    );
    let b = issue("2", "APP-2");
    commit(&store, &batch(T1, vec![a, b]));
    let snapshot = read::snapshot(&store).unwrap();
    let l1 = snapshot.links.iter().find(|l| l.id == "L1").unwrap();
    assert!(l1.target.saved);
    assert_eq!(l1.target.key.as_deref(), Some("APP-2"));
    assert_eq!(l1.target.summary.as_deref(), Some("Summary of APP-2"));
    let l2 = snapshot.links.iter().find(|l| l.id == "L2").unwrap();
    assert!(!l2.target.saved);
    assert_eq!(l2.target.key.as_deref(), Some("FAR-99"));
    assert_eq!(l2.target.summary.as_deref(), Some("Link says FAR-99"));
    assert_eq!(l2.target.status_category.as_deref(), Some("new"));
    assert_eq!(
        ids(&store),
        ["1", "2"],
        "a link target is never saved as an issue"
    );
}

#[test]
fn a_complete_list_replaces_the_issues_links() {
    let (_dir, store) = store();
    let both = |t: &str| {
        let _ = t;
        (
            issue_with_links(
                "1",
                "APP-1",
                json!([out_link("L1", "2", "APP-2"), out_link("L2", "3", "APP-3")]),
            ),
            issue("2", "APP-2"),
        )
    };
    let (a, b) = both("first");
    commit(&store, &batch(T1, vec![a, b]));
    assert_eq!(links(&store), ["L1:1>2", "L2:1>3"]);
    // Both issues come back with complete lists. Issue 1's no longer has L2, issue 2's has none.
    let a = issue_with_links("1", "APP-1", json!([out_link("L1", "2", "APP-2")]));
    let b = issue_with_links("2", "APP-2", json!([in_link("L1", "1", "APP-1")]));
    commit(&store, &batch(T2, vec![a, b]));
    assert_eq!(links(&store), ["L1:1>2"], "L2 is removed");
}

#[test]
fn a_link_is_removed_when_one_side_was_read_completely_and_the_other_was_not_fetched() {
    let (_dir, store) = store();
    let a = issue_with_links("1", "APP-1", json!([out_link("L1", "2", "APP-2")]));
    commit(&store, &batch(T1, vec![a, issue("2", "APP-2")]));
    // Only issue 2 is fetched now. Its list is complete and has no L1.
    let b = issue_with_links("2", "APP-2", json!([]));
    commit(&store, &batch(T2, vec![b]));
    assert!(links(&store).is_empty());
}

#[test]
fn a_link_stays_when_the_complete_lists_disagree() {
    let (_dir, store) = store();
    let a = issue_with_links("1", "APP-1", json!([out_link("L1", "2", "APP-2")]));
    commit(&store, &batch(T1, vec![a, issue("2", "APP-2")]));
    // Issue 1 says "no L1". Issue 2 still says L1. Keep it.
    let a = issue_with_links("1", "APP-1", json!([]));
    let b = issue_with_links("2", "APP-2", json!([in_link("L1", "1", "APP-1")]));
    commit(&store, &batch(T2, vec![a, b]));
    assert_eq!(links(&store), ["L1:1>2"]);
}

#[test]
fn a_link_stays_when_a_list_that_is_not_complete_still_has_it() {
    let (_dir, store) = store();
    let a = issue_with_links("1", "APP-1", json!([out_link("L1", "2", "APP-2")]));
    commit(&store, &batch(T1, vec![a, issue("2", "APP-2")]));
    let a = issue_with_links("1", "APP-1", json!([]));
    // Issue 2's list has L1 and one entry that cannot be read: it is incomplete, but it speaks.
    let b = issue_with_links("2", "APP-2", json!([in_link("L1", "1", "APP-1"), "junk"]));
    commit(&store, &batch(T2, vec![a, b]));
    assert_eq!(links(&store), ["L1:1>2"]);
}

#[test]
fn an_incomplete_absent_or_invalid_list_removes_nothing_and_a_warning_counts_it() {
    let (_dir, store) = store();
    let a = issue_with_links(
        "1",
        "APP-1",
        json!([out_link("L1", "2", "APP-2"), out_link("L2", "3", "APP-3")]),
    );
    commit(
        &store,
        &batch(T1, vec![a, issue("2", "APP-2"), issue("3", "APP-3")]),
    );
    assert_eq!(links(&store), ["L1:1>2", "L2:1>3"]);

    // Issue 1: a list with one readable link (new, L9) and two unreadable entries.
    let partial = issue_with_links(
        "1",
        "APP-1",
        json!([out_link("L9", "4", "APP-4"), "junk", {"id": "L8"}]),
    );
    // Issue 2: no `issuelinks` at all. Issue 3: `issuelinks` of the wrong type.
    let absent = one(&without(json_issue("2", "APP-2"), "issuelinks"));
    let invalid = one(&with(json_issue("3", "APP-3"), "issuelinks", json!("nope")));
    let saved = commit(&store, &batch(T2, vec![partial, absent, invalid]));
    assert_eq!(
        links(&store),
        ["L1:1>2", "L2:1>3", "L9:1>4"],
        "what could be read is added, nothing is removed"
    );
    assert_eq!(saved.unreadable_links, 2);
    assert_eq!(
        saved.incomplete_link_lists, 3,
        "the partial list, the absent one and the invalid one are all warnings"
    );
    let state = read::state(&store).unwrap();
    assert_eq!(
        (state.unreadable_links, state.incomplete_link_lists),
        (2, 3)
    );
}

#[test]
fn a_link_without_an_id_cannot_be_stored_and_does_not_fail_the_sync() {
    let (_dir, store) = store();
    let no_id = json!({"type": kind(), "outwardIssue": reference("2", "APP-2")});
    let other_no_id = json!({"id": "L3", "type": kind(), "outwardIssue": {"key": "APP-7"}});
    let a = issue_with_links(
        "1",
        "APP-1",
        json!([no_id, other_no_id, out_link("L1", "2", "APP-2")]),
    );
    let saved = commit(&store, &batch(T1, vec![a]));
    assert_eq!(links(&store), ["L1:1>2"]);
    assert_eq!(saved.unreadable_links, 2);
    assert_eq!(saved.incomplete_link_lists, 1);
}

#[test]
fn link_details_that_nothing_refers_to_are_removed_and_a_changed_link_is_updated() {
    let (_dir, store) = store();
    let a = issue_with_links("1", "APP-1", json!([out_link("L1", "99", "FAR-99")]));
    commit(&store, &batch(T1, vec![a]));
    let count = |table: &str| -> i64 {
        store
            .read(
                |tx| Ok(tx.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))?),
            )
            .unwrap()
    };
    assert_eq!(count("link_targets"), 1);
    let a = issue_with_links("1", "APP-1", json!([]));
    commit(&store, &batch(T2, vec![a]));
    assert_eq!((count("links"), count("link_targets")), (0, 0));

    // A link whose type text changes is updated in place.
    let a = issue_with_links("1", "APP-1", json!([out_link("L1", "2", "APP-2")]));
    commit(&store, &batch(T3, vec![a]));
    let mut changed = out_link("L1", "2", "APP-2");
    changed["type"]["name"] = json!("Renamed");
    let a = issue_with_links("1", "APP-1", json!([changed]));
    commit(&store, &batch(T3, vec![a]));
    assert_eq!(
        read::snapshot(&store).unwrap().links[0].type_name,
        "Renamed"
    );
    assert_eq!(links(&store).len(), 1);
}

#[test]
fn a_link_to_an_issue_in_another_project_that_is_not_saved_is_kept_with_its_details() {
    let (_dir, store) = store();
    let a = issue_with_links("1", "APP-1", json!([in_link("L1", "500", "OPS-500")]));
    commit(&store, &batch(T1, vec![a]));
    let l = &read::snapshot(&store).unwrap().links[0];
    assert_eq!((l.source.id.as_str(), l.target.id.as_str()), ("500", "1"));
    assert_eq!(
        (l.source.key.as_deref(), l.source.saved),
        (Some("OPS-500"), false)
    );
}

#[test]
fn a_context_parent_that_is_not_found_is_deleted_marked_and_can_come_back() {
    let (_dir, store) = store();
    // 1 -> 50 -> 51 (50 and 51 are context issues), and a normal issue 60 that is also listed
    // as unavailable by mistake (a normal row must never be deleted).
    let mut b = batch(
        T1,
        vec![
            child_of("1", "APP-1", "50", "OPS-50"),
            issue("60", "APP-60"),
        ],
    );
    b.context = vec![
        child_of("50", "OPS-50", "51", "OPS-51"),
        issue("51", "OPS-51"),
    ];
    commit(&store, &b);
    assert_eq!(ids(&store), ["1", "50*", "51*", "60"]);

    // 50 is not found any more: the row goes, the mark is saved, and 51 goes too because only 50
    // needed it. The child keeps its parent ID.
    let mut b = batch(
        T2,
        vec![
            child_of("1", "APP-1", "50", "OPS-50"),
            issue("60", "APP-60"),
        ],
    );
    b.context = vec![issue("51", "OPS-51")];
    b.unavailable = vec!["50".to_owned(), "60".to_owned()];
    commit(&store, &b);
    assert_eq!(ids(&store), ["1", "60"]);
    let r = row(&store, "1").unwrap();
    assert_eq!(
        (r.parent_id.as_deref(), r.parent_unavailable),
        (Some("50"), true)
    );

    // A later sync finds it: a context issue again, and the mark is cleared.
    let mut b = batch(T3, vec![child_of("1", "APP-1", "50", "OPS-50")]);
    b.context = vec![issue("50", "OPS-50")];
    commit(&store, &b);
    assert_eq!(ids(&store), ["1", "50*", "60"]);
    assert!(!row(&store, "1").unwrap().parent_unavailable);
}
