//! A small fake Jira for the sync tests. It answers `myself`, `project/<KEY>`, the paged search
//! and the bulk fetch from data that a test can change at any time.
//!
//! The search checks the WHOLE JQL: the project, the filter (open, or became Done within the last
//! N minutes of the fixed test time) and the order (`created`, then `key`). A JQL in any other
//! form is answered with 400 and recorded in `unknown_jql`: a test must assert that it is empty.
#![allow(dead_code)]

use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};

use super::{Recorded, Reply};

/// The fixed "now" of the sync tests, in seconds since the epoch.
pub const NOW_SECS: u64 = 1_800_000_000;
/// One day in seconds.
pub const DAY: u64 = 86_400;

/// The fixed "now".
pub fn now() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(NOW_SECS)
}

/// `days` days before now, in seconds since the epoch.
pub fn days_ago(days: u64) -> u64 {
    NOW_SECS - days * DAY
}

/// A Jira time stamp for `secs`: `2027-01-15T10:00:00.000+0000`.
pub fn jira_stamp(secs: u64) -> String {
    chrono::DateTime::from_timestamp(i64::try_from(secs).unwrap(), 0)
        .unwrap()
        .format("%Y-%m-%dT%H:%M:%S.000+0000")
        .to_string()
}

/// Our own form of a time stamp (what the store keeps): `2027-01-15T10:00:00Z`.
pub fn utc_stamp(secs: u64) -> String {
    chrono::DateTime::from_timestamp(i64::try_from(secs).unwrap(), 0)
        .unwrap()
        .format("%Y-%m-%dT%H:%M:%SZ")
        .to_string()
}

/// One fake issue.
#[derive(Clone)]
pub struct FakeIssue {
    pub id: String,
    pub key: String,
    pub project: String,
    /// `new`, `indeterminate` or `done`.
    pub category: String,
    /// When the status category last changed.
    pub changed: u64,
    pub created: u64,
    pub updated: u64,
    pub summary: String,
    pub parent: Option<String>,
    /// Replaces the `parent` field as it is (for `null` or a broken value).
    pub parent_json: Option<Value>,
    /// `None`: the field is absent. `Some(Value::Null)`: null.
    pub due: Option<Value>,
    /// Start fields by field ID. A field that is not here is absent.
    pub start: BTreeMap<String, Value>,
    pub labels: Vec<String>,
    pub assignee: Option<(String, String)>,
    /// Replaces `issuelinks` as it is.
    pub links_json: Option<Value>,
}

impl FakeIssue {
    /// An open issue created and changed a day ago.
    pub fn new(id: &str, key: &str, project: &str) -> Self {
        Self {
            id: id.to_owned(),
            key: key.to_owned(),
            project: project.to_owned(),
            category: "indeterminate".to_owned(),
            changed: days_ago(1),
            created: days_ago(1),
            updated: days_ago(1),
            summary: format!("Issue {key}"),
            parent: None,
            parent_json: None,
            due: None,
            start: BTreeMap::new(),
            labels: Vec::new(),
            assignee: None,
            links_json: None,
        }
    }

    pub fn closed_days_ago(mut self, days: u64) -> Self {
        self.category = "done".to_owned();
        self.changed = days_ago(days);
        self
    }

    pub fn created_days_ago(mut self, days: u64) -> Self {
        self.created = days_ago(days);
        self
    }

    pub fn parent(mut self, id: &str) -> Self {
        self.parent = Some(id.to_owned());
        self
    }
}

/// One link: `from` is the source (its outward text applies).
#[derive(Clone)]
pub struct FakeLink {
    pub id: String,
    pub type_name: String,
    pub from: String,
    pub to: String,
}

/// What runs after each served page: `(state, project, page index)`.
pub type PageHook = Arc<dyn Fn(&mut State, &str, usize) + Send + Sync>;

