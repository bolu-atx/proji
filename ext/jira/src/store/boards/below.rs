//! The saved issues below the epics of a board. Jira's backlog list leaves out the done issues, and
//! closed sprints are read only in part, so the lists of a board do not hold all the work of an epic.
//! The issue sync saves more of it (done issues only for the days in the settings). Only the epic
//! progress uses these issues.

use rusqlite::Transaction;

use super::read::BoardRaw;
use crate::store::StoreError;

/// A saved issue somewhere below an epic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Below {
    /// The epic's issue ID: the nearest one above.
    pub epic: String,
    /// The issue's ID.
    pub id: String,
    /// Its status category key, if known.
    pub category: Option<String>,
}

/// The saved issues below the epics that the read holds. As in `agile/epics.rs`:
///
/// - the epics are the issues at level 1, or the top-level ones if the read holds no level at all;
/// - the walk does not go into another epic;
/// - below an issue with no level (if the read holds levels), and below a parent that Jira says is
///   not available, the epic is not known, so nothing there counts.
///
/// An issue that is saved only as a parent (`is_context`) does not count, as in the Issues list, but
/// the issues below it do. An issue whose chain goes through a board-only issue is not found.
/// `UNION` drops repeats, so a parent loop ends.
pub(super) fn read(tx: &Transaction<'_>, raw: &BoardRaw) -> Result<Vec<Below>, StoreError> {
    let levels = raw.issues.iter().any(|issue| issue.type_level.is_some());
    let epics: Vec<String> = raw
        .issues
        .iter()
        .filter(|issue| match levels {
            true => issue.type_level == Some(1),
            false => issue.parent_id.is_none(),
        })
        .map(|issue| issue.id.clone())
        .collect();
    let mut statement = tx.prepare(
        "WITH RECURSIVE below (epic, id, category, counts, level) AS (
             SELECT e.value, i.id, i.status_category, i.is_context = 0, i.type_level
             FROM json_each(?1) e JOIN issues i ON i.parent_id = e.value
             WHERE i.type_level IS NOT 1
                 AND i.parent_id NOT IN (SELECT parent_id FROM parent_unavailable)
             UNION
             SELECT b.epic, i.id, i.status_category, i.is_context = 0, i.type_level
             FROM below b JOIN issues i ON i.parent_id = b.id
             WHERE i.type_level IS NOT 1
                 AND (b.level IS NOT NULL OR NOT ?2)
                 AND i.parent_id NOT IN (SELECT parent_id FROM parent_unavailable)
         )
         SELECT epic, id, category FROM below WHERE counts ORDER BY epic, id",
    )?;
    let found = statement
        .query_map(
            rusqlite::params![super::view::json(&epics), levels],
            |row| {
                Ok(Below {
                    epic: row.get(0)?,
                    id: row.get(1)?,
                    category: row.get(2)?,
                })
            },
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(found)
}
