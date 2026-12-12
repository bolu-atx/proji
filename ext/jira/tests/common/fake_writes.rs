//! A fake local Jira for the change flows (stories 8.1 to 8.3), on top of `FakeJira`: the allowed
//! changes, the three write requests, the assignable people, and a script of replies. Every write
//! is logged. The fake applies a write to the `FakeJira` state, so later reads show it. Written,
//! not run. Never talks to a real site: it only serves 127.0.0.1.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use super::fake_jira::{FakeJira, NOW_SECS, State, jira_stamp};
use super::world::*;
use super::{Recorded, Reply, Server};

/// What the fake does with the next write request.
#[derive(Clone, Debug)]
pub struct Rule {
    pub status: u16,
    /// True: the write is applied to the fake's data. False: it is validated and ignored.
    pub apply: bool,
    pub retry_after: Option<String>,
    pub location: Option<String>,
    pub delay: Duration,
}

impl Rule {
    /// The normal answer: it works.
    pub fn ok() -> Self {
        Self {
            status: 0,
            apply: true,
            retry_after: None,
            location: None,
            delay: Duration::ZERO,
        }
    }
    /// Answers `status` and applies nothing.
    pub fn refuse(status: u16) -> Self {
        Self {
            status,
            apply: false,
            ..Self::ok()
        }
    }
    /// Applies the write, then answers `status` (a lost or odd reply).
    pub fn applied_but(status: u16) -> Self {
        Self {
            status,
            apply: true,
            ..Self::ok()
        }
    }
    pub fn retry_after(mut self, value: &str) -> Self {
        self.retry_after = Some(value.to_owned());
        self
    }
    pub fn redirect(location: &str) -> Self {
        Self {
            status: 307,
            apply: false,
            location: Some(location.to_owned()),
            ..Self::ok()
        }
    }
    /// Applies the write and answers late: with the client timeout shorter, "no reply".
    pub fn slow(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }
}

/// The wire: the script, the log of writes and the data for the reads.
#[derive(Default)]
pub struct Wire {
    rules: Mutex<VecDeque<Rule>>,
    log: Mutex<Vec<String>>,
    /// The bodies of the issue edits (labels), in order.
    pub edits: Mutex<Vec<String>>,
    /// The people for the assignable search, as Jira sends them.
    pub people: Mutex<Vec<Value>>,
    /// The allowed changes, as Jira sends them.
    pub transitions: Mutex<Option<Value>>,
    next_comment: Mutex<u32>,
    /// The next read of the allowed changes: its status (0: the normal answer) and its delay.
    pub next_transitions: Mutex<Option<(u16, Duration)>>,
    /// Delays for the next people searches, one for each request (zero when the list is empty).
    pub people_delays: Mutex<VecDeque<Duration>>,
}

/// The standard allowed changes: 21 leads to Done (no fields), 31 to In Progress (no fields), 41
/// needs a screen, 51 is not available.
pub fn standard_transitions() -> Value {
    let done = json!({"id": "10002", "name": "Done", "statusCategory": {"key": "done"}});
    let doing =
        json!({"id": "10001", "name": "In Progress", "statusCategory": {"key": "indeterminate"}});
    json!({"transitions": [
        {"id": "21", "name": "Finish", "isAvailable": true, "hasScreen": false, "to": done, "fields": {}},
        {"id": "31", "name": "Start", "isAvailable": true, "hasScreen": false, "to": doing, "fields": {}},
        {"id": "41", "name": "Review", "isAvailable": true, "hasScreen": true, "to": doing, "fields": {}},
        {"id": "51", "name": "Block", "isAvailable": false, "hasScreen": false, "to": doing, "fields": {}}]})
}

impl Wire {
    /// The next write request gets this rule (after the ones before it).
    pub fn script(&self, rule: Rule) {
        self.rules.lock().unwrap().push_back(rule);
    }

    /// The writes that reached the server, as `METHOD path`, in order.
    pub fn writes(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }

    pub fn write_count(&self) -> usize {
        self.log.lock().unwrap().len()
    }

    fn next(&self) -> Rule {
        self.rules
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(Rule::ok)
    }

    fn answer(&self, rule: &Rule, success: Reply) -> Reply {
        let mut reply = if rule.status == 0 {
            success
        } else {
            Reply::json(rule.status, "{}")
        };
        if let Some(after) = &rule.retry_after {
            reply.headers.push(("Retry-After".into(), after.clone()));
        }
        if let Some(to) = &rule.location {
            reply.headers.push(("Location".into(), to.clone()));
        }
        reply.delay = rule.delay;
        reply
    }
}

