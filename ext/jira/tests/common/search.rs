//! Helpers for the story 6.2 tests: a world whose fake Jira also answers the text searches of "Search
//! Jira" with a script that the test sets. Written, not run.
#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use super::fake_jira::{FakeIssue, FakeJira};
use super::world::*;
use super::{Recorded, Reply, Server};

/// What the server does for a text search: it gets the request body.
pub type Script = Arc<Mutex<Box<dyn FnMut(&Value) -> Reply + Send>>>;

/// The bodies of the text searches that reached the server, in order.
pub type Seen = Arc<Mutex<Vec<Value>>>;

/// A world with project `APP` configured, three saved-to-be issues (10, 11, 12) and a text-search
/// script. The sync (`/search/jql` of a project) is the fake's own.
pub fn world(script: impl FnMut(&Value) -> Reply + Send + 'static) -> (World, Script, Seen) {
    let fake = FakeJira::new(&[("1", "APP")]);
    let inner = fake.handler();
    let script: Script = Arc::new(Mutex::new(Box::new(script)));
    let seen: Seen = Arc::default();
    let (run, log) = (script.clone(), seen.clone());
    let server = Arc::new(Server::start(move |request: &Recorded| {
        let is_text = request.method == "POST"
            && request.path.starts_with("/rest/api/3/search/jql")
            && request.body.contains("text ~");
        if !is_text {
            return inner(request);
        }
        let body: Value = serde_json::from_str(&request.body).unwrap_or(Value::Null);
        log.lock().unwrap().push(body.clone());
        (run.lock().unwrap())(&body)
    }));
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("config")).unwrap();
    let w = World { root, fake, server };
    w.config(SITE, &["APP"], None);
    w.fake.with(|s| s.issues = many("APP", 10, 3));
    (w, script, seen)
}

/// Replaces the script.
pub fn set(script: &Script, next: impl FnMut(&Value) -> Reply + Send + 'static) {
    *script.lock().unwrap() = Box::new(next);
}

/// One issue of a search reply.
pub fn found(id: &str) -> Value {
    json!({"id": id, "key": format!("APP-{id}"), "fields": {
        "summary": format!("Found {id}"),
        "status": {"name": "To Do", "statusCategory": {"key": "new"}},
        "project": {"id": "1", "key": "APP"},
        "updated": "2026-11-01T10:00:00.000+0000",
    }})
}

/// A page of a search reply, with an optional token for the next one.
pub fn page(ids: &[&str], next: Option<&str>) -> Reply {
    let issues: Vec<Value> = ids.iter().map(|id| found(id)).collect();
    let mut body = json!({"issues": issues, "isLast": next.is_none()});
    if let Some(token) = next {
        body["nextPageToken"] = json!(token);
    }
    Reply::ok(&body.to_string())
}

/// A reply with a `Retry-After`.
pub fn limited(seconds: u64) -> Reply {
    let mut reply = Reply::json(429, "{}");
    reply
        .headers
        .push(("Retry-After".to_owned(), seconds.to_string()));
    reply
}

/// The tokens a search was asked with, in order (`None` for the first page).
pub fn tokens(seen: &Seen) -> Vec<Option<String>> {
    seen.lock()
        .unwrap()
        .iter()
        .map(|body| body["nextPageToken"].as_str().map(str::to_owned))
        .collect()
}

/// An extra saved issue for the fake: it is saved by the next sync.
pub fn add_issue(w: &World, id: &str) {
    w.fake.with(|s| {
        s.issues
            .push(FakeIssue::new(id, &format!("APP-{id}"), "APP"))
    });
}