/// The data and the switches of the fake.
pub struct State {
    pub account_id: String,
    /// `(id, key)` of each project that exists.
    pub projects: Vec<(String, String)>,
    pub issues: Vec<FakeIssue>,
    pub links: Vec<FakeLink>,
    pub page_size: usize,
    /// Fail with status 500 on this page (counting from 0) of the search of this project.
    pub fail_page: Option<(String, usize)>,
    /// Fail the lookup of this project with status 500.
    pub fail_project: Option<String>,
    /// IDs that a bulk fetch leaves out with no error.
    pub bulk_not_found: HashSet<String>,
    /// IDs that a bulk fetch reports in `issueErrors`.
    pub bulk_failed: HashSet<String>,
    /// Makes every search reply wait.
    pub slow_search: Option<Duration>,
    /// Runs after each served page: `(state, project, page index)`.
    pub after_page: Option<PageHook>,
    /// Every JQL that was understood, in order.
    pub jqls: Vec<String>,
    /// Every JQL that was not understood.
    pub unknown_jql: Vec<String>,
    /// The IDs of each bulk fetch request.
    pub bulk_requests: Vec<Vec<String>>,
    /// The `fields` of each search request.
    pub search_fields: Vec<Vec<String>>,
    /// How many search requests were served.
    pub searches: usize,
    /// The fake's own time, in seconds since the epoch. A search keeps the issues that became
    /// Done within the last N minutes of THIS time. A test moves it to slide the window.
    pub now_secs: u64,
    /// The minutes of each JQL that was understood.
    pub minutes: Vec<u64>,
}

/// The fake. Clone it to share the data with the server.
#[derive(Clone)]
pub struct FakeJira {
    pub state: Arc<Mutex<State>>,
}

impl FakeJira {
    /// A fake with projects `(id, key)`.
    pub fn new(projects: &[(&str, &str)]) -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                account_id: "acc-1".to_owned(),
                projects: projects
                    .iter()
                    .map(|(id, key)| ((*id).to_owned(), (*key).to_owned()))
                    .collect(),
                issues: Vec::new(),
                links: Vec::new(),
                page_size: 100,
                fail_page: None,
                fail_project: None,
                bulk_not_found: HashSet::new(),
                bulk_failed: HashSet::new(),
                slow_search: None,
                after_page: None,
                jqls: Vec::new(),
                unknown_jql: Vec::new(),
                bulk_requests: Vec::new(),
                search_fields: Vec::new(),
                searches: 0,
                now_secs: NOW_SECS,
                minutes: Vec::new(),
            })),
        }
    }

    /// Changes the data.
    pub fn with<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        f(&mut self.state.lock().unwrap())
    }

    /// The handler for `Server::start`.
    pub fn handler(&self) -> impl Fn(&Recorded) -> Reply + Send + Sync + 'static {
        let state = self.state.clone();
        move |request| {
            let path = request.path.split('?').next().unwrap_or("");
            let mut state = state.lock().unwrap();
            let body: Value = serde_json::from_str(&request.body).unwrap_or(Value::Null);
            match (request.method.as_str(), path) {
                ("GET", "/rest/api/3/myself") => Reply::ok(
                    &json!({"accountId": state.account_id, "displayName": "Test User"}).to_string(),
                ),
                ("POST", "/rest/api/3/search/jql") => search(&mut state, &body),
                ("POST", "/rest/api/3/issue/bulkfetch") => bulk(&mut state, &body),
                ("GET", _) if path.starts_with("/rest/api/3/project/") => {
                    let key = &path["/rest/api/3/project/".len()..];
                    if state.fail_project.as_deref() == Some(key) {
                        return Reply::json(500, "{}");
                    }
                    match state.projects.iter().find(|(_, k)| k == key) {
                        Some((id, key)) => Reply::ok(
                            &json!({"id": id, "key": key, "name": format!("Project {key}")})
                                .to_string(),
                        ),
                        None => Reply::json(404, r#"{"errorMessages":["No project"]}"#),
                    }
                }
                _ => Reply::json(404, "{}"),
            }
        }
    }
}

