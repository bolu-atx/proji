//! A fake local Jira for moves and ranks (story 8.4), on top of `FakeJira` (which serves the board
//! reads): the three request kinds that move or rank issues, a script of replies, and a log. The
//! fake applies a move to the lists of the board, so later reads show it. Written, not run. It only
//! serves 127.0.0.1.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use jira::moves_view::IssueMoveRequest;
use jira::pending::PendingState;
use jira::store::outbox::{Loaded, Outbox};
use jira::sync::engine::Engine;

use super::fake_boards::{FakeBoard, FakeSprint};
use super::fake_jira::{FakeJira, State};
use super::world::*;
use super::{Recorded, Reply, Server};

/// How much of a move the fake applies to its lists.
#[derive(Clone, Debug)]
pub enum Apply {
    /// Every issue of the request.
    All,
    /// Nothing: the request is refused, or lost before it did anything.
    Nothing,
    /// The first `n` issues of the request (a 207 that only partly worked).
    First(usize),
}

/// What the fake does with the next move request.
#[derive(Clone, Debug)]
pub struct Rule {
    /// 0 means the normal answer (204 for a move and a rank).
    pub status: u16,
    pub apply: Apply,
    pub body: Option<String>,
    pub retry_after: Option<String>,
    pub delay: Duration,
}

impl Rule {
    pub fn ok() -> Self {
        Self {
            status: 0,
            apply: Apply::All,
            body: None,
            retry_after: None,
            delay: Duration::ZERO,
        }
    }
    /// Answers `status` and applies nothing.
    pub fn refuse(status: u16) -> Self {
        Self {
            status,
            apply: Apply::Nothing,
            ..Self::ok()
        }
    }
    /// Applies the move, then answers `status` (a lost or odd reply).
    pub fn applied_but(status: u16) -> Self {
        Self {
            status,
            ..Self::ok()
        }
    }
    /// A 207 with this body that applied the first `n` issues.
    pub fn partial(n: usize, body: &str) -> Self {
        Self {
            status: 207,
            apply: Apply::First(n),
            body: Some(body.to_owned()),
            ..Self::ok()
        }
    }
    pub fn retry_after(mut self, value: &str) -> Self {
        self.retry_after = Some(value.to_owned());
        self
    }
    pub fn slow(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }
}

/// One move request that reached the server.
#[derive(Clone, Debug)]
pub struct Move {
    pub method: String,
    pub path: String,
    pub issues: Vec<String>,
    pub before: Option<String>,
    pub after: Option<String>,
    pub field: Option<Value>,
}

type Spy = Arc<dyn Fn(&Move) + Send + Sync>;

/// The script and the log.
#[derive(Default)]
pub struct Wire {
    rules: Mutex<VecDeque<Rule>>,
    log: Mutex<Vec<Move>>,
    /// Runs when a move request arrives, before it is answered (for example to read the outbox file).
    pub spy: Mutex<Option<Spy>>,
}

impl Wire {
    pub fn script(&self, rule: Rule) {
        self.rules.lock().unwrap().push_back(rule);
    }
    pub fn moves(&self) -> Vec<Move> {
        self.log.lock().unwrap().clone()
    }
    pub fn count(&self) -> usize {
        self.log.lock().unwrap().len()
    }
    fn next(&self) -> Rule {
        self.rules
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(Rule::ok)
    }
}

