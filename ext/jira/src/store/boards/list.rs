//! The list of boards (story 7.1): one transaction after the lists of all configured projects were
//! read. Rules:
//!
//! - Every listed board is saved once, with its name, type and location. A board that several
//!   projects list is one row, with a row in `board_projects` for each project.
//! - Scrum boards and `simple` boards (team-managed projects) can have sprints. The other types are
//!   saved as `unsupported` (kanban is not in the first version). A real site has a `simple` board
//!   with sprints. One with no sprints is found when it is read (the problem `no_sprints`).
//! - A board that no COMPLETE list (every project listed, every page, no truncation) names is not
//!   deleted: it is marked not listed (`not_listed_since`), and keeps its data. It is deleted only if
//!   no complete list named it since the cutoff (7 days, by the injected clock) AND it is not wanted.
//!   A project that left the settings is the same case: its boards are in no list.
//! - A list that failed (403, 404 or another error) saves what the other lists gave, marks nothing
//!   as not listed and deletes nothing.

use rusqlite::{OptionalExtension, Transaction, named_params};

use super::{BoardHook, BoardMark, BoardSaved, BoardState, BoardStep, check_account, delete_board};
use crate::boards::{Board, BoardType};
use crate::store::{Store, StoreError};

/// What one project's list gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListResult {
    /// The boards. `complete` is false if the list was cut short (too many boards, or items kept
    /// moving while it was read).
    Listed {
        /// The boards, in Jira's order.
        boards: Vec<Board>,
        /// True if nothing is missing.
        complete: bool,
    },
    /// Jira answered 403.
    NotPermitted,
    /// Jira answered 404.
    NotAvailable,
    /// Any other failure.
    Failed,
}

/// One project's list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectList {
    /// The project key, as written in the settings.
    pub key: String,
    /// What it gave.
    pub result: ListResult,
}

/// What to save.
#[derive(Debug, Clone)]
pub struct ListSave {
    /// The account that the step checked.
    pub account_id: String,
    /// When the lists were read, UTC.
    pub now: String,
    /// A board that was last listed at or before this time, and is not wanted, goes (UTC).
    pub delete_before: String,
    /// One entry for each project that was read.
    pub lists: Vec<ProjectList>,
    /// True if a configured project was not read at all (the step stopped): then no list is
    /// complete, so nothing is marked as not listed or deleted.
    pub skipped: bool,
}

/// The text of a board type as saved.
pub fn kind_text(kind: &BoardType) -> &str {
    match kind {
        BoardType::Scrum => "scrum",
        BoardType::Kanban => "kanban",
        BoardType::Simple => "simple",
        BoardType::Other(text) => text,
    }
}

const UPSERT: &str = "
INSERT INTO boards (id, name, kind, project_id, project_key, project_name, listed_at,
    availability, availability_at)
VALUES (:id, :name, :kind, :project_id, :project_key, :project_name, :now,
    CASE WHEN :scrum THEN 'unknown' ELSE 'unsupported' END,
    CASE WHEN :scrum THEN NULL ELSE :now END)
ON CONFLICT (id) DO UPDATE SET
    name = excluded.name,
    kind = excluded.kind,
    project_id = excluded.project_id,
    project_key = excluded.project_key,
    project_name = excluded.project_name,
    listed_at = excluded.listed_at,
    not_listed_since = NULL,
    availability_at = CASE WHEN (:scrum) = (boards.availability = 'unsupported')
        THEN :now ELSE boards.availability_at END,
    availability = CASE WHEN NOT :scrum THEN 'unsupported'
        WHEN boards.availability = 'unsupported' THEN 'unknown'
        ELSE boards.availability END";

fn board_id(board: &Board) -> Result<i64, StoreError> {
    i64::try_from(board.id).map_err(|_| StoreError::BadData {
        what: "a board ID is too large".to_owned(),
    })
}

fn upsert_board(tx: &Transaction<'_>, board: &Board, now: &str) -> Result<(), StoreError> {
    let project = board.project.as_ref();
    tx.prepare_cached(UPSERT)?.execute(named_params! {
        ":id": board_id(board)?,
        ":name": board.name,
        ":kind": kind_text(&board.kind),
        ":project_id": project.and_then(|p| p.id.clone()),
        ":project_key": project.and_then(|p| p.key.clone()),
        ":project_name": project.and_then(|p| p.name.clone()),
        ":now": now,
        ":scrum": matches!(board.kind, BoardType::Scrum | BoardType::Simple),
    })?;
    Ok(())
}