fn status_name(category: &str) -> &'static str {
    match category {
        "done" => "Done",
        "new" => "To Do",
        _ => "In Progress",
    }
}

fn short(issue: &FakeIssue) -> Value {
    json!({"id": issue.id, "key": issue.key, "fields": {
        "summary": issue.summary,
        "status": {"name": status_name(&issue.category),
                   "statusCategory": {"key": issue.category}},
        "issuetype": {"id": "10001", "name": "Story", "hierarchyLevel": 0, "subtask": false},
    }})
}

fn render(state: &State, issue: &FakeIssue, wanted: &HashSet<String>) -> Value {
    let project_id = state
        .projects
        .iter()
        .find(|(_, key)| *key == issue.project)
        .map_or("0", |(id, _)| id.as_str());
    let mut fields = serde_json::Map::new();
    fields.insert("summary".into(), json!(issue.summary));
    fields.insert("status".into(), short(issue)["fields"]["status"].clone());
    fields.insert(
        "issuetype".into(),
        short(issue)["fields"]["issuetype"].clone(),
    );
    fields.insert(
        "project".into(),
        json!({"id": project_id, "key": issue.project}),
    );
    fields.insert("labels".into(), json!(issue.labels));
    fields.insert(
        "assignee".into(),
        match &issue.assignee {
            Some((id, name)) => json!({"accountId": id, "displayName": name}),
            None => Value::Null,
        },
    );
    fields.insert("created".into(), json!(jira_stamp(issue.created)));
    fields.insert("updated".into(), json!(jira_stamp(issue.updated)));
    if let Some(due) = &issue.due {
        fields.insert("duedate".into(), due.clone());
    }
    for (field, value) in &issue.start {
        fields.insert(field.clone(), value.clone());
    }
    if let Some(json) = &issue.parent_json {
        fields.insert("parent".into(), json.clone());
    } else if let Some(parent) = &issue.parent {
        match state.issues.iter().find(|other| &other.id == parent) {
            Some(other) => fields.insert("parent".into(), short(other)),
            None => fields.insert(
                "parent".into(),
                json!({"id": parent, "key": format!("GONE-{parent}")}),
            ),
        };
    }
    let links = match &issue.links_json {
        Some(json) => json.clone(),
        None => {
            let mut list = Vec::new();
            for link in &state.links {
                let kind = json!({"id": "10000", "name": link.type_name,
                                  "inward": format!("is {} by", link.type_name),
                                  "outward": link.type_name.to_lowercase()});
                if link.from == issue.id {
                    if let Some(other) = state.issues.iter().find(|i| i.id == link.to) {
                        list.push(
                            json!({"id": link.id, "type": kind, "outwardIssue": short(other)}),
                        );
                    } else {
                        list.push(json!({"id": link.id, "type": kind,
                                         "outwardIssue": {"id": link.to, "key": format!("FAR-{}", link.to)}}));
                    }
                } else if link.to == issue.id {
                    if let Some(other) = state.issues.iter().find(|i| i.id == link.from) {
                        list.push(
                            json!({"id": link.id, "type": kind, "inwardIssue": short(other)}),
                        );
                    } else {
                        list.push(json!({"id": link.id, "type": kind,
                                         "inwardIssue": {"id": link.from, "key": format!("FAR-{}", link.from)}}));
                    }
                }
            }
            Value::Array(list)
        }
    };
    fields.insert("issuelinks".into(), links);
    if !wanted.is_empty() {
        fields.retain(|name, _| wanted.contains(name));
    }
    json!({"id": issue.id, "key": issue.key, "fields": fields})
}

