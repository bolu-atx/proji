//! Helpers for the store tests: issues from JSON, batches, and a dump of every table.
#![allow(dead_code)]

use jira::account::{Account, ProjectInfo};
use jira::issue::{Issue, parse_issue};
use jira::store::Store;
use jira::store::save::{Batch, Step, save};
use jira::sync::kind::Kind;
use rusqlite::types::Value as Sql;
use serde_json::{Value, json};

/// The start date field of the tests.
pub const START: &str = "customfield_10015";

/// An issue in the shape of a search reply, with the fields every test needs.
pub fn json_issue(id: &str, key: &str) -> Value {
    json!({"id": id, "key": key, "fields": {
        "summary": format!("Summary of {key}"),
        "status": {"name": "In Progress", "statusCategory": {"key": "indeterminate"}},
        "issuetype": {"id": "10001", "name": "Story", "hierarchyLevel": 0, "subtask": false},
        "project": {"id": "1", "key": "APP"},
        "labels": [],
        "assignee": null,
        "created": "2027-01-01T10:00:00.000+0000",
        "updated": "2027-01-02T10:00:00.000+0000",
        "issuelinks": []
    }})
}

pub fn parse(value: &Value, field: Option<&str>) -> Issue {
    parse_issue(value, field).unwrap()
}

pub fn issue(id: &str, key: &str) -> Issue {
    parse(&json_issue(id, key), Some(START))
}

/// Sets one field of an issue's `fields` object.
pub fn with(mut value: Value, name: &str, field: Value) -> Value {
    value["fields"][name] = field;
    value
}

/// Removes one field, so that it is absent.
pub fn without(mut value: Value, name: &str) -> Value {
    value["fields"].as_object_mut().unwrap().remove(name);
    value
}

pub fn reference(id: &str, key: &str) -> Value {
    json!({"id": id, "key": key, "fields": {"summary": format!("Link says {key}"),
        "status": {"name": "To Do", "statusCategory": {"key": "new"}}}})
}

pub fn kind() -> Value {
    json!({"id": "10000", "name": "Blocks", "inward": "is blocked by", "outward": "blocks"})
}

/// A link that this issue is the source of.
pub fn out_link(id: &str, other: &str, key: &str) -> Value {
    json!({"id": id, "type": kind(), "outwardIssue": reference(other, key)})
}

/// A link that this issue is the target of.
pub fn in_link(id: &str, other: &str, key: &str) -> Value {
    json!({"id": id, "type": kind(), "inwardIssue": reference(other, key)})
}

/// A batch with no context issues, the account `acc-1` and one project.
pub fn batch(started: &str, issues: Vec<Issue>) -> Batch {
    Batch {
        kind: Kind::Full,
        config_projects: vec!["APP".to_owned()],
        gone: Vec::new(),
        started_at: started.to_owned(),
        finished_at: "2027-01-15T10:05:00Z".to_owned(),
        account: Account {
            account_id: "acc-1".to_owned(),
            display_name: Some("Test User".to_owned()),
        },
        start_field: Some(START.to_owned()),
        projects: vec![ProjectInfo {
            id: "1".to_owned(),
            key: "APP".to_owned(),
            name: Some("App".to_owned()),
        }],
        issues,
        context: Vec::new(),
        unavailable: Vec::new(),
        start_dates: Vec::new(),
        priority_order: None,
        pull_field: None,
    }
}

/// Saves with no hook.
pub fn commit(store: &Store, batch: &Batch) -> jira::store::save::Saved {
    save(store, batch, &mut |_: Step| Ok(())).unwrap()
}

/// Every table, every row, every column, as text. Equal dumps mean equal data.
pub fn dump(store: &Store) -> String {
    let tables = [
        ("sync_state", "id"),
        ("projects", "id"),
        ("issues", "id"),
        ("parent_unavailable", "parent_id"),
        ("links", "id"),
        ("link_targets", "id"),
        ("boards", "id"),
        ("board_lists", "project_key"),
        ("board_projects", "board_id, project_key"),
        ("board_columns", "board_id, position"),
        (
            "board_column_statuses",
            "board_id, column_position, position",
        ),
        ("board_sprints", "board_id, sprint_id"),
        ("board_members", "board_id, list_kind, sprint_id, position"),
        ("board_estimates", "board_id, issue_id"),
        ("board_issues", "id"),
        ("board_links", "issue_id, link_id"),
        ("board_older_done", "board_id, issue_id"),
        ("board_older_reads", "board_id"),
        ("board_older_parents", "board_id, issue_id"),
    ];
    store
        .read(|tx| {
            let mut out = String::new();
            for (table, order) in tables {
                let mut statement =
                    tx.prepare(&format!("SELECT * FROM {table} ORDER BY {order}"))?;
                let columns = statement.column_count();
                let rows = statement.query_map([], |row| {
                    (0..columns)
                        .map(|i| row.get::<_, Sql>(i).map(|v| format!("{v:?}")))
                        .collect::<Result<Vec<_>, _>>()
                })?;
                out.push_str(&format!("[{table}]\n"));
                for row in rows {
                    out.push_str(&row?.join(" | "));
                    out.push('\n');
                }
            }
            Ok(out)
        })
        .unwrap()
}

/// One saved issue, by ID.
pub fn row(store: &Store, id: &str) -> Option<jira::store::read::IssueRow> {
    jira::store::read::snapshot(store)
        .unwrap()
        .issues
        .into_iter()
        .find(|row| row.id == id)
}

/// The IDs of the saved issues, sorted, with `*` after a context issue.
pub fn ids(store: &Store) -> Vec<String> {
    let mut list: Vec<String> = jira::store::read::snapshot(store)
        .unwrap()
        .issues
        .iter()
        .map(|r| format!("{}{}", r.id, if r.is_context { "*" } else { "" }))
        .collect();
    list.sort();
    list
}

/// The saved links as `id:source>target`, sorted.
pub fn links(store: &Store) -> Vec<String> {
    jira::store::read::snapshot(store)
        .unwrap()
        .links
        .iter()
        .map(|l| format!("{}:{}>{}", l.id, l.source.id, l.target.id))
        .collect()
}