fn issue_id(path: &str) -> String {
    path.split('/').nth(5).unwrap_or_default().to_owned()
}

/// `/rest/api/3/issue/{id}` with nothing after the ID.
fn is_issue_path(path: &str) -> bool {
    path.strip_prefix("/rest/api/3/issue/")
        .is_some_and(|rest| !rest.is_empty() && !rest.contains('/'))
}

/// Applies `update.labels` as Jira does: adds and removes, never a whole list.
fn apply_labels(labels: &mut Vec<String>, body: &Value) {
    for op in body["update"]["labels"].as_array().into_iter().flatten() {
        if let Some(add) = op["add"].as_str()
            && !labels.iter().any(|label| label == add)
        {
            labels.push(add.to_owned());
        }
        if let Some(remove) = op["remove"].as_str() {
            labels.retain(|label| label != remove);
        }
    }
}

/// Applies a parent edit as the spec describes it: `fields.parent` by ID sets it, and
/// `update.parent` with `set.none` clears it (story 8.12).
fn apply_parent(parent: &mut Option<String>, body: &Value) {
    if let Some(id) = body["fields"]["parent"]["id"].as_str() {
        *parent = Some(id.to_owned());
    }
    if body["update"]["parent"][0]["set"]["none"] == json!(true) {
        *parent = None;
    }
}

fn apply_status(state: &mut State, id: &str, transition: &str) {
    let category = if transition == "21" {
        "done"
    } else {
        "indeterminate"
    };
    if let Some(issue) = state.issues.iter_mut().find(|i| i.id == id) {
        issue.category = category.to_owned();
        issue.updated = NOW_SECS;
        issue.changed = NOW_SECS;
    }
}

/// The handler: writes and their reads here, everything else to the `FakeJira`.
pub fn handler(
    wire: Arc<Wire>,
    fake: &FakeJira,
) -> impl Fn(&Recorded) -> Reply + Send + Sync + 'static {
    let (state, inner) = (fake.state.clone(), fake.handler());
    move |request| {
        let path = request.path.split('?').next().unwrap_or("").to_owned();
        let body: Value = serde_json::from_str(&request.body).unwrap_or(Value::Null);
        match (request.method.as_str(), path.as_str()) {
            ("GET", p) if p.ends_with("/transitions") => {
                let next = wire.next_transitions.lock().unwrap().take();
                let (status, delay) = next.unwrap_or_default();
                let list = wire.transitions.lock().unwrap().clone();
                let normal = Reply::ok(&list.unwrap_or_else(standard_transitions).to_string());
                let reply = match status {
                    0 => normal,
                    status => Reply::json(status, "{}"),
                };
                reply.slow(delay)
            }
            ("GET", "/rest/api/3/user/assignable/search") => {
                let people = wire.people.lock().unwrap().clone();
                let delay = wire
                    .people_delays
                    .lock()
                    .unwrap()
                    .pop_front()
                    .unwrap_or_default();
                Reply::ok(&Value::Array(people).to_string()).slow(delay)
            }
            ("POST", p) if p.ends_with("/transitions") => {
                wire.log.lock().unwrap().push(format!("POST {path}"));
                let rule = wire.next();
                if rule.apply {
                    let id = body["transition"]["id"].as_str().unwrap_or("").to_owned();
                    apply_status(&mut state.lock().unwrap(), &issue_id(&path), &id);
                }
                wire.answer(
                    &rule,
                    Reply {
                        status: 204,
                        headers: vec![],
                        body: String::new(),
                        delay: Duration::ZERO,
                    },
                )
            }
            ("PUT", p) if is_issue_path(p) => {
                wire.log.lock().unwrap().push(format!("PUT {path}"));
                wire.edits.lock().unwrap().push(request.body.clone());
                let rule = wire.next();
                if rule.apply {
                    let mut state = state.lock().unwrap();
                    if let Some(issue) = state.issues.iter_mut().find(|i| i.id == issue_id(&path)) {
                        apply_labels(&mut issue.labels, &body);
                        apply_parent(&mut issue.parent, &body);
                        issue.updated = NOW_SECS;
                    }
                }
                wire.answer(
                    &rule,
                    Reply {
                        status: 204,
                        headers: vec![],
                        body: String::new(),
                        delay: Duration::ZERO,
                    },
                )
            }
            ("PUT", p) if p.ends_with("/assignee") => {
                wire.log.lock().unwrap().push(format!("PUT {path}"));
                let rule = wire.next();
                if rule.apply {
                    let who = body["accountId"].as_str().map(str::to_owned);
                    let people = wire.people.lock().unwrap().clone();
                    let mut state = state.lock().unwrap();
                    if let Some(issue) = state.issues.iter_mut().find(|i| i.id == issue_id(&path)) {
                        issue.assignee = who.map(|id| {
                            let name = people
                                .iter()
                                .find(|p| p["accountId"] == id.as_str())
                                .and_then(|p| p["displayName"].as_str())
                                .unwrap_or("Test User")
                                .to_owned();
                            (id, name)
                        });
                        issue.updated = NOW_SECS;
                    }
                }
                wire.answer(
                    &rule,
                    Reply {
                        status: 204,
                        headers: vec![],
                        body: String::new(),
                        delay: Duration::ZERO,
                    },
                )
            }
            ("POST", p) if p.ends_with("/comment") => {
                wire.log.lock().unwrap().push(format!("POST {path}"));
                let rule = wire.next();
                let id = {
                    let mut next = wire.next_comment.lock().unwrap();
                    *next += 1;
                    6000 + *next
                };
                if rule.apply {
                    let comment = json!({"id": id.to_string(),
                        "author": {"accountId": "acc-1", "displayName": "Test User"},
                        "created": jira_stamp(NOW_SECS), "updated": jira_stamp(NOW_SECS),
                        "body": body["body"]});
                    state
                        .lock()
                        .unwrap()
                        .comments
                        .entry(issue_id(&path))
                        .or_default()
                        .push(comment);
                }
                wire.answer(
                    &rule,
                    Reply::json(201, &json!({"id": id.to_string()}).to_string()),
                )
            }
            _ => inner(request),
        }
    }
}