/// The issue IDs of the first `n` issues of `ids`.
pub fn ids(first: u32, count: u32) -> Vec<String> {
    (first..first + count).map(|n| n.to_string()).collect()
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|id| id.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// Takes `ids` out of every list of every board.
fn remove(state: &mut State, ids: &[String]) {
    for board in &mut state.boards.boards {
        board.backlog.retain(|id| !ids.contains(id));
        for list in board.sprint_issues.values_mut() {
            list.retain(|id| !ids.contains(id));
        }
    }
}

/// Puts `ids` into `list`, next to the anchor if it is in the list, else at the end.
fn put(list: &mut Vec<String>, ids: &[String], before: &Option<String>, after: &Option<String>) {
    let at = match (before, after) {
        (Some(anchor), _) => list.iter().position(|id| id == anchor),
        (_, Some(anchor)) => list.iter().position(|id| id == anchor).map(|n| n + 1),
        _ => None,
    }
    .unwrap_or(list.len());
    for (offset, id) in ids.iter().enumerate() {
        list.insert(at + offset, id.clone());
    }
}

fn apply_move(state: &mut State, request: &Move, take: &[String], target: &str) {
    if take.is_empty() {
        return;
    }
    remove(state, take);
    for board in &mut state.boards.boards {
        let list = match target {
            "backlog" => Some(&mut board.backlog),
            sprint => sprint
                .parse::<u64>()
                .ok()
                .and_then(|id| board.sprint_issues.get_mut(&id)),
        };
        if let Some(list) = list {
            put(list, take, &request.before, &request.after);
            return;
        }
    }
}

/// A rank: the issues go next to the anchor, in the list that holds the anchor.
fn apply_rank(state: &mut State, request: &Move, take: &[String]) {
    let anchor = request.before.clone().or_else(|| request.after.clone());
    let Some(anchor) = anchor else { return };
    remove(state, take);
    for board in &mut state.boards.boards {
        let mut lists: Vec<&mut Vec<String>> = board.sprint_issues.values_mut().collect();
        lists.push(&mut board.backlog);
        for list in lists {
            if list.contains(&anchor) {
                put(list, take, &request.before, &request.after);
                return;
            }
        }
    }
}

/// The handler: the move requests here, everything else to the `FakeJira`.
pub fn handler(
    wire: Arc<Wire>,
    fake: &FakeJira,
) -> impl Fn(&Recorded) -> Reply + Send + Sync + 'static {
    let (state, inner) = (fake.state.clone(), fake.handler());
    move |request| {
        let path = request.path.split('?').next().unwrap_or("").to_owned();
        let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        let kind = match (request.method.as_str(), &parts[..]) {
            ("POST", ["rest", "agile", "1.0", "sprint", id, "issue"]) => Some(id.to_string()),
            ("POST", ["rest", "agile", "1.0", "backlog", _board, "issue"]) => {
                Some("backlog".to_owned())
            }
            ("POST", ["rest", "agile", "1.0", "backlog", "issue"]) => Some("backlog".to_owned()),
            ("PUT", ["rest", "agile", "1.0", "issue", "rank"]) => Some("rank".to_owned()),
            _ => None,
        };
        let Some(target) = kind else {
            return inner(request);
        };
        let body: Value = serde_json::from_str(&request.body).unwrap_or(Value::Null);
        let moved = Move {
            method: request.method.clone(),
            path: path.clone(),
            issues: strings(&body["issues"]),
            before: body["rankBeforeIssue"].as_str().map(str::to_owned),
            after: body["rankAfterIssue"].as_str().map(str::to_owned),
            field: body.get("rankCustomFieldId").cloned(),
        };
        wire.log.lock().unwrap().push(moved.clone());
        let spy = wire.spy.lock().unwrap().clone();
        if let Some(spy) = spy {
            spy(&moved);
        }
        let rule = wire.next();
        let take: Vec<String> = match rule.apply {
            Apply::All => moved.issues.clone(),
            Apply::Nothing => Vec::new(),
            Apply::First(n) => moved.issues.iter().take(n).cloned().collect(),
        };
        {
            let mut state = state.lock().unwrap();
            if target == "rank" {
                apply_rank(&mut state, &moved, &take);
            } else {
                apply_move(&mut state, &moved, &take, &target);
            }
        }
        let mut reply = if rule.status == 0 {
            Reply {
                status: 204,
                headers: vec![],
                body: String::new(),
                delay: Duration::ZERO,
            }
        } else {
            Reply::json(rule.status, rule.body.as_deref().unwrap_or("{}"))
        };
        if let Some(after) = &rule.retry_after {
            reply.headers.push(("Retry-After".into(), after.clone()));
        }
        reply.delay = rule.delay;
        reply
    }
}

/// The body of a 207 with an entry for each `(issue, status)`.
pub fn reply_207(entries: &[(&str, u16)]) -> String {
    let list: Vec<Value> = entries
        .iter()
        .map(|(id, status)| json!({"issueId": id.parse::<u64>().unwrap(), "status": status}))
        .collect();
    json!({"entries": list}).to_string()
}

/// The board of the world: sprint 11 (active), 12 (future) and 10 (closed), the backlog, and the
/// issues that each holds. Board 1 is a scrum board of project APP.
pub fn board_with(sprint_11: &[String], sprint_12: &[String], backlog: &[String]) -> FakeBoard {
    let refs = |list: &[String]| -> Vec<String> { list.to_vec() };
    let mut board = FakeBoard::scrum(1, "APP");
    board.sprints = vec![
        FakeSprint::new(10, "closed").completed("2027-01-01T10:00:00.000+0000"),
        FakeSprint::new(11, "active"),
        FakeSprint::new(12, "future"),
    ];
    board.sprint_issues.insert(10, Vec::new());
    board.sprint_issues.insert(11, refs(sprint_11));
    board.sprint_issues.insert(12, refs(sprint_12));
    board.backlog = refs(backlog);
    board
}

/// A world with `total` issues (IDs 10, 11, ...), board 1 with the given lists, a first full sync
/// done, the move fake, and the engine open with `options`. The server is a test server, so changes
/// are allowed.
pub fn move_world_lists(
    options: jira::sync::engine::Options,
    total: u32,
    sprint_11: &[String],
    sprint_12: &[String],
    backlog: &[String],
) -> (World, jira::sync::open::Opened, Arc<Wire>) {
    let fake = FakeJira::new(&[("1", "APP")]);
    fake.with(|s| {
        s.issues = many("APP", 10, total);
        s.boards.boards = vec![board_with(sprint_11, sprint_12, backlog)];
    });
    let wire = Arc::new(Wire::default());
    let server = Arc::new(Server::start(handler(wire.clone(), &fake)));
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("config")).unwrap();
    let world = World { root, fake, server };
    world.config(super::SITE, &["APP"], None);
    let opened = world.open(options);
    assert_eq!(sync(&opened.engine), jira::sync::engine::Start::Started);
    (world, opened, wire)
}

