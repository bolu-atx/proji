//! Boards, sprints and their order in the store (story 7.1).
//!
//! **Board issues.** An issue that a board needs, and that the normal sync does not own, is saved
//! in its own table, `board_issues` (same columns as `issues`). No reader of `issues` reads it, so a
//! board issue is in no list, tree, sidebar count, status group, filter or filter choice, quick
//! find, timeline input, done count, blocker marker or sync number. `is_context` is not used for
//! this: it means "only a parent" in the whole code. The rules, each tested:
//!
//! - A board save never writes `issues`. A normal issue never becomes a board issue because of a
//!   board sync. Only the cleanup of a FULL sync (`store/save.rs`) moves a context issue that no
//!   normal issue needs, but a saved board needs, into `board_issues` ([`move_to_pool`]).
//! - An issue that is saved in `issues` is never also a board issue: [`tidy_pool`] drops the copy
//!   in every save, so a board issue that enters the sync scope, or becomes a parent, becomes a
//!   normal or a context issue at once.
//! - "A saved board needs an issue" is one recursive SQL query ([`NEED`]): the issue is on a list
//!   of a saved board (and not marked unavailable), or it is a parent of such an issue, through
//!   `issues` and `board_issues`. The epic on a card is the nearest parent at the epic level.
//! - Board issues that no board needs go in a FULL sync and in a board save, never in a delta.
//! - An issue that Jira says is not available goes ([`forget_gone`]). Its places in the lists stay,
//!   marked `unavailable`, until that board's next sync.
//!
//! The data of one board is saved in ONE transaction (`data.rs`). The list of boards is saved in
//! another (`list.rs`). `read.rs` reads both back. Every save moves the revision only if something
//! a screen shows changed ([`BoardMark`]), and the engine sends one change event after the commit.

pub mod below;
pub mod data;
pub mod list;
pub mod older;
pub mod read;
pub mod view;

use nsh_core::prelude::PropEnum;
use rusqlite::Transaction;

use crate::store::{StoreError, change};

/// What a board's saved data can say about the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum BoardState {
    /// The board is listed, but no data was read yet.
    Unknown,
    /// The last read of the board worked. See the age of the data.
    Ready,
    /// The board type is not supported in this version (kanban, simple, other).
    Unsupported,
    /// Jira answered 403 for the board.
    NotPermitted,
    /// Jira answered 404 for the board.
    NotAvailable,
}

impl BoardState {
    /// The value in the database.
    pub fn db(self) -> &'static str {
        match self {
            BoardState::Unknown => "unknown",
            BoardState::Ready => "ok",
            BoardState::Unsupported => "unsupported",
            BoardState::NotPermitted => "not_permitted",
            BoardState::NotAvailable => "not_available",
        }
    }

    /// Reads the value in the database. Anything else is unknown.
    pub fn from_db(text: &str) -> Self {
        match text {
            "ok" => BoardState::Ready,
            "unsupported" => BoardState::Unsupported,
            "not_permitted" => BoardState::NotPermitted,
            "not_available" => BoardState::NotAvailable,
            _ => BoardState::Unknown,
        }
    }
}

/// One step of a board save. The hook runs after the step's work. If it fails, the transaction rolls
/// back and nothing changes. A list save uses `Account`, `Boards`, `Cleanup` and `BeforeCommit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardStep {
    /// Check that the file holds the same account.
    Account,
    /// Save the board rows (the list) or the board's settings (the data).
    Boards,
    /// Save the columns and their statuses.
    Columns,
    /// Save the sprints.
    Sprints,
    /// Save the ordered lists and the estimates.
    Members,
    /// Save the board issues, their links and their parents.
    Issues,
    /// Remove what nothing needs anymore.
    Cleanup,
    /// Everything is written. Only the commit is left.
    BeforeCommit,
}

/// Every step of the save of one board's data, in order.
pub const DATA_STEPS: [BoardStep; 8] = [
    BoardStep::Account,
    BoardStep::Boards,
    BoardStep::Columns,
    BoardStep::Sprints,
    BoardStep::Members,
    BoardStep::Issues,
    BoardStep::Cleanup,
    BoardStep::BeforeCommit,
];

/// Every step of the save of a list of boards, in order.
pub const LIST_STEPS: [BoardStep; 4] = [
    BoardStep::Account,
    BoardStep::Boards,
    BoardStep::Cleanup,
    BoardStep::BeforeCommit,
];

/// The hook of a board save.
pub type BoardHook<'a> = &'a mut dyn FnMut(BoardStep) -> Result<(), StoreError>;

