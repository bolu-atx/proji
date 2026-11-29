//! Helpers for the timeline tests: a store filled by the real save code, issues from a builder,
//! prepared timelines and frame requests. NONE OF THE TESTS THAT USE THEM HAS BEEN RUN.
#![allow(dead_code)]

use std::sync::Arc;

use jira::account::ProjectInfo;
use jira::day::Day;
use jira::issue::Issue;
use jira::store::Store;
use jira::timeline_view::{
    FrameRequest, Now, Prepared, Service, TimelineFrame, TimelineQuery, build,
};
use jira::views::filter::Filters;
use serde_json::{Value, json};

use super::batch::*;

pub const T1: &str = "2027-01-15T10:00:00Z";
pub const TODAY: &str = "2027-01-20";

pub fn new_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), "test.sqlite").unwrap();
    (dir, store)
}

pub fn now() -> Now {
    Now {
        day: Day::parse(TODAY).unwrap(),
        ms_left: 3_600_000.0,
    }
}

/// A builder for one issue. `day` makes the creation date (`2027-01-<day>`).
pub struct B(pub Value);

pub fn mk(id: &str, key: &str, day: u32) -> B {
    let mut v = json_issue(id, key);
    v["fields"]["created"] = json!(format!("2027-01-{:02}T10:00:00.000+0000", day.clamp(1, 28)));
    B(v)
}

impl B {
    pub fn parent(mut self, id: &str, key: &str) -> B {
        self.0["fields"]["parent"] = reference(id, key);
        self
    }
    pub fn level(mut self, level: i64, name: &str) -> B {
        self.0["fields"]["issuetype"] =
            json!({"id": "1", "name": name, "hierarchyLevel": level, "subtask": false});
        self
    }
    pub fn no_level(mut self) -> B {
        self.0["fields"]["issuetype"] = json!({"id": "1", "name": "Story", "subtask": false});
        self
    }
    pub fn project(mut self, id: &str, key: &str) -> B {
        self.0["fields"]["project"] = json!({"id": id, "key": key});
        self
    }
    pub fn labels(mut self, labels: &[&str]) -> B {
        self.0["fields"]["labels"] = json!(labels);
        self
    }
    pub fn dates(mut self, start: Option<&str>, due: Option<&str>) -> B {
        self.0["fields"][START] = json!(start);
        self.0["fields"]["duedate"] = json!(due);
        self
    }
    pub fn done(mut self) -> B {
        self.0["fields"]["status"] = json!({"name": "Done", "statusCategory": {"key": "done"}});
        self
    }
    pub fn blocks(mut self, link: &str, other: &str, key: &str) -> B {
        self.0["fields"]["issuelinks"]
            .as_array_mut()
            .unwrap()
            .push(out_link(link, other, key));
        self
    }
    pub fn issue(&self) -> Issue {
        parse(&self.0, Some(START))
    }
}

pub fn save(store: &Store, issues: &[B], context: &[B], unavailable: &[&str]) {
    let mut b = batch(T1, issues.iter().map(B::issue).collect());
    b.context = context.iter().map(B::issue).collect();
    b.unavailable = unavailable.iter().map(|s| (*s).to_owned()).collect();
    b.projects.push(ProjectInfo {
        id: "2".to_owned(),
        key: "OPS".to_owned(),
        name: Some("Operations".to_owned()),
    });
    commit(store, &b);
}

pub fn query(project: &str) -> TimelineQuery {
    TimelineQuery {
        project: project.to_owned(),
        closed: Vec::new(),
        filter_closed: Vec::new(),
        filters: Filters::default(),
        selected: None,
    }
}

pub fn prepare(store: &Store, q: &TimelineQuery) -> Prepared {
    build(store, q, now(), 1).unwrap()
}

pub fn service(prepared: Prepared) -> (Service, u32) {
    let mut service = Service::new(Arc::new(now));
    let number = service.install(prepared).prepared;
    (service, number)
}

pub fn request(prepared: u32, first_row: u32, row_count: u32) -> FrameRequest {
    FrameRequest {
        prepared,
        zoom: "month".to_owned(),
        position: f64::from(Day::parse(TODAY).unwrap().days()) - 30.0,
        width: 800.0,
        pad: 0.0,
        first_row,
        row_count,
        selected: None,
        show_all_blockers: false,
        no_dates_only: false,
    }
}

pub fn frame_ids(frame: &TimelineFrame) -> Vec<&str> {
    frame.rows.iter().map(|row| row.id.as_str()).collect()
}

pub fn visible_ids(prepared: &Prepared) -> Vec<&str> {
    prepared.visible.iter().map(|row| row.id.as_str()).collect()
}

/// The ids of the rows that match a filter: shown and not dimmed.
pub fn matched(prepared: &Prepared) -> Vec<&str> {
    prepared
        .visible
        .iter()
        .filter(|row| !row.dimmed)
        .map(|row| row.id.as_str())
        .collect()
}

pub fn with_filters(project: &str, f: impl FnOnce(&mut Filters)) -> TimelineQuery {
    let mut q = query(project);
    f(&mut q.filters);
    q
}