/// `count` issues (IDs 10, 11, ...): the first `in_backlog` are in the backlog, the rest in sprint
/// 11. Sprint 12 is empty.
pub fn move_world(
    options: jira::sync::engine::Options,
    count: u32,
    in_backlog: u32,
) -> (World, jira::sync::open::Opened, Arc<Wire>) {
    let all = ids(10, count);
    let (backlog, active) = all.split_at(in_backlog as usize);
    move_world_lists(options, count, active, &[], backlog)
}

/// The name of the issue cache file, which the outbox file is named after.
pub fn db_name(engine: &Engine) -> String {
    engine
        .store()
        .path()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned()
}

/// A second connection to the outbox file (the test's own).
pub fn outbox(w: &World, engine: &Engine) -> Outbox {
    Outbox::open(&w.data_dir(), &db_name(engine), None).unwrap()
}

/// Every row of the outbox for the account of the fake.
pub fn rows(w: &World, engine: &Engine) -> Loaded {
    outbox(w, engine).load(&db_name(engine), "acc-1").unwrap()
}

/// The states of the parts of the FIRST row.
pub fn states(w: &World, engine: &Engine) -> Vec<PendingState> {
    rows(w, engine).rows[0]
        .change
        .parts()
        .iter()
        .map(|part| part.state)
        .collect()
}

/// A request to move `issues`, all from `from`, to `to`.
pub fn ask(
    board: u32,
    issues: &[String],
    from: &str,
    to: &str,
    before: Option<&str>,
    after: Option<&str>,
) -> IssueMoveRequest {
    IssueMoveRequest {
        board,
        issues: issues.to_vec(),
        from_places: vec![from.to_owned(); issues.len()],
        to_place: to.to_owned(),
        before: before.map(str::to_owned),
        after: after.map(str::to_owned),
    }
}

/// Fails if any file in the data folder holds the fake token or the account email.
pub fn assert_no_secrets(w: &World) {
    assert_files_clean(&w.data_dir());
}

/// The issue IDs of one list of the fake board, in order: `backlog` or a sprint ID.
pub fn list_of(world: &World, place: &str) -> Vec<String> {
    world.fake.with(|s| {
        let board = &s.boards.boards[0];
        match place {
            "backlog" => board.backlog.clone(),
            sprint => board.sprint_issues[&sprint.parse::<u64>().unwrap()].clone(),
        }
    })
}

/// Queues a move and waits until the queue has finished with it (story 8.10). Returns the answer
/// as the saved row has it: each issue that is not done has the reason that the row keeps, and
/// `requests_sent` counts the groups that may have gone out. A move that was not queued returns its
/// own answer.
pub fn moved(
    engine: &std::sync::Arc<Engine>,
    request: jira::moves_view::IssueMoveRequest,
) -> jira::moves_view::MoveAnswer {
    let answer = super::block_on(engine.move_issues(request));
    settled_move(engine, answer)
}

/// The end of a queued move, as [`moved`] says.
pub fn settled_move(
    engine: &Engine,
    answer: jira::moves_view::MoveAnswer,
) -> jira::moves_view::MoveAnswer {
    use jira::moves_view::{MoveAnswer, MoveOutcome};
    if answer.outcome != MoveOutcome::Queued {
        return answer;
    }
    let local = answer.local_id.clone().expect("a queued move has an ID");
    let name = db_name(engine);
    let path = engine.store().path();
    let outbox = Outbox::open(path.parent().unwrap(), &name, None).unwrap();
    let mut ended = None;
    super::world::wait_for("the queued move to end", || {
        let loaded = outbox.load(&name, "acc-1").unwrap();
        let row = loaded
            .rows
            .into_iter()
            .find(|row| row.change.local_id() == local)
            .expect("the move is saved");
        let waits = row.change.parts().iter().any(|part| {
            matches!(
                part.state,
                PendingState::Queued | PendingState::Saved | PendingState::Sending
            )
        });
        let idle = engine.quit_question().is_none();
        ended = (!waits && idle).then_some(row);
        ended.is_some()
    });
    let row = ended.unwrap();
    let sent = row
        .change
        .parts()
        .chunks(50)
        .filter(|group| {
            group
                .iter()
                .any(|part| !matches!(part.state, PendingState::NotSent | PendingState::Queued))
        })
        .count();
    let parts = row.change.parts();
    let stopped_from = parts
        .iter()
        .position(|part| part.state == PendingState::NotSent);
    let mut settled = MoveAnswer::of_change(&row.change, &[], stopped_from, sent as u32);
    if let Some(message) = &row.message {
        for issue in &mut settled.issues {
            if issue.kind != jira::writes_view::AnswerKind::Done {
                issue.title.clone_from(&message.title);
            }
        }
        // Nothing went out: the reason is the answer, as it was before the queue.
        if sent == 0 {
            settled.title.clone_from(&message.title);
            settled.what_to_do.clone_from(&message.what_to_do);
            settled.screen_name.clone_from(&message.screen_name);
        }
    }
    settled
}
