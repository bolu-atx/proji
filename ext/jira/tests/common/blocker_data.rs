//! Test data for the blocker stories (4.5): issues with links, saved by the real save code, and read through
//! the real view code. Shared by `views_blockers.rs` and `views_blockers_tree.rs`.

use jira::account::ProjectInfo;
use jira::issue::Issue;
use jira::store::Store;
use jira::store::save::Batch;
use jira::sync::kind::Kind;
use jira::views::{
    Layout, ViewQuery, ViewRead, ViewRow, filter::Filters, read_view, sort::SortKey,
};
use serde_json::{Value, json};

use super::batch::*;

pub const T1: &str = "2027-01-15T10:00:00Z";
pub const T2: &str = "2027-01-15T11:00:00Z";
pub const YEAR: i32 = 2027;

pub fn new_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), "test.sqlite").unwrap();
    (dir, store)
}

/// A reference to another issue inside a link. `cat` is the status category the link says: `None` leaves the
/// status out. `key` is left out when `None`.
pub fn reference_to(id: &str, key: Option<&str>, cat: Option<&str>) -> Value {
    let mut v = json!({"id": id, "fields": {"summary": "From a link"}});
    if let Some(key) = key {
        v["key"] = json!(key);
    }
    if let Some(cat) = cat {
        v["fields"]["status"] = json!({"name": "S", "statusCategory": {"key": cat}});
    }
    v
}

pub fn kind_named(name: &str) -> Value {
    json!({"id": "10000", "name": name, "inward": "is blocked by", "outward": "blocks"})
}

/// One issue, with links added by `blocks` and `blocked_by`.
pub struct B(pub Value);

pub fn mk(id: &str, key: &str, day: u32) -> B {
    let mut v = json_issue(id, key);
    v["fields"]["created"] = json!(format!("2027-01-{day:02}T10:00:00.000+0000"));
    v["fields"]["updated"] = json!(format!("2027-01-{day:02}T11:00:00.000+0000"));
    B(v)
}

impl B {
    pub fn f(mut self, name: &str, value: Value) -> B {
        self.0["fields"][name] = value;
        self
    }
    pub fn cat(self, category: &str) -> B {
        self.f(
            "status",
            json!({"name": category, "statusCategory": {"key": category}}),
        )
    }
    pub fn done(self) -> B {
        self.cat("done")
    }
    /// A status with no category, and one with a category that is not one of the three.
    pub fn no_category(self) -> B {
        self.f("status", json!({"name": "Odd"}))
    }
    pub fn odd_category(self) -> B {
        self.f(
            "status",
            json!({"name": "Odd", "statusCategory": {"key": "weird"}}),
        )
    }
    pub fn parent(self, id: &str, key: &str) -> B {
        self.f("parent", reference(id, key))
    }
    pub fn project(self, id: &str, key: &str) -> B {
        self.f("project", json!({"id": id, "key": key}))
    }
    pub fn label(self, label: &str) -> B {
        self.f("labels", json!([label]))
    }
    pub fn who(self, account: &str) -> B {
        self.f(
            "assignee",
            json!({"accountId": account, "displayName": account}),
        )
    }
    pub fn link(mut self, link: Value) -> B {
        self.0["fields"]["issuelinks"]
            .as_array_mut()
            .unwrap()
            .push(link);
        self
    }
    /// This issue blocks `other` (a link of type Blocks, this issue is the source).
    pub fn blocks(self, link: &str, other: &str, key: &str, cat: Option<&str>) -> B {
        let r = reference_to(other, Some(key), cat);
        self.link(json!({"id": link, "type": kind_named("Blocks"), "outwardIssue": r}))
    }
    /// `other` blocks this issue (this issue is the target).
    pub fn blocked_by(self, link: &str, other: &str, key: &str, cat: Option<&str>) -> B {
        let r = reference_to(other, Some(key), cat);
        self.link(json!({"id": link, "type": kind_named("Blocks"), "inwardIssue": r}))
    }
    /// Like `blocked_by`, with a link type of another name.
    pub fn related(self, link: &str, kind: &str, other: &str, key: &str) -> B {
        let r = reference_to(other, Some(key), Some("new"));
        self.link(json!({"id": link, "type": kind_named(kind), "inwardIssue": r}))
    }
    pub fn issue(&self) -> Issue {
        parse(&self.0, Some(START))
    }
}

pub fn full_batch(issues: &[B], context: &[B]) -> Batch {
    let mut b = batch(T1, issues.iter().map(B::issue).collect());
    b.context = context.iter().map(B::issue).collect();
    b.projects.push(ProjectInfo {
        id: "2".into(),
        key: "OPS".into(),
        name: Some("Operations".into()),
    });
    b
}

pub fn save_all(store: &Store, issues: &[B]) {
    commit(store, &full_batch(issues, &[]));
}

pub fn delta(store: &Store, started: &str, issues: &[B]) {
    let mut b = batch(started, issues.iter().map(B::issue).collect());
    b.kind = Kind::Delta;
    b.projects = Vec::new();
    b.config_projects = Vec::new();
    commit(store, &b);
}

pub fn query(layout: Layout) -> ViewQuery {
    ViewQuery {
        view: "all".to_owned(),
        layout,
        group: jira::views::groups::GroupBy::Status,
        closed: Vec::new(),
        sort: SortKey::Created,
        reverse: false,
        filters: Filters::default(),
        filter_closed: Vec::new(),
        selected: None,
        selected_index: None,
    }
}

pub fn blocked_only(layout: Layout, ids: &[&str]) -> ViewQuery {
    ViewQuery {
        filters: Filters {
            blocked: ids.iter().map(|s| (*s).to_owned()).collect(),
            ..Filters::default()
        },
        ..query(layout)
    }
}

pub fn closed(ids: &[&str]) -> ViewQuery {
    ViewQuery {
        closed: ids.iter().map(|s| (*s).to_owned()).collect(),
        ..query(Layout::Tree)
    }
}

pub fn shown() -> jira::sync::clock::Shown {
    jira::sync::clock::Shown {
        now: std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_800_000_000),
        mono: std::time::Duration::ZERO,
        zone: jira::sync::clock::fixed_zone(2 * 3600),
    }
}

pub fn read(store: &Store, q: &ViewQuery) -> ViewRead {
    read_view(store, q, YEAR, &shown()).unwrap()
}

pub fn row<'a>(read: &'a ViewRead, id: &str) -> &'a ViewRow {
    read.rows
        .iter()
        .find(|r| r.id == id)
        .unwrap_or_else(|| panic!("no row {id}"))
}

pub fn tip(m: &Option<jira::views::blocks::Marker>) -> &str {
    m.as_ref().map_or("", |m| m.tip.as_str())
}

pub fn keys(r: &ViewRead) -> Vec<&str> {
    r.rows
        .iter()
        .filter(|row| !row.key.is_empty())
        .map(|row| row.key.as_str())
        .collect()
}

/// No marker of any kind on the row.
pub fn bare(r: &ViewRow) -> bool {
    r.blocked.is_none()
        && r.blocked_unknown.is_none()
        && r.blocking.is_none()
        && r.below_blocked.is_none()
}
