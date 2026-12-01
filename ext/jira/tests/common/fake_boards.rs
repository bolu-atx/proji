//! The board routes of the fake Jira (story 7.1): the board list, the configuration, the sprints,
//! and the three issue lists (sprint, backlog), from data that a test can change at any time.
//!
//! The routes follow the public spec read in `handover/session3/reference/jira-spec`: the agile
//! routes page with `startAt`, `maxResults`, `isLast` and `total`; the software routes page with
//! `nextPageToken` and `isLast`. A route that the fake does not know answers 404 (a site with no
//! boards answers 404 for everything: a fixture without boards).
//!
//! Switches: `fail` ("let the nth request whose path holds a text fail, with a status"),
//! `on_request` (a hook that runs before a request is served, to change data BETWEEN two lists),
//! `repeat_on` (a page that repeats its first item, as if items moved while pages were read) and
//! `estimates` (the raw estimate of an issue on one board). `requests` records every board request.
#![allow(dead_code)]

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use serde_json::{Value, json};

use super::Reply;
use super::fake_jira::{State, render};

/// The status ID that the fake gives each category.
pub fn status_id(category: &str) -> &'static str {
    match category {
        "done" => "10002",
        "new" => "10000",
        _ => "10001",
    }
}

/// True for a path of the board routes.
pub fn is_board_path(path: &str) -> bool {
    path.starts_with("/rest/agile/1.0/") || path.starts_with("/rest/software/1.0/")
}

/// One sprint of a fake board. Dates are Jira stamps such as `2027-01-10T09:00:00.000+0000`.
#[derive(Clone)]
pub struct FakeSprint {
    pub id: u64,
    pub name: String,
    pub state: String,
    pub start: Option<String>,
    pub end: Option<String>,
    pub complete: Option<String>,
}

impl FakeSprint {
    pub fn new(id: u64, state: &str) -> Self {
        Self {
            id,
            name: format!("Sprint {id}"),
            state: state.to_owned(),
            start: None,
            end: None,
            complete: None,
        }
    }

    pub fn completed(mut self, stamp: &str) -> Self {
        self.complete = Some(stamp.to_owned());
        self
    }
}

/// `(name, status IDs, min, max)` of one column.
pub type FakeColumn = (String, Vec<String>, Option<u32>, Option<u32>);

/// One fake board.
#[derive(Clone)]
pub struct FakeBoard {
    pub id: u64,
    pub name: String,
    /// `scrum`, `kanban` or `simple`.
    pub kind: String,
    /// The keys of the projects whose list holds this board.
    pub projects: Vec<String>,
    /// `(project ID, key)` of the board's location, if it has one.
    pub location: Option<(String, String)>,
    /// The estimate field ID (`estimation.type` is `field`). `None`: `estimation_type` decides.
    pub estimate: Option<String>,
    /// `none` or `issueCount`, when there is no estimate field.
    pub estimation_type: String,
    /// `(name, status IDs, min, max)` for each column.
    pub columns: Vec<FakeColumn>,
    pub sprints: Vec<FakeSprint>,
    /// The issue IDs of each sprint, in order.
    pub sprint_issues: BTreeMap<u64, Vec<String>>,
    /// The issue IDs of the backlog, in order.
    pub backlog: Vec<String>,
}

impl FakeBoard {
    /// A scrum board listed by `project`, with three columns and no sprints.
    pub fn scrum(id: u64, project: &str) -> Self {
        Self {
            id,
            name: format!("Board {id}"),
            kind: "scrum".to_owned(),
            projects: vec![project.to_owned()],
            location: Some(("10000".to_owned(), project.to_owned())),
            estimate: Some("customfield_10016".to_owned()),
            estimation_type: "none".to_owned(),
            columns: vec![
                ("To Do".to_owned(), vec!["10000".to_owned()], None, None),
                (
                    "In Progress".to_owned(),
                    vec!["10001".to_owned()],
                    None,
                    Some(3),
                ),
                ("Done".to_owned(), vec!["10002".to_owned()], None, None),
            ],
            sprints: Vec::new(),
            sprint_issues: BTreeMap::new(),
            backlog: Vec::new(),
        }
    }

    /// Puts `ids` in sprint `sprint` (which is added if it is not there).
    pub fn with_sprint(mut self, sprint: FakeSprint, ids: &[&str]) -> Self {
        self.sprint_issues
            .insert(sprint.id, ids.iter().map(|id| (*id).to_owned()).collect());
        self.sprints.push(sprint);
        self
    }