/// A world with three open issues (10, 11, 12), the write fake, a first full sync done, and the
/// engine open with `options`. The server is a test server, so changes are allowed.
pub fn write_world(
    options: jira::sync::engine::Options,
) -> (World, jira::sync::open::Opened, Arc<Wire>) {
    write_world_with(options, many("APP", 10, 3))
}

/// [`write_world`] with these issues in project APP.
pub fn write_world_with(
    options: jira::sync::engine::Options,
    issues: Vec<super::fake_jira::FakeIssue>,
) -> (World, jira::sync::open::Opened, Arc<Wire>) {
    let fake = FakeJira::new(&[("1", "APP")]);
    fake.with(|s| s.issues = issues);
    let wire = Arc::new(Wire::default());
    *wire.people.lock().unwrap() = vec![
        json!({"accountId": "acc-ana1", "displayName": "Ana Ruiz", "active": true}),
        json!({"accountId": "acc-ana2", "displayName": "Ana Ruiz", "active": true}),
        json!({"accountId": "acc-bob", "displayName": "Bob Old", "active": false}),
    ];
    let server = Arc::new(Server::start(handler(wire.clone(), &fake)));
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("config")).unwrap();
    let world = World { root, fake, server };
    world.config(super::SITE, &["APP"], None);
    let opened = world.open(options);
    assert_eq!(sync(&opened.engine), jira::sync::engine::Start::Started);
    (world, opened, wire)
}

/// Fails if any file in the data folder holds the fake token or the account email.
pub fn assert_no_secrets(world: &World) {
    assert_files_clean(&world.data_dir());
}

/// Waits until a queued change has ended, and gives its end as the answer. Any other answer comes
/// back as it is. The sending is the real one, on the queue's own thread.
pub fn settled(
    engine: &jira::sync::engine::Engine,
    answer: jira::writes_view::WriteAnswer,
) -> jira::writes_view::WriteAnswer {
    use jira::pending::PendingState;
    use jira::writes_view::{AnswerKind, WriteAnswer};
    if answer.kind != AnswerKind::Queued {
        return answer;
    }
    let local = answer.local_id.clone().expect("a queued change has an ID");
    let path = engine.store().path();
    let name = path.file_name().unwrap().to_str().unwrap();
    let outbox = jira::store::outbox::Outbox::open(path.parent().unwrap(), name, None).unwrap();
    let mut ended = None;
    wait_for("the queued change to end", || {
        let loaded = outbox.load(name, "acc-1").unwrap();
        let row = loaded
            .rows
            .into_iter()
            .find(|row| row.change.local_id() == local)
            .expect("the change is saved");
        let waits = matches!(
            row.change.state(),
            PendingState::Queued | PendingState::Saved | PendingState::Sending
        );
        ended = (!waits).then_some(row);
        ended.is_some()
    });
    let row = ended.unwrap();
    let (title, what_to_do) = row
        .message
        .map(|m| (m.title, m.what_to_do))
        .unwrap_or_default();
    WriteAnswer {
        kind: jira::moves_view::kind_of(row.change.state()),
        screen_name: title.clone(),
        title,
        what_to_do,
        ..answer
    }
}
