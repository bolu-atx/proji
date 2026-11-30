//! Story 7.5: the groups of the grouped list, their order, the rows of an issue with several labels,
//! the selection when the grouping changes, and the sorts by due date and assignee. Today is
//! 2027-01-15 (`common::blocker_data::shown`).

mod common;

use jira::store::Store;
use jira::views::groups::GroupBy;
use jira::views::sort::SortKey;
use jira::views::{Layout, RowKind, ViewQuery, ViewRead};
use serde_json::{Value, json};

use common::blocker_data::*;

fn grouped(by: GroupBy) -> ViewQuery {
    ViewQuery {
        group: by,
        ..query(Layout::Status)
    }
}

fn saved(issues: &[B]) -> (tempfile::TempDir, Store) {
    let (dir, store) = new_store();
    save_all(&store, issues);
    (dir, store)
}

fn one(id: &str) -> B {
    mk(id, &format!("APP-{id}"), 1)
}

fn person(field: &str, id: &str, account: &str, name: &str) -> B {
    one(id).f(field, json!({"accountId": account, "displayName": name}))
}

fn without(id: &str, field: &str) -> B {
    let mut issue = one(id);
    issue.0["fields"].as_object_mut().unwrap().remove(field);
    issue
}

/// Each group's title with the keys of its rows, in order.
fn outline(read: &ViewRead) -> Vec<(String, Vec<String>)> {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for row in &read.rows {
        match row.kind {
            RowKind::Group => groups.push((row.title.clone(), Vec::new())),
            RowKind::Issue => groups.last_mut().unwrap().1.push(row.key.clone()),
        }
    }
    groups
}

fn expect(read: &ViewRead, groups: &[(&str, &[&str])]) {
    let wanted: Vec<(String, Vec<String>)> = groups
        .iter()
        .map(|(title, keys)| {
            (
                (*title).to_owned(),
                keys.iter().map(|key| (*key).to_owned()).collect(),
            )
        })
        .collect();
    assert_eq!(outline(read), wanted);
}

/// The people of the two person groupings: the signed-in account is `acc-1` (`batch()`).
fn people(field: &str) -> Vec<B> {
    vec![
        person(field, "1", "acc-3", "zed"),
        person(field, "2", "acc-2", "Bo"),
        one("3").f(field, Value::Null),
        without("4", field),
        person(field, "5", "acc-1", "Mine Person"),
    ]
}

#[test]
fn by_assignee_the_person_comes_first_then_a_to_z_then_nobody_then_not_known() {
    let (_dir, store) = saved(&people("assignee"));
    let shown = read(&store, &grouped(GroupBy::Assignee));
    expect(
        &shown,
        &[
            ("Mine Person", &["APP-5"]),
            ("Bo", &["APP-2"]),
            ("zed", &["APP-1"]),
            ("Unassigned", &["APP-3"]),
            ("Assignee unknown", &["APP-4"]),
        ],
    );
    assert_eq!(shown.count_text, "5 issues");
    assert!(
        shown
            .rows
            .iter()
            .all(|r| (r.kind == RowKind::Issue) == r.icon)
    );
}

#[test]
fn by_reporter_the_same_order_with_its_own_words() {
    let (_dir, store) = saved(&people("reporter"));
    expect(
        &read(&store, &grouped(GroupBy::Reporter)),
        &[
            ("Mine Person", &["APP-5"]),
            ("Bo", &["APP-2"]),
            ("zed", &["APP-1"]),
            ("No reporter", &["APP-3"]),
            ("Reporter unknown", &["APP-4"]),
        ],
    );
}

#[test]
fn by_status_the_groups_are_as_before() {
    let (_dir, store) = saved(&[one("1").done(), one("2").cat("new"), one("3").no_category()]);
    let shown = read(&store, &grouped(GroupBy::Status));
    expect(
        &shown,
        &[
            ("new", &["APP-2"]),
            ("done", &["APP-1"]),
            ("Odd", &["APP-3"]),
        ],
    );
    assert_eq!(shown.rows[0].id, "status:new:new");
    assert!(shown.rows[0].icon);
}