/// The board issues that a saved board needs, and their parents: `need(id)`. A place that is
/// marked unavailable needs nothing.
pub const NEED: &str = "
WITH RECURSIVE need (id) AS (
    SELECT issue_id FROM board_members WHERE unavailable = 0
    UNION
    SELECT i.parent_id FROM issues i JOIN need n ON i.id = n.id WHERE i.parent_id IS NOT NULL
    UNION
    SELECT b.parent_id FROM board_issues b JOIN need n ON b.id = n.id
        WHERE b.parent_id IS NOT NULL)";

fn json(ids: &[String]) -> String {
    serde_json::to_string(ids).unwrap_or_else(|_| "[]".to_owned())
}

/// The ones of `ids` that a saved board needs. Worked out in SQL, in the transaction of the caller,
/// after its other changes.
pub fn needed_among(tx: &Transaction<'_>, ids: &[String]) -> Result<Vec<String>, StoreError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let sql =
        format!("{NEED} SELECT value FROM json_each(?1) WHERE value IN (SELECT id FROM need)");
    let mut statement = tx.prepare(&sql)?;
    let found = statement
        .query_map([json(ids)], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(found)
}

const COLUMNS: &str = "id, key, project_id, project_key, summary, status_name, status_category,
    type_id, type_name, type_level, type_subtask, parent_id, labels, assignee_account_id,
    assignee_name, created, updated, due_date, start_date, start_field, fetched_at, priority_id,
    priority_name, fix_versions, status_id, unknown_fields, reporter_account_id, reporter_name,
    pr_state, pr_count, pr_open, pr_updated";

/// Copies the saved CONTEXT issues in `ids` into `board_issues`. The caller deletes them from
/// `issues` after. An older copy never replaces a newer one that is already there.
pub fn move_to_pool(tx: &Transaction<'_>, ids: &[String]) -> Result<(), StoreError> {
    if ids.is_empty() {
        return Ok(());
    }
    let set: String = COLUMNS
        .split(',')
        .map(|name| name.trim())
        .filter(|name| *name != "id")
        .map(|name| format!("{name} = excluded.{name}"))
        .collect::<Vec<_>>()
        .join(", ");
    tx.execute(
        &format!(
            "INSERT INTO board_issues ({COLUMNS}, partial)
             SELECT {COLUMNS}, 0 FROM issues
             WHERE is_context = 1 AND id IN (SELECT value FROM json_each(?1))
             ON CONFLICT (id) DO UPDATE SET {set}, partial = 0
             WHERE board_issues.updated IS NULL OR excluded.updated >= board_issues.updated"
        ),
        [json(ids)],
    )?;
    Ok(())
}

/// Jira says the issues in `ids` are not available: their board data goes, and their places in the
/// lists are marked, not removed. No data is made up for them.
pub fn forget_gone(tx: &Transaction<'_>, ids: &[String]) -> Result<(), StoreError> {
    if ids.is_empty() {
        return Ok(());
    }
    let list = json(ids);
    tx.execute(
        "DELETE FROM board_issues WHERE id IN (SELECT value FROM json_each(?1))",
        [&list],
    )?;
    tx.execute(
        "DELETE FROM board_links WHERE issue_id IN (SELECT value FROM json_each(?1))",
        [&list],
    )?;
    tx.execute(
        "UPDATE board_members SET unavailable = 1
         WHERE issue_id IN (SELECT value FROM json_each(?1))",
        [&list],
    )?;
    Ok(())
}

/// Keeps `board_issues` tidy. Always: an issue that is saved in `issues` is not also a board issue.
/// With `clean`: board issues that no saved board needs go too. A delta passes false.
pub fn tidy_pool(tx: &Transaction<'_>, clean: bool) -> Result<(), StoreError> {
    tx.execute(
        "DELETE FROM board_issues WHERE id IN (SELECT id FROM issues)",
        [],
    )?;
    if clean {
        tx.execute(
            &format!("{NEED} DELETE FROM board_issues WHERE id NOT IN (SELECT id FROM need)"),
            [],
        )?;
    }
    tx.execute(
        "DELETE FROM board_links WHERE issue_id NOT IN (SELECT id FROM board_issues)",
        [],
    )?;
    Ok(())
}

/// Deletes one board and what only it holds. The caller then calls [`tidy_pool`] with `clean`.
pub(crate) fn delete_board(tx: &Transaction<'_>, id: i64) -> Result<(), StoreError> {
    for table in [
        "board_projects",
        "board_columns",
        "board_column_statuses",
        "board_sprints",
        "board_members",
        "board_estimates",
        "board_older_done",
        "board_older_reads",
        "board_older_parents",
    ] {
        tx.execute(&format!("DELETE FROM {table} WHERE board_id = ?1"), [id])?;
    }
    tx.execute("DELETE FROM boards WHERE id = ?1", [id])?;
    Ok(())
}

/// The rows that a screen can show about boards, without the times of the last try. A change here
/// moves the revision. Times that only grow with every sync (`attempt_at`, `synced_at`, `listed_at`,
/// `fetched_at`) are left out: the age of the data is read from the row, it is not a reason to
/// draw again. A project list's own state (`board_lists`: 403, 404, failed) is left out too: it
/// alone does not move the revision (the status event at the end of the step tells the screen), so
/// a site with no boards never moves it.
const SHOWN: [(&str, &str); 12] = [
    (
        "boards",
        "SELECT id, name, kind, project_id, project_key, project_name, wanted,
                not_listed_since IS NOT NULL, availability, problem, constraint_type,
                estimation_kind, estimation_field_id, estimation_field_name, ranking_field_id,
                closed_more, synced_at IS NOT NULL FROM boards ORDER BY id",
    ),
    (
        "board_projects",
        "SELECT board_id, project_key FROM board_projects ORDER BY board_id, project_key",
    ),
    (
        "board_columns",
        "SELECT * FROM board_columns ORDER BY board_id, position",
    ),
    (
        "board_column_statuses",
        "SELECT * FROM board_column_statuses ORDER BY board_id, column_position, position",
    ),
    (
        "board_sprints",
        "SELECT * FROM board_sprints ORDER BY board_id, sprint_id",
    ),
    (
        "board_members",
        "SELECT * FROM board_members ORDER BY board_id, list_kind, sprint_id, position",
    ),
    (
        "board_estimates",
        "SELECT * FROM board_estimates ORDER BY board_id, issue_id",
    ),
    (
        "board_issues",
        "SELECT id, key, project_id, project_key, summary, status_name, status_category, type_id,
                type_name, type_level, type_subtask, parent_id, labels, assignee_account_id,
                assignee_name, created, updated, due_date, priority_id, priority_name,
                fix_versions, status_id, partial, unknown_fields, reporter_account_id, reporter_name,
                pr_state, pr_count, pr_open
         FROM board_issues ORDER BY id",
    ),
    (
        "board_links",
        "SELECT * FROM board_links ORDER BY issue_id, link_id",
    ),
    (
        "board_older_done",
        "SELECT * FROM board_older_done ORDER BY board_id, issue_id",
    ),
    // Only the day: a set that was too old and is read again must be drawn, but not every set.
    (
        "board_older_reads",
        "SELECT board_id, substr(synced_at, 1, 10), scope FROM board_older_reads ORDER BY board_id",
    ),
    (
        "board_older_parents",
        "SELECT * FROM board_older_parents ORDER BY board_id, issue_id",
    ),
];

/// A fingerprint of the board data before a save. Call [`BoardMark::finish`] after the save, in the
/// same transaction.
pub struct BoardMark(u64);

impl BoardMark {
    /// Takes the fingerprint now.
    pub fn take(tx: &Transaction<'_>) -> Result<Self, StoreError> {
        Ok(Self(change::hash_tables(tx, &SHOWN)?))
    }

    /// Moves the revision if the board data changed since [`BoardMark::take`]. Returns the new
    /// revision and whether it moved.
    pub fn finish(self, tx: &Transaction<'_>) -> Result<(i64, bool), StoreError> {
        let changed = self.0 != change::hash_tables(tx, &SHOWN)?;
        if changed {
            tx.execute(
                "UPDATE sync_state SET revision = revision + 1 WHERE id = 1",
                [],
            )?;
        }
        let revision = tx.query_row("SELECT revision FROM sync_state WHERE id = 1", [], |row| {
            row.get(0)
        })?;
        Ok((revision, changed))
    }
}

/// What a board save did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoardSaved {
    /// The revision after the save.
    pub revision: i64,
    /// True if the revision moved: something a screen shows changed.
    pub changed: bool,
}

/// Checks that the file holds the account that the board step checked.
pub(crate) fn check_account(tx: &Transaction<'_>, account: &str) -> Result<(), StoreError> {
    let stored: Option<String> = tx.query_row(
        "SELECT account_id FROM sync_state WHERE id = 1",
        [],
        |row| row.get(0),
    )?;
    match stored {
        Some(stored) if stored == account => Ok(()),
        // No account yet means that no sync has finished: boards wait for one.
        _ => Err(StoreError::AccountMismatch),
    }
}
