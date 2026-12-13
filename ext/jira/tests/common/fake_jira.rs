//! A small fake Jira for the sync tests. It answers `myself`, `project/<KEY>`, the paged search
//! and the bulk fetch from data that a test can change at any time.
//!
//! The search checks the WHOLE JQL: the project, the filter (open, or became Done within the last
//! N minutes of the fixed test time), for a delta also `updated >= "-Dm"`, and the order (`created`,
//! then `key`). A JQL in any other form is answered with 400 and recorded in `unknown_jql`: a test
//! must assert that it is empty.
//!
//! Switches: `hidden`, `search_copy`, `fail_next` ("fail N times, then work", also with `Retry-After`)
//! and `bulk_extra_*`. Boards (story 7.1) are in `fake_boards.rs`.
#![allow(dead_code)]

use super::fake_jql::{Parsed, parse_jql};
use std::collections::{BTreeMap, HashMap, HashSet};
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
    /// The `priority` field as it is. `None`: the field is absent. `Some(Value::Null)`: null.
    pub priority_json: Option<Value>,
    /// The `fixVersions` field as it is. `None`: the field is absent.
    pub versions_json: Option<Value>,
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
            priority_json: None,
            versions_json: None,
        }
    }

    /// Sets the priority to `{id, name}`.
    pub fn priority(mut self, id: &str, name: &str) -> Self {
        self.priority_json = Some(json!({"id": id, "name": name}));
        self
    }

    /// Sets the fix versions to `(id, name)` pairs.
    pub fn versions(mut self, versions: &[(&str, &str)]) -> Self {
        self.versions_json = Some(Value::Array(
            versions
                .iter()
                .map(|(id, name)| json!({"id": id, "name": name}))
                .collect(),
        ));
        self
    }
}

