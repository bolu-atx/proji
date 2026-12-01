//! The older done issues below the epics of a board (story 7.9).

use rusqlite::{OptionalExtension, params};

use crate::store::boards::data::int;
use crate::store::boards::{BoardHook, BoardMark, BoardSaved, BoardStep, check_account};
use crate::store::{Store, StoreError};

/// An older done issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OlderDone {
    /// The issue's ID.
    pub id: String,
    /// Its parent's ID.
    pub parent: String,
    /// Its type level, if known.
    pub level: Option<i32>,
    /// Its status category key, if known.
    pub category: Option<String>,
}

/// One complete read for one board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OlderSave {
    /// The account that the read was made with.
    pub account_id: String,
    /// The board.
    pub board: u64,
    /// The epics that the read covers.
    pub epics: Vec<String>,
    /// Every older done issue that it found.
    pub issues: Vec<OlderDone>,
}

/// Puts the read in place of everything that was saved for its board, in one transaction. The start
/// and the scope of the last sync are saved with it, so call it before another sync can run. `None`
/// if the board is not saved. An error, also from `hook`, changes nothing.
pub fn save_older(
    store: &Store,
    input: &OlderSave,
    hook: BoardHook<'_>,
) -> Result<Option<BoardSaved>, StoreError> {
    let board = int(input.board)?;
    store.write(|tx| {
        let mark = BoardMark::take(tx)?;
        check_account(tx, &input.account_id)?;
        let exists = tx
            .query_row("SELECT 1 FROM boards WHERE id = ?1", [board], |_| Ok(()))
            .optional()?;
        if exists.is_none() {
            return Ok(None);
        }
        for table in ["board_older_done", "board_older_epics"] {
            tx.execute(&format!("DELETE FROM {table} WHERE board_id = ?1"), [board])?;
        }
        let mut add = tx.prepare(
            "INSERT OR REPLACE INTO board_older_done
                 (board_id, issue_id, parent_id, type_level, status_category)
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for one in &input.issues {
            add.execute(params![board, one.id, one.parent, one.level, one.category])?;
        }
        let mut add = tx.prepare(
            "INSERT OR REPLACE INTO board_older_epics (board_id, epic_id, synced_at, scope)
             SELECT ?1, ?2, last_started_at, full_projects FROM sync_state WHERE id = 1",
        )?;
        for epic in &input.epics {
            add.execute(params![board, epic])?;
        }
        hook(BoardStep::BeforeCommit)?;
        let (revision, changed) = mark.finish(tx)?;
        Ok(Some(BoardSaved { revision, changed }))
    })
}