#[test]
fn by_due_date_a_done_issue_is_never_overdue_and_not_known_is_never_no_date() {
    let due = |id: &str, day: Value| one(id).f("duedate", day);
    let (_dir, store) = saved(&[
        due("1", json!("2027-01-14")),
        due("2", json!("2027-01-15")),
        due("3", json!("2027-01-16")),
        due("4", json!("2027-01-22")),
        due("5", json!("2027-01-23")),
        due("6", json!("2027-01-01")).done(),
        due("7", Value::Null),
        without("8", "duedate"),
        due("9", json!("2027-01-15")).done(),
    ]);
    let shown = read(&store, &grouped(GroupBy::Due));
    expect(
        &shown,
        &[
            ("Overdue", &["APP-1"]),
            ("Due today", &["APP-2", "APP-9"]),
            ("Next 7 days", &["APP-3", "APP-4"]),
            ("Later", &["APP-5"]),
            ("Done, past due date", &["APP-6"]),
            ("No due date", &["APP-7"]),
            ("Due date unknown", &["APP-8"]),
        ],
    );
    // The day ends at 22:00 UTC in this zone: the screen asks again then.
    assert!(shown.day_ends_in_ms.unwrap() > 0.0);
    assert!(
        read(&store, &grouped(GroupBy::Status))
            .day_ends_in_ms
            .is_none()
    );
    assert!(read(&store, &query(Layout::Tree)).day_ends_in_ms.is_none());
}

#[test]
fn by_epic_an_epic_is_in_its_own_group_and_the_nearest_one_counts() {
    let epic = |id: &str, title: &str| {
        one(id).f("summary", json!(title)).f(
            "issuetype",
            json!({"id": "1", "name": "Epic", "hierarchyLevel": 1, "subtask": false}),
        )
    };
    let mut lost = one("6").parent("99", "APP-99");
    lost.0["fields"]["summary"] = json!("Its parent is not saved");
    let (_dir, store) = saved(&[
        epic("1", "Zulu"),
        epic("2", "alpha"),
        one("3").parent("1", "APP-1"),
        one("4").parent("3", "APP-3"),
        one("5"),
        lost,
    ]);
    expect(
        &read(&store, &grouped(GroupBy::Epic)),
        &[
            ("alpha (APP-2)", &["APP-2"]),
            ("Zulu (APP-1)", &["APP-1", "APP-3", "APP-4"]),
            ("No epic", &["APP-5"]),
            ("Epic unknown", &["APP-6"]),
        ],
    );
}

fn labelled() -> Vec<B> {
    vec![
        one("1").f("labels", json!(["sync", "Data"])),
        one("2").f("labels", json!(["sync"])),
        one("3").f("labels", json!([])),
        without("4", "labels"),
    ]
}

#[test]
fn by_label_an_issue_is_under_each_label_and_counts_once() {
    let (_dir, store) = saved(&labelled());
    let shown = read(&store, &grouped(GroupBy::Label));
    expect(
        &shown,
        &[
            ("Data", &["APP-1"]),
            ("sync", &["APP-1", "APP-2"]),
            ("No label", &["APP-3"]),
            ("Labels unknown", &["APP-4"]),
        ],
    );
    assert_eq!(shown.count_text, "4 issues");
    let mut ids: Vec<&str> = shown.rows.iter().map(|r| r.id.as_str()).collect();
    let all = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), all, "every row has its own ID");
    let first = row(&shown, "label-row:1:group:label:name:sync");
    assert_eq!(first.issue_id, "1");
    assert_eq!(first.parent_row.as_deref(), Some("group:label:name:sync"));
}

fn selected(store: &Store, by: GroupBy, layout: Layout, id: &str, closed: &[&str]) -> String {
    let mut asked = grouped(by);
    asked.layout = layout;
    asked.selected = Some(id.to_owned());
    asked.closed = closed.iter().map(|id| (*id).to_owned()).collect();
    read(store, &asked).selected_id.unwrap()
}

#[test]
fn the_selection_stays_on_its_row_and_follows_its_issue_between_groupings_and_layouts() {
    let (_dir, store) = saved(&labelled());
    let second = "label-row:1:group:label:name:sync";
    // The same row after a read.
    assert_eq!(
        selected(&store, GroupBy::Label, Layout::Status, second, &[]),
        second
    );
    // To the tree and to another grouping: the issue's row.
    assert_eq!(
        selected(&store, GroupBy::Label, Layout::Tree, second, &[]),
        "1"
    );
    assert_eq!(
        selected(&store, GroupBy::Status, Layout::Status, second, &[]),
        "1"
    );
    // From the tree: the first row of the issue.
    assert_eq!(
        selected(&store, GroupBy::Label, Layout::Status, "1", &[]),
        "label-row:1:group:label:name:Data"
    );
    // A closed group hides the selected row: its header, not the issue's row somewhere else.
    let closed = ["group:label:name:sync"];
    assert_eq!(
        selected(&store, GroupBy::Label, Layout::Status, second, &closed),
        "group:label:name:sync"
    );
    // From the tree with one of its groups closed: the row that shows.
    assert_eq!(
        selected(
            &store,
            GroupBy::Label,
            Layout::Status,
            "1",
            &["group:label:name:Data"]
        ),
        second
    );
    // With every group of the issue closed: the first header that hides it.
    assert_eq!(
        selected(
            &store,
            GroupBy::Label,
            Layout::Status,
            "1",
            &["group:label:name:Data", "group:label:name:sync"]
        ),
        "group:label:name:Data"
    );
    // A label that went in a sync: the issue's other row.
    delta(&store, T2, &[one("1").f("labels", json!(["Data"]))]);
    assert_eq!(
        selected(&store, GroupBy::Label, Layout::Status, second, &[]),
        "label-row:1:group:label:name:Data"
    );
}

