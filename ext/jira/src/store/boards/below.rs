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

/// Every saved issue below an epic that the read holds. As in `agile/epics.rs`, the epics are the
/// issues at level 1, or the top-level ones if the read holds no level at all. The walk does not go
/// into another epic, and `UNION` drops repeats, so a parent loop ends.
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
        "WITH RECURSIVE below (epic, id, category) AS (
             SELECT e.value, i.id, i.status_category
             FROM json_each(?1) e JOIN issues i ON i.parent_id = e.value
             WHERE i.type_level IS NOT 1
             UNION
             SELECT b.epic, i.id, i.status_category
             FROM below b JOIN issues i ON i.parent_id = b.id
             WHERE i.type_level IS NOT 1
         )
         SELECT DISTINCT epic, id, category FROM below WHERE id <> epic ORDER BY epic, id",
    )?;
    let found = statement
        .query_map([super::view::json(&epics)], |row| {
            Ok(Below {
                epic: row.get(0)?,
                id: row.get(1)?,
                category: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(found)
}
