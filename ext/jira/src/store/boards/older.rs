//! The older done issues below the epics of a board (story 7.9).

use rusqlite::{OptionalExtension, params};

use crate::store::boards::data::int;
use crate::store::boards::{BoardHook, BoardMark, BoardSaved, BoardStep, check_account};
use crate::store::boards::{below, read, view};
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
    /// Every parent that it asked about, the epics too.
    pub parents: Vec<String>,
    /// Every older done issue that it found.
    pub issues: Vec<OlderDone>,
}

/// Where a read starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roots {
    /// The epics whose progress Planning shows.
    pub epics: Vec<String>,
    /// The saved issues right below them, also the ones that are saved only as a parent.
    pub children: Vec<String>,
}

/// The wanted boards that can be read, and where the read of each one starts. The board whose older
/// work was never read, or was read the longest ago, comes first, so that none waits for ever. A
/// board that was never read itself is left out: its epics are not known. So is an epic that Jira
/// does not show: nothing below it counts.
pub fn wanted_roots(store: &Store) -> Result<Vec<(u64, Roots)>, StoreError> {
    store.read(|tx| {
        let mut boards = tx.prepare(
            "SELECT b.id FROM boards b LEFT JOIN board_older_reads r ON r.board_id = b.id
             WHERE b.wanted = 1 AND b.synced_at IS NOT NULL
                 AND b.availability <> 'unsupported' AND b.kind IN ('scrum', 'simple')
             ORDER BY r.synced_at IS NOT NULL, r.synced_at, b.id",
        )?;
        let ids = boards
            .query_map([], |row| row.get::<_, u32>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut children = tx.prepare(
            "SELECT id FROM issues WHERE type_level IS NOT 1
                 AND parent_id IN (SELECT value FROM json_each(?1)) ORDER BY id",
        )?;
        let mut shown = tx.prepare(
            "SELECT value FROM json_each(?1)
             WHERE value NOT IN (SELECT parent_id FROM parent_unavailable)",
        )?;
        let mut all = Vec::new();
        for id in ids {
            let raw = read::read_in(tx, id)?;
            let (epics, _) = below::epics_of(&raw);
            let epics = shown
                .query_map([view::json(&epics)], |row| row.get(0))?
                .collect::<rusqlite::Result<Vec<String>>>()?;
            let children = children
                .query_map([view::json(&epics)], |row| row.get(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            all.push((u64::from(id), Roots { epics, children }));
        }
        Ok(all)
    })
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
        // The clock was set back since the old read: the screen can show that nothing is known, also if
        // the new set is the same.
        let back = tx
            .query_row(
                "SELECT unixepoch(r.synced_at) > unixepoch(s.last_started_at)
                 FROM board_older_reads r JOIN sync_state s ON s.id = 1 WHERE r.board_id = ?1",
                [board],
                |row| row.get::<_, Option<bool>>(0),
            )
            .optional()?
            .flatten()
            .unwrap_or(false);
        for table in [
            "board_older_done",
            "board_older_reads",
            "board_older_parents",
        ] {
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
        tx.execute(
            "INSERT INTO board_older_reads (board_id, synced_at, scope)
             SELECT ?1, last_started_at, full_projects FROM sync_state WHERE id = 1",
            [board],
        )?;
        let mut add = tx.prepare(
            "INSERT OR REPLACE INTO board_older_parents (board_id, issue_id, epic)
             VALUES (?1, ?2, ?3)",
        )?;
        // The epics last: an epic stays one, also if it is in both lists.
        let parents = input.parents.iter().map(|id| (id, false));
        for (id, epic) in parents.chain(input.epics.iter().map(|id| (id, true))) {
            add.execute(params![board, id, epic])?;
        }
        hook(BoardStep::BeforeCommit)?;
        let (mut revision, mut changed) = mark.finish(tx)?;
        if back && !changed {
            tx.execute(
                "UPDATE sync_state SET revision = revision + 1 WHERE id = 1",
                [],
            )?;
            (revision, changed) = (revision + 1, true);
        }
        Ok(Some(BoardSaved { revision, changed }))
    })
}
