//! The search for older done work (story 7.9), as the fake Jira answers it. It checks the WHOLE JQL:
//! any other text goes on to the sync's own check, which refuses it.
#![allow(dead_code)]

use std::collections::HashSet;

use serde_json::{Value, json};

use super::Reply;
use super::fake_jira::{FakeIssue, State, render};

/// The data and the switches.
#[derive(Default)]
pub struct OlderFake {
    /// The JQL of each request, in order.
    pub jqls: Vec<String>,
    /// The `fields` of each request.
    pub fields: Vec<Value>,
    /// The issues on one page. 0 means 100.
    pub page_size: usize,
    /// Fails this request (counted from 0) and every later one with this status, so that a retry
    /// fails too. A 429 has a `Retry-After` of 60 seconds.
    pub fail: Option<(usize, u16)>,
    /// A search whose JQL holds this text is answered too late: it times out.
    pub late: Option<String>,
    /// Replaces the `parent` of each issue in the replies.
    pub parent: Option<Value>,
    /// Runs at each request, before its answer.
    pub hook: Option<std::sync::Arc<dyn Fn() + Send + Sync>>,
}

/// An issue's level: IDs from 5000 are epics, IDs from 7000 are subtasks. The rest are base issues.
pub fn level(id: &str) -> i32 {
    match id.parse::<u32>() {
        Ok(5000..=5999) => 1,
        Ok(7000..=7999) => -1,
        _ => 0,
    }
}

struct Asked {
    projects: Vec<String>,
    parents: Vec<String>,
    minutes: u64,
}

fn parse(jql: &str) -> Option<Asked> {
    let rest = jql.strip_prefix("project in (")?;
    let (projects, rest) = rest.split_once(") AND parent in (")?;
    let (parents, rest) =
        rest.split_once(") AND statusCategory = Done AND statusCategoryChangedDate < \"-")?;
    let minutes = rest.strip_suffix("m\" ORDER BY created ASC, key ASC")?;
    let project = |text: &str| {
        let inner = text.strip_prefix('"')?.strip_suffix('"')?;
        Some(inner.to_owned())
    };
    let parent = |text: &str| text.parse::<u64>().ok().map(|_| text.to_owned());
    Some(Asked {
        projects: projects.split(", ").map(project).collect::<Option<_>>()?,
        parents: parents.split(", ").map(parent).collect::<Option<_>>()?,
        minutes: minutes.parse().ok()?,
    })
}

/// The reply, or `None` if this is not the search for older done work.
pub fn answer(state: &mut State, jql: &str, body: &Value) -> Option<Reply> {
    let asked = parse(jql).filter(|asked| (1..=100).contains(&asked.parents.len()))?;
    let number = state.boards.older.jqls.len();
    state.boards.older.jqls.push(jql.to_owned());
    state.boards.older.fields.push(body["fields"].clone());
    if let Some(hook) = state.boards.older.hook.clone() {
        hook();
    }
    let late = state.boards.older.late.as_ref();
    if late.is_some_and(|text| jql.contains(text.as_str())) {
        return Some(Reply::ok("{}").slow(std::time::Duration::from_secs(6)));
    }
    if let Some((_, status)) = state.boards.older.fail.filter(|(at, _)| *at <= number) {
        let mut reply = Reply::json(status, "{}");
        if status == 429 {
            reply.headers.push(("Retry-After".into(), "60".into()));
        }
        return Some(reply);
    }
    let before = state.now_secs.saturating_sub(asked.minutes * 60);
    let mut found: Vec<&FakeIssue> = state
        .issues
        .iter()
        .filter(|one| asked.projects.contains(&one.project))
        .filter(|one| {
            one.parent
                .as_ref()
                .is_some_and(|id| asked.parents.contains(id))
        })
        .filter(|one| one.category == "done" && one.changed < before)
        .collect();
    found.sort_by(|a, b| (a.created, &a.key).cmp(&(b.created, &b.key)));
    let size = match state.boards.older.page_size {
        0 => 100,
        size => size,
    };
    let start = match body.get("nextPageToken").and_then(Value::as_str) {
        None => 0,
        Some(token) => token.strip_prefix("old").and_then(|n| n.parse().ok())?,
    };
    let wanted: HashSet<String> = ["parent", "issuetype", "status"]
        .map(str::to_owned)
        .into_iter()
        .collect();
    let issues: Vec<Value> = found
        .iter()
        .skip(start)
        .take(size)
        .map(|one| {
            let mut issue = render(state, one, &wanted);
            if let Some(parent) = &state.boards.older.parent {
                issue["fields"]["parent"] = parent.clone();
            }
            issue
        })
        .collect();
    let more = start + size < found.len();
    let mut reply = json!({"issues": issues, "isLast": !more});
    if more {
        reply["nextPageToken"] = json!(format!("old{}", start + size));
    }
    Some(Reply::ok(&reply.to_string()))
}
