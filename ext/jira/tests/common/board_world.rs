//! A test world with boards (story 7.1): the issues of project APP, issues that only boards know
//! (project BRD), three boards, and helpers to sync, want and refresh. None of the tests that use
//! it has been run.
#![allow(dead_code)]

use std::sync::Arc;

use jira::boards_view::{BoardRefresh, BoardRefreshOutcome};
use jira::store::Store;
use jira::store::boards::read::BoardRaw;
use jira::sync::engine::Engine;
use jira::sync::open::Opened;
use serde_json::json;

use super::fake_boards::{FakeBoard, FakeSprint};
use super::fake_jira::{FakeIssue, days_ago};
use super::world::{Moving, World, fake_world, many, moving_options, sync};

/// The field of the board's estimate in the fake.
pub const FIELD: &str = "customfield_10016";

/// Issues APP-1 to APP-4 (project APP, synced), and BRD-1 to BRD-3 (project BRD, on boards only).
/// Board 1 (scrum): sprint 11 (active) with 1, 2 and 901; sprint 12 (future) with 3; sprint 10
/// (closed) with 902; the backlog with 4 and 903. Board 2 is kanban. Board 3 is an empty scrum
/// board. Estimates on board 1: issue 1 is 3, issue 2 is null, issue 901 is 0, issue 3 is text.
pub fn scene() -> (World, Moving) {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        s.issues = many("APP", 1, 4);
        for (id, key) in [("901", "BRD-1"), ("902", "BRD-2"), ("903", "BRD-3")] {
            let mut issue = FakeIssue::new(id, key, "BRD");
            issue.created = days_ago(100);
            s.issues.push(issue);
        }
        let mut one = FakeBoard::scrum(1, "APP")
            .with_sprint(FakeSprint::new(11, "active"), &["1", "2", "901"])
            .with_sprint(FakeSprint::new(12, "future"), &["3"])
            .with_sprint(
                FakeSprint::new(10, "closed").completed("2027-01-01T10:00:00.000+0000"),
                &["902"],
            )
            .with_backlog(&["4", "903"]);
        one.estimate = Some(FIELD.to_owned());
        let mut kanban = FakeBoard::scrum(2, "APP");
        kanban.kind = "kanban".to_owned();
        s.boards.boards = vec![one, kanban, FakeBoard::scrum(3, "APP")];
        for (issue, value) in [
            ("1", json!(3)),
            ("2", json!(null)),
            ("901", json!(0)),
            ("3", json!("text")),
        ] {
            s.boards.estimates.insert((1, issue.to_owned()), value);
        }
    });
    (w, Moving::default())
}

/// Opens the engine with a clock that the test moves.
pub fn open(w: &World, moving: &Moving) -> Opened {
    w.open(moving_options(moving))
}

/// A full sync, and the board list that follows it.
pub fn synced(w: &World, moving: &Moving) -> Opened {
    let opened = open(w, moving);
    sync(&opened.engine);
    opened
}

/// Says that a board is wanted. It reads nothing.
pub fn want(engine: &Engine, board: u32) {
    let result = engine.set_board_wanted(board, true).unwrap();
    assert_eq!(
        result.outcome,
        jira::boards_view::WantedOutcome::Set,
        "{result:?}"
    );
}

/// Asks for a board and waits for the worker.
pub fn refresh(engine: &Arc<Engine>, board: u32) -> BoardRefresh {
    let result = engine.refresh_board(board).unwrap();
    engine.join();
    result
}

/// Asks for a board and expects that it is read.
pub fn read_now(engine: &Arc<Engine>, board: u32) {
    let result = refresh(engine, board);
    assert_eq!(result.outcome, BoardRefreshOutcome::Started, "{result:?}");
}

/// The path of every board request so far (the board list included), in order.
pub fn board_paths(w: &World) -> Vec<String> {
    w.fake.with(|s| s.boards.requests.clone())
}

/// How many board requests so far hold `text`.
pub fn board_count(w: &World, text: &str) -> usize {
    w.fake.with(|s| s.boards.count(text))
}

pub fn raw(engine: &Engine, board: u32) -> BoardRaw {
    engine.read_board(board).unwrap()
}

/// What the data of the boards holds, without the rows that a failed try may change (the board row
/// itself), `board_older_reads` (the time of the last sync) and `issues` (every sync saves their fetch time): equal text means equal data.
pub fn data_dump(store: &Store) -> String {
    let tables = [
        ("board_columns", "board_id, position"),
        (
            "board_column_statuses",
            "board_id, column_position, position",
        ),
        ("board_sprints", "board_id, sprint_id"),
        ("board_members", "board_id, list_kind, sprint_id, position"),
        ("board_estimates", "board_id, issue_id"),
        ("board_issues", "id"),
        ("board_links", "issue_id, link_id"),
        ("board_older_done", "board_id, issue_id"),
        ("board_older_parents", "board_id, issue_id"),
    ];
    store
        .read(|tx| {
            let mut out = String::new();
            for (table, order) in tables {
                let mut statement =
                    tx.prepare(&format!("SELECT * FROM {table} ORDER BY {order}"))?;
                let columns = statement.column_count();
                let rows = statement.query_map([], |row| {
                    (0..columns)
                        .map(|i| {
                            row.get::<_, rusqlite::types::Value>(i)
                                .map(|v| format!("{v:?}"))
                        })
                        .collect::<Result<Vec<_>, _>>()
                })?;
                out.push_str(&format!("[{table}]\n"));
                for row in rows {
                    out.push_str(&row?.join(" | "));
                    out.push('\n');
                }
            }
            let synced: Vec<String> = tx
                .prepare("SELECT id || ':' || COALESCE(synced_at, '-') FROM boards ORDER BY id")?
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            out.push_str(&synced.join("\n"));
            Ok(out)
        })
        .unwrap()
}

/// One number from a query.
pub fn count(store: &Store, sql: &str) -> i64 {
    store
        .read(|tx| Ok(tx.query_row(sql, [], |row| row.get(0))?))
        .unwrap()
}

/// One text column of every row of a query.
pub fn texts(store: &Store, sql: &str) -> Vec<String> {
    store
        .read(|tx| {
            let mut statement = tx.prepare(sql)?;
            let rows = statement
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(rows)
        })
        .unwrap()
}
