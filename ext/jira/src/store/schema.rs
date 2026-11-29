//! The schema and its migrations. The version is SQLite's `user_version`.
//!
//! Each migration runs in its own transaction, together with the new `user_version`. A migration
//! that fails changes nothing, and the version stays where it was. A database with a newer version
//! than this code knows is never touched (see `store.rs`).

use rusqlite::{Connection, TransactionBehavior};

/// Marks the file as proji's. A file with another ID, or none, and any content is not ours.
/// `0x70726F6A` is "proj". It is also set inside migration 1.
pub const APPLICATION_ID: i64 = 0x7072_6F6A;

/// The migrations. Migration `n` (counting from 1) takes the database from version `n - 1` to `n`.
pub const MIGRATIONS: &[&str] = &[MIGRATION_1];

/// The newest version this code knows.
pub const LATEST: i64 = MIGRATIONS.len() as i64;

const MIGRATION_1: &str = "
PRAGMA application_id = 1886547818;

-- One row. `revision` grows with every committed sync. `account_id` is the account whose data the
-- file holds. `start_field` is the start date field the saved start dates come from.
CREATE TABLE sync_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    revision INTEGER NOT NULL,
    account_id TEXT,
    account_name TEXT,
    start_field TEXT,
    last_started_at TEXT,
    last_finished_at TEXT,
    issue_count INTEGER,
    context_count INTEGER,
    project_count INTEGER,
    unreadable_links INTEGER NOT NULL DEFAULT 0,
    incomplete_link_lists INTEGER NOT NULL DEFAULT 0
) STRICT;
INSERT INTO sync_state (id, revision) VALUES (1, 0);

-- The projects of the config file, as Jira described them in the last sync.
CREATE TABLE projects (
    id TEXT PRIMARY KEY,
    key TEXT NOT NULL,
    name TEXT,
    last_synced_at TEXT NOT NULL
) STRICT;

-- Jira's issue ID is the key. The issue key is data: a move changes it.
-- `parent_id` is the parent as Jira last said, also if the parent is not available.
-- `start_field` is the field `start_date` came from. Dates are plain days, `YYYY-MM-DD`.
CREATE TABLE issues (
    id TEXT PRIMARY KEY,
    key TEXT NOT NULL,
    project_id TEXT,
    project_key TEXT,
    summary TEXT,
    status_name TEXT,
    status_category TEXT,
    type_id TEXT,
    type_name TEXT,
    type_level INTEGER,
    type_subtask INTEGER,
    parent_id TEXT,
    labels TEXT NOT NULL DEFAULT '[]',
    assignee_account_id TEXT,
    assignee_name TEXT,
    created TEXT,
    updated TEXT,
    due_date TEXT,
    start_date TEXT,
    start_field TEXT,
    is_context INTEGER NOT NULL DEFAULT 0 CHECK (is_context IN (0, 1)),
    fetched_at TEXT NOT NULL
) STRICT;
CREATE INDEX issues_created ON issues (created, id);
CREATE INDEX issues_project ON issues (project_id, created, id);
CREATE INDEX issues_key ON issues (key);
CREATE INDEX issues_parent ON issues (parent_id) WHERE parent_id IS NOT NULL;
CREATE INDEX issues_assignee ON issues (assignee_account_id) WHERE assignee_account_id IS NOT NULL;
CREATE INDEX issues_start_field ON issues (start_field) WHERE start_field IS NOT NULL;
CREATE INDEX issues_context ON issues (id) WHERE is_context = 1;

-- Parents that Jira said are not available. The child keeps its `parent_id`.
CREATE TABLE parent_unavailable (
    parent_id TEXT PRIMARY KEY,
    checked_at TEXT NOT NULL
) STRICT;

-- Each link once, by Jira's link ID, with its real source and target.
CREATE TABLE links (
    id TEXT PRIMARY KEY,
    type_id TEXT,
    type_name TEXT NOT NULL,
    inward TEXT NOT NULL,
    outward TEXT NOT NULL,
    source_id TEXT NOT NULL,
    target_id TEXT NOT NULL
) STRICT;
CREATE INDEX links_source ON links (source_id);
CREATE INDEX links_target ON links (target_id);

-- What a link says about the issue at its other end, and when. Used only if that issue is not a
-- saved issue.
CREATE TABLE link_targets (
    id TEXT PRIMARY KEY,
    key TEXT,
    summary TEXT,
    status_name TEXT,
    status_category TEXT,
    type_name TEXT,
    fetched_at TEXT NOT NULL
) STRICT;
";

/// Runs the migrations from `LATEST`-style lists. `migrations[n]` takes version `n` to `n + 1`.
/// Only the ones after the current version run, each in its own transaction. A migration that
/// fails rolls back and returns its error. Earlier ones stay done.
pub fn migrate_with(conn: &mut Connection, migrations: &[&str]) -> rusqlite::Result<()> {
    let current: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let start = usize::try_from(current).unwrap_or(0);
    for (index, sql) in migrations.iter().enumerate().skip(start) {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        // Another connection may have migrated while we waited for the lock.
        let now: i64 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if now > index as i64 {
            continue;
        }
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", index as i64 + 1)?;
        tx.commit()?;
    }
    Ok(())
}

/// Runs the real migrations.
pub fn migrate(conn: &mut Connection) -> rusqlite::Result<()> {
    migrate_with(conn, MIGRATIONS)
}