    pub fn with_backlog(mut self, ids: &[&str]) -> Self {
        self.backlog = ids.iter().map(|id| (*id).to_owned()).collect();
        self
    }
}

/// "Let a request fail": the first `skip` requests whose path holds `contains` work, then
/// `remaining` of them answer `status`.
#[derive(Clone)]
pub struct BoardFail {
    pub contains: String,
    pub skip: usize,
    pub remaining: u32,
    /// 0: the answer comes too late.
    pub status: u16,
    pub retry_after: Option<String>,
}

/// Runs before a board request is served: `(state, path, index of the request)`.
pub type RequestHook = Arc<dyn Fn(&mut State, &str, usize) + Send + Sync>;

/// The board data and the switches of the fake.
#[derive(Default)]
pub struct BoardsFake {
    /// The search for older done work (story 7.9).
    pub older: super::fake_older::OlderFake,
    pub boards: Vec<FakeBoard>,
    /// The most items a page holds. 0 means 50 (the agile default) and 100 for issue lists.
    pub page_size: usize,
    /// The raw value of the estimate field of an issue on one board: `(board, issue ID)`.
    pub estimates: HashMap<(u64, String), Value>,
    pub fail: Vec<BoardFail>,
    /// The path and query of every board request, in order.
    pub requests: Vec<String>,
    pub on_request: Option<RequestHook>,
    /// A page of a path that holds one of these texts repeats its first item once.
    pub repeat_on: HashSet<String>,
}

impl BoardsFake {
    /// How many requests so far held `text` in their path.
    pub fn count(&self, text: &str) -> usize {
        self.requests.iter().filter(|r| r.contains(text)).count()
    }
}