/// Saves the lists of all projects in one transaction. See the module text.
pub fn save_list(
    store: &Store,
    input: &ListSave,
    hook: BoardHook<'_>,
) -> Result<BoardSaved, StoreError> {
    store.write(|tx| {
        let mark = BoardMark::take(tx)?;
        check_account(tx, &input.account_id)?;
        hook(BoardStep::Account)?;

        let mut every_list_complete = !input.lists.is_empty() && !input.skipped;
        let mut listed: Vec<i64> = Vec::new();
        // Every board that any list of this save holds.
        let mut everywhere: Vec<i64> = Vec::new();
        for list in &input.lists {
            if let ListResult::Listed { boards, .. } = &list.result {
                for board in boards {
                    everywhere.push(board_id(board)?);
                }
            }
        }
        let elsewhere = serde_json::to_string(&everywhere).unwrap_or_else(|_| "[]".to_owned());
        for list in &input.lists {
            let state = match &list.result {
                ListResult::Listed { boards, complete } => {
                    // A board that this list no longer holds but another list does, has moved:
                    // its link to this project goes. A board that NO list holds keeps its links,
                    // so that it stays under its project, marked "not listed", with its data.
                    let here: Vec<i64> = boards.iter().map(board_id).collect::<Result<_, _>>()?;
                    tx.execute(
                        "DELETE FROM board_projects WHERE project_key = ?1
                           AND board_id NOT IN (SELECT value FROM json_each(?2))
                           AND board_id IN (SELECT value FROM json_each(?3))",
                        rusqlite::params![
                            list.key,
                            serde_json::to_string(&here).unwrap_or_else(|_| "[]".to_owned()),
                            elsewhere,
                        ],
                    )?;
                    for board in boards {
                        upsert_board(tx, board, &input.now)?;
                        let id = board_id(board)?;
                        tx.execute(
                            "INSERT OR IGNORE INTO board_projects (board_id, project_key)
                             VALUES (?1, ?2)",
                            rusqlite::params![id, list.key],
                        )?;
                        listed.push(id);
                    }
                    if !*complete {
                        every_list_complete = false;
                    }
                    "ok"
                }
                ListResult::NotPermitted => "not_permitted",
                ListResult::NotAvailable => "not_available",
                ListResult::Failed => "failed",
            };
            if state != "ok" {
                every_list_complete = false;
            }
            tx.execute(
                "INSERT INTO board_lists (project_key, availability, at, listed_at)
                 VALUES (?1, ?2, ?3, CASE WHEN ?2 = 'ok' THEN ?3 END)
                 ON CONFLICT (project_key) DO UPDATE SET availability = excluded.availability,
                     at = excluded.at,
                     listed_at = CASE WHEN excluded.availability = 'ok'
                         THEN excluded.at ELSE board_lists.listed_at END",
                rusqlite::params![list.key, state, input.now],
            )?;
        }
        hook(BoardStep::Boards)?;

        if every_list_complete {
            let ids = serde_json::to_string(&listed).unwrap_or_else(|_| "[]".to_owned());
            tx.execute(
                "UPDATE boards SET not_listed_since = COALESCE(not_listed_since, ?1)
                 WHERE id NOT IN (SELECT value FROM json_each(?2))",
                rusqlite::params![input.now, ids],
            )?;
            let expired: Vec<i64> = {
                let mut statement = tx.prepare(
                    "SELECT id FROM boards
                     WHERE not_listed_since IS NOT NULL AND wanted = 0 AND listed_at <= ?1
                       AND id NOT IN (SELECT value FROM json_each(?2))",
                )?;
                statement
                    .query_map(rusqlite::params![input.delete_before, ids], |row| {
                        row.get(0)
                    })?
                    .collect::<rusqlite::Result<_>>()?
            };
            for id in &expired {
                delete_board(tx, *id)?;
            }
            if !expired.is_empty() {
                super::tidy_pool(tx, true)?;
            }
        }
        hook(BoardStep::Cleanup)?;
        hook(BoardStep::BeforeCommit)?;
        let (revision, changed) = mark.finish(tx)?;
        Ok(BoardSaved { revision, changed })
    })
}

/// What [`set_wanted`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    /// The choice is saved.
    Set(BoardSaved),
    /// No board has this ID.
    NoSuchBoard,
    /// The board type is not supported, so it cannot be wanted.
    Unsupported,
    /// The most wanted boards is reached.
    TooMany,
}

/// Saves that the user wants a board, or does not. `limit` is the most wanted boards: a request for
/// one more is refused. The choice is shown by the lists, so it can move the revision.
pub fn set_wanted(
    store: &Store,
    board: i64,
    wanted: bool,
    limit: usize,
) -> Result<Wanted, StoreError> {
    store.write(|tx| {
        let row: Option<(String, i64)> = tx
            .query_row(
                "SELECT availability, wanted FROM boards WHERE id = ?1",
                [board],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((state, current)) = row else {
            return Ok(Wanted::NoSuchBoard);
        };
        if wanted && BoardState::from_db(&state) == BoardState::Unsupported {
            return Ok(Wanted::Unsupported);
        }
        if wanted && current == 0 {
            let count: i64 =
                tx.query_row("SELECT count(*) FROM boards WHERE wanted = 1", [], |row| {
                    row.get(0)
                })?;
            if usize::try_from(count).unwrap_or(usize::MAX) >= limit {
                return Ok(Wanted::TooMany);
            }
        }
        let mark = BoardMark::take(tx)?;
        tx.execute(
            "UPDATE boards SET wanted = ?2 WHERE id = ?1",
            rusqlite::params![board, i64::from(wanted)],
        )?;
        let (revision, changed) = mark.finish(tx)?;
        Ok(Wanted::Set(BoardSaved { revision, changed }))
    })
}
