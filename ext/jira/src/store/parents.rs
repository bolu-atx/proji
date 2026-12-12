//! The saved facts for the parent picker (story 8.12): one issue's level and parent, and the saved
//! issues at one level that can be its parent. Read only.

use rusqlite::OptionalExtension;

use crate::store::{Store, StoreError};

/// What the picker needs to know about the issue whose parent changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    /// The issue key.
    pub key: String,
    /// Jira's `hierarchyLevel` of its type, if known.
    pub level: Option<i64>,
    /// True for a subtask type (also when the level says so).
    pub subtask: bool,
    /// The parent as Jira last said, also one that is not available.
    pub parent_id: Option<String>,
}

/// A saved issue that can be the parent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// The issue ID.
    pub id: String,
    /// The issue key.
    pub key: String,
    /// The title, if known.
    pub summary: Option<String>,
}

/// The facts of one saved issue, or `None` if it is not saved.
pub fn facts(store: &Store, issue_id: &str) -> Result<Option<Facts>, StoreError> {
    store.read(|tx| {
        Ok(tx
            .query_row(
                "SELECT key, type_level, coalesce(type_subtask, 0), parent_id
                 FROM issues WHERE id = ?1",
                [issue_id],
                |row| {
                    let level: Option<i64> = row.get(1)?;
                    let subtask: i64 = row.get(2)?;
                    Ok(Facts {
                        key: row.get(0)?,
                        level,
                        subtask: subtask != 0 || level.is_some_and(|level| level < 0),
                        parent_id: row.get(3)?,
                    })
                },
            )
            .optional()?)
    })
}

/// The saved issues at `level` (also those saved only as a parent), without `issue_id` and every
/// saved issue below it, by project key and then key number.
pub fn candidates(store: &Store, issue_id: &str, level: i64) -> Result<Vec<Candidate>, StoreError> {
    store.read(|tx| {
        let mut statement = tx.prepare(
            "WITH RECURSIVE below (id) AS (
                 SELECT ?1
                 UNION
                 SELECT i.id FROM issues i JOIN below b ON i.parent_id = b.id
             )
             SELECT id, key, summary FROM issues
             WHERE type_level = ?2 AND coalesce(type_subtask, 0) = 0
                 AND id NOT IN (SELECT id FROM below)
             ORDER BY project_key, length(key), key, id",
        )?;
        let rows = statement.query_map(rusqlite::params![issue_id, level], |row| {
            Ok(Candidate {
                id: row.get(0)?,
                key: row.get(1)?,
                summary: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    })
}
