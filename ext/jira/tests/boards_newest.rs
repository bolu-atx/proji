//! Board data (story 7.1): which copy of an issue is saved, and how a partial parent is filled in.
//! Written, not run.

mod common;

use jira::boards::issues::Estimate;
use serde_json::json;

use common::batch::*;
use common::board_data::*;

#[test]
fn data_with_no_time_never_replaces_a_newer_copy() {
    let (_dir, store) = store();
    list_boards(&store, vec![scrum(1)]);
    let known = with(board_json("901", "BRD-1"), "summary", json!("Known time"));
    let mut unknown = with(board_json("901", "BRD-1"), "summary", json!("No time"));
    unknown["fields"].as_object_mut().unwrap().remove("updated");
    for value in [&known, &unknown] {
        let one = entry(parse(value, None), Estimate::Absent);
        put(&store, &data(1, None, vec![one], vec![], T1));
    }
    assert_eq!(
        texts(&store, "SELECT summary FROM board_issues WHERE id = '901'"),
        ["Known time"]
    );
}

#[test]
fn the_newest_copy_of_an_issue_on_two_lists_is_saved_whatever_the_order() {
    let copy = |summary: &str, updated: &str| {
        let value = with(board_json("901", "BRD-1"), "summary", json!(summary));
        let value = with(value, "updated", json!(updated));
        entry(parse(&value, None), Estimate::Absent)
    };
    let old = copy("Old", "2027-01-01T10:00:00.000+0000");
    let new = copy("New", "2027-01-02T10:00:00.000+0000");
    for (first, second) in [(&old, &new), (&new, &old)] {
        let (_dir, store) = store();
        list_boards(&store, vec![scrum(1)]);
        put(
            &store,
            &data(1, None, vec![first.clone()], vec![second.clone()], T1),
        );
        assert_eq!(
            texts(&store, "SELECT summary FROM board_issues WHERE id = '901'"),
            ["New"]
        );
    }
}

#[test]
fn a_partial_parent_is_filled_in_later_and_unknown_data_never_clears_it() {
    let (_dir, store) = store();
    list_boards(&store, vec![scrum(1)]);
    let child = |fields: serde_json::Value| {
        let mut value = board_json("902", "BRD-2");
        value["fields"]["parent"] = json!({"id": "900", "key": "BRD-0", "fields": fields});
        entry(parse(&value, None), Estimate::Absent)
    };
    let full = json!({"summary": "The epic",
        "status": {"id": "10001", "name": "In Progress", "statusCategory": {"key": "indeterminate"}},
        "issuetype": {"id": "10000", "name": "Epic", "hierarchyLevel": 1, "subtask": false}});
    for fields in [json!({}), full, json!({})] {
        put(&store, &data(1, None, vec![child(fields)], vec![], T1));
    }
    assert_eq!(
        texts(
            &store,
            "SELECT summary || '|' || status_id || '|' || type_level || '|' || partial
             FROM board_issues WHERE id = '900'"
        ),
        ["The epic|10001|1|1"]
    );
}