fn wanted_fields(body: &Value) -> Vec<String> {
    body.get("fields")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// The least minutes that a full sync sends: 90 days plus the margin of 60 minutes.
pub const MIN_MINUTES: u64 = 90 * 24 * 60 + 60;

/// `(project key, minutes)` of the one JQL form that a full sync sends. The window must hold the
/// 90 days and the margin: fewer minutes is not the sync's JQL.
fn parse_jql(jql: &str) -> Option<(String, u64)> {
    let rest = jql.strip_prefix("project = \"")?;
    let (key, rest) = rest.split_once('"')?;
    let rest =
        rest.strip_prefix(" AND (statusCategory != Done OR statusCategoryChangedDate >= \"-")?;
    let (minutes, rest) = rest.split_once("m\")")?;
    if rest != " ORDER BY created ASC, key ASC" {
        return None;
    }
    let minutes: u64 = minutes.parse().ok()?;
    (minutes >= MIN_MINUTES).then(|| (key.to_owned(), minutes))
}

fn search(state: &mut State, body: &Value) -> Reply {
    let jql = body
        .get("jql")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let Some((project, minutes)) = parse_jql(&jql) else {
        state.unknown_jql.push(jql);
        return Reply::json(400, r#"{"errorMessages":["unknown JQL"]}"#);
    };
    state.jqls.push(jql);
    state.minutes.push(minutes);
    state.searches += 1;
    let wanted_list = wanted_fields(body);
    state.search_fields.push(wanted_list.clone());
    let wanted: HashSet<String> = wanted_list.into_iter().collect();
    let cutoff = state.now_secs.saturating_sub(minutes * 60);
    let mut found: Vec<&FakeIssue> = state
        .issues
        .iter()
        .filter(|i| i.project == project && (i.category != "done" || i.changed >= cutoff))
        .collect();
    found.sort_by(|a, b| (a.created, &a.key).cmp(&(b.created, &b.key)));
    let size = state.page_size;
    let offset = match body.get("nextPageToken").and_then(Value::as_str) {
        None => 0,
        Some(token) => match token
            .strip_prefix('o')
            .and_then(|n| n.parse::<usize>().ok())
        {
            Some(offset) => offset,
            None => return Reply::json(400, "{}"),
        },
    };
    let page_index = offset / size;
    if state.fail_page == Some((project.clone(), page_index)) {
        return Reply::json(500, "{}");
    }
    let chunk: Vec<Value> = found
        .iter()
        .skip(offset)
        .take(size)
        .map(|issue| render(state, issue, &wanted))
        .collect();
    let more = offset + size < found.len();
    let mut reply = json!({"issues": chunk, "isLast": !more});
    if more {
        reply["nextPageToken"] = json!(format!("o{}", offset + size));
    }
    let delay = state.slow_search;
    let hook = state.after_page.clone();
    if let Some(hook) = hook {
        hook(state, &project, page_index);
    }
    let mut out = Reply::ok(&reply.to_string());
    if let Some(delay) = delay {
        out = out.slow(delay);
    }
    out
}

fn bulk(state: &mut State, body: &Value) -> Reply {
    let ids: Vec<String> = body
        .get("issueIdsOrKeys")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    if ids.len() > 100 {
        return Reply::json(400, "{}");
    }
    state.bulk_requests.push(ids.clone());
    let wanted: HashSet<String> = wanted_fields(body).into_iter().collect();
    let mut issues: Vec<(u64, Value)> = Vec::new();
    let mut errors: Vec<Value> = Vec::new();
    for id in &ids {
        if state.bulk_failed.contains(id) {
            errors.push(json!({"id": id, "errorMessage": "try again later"}));
            continue;
        }
        if state.bulk_not_found.contains(id) {
            continue;
        }
        if let Some(issue) = state.issues.iter().find(|i| &i.id == id) {
            issues.push((id.parse().unwrap_or(0), render(state, issue, &wanted)));
        }
    }
    issues.sort_by_key(|(id, _)| *id);
    let issues: Vec<Value> = issues.into_iter().map(|(_, v)| v).collect();
    Reply::ok(&json!({"issues": issues, "issueErrors": errors}).to_string())
}
