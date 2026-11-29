//! Helpers for the story 4.1 tests: a synced world with a few issues, ADF documents, comments, a
//! recording sleeper and a dump of the details tables. Written, not run.
#![allow(dead_code)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use jira::api::Retry;
use jira::detail_view::DetailsRefresh;
use jira::store::Store;
use jira::sync::engine::details::Mode;
use jira::sync::engine::{Engine, Options, Start};
use jira::sync::open::Opened;
use rusqlite::types::Value as Sql;
use serde_json::{Value, json};

use super::fake_jira::now;
use super::world::*;

/// An ADF document with one paragraph. Use letters, digits and spaces: they need no escape.
pub fn doc(text: &str) -> Value {
    json!({"type": "doc", "version": 1, "content": [
        {"type": "paragraph", "content": [{"type": "text", "text": text}]}]})
}

/// A comment as Jira sends it, with an email that must never be saved.
pub fn comment(id: &str, author: &str, text: &str) -> Value {
    json!({"id": id,
           "author": {"accountId": format!("acc-{author}"), "displayName": author,
                      "emailAddress": "someone@example.org"},
           "created": "2027-01-10T09:30:00.000+0000",
           "updated": "2027-01-10T09:30:00.000+0000",
           "body": doc(text)})
}

/// Sets the description (raw) of one issue in the fake.
pub fn describe(w: &World, id: &str, description: Value) {
    w.fake.with(|s| {
        s.detail_fields
            .entry(id.to_owned())
            .or_default()
            .insert("description".to_owned(), description);
    });
}

/// Sets the comments of one issue in the fake.
pub fn comment_all(w: &World, id: &str, comments: Vec<Value>) {
    w.fake.with(|s| {
        s.comments.insert(id.to_owned(), comments);
    });
}

/// A retry policy whose sleeper only records the waits and returns at once.
pub fn recording_retry() -> (Retry, Arc<Mutex<Vec<Duration>>>) {
    let log: Arc<Mutex<Vec<Duration>>> = Arc::default();
    let mut retry = Retry::standard(Arc::new(now));
    let seen = log.clone();
    retry.sleep = Arc::new(move |wait| {
        seen.lock().unwrap().push(wait);
        Box::pin(async {})
    });
    (retry, log)
}

/// Engine options with the fixed clock and a recording sleeper.
pub fn recording_options() -> (Options, Arc<Mutex<Vec<Duration>>>) {
    let (retry, log) = recording_retry();
    (
        Options {
            retry: Some(retry),
            ..options()
        },
        log,
    )
}

/// A world with three open issues (IDs 10, 11, 12) and one finished full sync, so that an account is
/// saved. The issues have no comments and no description until a test sets them.
pub fn synced(options: Options) -> (World, Opened) {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| s.issues = many("APP", 10, 3));
    let opened = w.open(options);
    assert_eq!(sync(&opened.engine), Start::Started);
    assert!(opened.engine.status().last_failure.is_none());
    (w, opened)
}

/// Refreshes one issue and waits for the answer.
pub fn refresh(engine: &Arc<Engine>, id: &str, mode: Mode) -> DetailsRefresh {
    super::block_on(engine.refresh_details(id.to_owned(), mode))
}

/// The details and comments tables as text.
pub fn dump_details(store: &Store) -> String {
    store
        .read(|tx| {
            let mut out = String::new();
            for (table, order) in [("details", "issue_id"), ("comments", "issue_id, position")] {
                let mut statement =
                    tx.prepare(&format!("SELECT * FROM {table} ORDER BY {order}"))?;
                let columns = statement.column_count();
                let rows = statement.query_map([], |row| {
                    (0..columns)
                        .map(|i| row.get::<_, Sql>(i).map(|v| format!("{v:?}")))
                        .collect::<Result<Vec<_>, _>>()
                })?;
                out.push_str(&format!("[{table}]\n"));
                for row in rows {
                    out.push_str(&row?.join(" | "));
                    out.push('\n');
                }
            }
            Ok(out)
        })
        .unwrap()
}

/// Everything that a details save must not change, and the details too.
pub fn dump_everything(store: &Store) -> String {
    format!("{}{}", super::batch::dump(store), dump_details(store))
}

/// How many requests of a kind the server got: `/issue/<id>?` for the issue, `/comment` for pages.
pub fn issue_requests(w: &World) -> usize {
    w.fake.with(|s| s.detail_requests.len())
}

pub fn comment_requests(w: &World) -> usize {
    w.fake.with(|s| s.comment_requests.len())
}