fn query_of(path: &str) -> HashMap<String, String> {
    path.split_once('?')
        .map(|(_, query)| query)
        .unwrap_or("")
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            (name.to_owned(), decode(value))
        })
        .collect()
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%'
            && at + 2 < bytes.len()
            && let Ok(byte) = u8::from_str_radix(&text[at + 1..at + 3], 16)
        {
            out.push(byte);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn not_found() -> Reply {
    Reply::json(404, r#"{"errorMessages":["Not found"]}"#)
}

/// One page of the agile routes.
fn agile_page(path: &str, values: Vec<Value>, size: usize) -> Reply {
    let query = query_of(path);
    let start: usize = query
        .get("startAt")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let max: usize = query
        .get("maxResults")
        .and_then(|v| v.parse().ok())
        .unwrap_or(50);
    let size = if size == 0 { max } else { size.min(max) };
    let total = values.len();
    let page: Vec<Value> = values.into_iter().skip(start).take(size).collect();
    let last = start + page.len() >= total;
    Reply::ok(
        &json!({"maxResults": size, "startAt": start, "total": total, "isLast": last,
                "values": page})
        .to_string(),
    )
}

fn board_json(board: &FakeBoard) -> Value {
    let mut value = json!({"id": board.id, "name": board.name, "type": board.kind});
    if let Some((id, key)) = &board.location {
        value["location"] =
            json!({"projectId": id, "projectKey": key, "projectName": format!("Project {key}")});
    }
    value
}

fn config_json(board: &FakeBoard) -> Value {
    let columns: Vec<Value> = board
        .columns
        .iter()
        .map(|(name, statuses, min, max)| {
            let mut column = json!({"name": name,
                "statuses": statuses.iter().map(|id| json!({"id": id})).collect::<Vec<_>>()});
            if let Some(min) = min {
                column["min"] = json!(min);
            }
            if let Some(max) = max {
                column["max"] = json!(max);
            }
            column
        })
        .collect();
    let estimation = match &board.estimate {
        Some(field) => {
            json!({"type": "field", "field": {"fieldId": field, "displayName": "Story Points"}})
        }
        None => json!({"type": board.estimation_type}),
    };
    json!({"id": board.id, "name": board.name,
           "columnConfig": {"columns": columns, "constraintType": "issueCount"},
           "estimation": estimation, "ranking": {"rankCustomFieldId": 10019}})
}

fn sprint_json(sprint: &FakeSprint, board: u64) -> Value {
    let mut value = json!({"id": sprint.id, "name": sprint.name, "state": sprint.state,
                           "originBoardId": board});
    for (name, stamp) in [
        ("startDate", &sprint.start),
        ("endDate", &sprint.end),
        ("completeDate", &sprint.complete),
    ] {
        if let Some(stamp) = stamp {
            value[name] = json!(stamp);
        }
    }
    value
}

/// One page of an issue list. The token is the offset of the next page as text.
fn issue_page(state: &State, board: u64, path: &str, ids: &[String], repeat: bool) -> Reply {
    let query = query_of(path);
    let wanted: HashSet<String> = query
        .get("fields")
        .map(|list| list.split(',').map(str::to_owned).collect())
        .unwrap_or_default();
    let start: usize = query
        .get("nextPageToken")
        .and_then(|token| token.strip_prefix('p'))
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    let max: usize = query
        .get("maxResults")
        .and_then(|v| v.parse().ok())
        .unwrap_or(100);
    let size = match state.boards.page_size {
        0 => max,
        n => n.min(max),
    };
    let mut page: Vec<&String> = ids.iter().skip(start).take(size).collect();
    let last = start + page.len() >= ids.len();
    if repeat
        && start > 0
        && let Some(first) = ids.first()
    {
        page.insert(0, first);
    }
    let mut issues: Vec<Value> = Vec::new();
    for id in page {
        let Some(issue) = state.issues.iter().find(|issue| &issue.id == id) else {
            continue;
        };
        let mut rendered = render(state, issue, &wanted);
        if let Some(value) = state.boards.estimates.get(&(board, id.clone())) {
            for field in &wanted {
                if field.starts_with("customfield_") {
                    rendered["fields"][field] = value.clone();
                }
            }
        }
        issues.push(rendered);
    }
    let mut reply = json!({"issues": issues, "isLast": last});
    if !last {
        reply["nextPageToken"] = json!(format!("p{}", start + size));
    }
    Reply::ok(&reply.to_string())
}

/// Answers one board request.
pub fn reply(state: &mut State, full_path: &str) -> Reply {
    let index = state.boards.requests.len();
    state.boards.requests.push(full_path.to_owned());
    if let Some(hook) = state.boards.on_request.clone() {
        hook(state, full_path, index);
    }
    for rule in &mut state.boards.fail {
        if rule.remaining > 0 && full_path.contains(&rule.contains) {
            if rule.skip > 0 {
                rule.skip -= 1;
                continue;
            }
            rule.remaining -= 1;
            if rule.status == 0 {
                // Longer than the time limit of the tests: the request times out.
                return Reply::ok("{}").slow(std::time::Duration::from_secs(6));
            }
            let mut reply = Reply::json(rule.status, "{}");
            if let Some(after) = &rule.retry_after {
                reply.headers.push(("Retry-After".into(), after.clone()));
            }
            return reply;
        }
    }
    let path = full_path.split('?').next().unwrap_or("");
    let query = query_of(full_path);
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let repeat = state
        .boards
        .repeat_on
        .iter()
        .any(|text| full_path.contains(text));
    let size = state.boards.page_size;
    // /rest/agile/1.0/board
    if parts[..] == ["rest", "agile", "1.0", "board"] {
        let key = query.get("projectKeyOrId").cloned().unwrap_or_default();
        let values: Vec<Value> = state
            .boards
            .boards
            .iter()
            .filter(|board| board.projects.contains(&key))
            .map(board_json)
            .collect();
        return agile_page(full_path, values, size);
    }
    let board_id = parts.get(4).and_then(|id| id.parse::<u64>().ok());
    let Some(board) = board_id.and_then(|id| state.boards.boards.iter().find(|b| b.id == id))
    else {
        return not_found();
    };
    match (parts.get(1).copied(), &parts[5..]) {
        (Some("agile"), ["configuration"]) => Reply::ok(&config_json(board).to_string()),
        (Some("agile"), ["sprint"]) => {
            let states: Vec<String> = query
                .get("state")
                .map(|list| list.split(',').map(str::to_owned).collect())
                .unwrap_or_default();
            let values: Vec<Value> = board
                .sprints
                .iter()
                .filter(|sprint| states.contains(&sprint.state))
                .map(|sprint| sprint_json(sprint, board.id))
                .collect();
            agile_page(full_path, values, size)
        }
        (Some("software"), ["sprint", sprint, "issue"]) => {
            let Some(ids) = sprint
                .parse::<u64>()
                .ok()
                .and_then(|id| board.sprint_issues.get(&id))
            else {
                return not_found();
            };
            issue_page(state, board.id, full_path, ids, repeat)
        }
        (Some("software"), ["backlog"]) => {
            issue_page(state, board.id, full_path, &board.backlog.clone(), repeat)
        }
        _ => not_found(),
    }
}
