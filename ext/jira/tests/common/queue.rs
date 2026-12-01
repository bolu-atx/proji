//! What the tests of the queue of changes share (story 8.10).
#![allow(dead_code)]

use std::sync::Arc;

use jira::pending::PendingState;
use jira::store::outbox::Outbox;
use jira::sync::engine::Engine;
use jira::sync::engine::writes_actions::Target;
use jira::sync::lock::{SyncLock, try_lock};
use jira::writes_view::{AnswerKind, WriteAnswer};

use super::block_on;

pub fn file(engine: &Engine) -> (std::path::PathBuf, String) {
    let path = engine.store().path();
    let name = path.file_name().unwrap().to_str().unwrap().to_owned();
    (path.parent().unwrap().to_owned(), name)
}

pub fn outbox(engine: &Engine) -> Outbox {
    let (dir, name) = file(engine);
    Outbox::open(&dir, &name, None).unwrap()
}

/// The issue, the state and the message's title of each change, oldest first.
pub fn changes(engine: &Engine) -> Vec<(String, PendingState, String)> {
    let (_, name) = file(engine);
    let loaded = outbox(engine).load(&name, "acc-1").unwrap();
    let row = |row: &jira::store::outbox::Row| {
        let title = row.message.as_ref().map(|m| m.title.clone());
        (
            row.change.issue_id().to_owned(),
            row.change.state(),
            title.unwrap_or_default(),
        )
    };
    loaded.rows.iter().map(row).collect()
}

pub fn states(engine: &Engine) -> Vec<PendingState> {
    changes(engine).into_iter().map(|change| change.1).collect()
}

/// Another process that sends: while this is held, the queue waits.
pub fn block(engine: &Engine) -> SyncLock {
    try_lock(outbox(engine).path()).unwrap().expect("free")
}

pub fn assign(engine: &Arc<Engine>, issue: &str) -> WriteAnswer {
    let answer = block_on(engine.assign(issue.to_owned(), Target::Me));
    assert_eq!(answer.kind, AnswerKind::Queued, "{answer:?}");
    answer
}

/// Makes the thread look at everything again. Cancelling an unknown change changes nothing.
pub fn poke(engine: &Arc<Engine>) {
    block_on(engine.cancel_change("no-such-change".to_owned()));
}

pub fn end(engine: &Engine) {
    engine.stop();
    engine.join_all();
}