impl FakeIssue {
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

/// "Fail N times, then work", for one kind of request: `myself`, `project`, `search` or `bulk`.
#[derive(Clone)]
pub struct FailRule {
    pub kind: String,
    /// How many more requests fail.
    pub remaining: u32,
    pub status: u16,
    /// The `Retry-After` header to send, as text.
    pub retry_after: Option<String>,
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
    /// The `updated` minutes of each delta JQL.
    pub delta_minutes: Vec<u64>,
    /// IDs that the search never returns, while bulk fetch still finds them (a search that is out of
    /// date, or an issue that moved between pages).
    pub hidden: HashSet<String>,
    /// For these IDs the search shows this copy, not the real issue (a change that search does not
    /// show yet).
    pub search_copy: HashMap<String, FakeIssue>,
    /// Requests that fail a number of times, in order. The first rule of the kind that is not used
    /// up applies.
    pub fail_next: Vec<FailRule>,
    /// An issue that a bulk fetch also returns, which was not asked for.
    pub bulk_extra_issue: Option<String>,
    /// An ID that a bulk fetch also names in `issueErrors`, which was not asked for.
    pub bulk_extra_error: Option<String>,
    /// The `fields` of each bulk fetch request.
    pub bulk_fields: Vec<Vec<String>>,
    /// Leave `statuscategorychangedate` out of every reply, also when it is asked for.
    pub omit_category_date: bool,
    /// IDs of issues whose reply has no `project`.
    pub omit_project: HashSet<String>,
    // ---- story 4.1: `GET /issue/{id}` and `GET /issue/{id}/comment` ----
    /// Extra raw fields for the issue reply by issue ID (`description`, `priority`, `reporter`,
    /// `fixVersions`, ...). They are added after the normal fields and only if asked for.
    pub detail_fields: HashMap<String, serde_json::Map<String, Value>>,
    /// The raw comments of an issue by issue ID, oldest first.
    pub comments: HashMap<String, Vec<Value>>,
    /// The most comments a page holds (Jira may send fewer than `maxResults`).
    pub comment_page: usize,
    /// Fail the comment request that starts here (`startAt`) with this status.
    pub fail_comment_at: Option<(usize, u16)>,
    /// Makes the issue reply wait.
    pub slow_detail: Option<Duration>,
    /// Makes every comment reply wait.
    pub slow_comments: Option<Duration>,
    /// Answers the issue request for another ID than the one asked for.
    pub detail_wrong_id: Option<String>,
    /// The path and query of every issue request, in order.
    pub detail_requests: Vec<String>,
    /// The path and query of every comment request, in order.
    pub comment_requests: Vec<String>,
    /// The pull requests of each issue ID, as dev-status entries (`fake_devstatus.rs`).
    pub pull_requests: BTreeMap<String, Vec<Value>>,
    /// The path and query of every dev-status request, in order.
    pub devstatus_requests: Vec<String>,
    /// Query names of a details request that the fake does not know. A test asserts this is empty.
    pub unknown_queries: Vec<String>,
    /// The site's priorities, in the order that `priority/search` lists them. `None`: the route
    /// answers 404 (a site where the read is not possible).
    pub priorities: Option<Vec<(String, String)>>,
    /// Makes `priority/search` fail with this status.
    pub priorities_status: Option<u16>,
    /// Priorities per page of `priority/search`.
    pub priority_page_size: usize,
    /// The query of each `priority/search` request, without the path.
    pub priority_requests: Vec<String>,
    /// Boards, sprints and their lists (story 7.1), see `fake_boards.rs`.
    pub boards: super::fake_boards::BoardsFake,
    /// The reply of `GET /rest/api/3/field` (story 6.11). An issue's Development value goes in its `start` map.
    pub fields: Value,
    /// A delay before the field list's reply.
    pub slow_fields: Option<Duration>,
    /// How many field list requests arrived (counted before any delay).
    pub fields_asked: u32,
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
                delta_minutes: Vec::new(),
                hidden: HashSet::new(),
                search_copy: HashMap::new(),
                fail_next: Vec::new(),
                bulk_extra_issue: None,
                bulk_extra_error: None,
                bulk_fields: Vec::new(),
                omit_category_date: false,
                omit_project: HashSet::new(),
                detail_fields: HashMap::new(),
                comments: HashMap::new(),
                comment_page: 100,
                fail_comment_at: None,
                slow_detail: None,
                slow_comments: None,
                detail_wrong_id: None,
                detail_requests: Vec::new(),
                comment_requests: Vec::new(),
                pull_requests: BTreeMap::new(),
                devstatus_requests: Vec::new(),
                unknown_queries: Vec::new(),
                priorities: None,
                priorities_status: None,
                priority_page_size: 100,
                priority_requests: Vec::new(),
                boards: Default::default(),
                fields: json!([]),
                slow_fields: None,
                fields_asked: 0,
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
            let kind = match (request.method.as_str(), path) {
                ("GET", "/rest/api/3/myself") => "myself",
                ("POST", "/rest/api/3/search/jql") => "search",
                ("POST", "/rest/api/3/issue/bulkfetch") => "bulk",
                ("GET", _) if path.starts_with("/rest/api/3/project/") => "project",
                ("GET", _)
                    if path.starts_with("/rest/api/3/issue/") && path.ends_with("/comment") =>
                {
                    "comments"
                }
                ("GET", _) if path.starts_with("/rest/api/3/issue/") => "detail",
                ("GET", "/rest/api/3/priority/search") => "priorities",
                ("GET", _) if super::fake_devstatus::is_path(path) => "devstatus",
                _ => "",
            };
            if let Some(rule) = state
                .fail_next
                .iter_mut()
                .find(|rule| rule.kind == kind && rule.remaining > 0)
            {
                rule.remaining -= 1;
                let mut reply = Reply::json(rule.status, "{}");
                if let Some(after) = &rule.retry_after {
                    reply.headers.push(("Retry-After".into(), after.clone()));
                }
                return reply;
            }
            match (request.method.as_str(), path) {
                ("GET", "/rest/api/3/myself") => Reply::ok(
                    &json!({"accountId": state.account_id, "displayName": "Test User"}).to_string(),
                ),
                ("POST", "/rest/api/3/search/jql") => search(&mut state, &body),
                ("POST", "/rest/api/3/issue/bulkfetch") => bulk(&mut state, &body),
                ("GET", "/rest/api/3/field") => {
                    state.fields_asked += 1;
                    let reply = Reply::ok(&state.fields.to_string());
                    match state.slow_fields {
                        Some(delay) => reply.slow(delay),
                        None => reply,
                    }
                }
                ("GET", "/rest/api/3/priority/search") => {
                    priorities(&mut state, request.path.split_once('?').map_or("", |p| p.1))
                }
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
                ("GET", _) if super::fake_boards::is_board_path(path) => {
                    super::fake_boards::reply(&mut state, &request.path)
                }
                ("GET", _) if kind == "comments" => comments_reply(&mut state, &request.path),
                ("GET", _) if kind == "detail" => detail_reply(&mut state, &request.path),
                ("GET", _) if kind == "devstatus" => {
                    super::fake_devstatus::reply(&mut state, &request.path)
                }
                _ => Reply::json(404, "{}"),
            }
        }
    }
}