#[test]
fn sorting_by_due_date_and_assignee_puts_none_and_then_not_known_last_in_both_directions() {
    let due = |id: &str, day: &str| one(id).f("duedate", json!(day));
    let (_dir, store) = saved(&[
        due("1", "2027-03-01"),
        due("2", "2027-02-01"),
        one("3").f("duedate", Value::Null),
        without("4", "duedate"),
    ]);
    let sorted = |key, reverse| {
        let mut asked = grouped(GroupBy::Status);
        asked.sort = key;
        asked.reverse = reverse;
        let read = read(&store, &asked);
        keys(&read).join(" ")
    };
    assert_eq!(sorted(SortKey::Due, false), "APP-2 APP-1 APP-3 APP-4");
    assert_eq!(sorted(SortKey::Due, true), "APP-1 APP-2 APP-3 APP-4");
    let (_dir, store) = saved(&people("assignee"));
    let sorted = |reverse| {
        let mut asked = grouped(GroupBy::Status);
        asked.sort = SortKey::Assignee;
        asked.reverse = reverse;
        keys(&read(&store, &asked)).join(" ")
    };
    assert_eq!(sorted(false), "APP-2 APP-5 APP-1 APP-3 APP-4");
    assert_eq!(sorted(true), "APP-1 APP-5 APP-2 APP-3 APP-4");
}

#[test]
fn the_menu_gets_every_grouping_and_its_words() {
    let (_dir, store) = saved(&[one("1")]);
    let info = read(&store, &grouped(GroupBy::Due)).group;
    assert_eq!(info.text, "Grouped by due date");
    let names: Vec<&str> = info.options.iter().map(|o| o.text.as_str()).collect();
    assert_eq!(
        names,
        [
            "Status", "Assignee", "Reporter", "Epic", "Due date", "Label"
        ]
    );
}

#[test]
fn one_person_has_one_group_also_when_the_saved_names_differ() {
    // A rename in Jira that a delta sync has read for one issue only. The newest copy names the group.
    let newer = person("assignee", "2", "acc-2", "Bo New")
        .f("updated", json!("2027-01-05T10:00:00.000+0000"));
    let (_dir, store) = saved(&[
        person("assignee", "1", "acc-2", "Bo Old"),
        newer,
        person("assignee", "3", "acc-3", "Cy"),
    ]);
    let shown = read(&store, &grouped(GroupBy::Assignee));
    expect(
        &shown,
        &[("Bo New", &["APP-1", "APP-2"]), ("Cy", &["APP-3"])],
    );
}

#[test]
fn a_row_that_is_gone_goes_to_the_closed_group_that_hides_its_issue() {
    let (_dir, store) = saved(&[
        one("1").f("labels", json!(["a", "b"])).done(),
        one("2").f("labels", json!(["b"])).cat("new"),
    ]);
    let row = "label-row:1:group:label:name:a";
    // Another grouping, and the issue's group there is closed.
    assert_eq!(
        selected(
            &store,
            GroupBy::Status,
            Layout::Status,
            row,
            &["status:done:done"]
        ),
        "status:done:done"
    );
    // A sync removed the label, and the issue's other group is closed.
    delta(&store, T2, &[one("1").f("labels", json!(["b"])).done()]);
    assert_eq!(
        selected(
            &store,
            GroupBy::Label,
            Layout::Status,
            row,
            &["group:label:name:b"]
        ),
        "group:label:name:b"
    );
}

#[test]
fn no_label_is_ever_read_as_a_row_of_an_issue() {
    // A label that ends like an issue ID, and one that looks like the row ID of another.
    let (_dir, store) = saved(&[
        one("1").f("labels", json!(["a"])),
        one("2").f("labels", json!(["release/1", "a:1", "a/1"])),
    ]);
    let shown = read(&store, &grouped(GroupBy::Label));
    let mut ids: Vec<&str> = shown.rows.iter().map(|r| r.id.as_str()).collect();
    let all = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), all, "every row has its own ID");
    // A selected group header stays itself, and in the tree it is no issue.
    let header = "group:label:name:release/1";
    assert_eq!(
        selected(&store, GroupBy::Label, Layout::Status, header, &[]),
        header
    );
    let mut asked = query(Layout::Tree);
    asked.selected = Some(header.to_owned());
    asked.selected_index = Some(1);
    assert_eq!(read(&store, &asked).selected_id.as_deref(), Some("2"));
}