/// The query of a path as `(name, value)` pairs. Values are not decoded: the client sends plain ones.
fn query_of(path: &str) -> Vec<(String, String)> {
    path.split_once('?')
        .map(|(_, query)| query)
        .unwrap_or("")
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            (name.to_owned(), value.to_owned())
        })
        .collect()
}

/// `GET /rest/api/3/issue/{id}?fields=a,b,c`. The only query name is `fields`.
fn detail_reply(state: &mut State, full_path: &str) -> Reply {
    state.detail_requests.push(full_path.to_owned());
    let path = full_path.split('?').next().unwrap_or("");
    let id = &path["/rest/api/3/issue/".len()..];
    let query = query_of(full_path);
    for (name, _) in &query {
        if name != "fields" {
            state.unknown_queries.push(name.clone());
            return Reply::json(400, r#"{"errorMessages":["unknown query"]}"#);
        }
    }
    let wanted: HashSet<String> = query
        .iter()
        .find(|(name, _)| name == "fields")
        .map(|(_, value)| value.split(',').map(str::to_owned).collect())
        .unwrap_or_default();
    let Some(issue) = state.issues.iter().find(|i| i.id == id) else {
        return Reply::json(404, r#"{"errorMessages":["Issue does not exist"]}"#);
    };
    let mut reply = render(state, issue, &wanted);
    if let Some(extra) = state.detail_fields.get(id) {
        for (name, value) in extra {
            if wanted.contains(name) {
                reply["fields"][name] = value.clone();
            }
        }
    }
    if let Some(other) = &state.detail_wrong_id {
        reply["id"] = json!(other);
    }
    let mut out = Reply::ok(&reply.to_string());
    if let Some(delay) = state.slow_detail {
        out = out.slow(delay);
    }
    out
}

/// `GET /rest/api/3/issue/{id}/comment?startAt=N&maxResults=M&orderBy=created`.
fn comments_reply(state: &mut State, full_path: &str) -> Reply {
    state.comment_requests.push(full_path.to_owned());
    let path = full_path.split('?').next().unwrap_or("");
    let id = path["/rest/api/3/issue/".len()..].trim_end_matches("/comment");
    let (mut start, mut max, mut order) = (None, None, None);
    for (name, value) in query_of(full_path) {
        match name.as_str() {
            "startAt" => start = value.parse::<usize>().ok(),
            "maxResults" => max = value.parse::<usize>().ok(),
            "orderBy" => order = Some(value),
            _ => {
                state.unknown_queries.push(name);
                return Reply::json(400, r#"{"errorMessages":["unknown query"]}"#);
            }
        }
    }
    let (Some(start), Some(max)) = (start, max) else {
        return Reply::json(400, "{}");
    };
    if order.as_deref() != Some("created") {
        return Reply::json(400, "{}");
    }
    if !state.issues.iter().any(|i| i.id == id) {
        return Reply::json(404, r#"{"errorMessages":["Issue does not exist"]}"#);
    }
    if let Some((at, status)) = state.fail_comment_at
        && at == start
    {
        return Reply::json(status, "{}");
    }
    let all = state.comments.get(id).cloned().unwrap_or_default();
    let size = max.min(state.comment_page);
    let page: Vec<Value> = all.iter().skip(start).take(size).cloned().collect();
    let reply = json!({"startAt": start, "maxResults": size, "total": all.len(), "comments": page});
    let mut out = Reply::ok(&reply.to_string());
    if let Some(delay) = state.slow_comments {
        out = out.slow(delay);
    }
    out
}

fn status_name(category: &str) -> &'static str {
    match category {
        "done" => "Done",
        "new" => "To Do",
        _ => "In Progress",
    }
}

pub fn short(issue: &FakeIssue) -> Value {
    json!({"id": issue.id, "key": issue.key, "fields": {
        "summary": issue.summary,
        "status": {"id": super::fake_boards::status_id(&issue.category), "name": status_name(&issue.category),
                   "statusCategory": {"key": issue.category}},
        "issuetype": {"id": "10001", "name": "Story", "hierarchyLevel": super::fake_older::level(&issue.id), "subtask": false},
    }})
}

pub fn render(state: &State, issue: &FakeIssue, wanted: &HashSet<String>) -> Value {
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
    fields.insert(
        "statuscategorychangedate".into(),
        json!(jira_stamp(issue.changed)),
    );
    fields.insert("created".into(), json!(jira_stamp(issue.created)));
    fields.insert("updated".into(), json!(jira_stamp(issue.updated)));
    if let Some(due) = &issue.due {
        fields.insert("duedate".into(), due.clone());
    }
    if let Some(priority) = &issue.priority_json {
        fields.insert("priority".into(), priority.clone());
    }
    if let Some(versions) = &issue.versions_json {
        fields.insert("fixVersions".into(), versions.clone());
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
    if state.omit_category_date {
        fields.remove("statuscategorychangedate");
    }
    if state.omit_project.contains(&issue.id) {
        fields.remove("project");
    }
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

fn search(state: &mut State, body: &Value) -> Reply {
    let jql = body
        .get("jql")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    if let Some(reply) = super::fake_older::answer(state, &jql, body) {
        return reply;
    }
    let Some(Parsed {
        project,
        minutes,
        delta,
    }) = parse_jql(&jql)
    else {
        state.unknown_jql.push(jql);
        return Reply::json(400, r#"{"errorMessages":["unknown JQL"]}"#);
    };
    state.jqls.push(jql);
    state.minutes.push(minutes);
    if let Some(delta) = delta {
        state.delta_minutes.push(delta);
    }
    let updated_from = delta.map(|d| state.now_secs.saturating_sub(d * 60));
    state.searches += 1;
    let wanted_list = wanted_fields(body);
    state.search_fields.push(wanted_list.clone());
    let wanted: HashSet<String> = wanted_list.into_iter().collect();
    let cutoff = state.now_secs.saturating_sub(minutes * 60);
    let mut found: Vec<&FakeIssue> = state
        .issues
        .iter()
        .filter(|i| !state.hidden.contains(&i.id))
        .map(|i| state.search_copy.get(&i.id).unwrap_or(i))
        .filter(|i| i.project == project && (i.category != "done" || i.changed >= cutoff))
        .filter(|i| updated_from.is_none_or(|from| i.updated >= from))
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
    state.bulk_fields.push(wanted_fields(body));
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
    if let Some(id) = state.bulk_extra_issue.clone()
        && let Some(issue) = state.issues.iter().find(|i| i.id == id)
    {
        issues.push((id.parse().unwrap_or(0), render(state, issue, &wanted)));
    }
    if let Some(id) = state.bulk_extra_error.clone() {
        errors.push(json!({"id": id, "errorMessage": "not asked for"}));
    }
    issues.sort_by_key(|(id, _)| *id);
    let issues: Vec<Value> = issues.into_iter().map(|(_, v)| v).collect();
    Reply::ok(&json!({"issues": issues, "issueErrors": errors}).to_string())
}

/// `GET /rest/api/3/priority/search?startAt=N&maxResults=M`. Only these two names, each once, are
/// understood: any other query is a 400.
fn priorities(state: &mut State, query: &str) -> Reply {
    state.priority_requests.push(query.to_owned());
    if let Some(status) = state.priorities_status {
        return Reply::json(status, "{}");
    }
    let Some(list) = state.priorities.clone() else {
        return Reply::json(404, "{}");
    };
    let mut start: Option<usize> = None;
    let mut max: Option<usize> = None;
    for pair in query.split('&') {
        match pair.split_once('=') {
            Some(("startAt", v)) if start.is_none() => start = v.parse().ok(),
            Some(("maxResults", v)) if max.is_none() => max = v.parse().ok(),
            _ => return Reply::json(400, r#"{"errorMessages":["unknown query"]}"#),
        }
    }
    let (Some(start), Some(max)) = (start, max) else {
        return Reply::json(400, "{}");
    };
    let size = max.min(state.priority_page_size);
    let page: Vec<Value> = list
        .iter()
        .skip(start)
        .take(size)
        .map(|(id, name)| json!({"id": id, "name": name}))
        .collect();
    Reply::ok(
        &json!({"values": page, "startAt": start, "maxResults": size,
                "total": list.len(), "isLast": start + size >= list.len()})
        .to_string(),
    )
}
