//! The saved issues below the epics of a board. Jira's backlog list leaves out the done issues, and
//! closed sprints are read only in part, so the lists of a board do not hold all the work of an epic.
//! The issue sync saves more of it (done issues only for the days in the settings), and
//! `older.rs` has the older done ones. Only the epic progress uses these issues.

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

/// What is saved below the epics of one board.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AllBelow {
    /// The issues.
    pub issues: Vec<Below>,
    /// The epics whose older done work is not known to be complete: no complete read covers them, or
    /// that read does not meet what the issue sync saves now. Their older issues still count.
    pub missing: Vec<String>,
}

/// The epics of a read (see [`read`]), and if it holds any level.
pub(super) fn epics_of(raw: &BoardRaw) -> (Vec<String>, bool) {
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
    (epics, levels)
}

/// The walk of [`read`]. ?1: the epics, as JSON. ?2: true if the read holds levels. ?3: the board.
/// `CROSS JOIN` fixes the order in SQLite: the issues are looked up by their parent. Without it, each
/// step went through every older issue of the board.
const WALK: &str = "WITH RECURSIVE below (epic, id, category, counts, level) AS (
             SELECT value, value, NULL, 0, 1 FROM json_each(?1)
             UNION
             SELECT b.epic, i.id, i.status_category,
                 i.is_context = 0 OR EXISTS
                     (SELECT 1 FROM board_older_done o WHERE o.board_id = ?3 AND o.issue_id = i.id),
                 i.type_level
             FROM below b CROSS JOIN issues i ON i.parent_id = b.id
             WHERE i.type_level IS NOT 1
                 AND (b.level IS NOT NULL OR NOT ?2)
                 AND i.parent_id NOT IN (SELECT parent_id FROM parent_unavailable)
             UNION
             SELECT b.epic, o.issue_id, o.status_category, 1, o.type_level
             FROM below b CROSS JOIN board_older_done o ON o.board_id = ?3 AND o.parent_id = b.id
             WHERE o.type_level IS NOT 1
                 AND (b.level IS NOT NULL OR NOT ?2)
                 AND o.parent_id NOT IN (SELECT parent_id FROM parent_unavailable)
                 AND NOT EXISTS (SELECT 1 FROM issues i WHERE i.id = o.issue_id)
         )
         SELECT epic, id, category FROM below WHERE counts ORDER BY epic, id";

/// The saved issues below the epics that the read holds. As in `agile/epics.rs`:
///
/// - the epics are the issues at level 1, or the top-level ones if the read holds no level at all;
/// - the walk does not go into another epic;
/// - below an issue with no level (if the read holds levels), and below a parent that Jira says is
///   not available, the epic is not known, so nothing there counts.
///
/// An issue that is saved only as a parent (`is_context`) does not count, as in the Issues list, but
/// the issues below it do. An issue whose chain goes through a board-only issue is not found.
/// `UNION` drops repeats, so a parent loop ends. If an older done issue is also in `issues`, that
/// copy says its parent and status, because it is newer. If it is there only as a parent, it counts.
pub(super) fn read(
    tx: &Transaction<'_>,
    raw: &BoardRaw,
    board: u32,
) -> Result<AllBelow, StoreError> {
    let (epics, levels) = epics_of(raw);
    let ids = super::view::json(&epics);
    let mut statement = tx.prepare(WALK)?;
    let found = statement
        .query_map(rusqlite::params![ids, levels, board], |row| {
            Ok(Below {
                epic: row.get(0)?,
                id: row.get(1)?,
                category: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    // A day is the overlap of the two searches (`sync/older.rs`). A sync that started before the
    // one of the set means that the clock was set back: nothing is known then. A child that the
    // read did not ask about can have older work below it, unless it was made after the read.
    let mut statement = tx.prepare(
        "SELECT value FROM json_each(?1) WHERE value NOT IN (
             SELECT p.issue_id FROM board_older_parents p
                 JOIN board_older_reads r ON r.board_id = p.board_id JOIN sync_state s ON s.id = 1
             WHERE p.board_id = ?2 AND p.epic = 1
                 AND r.scope IS s.full_projects AND r.scope IS NOT NULL
                 AND unixepoch(s.last_started_at) BETWEEN unixepoch(r.synced_at)
                     AND unixepoch(r.synced_at) + 86400
                 AND NOT EXISTS (
                     SELECT 1 FROM issues i WHERE i.parent_id = p.issue_id
                         AND i.type_level IS NOT 1
                         AND (unixepoch(i.created) IS NULL
                             OR unixepoch(i.created) <= unixepoch(r.synced_at))
                         AND i.id NOT IN (SELECT issue_id FROM board_older_parents
                                          WHERE board_id = ?2)))
             AND value NOT IN (SELECT parent_id FROM parent_unavailable)",
    )?;
    let missing = statement
        .query_map(rusqlite::params![ids, board], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(AllBelow {
        issues: found,
        missing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    /// With thousands of older rows, looking them up by the board alone took seconds for each read.
    #[test]
    fn each_step_of_the_walk_looks_its_issues_up_by_their_parent() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path(), "test.sqlite").unwrap();
        let plan = store
            .read(|tx| {
                let mut ask = tx.prepare(&format!("EXPLAIN QUERY PLAN {WALK}"))?;
                let lines = ask.query_map(rusqlite::params!["[]", true, 1], |row| {
                    row.get::<_, String>(3)
                })?;
                Ok(lines.collect::<rusqlite::Result<Vec<_>>>()?)
            })
            .unwrap();
        let by_parent =
            |line: &&String| line.starts_with("SEARCH o ") && line.contains("parent_id=?");
        assert!(plan.iter().any(|line| by_parent(&line)), "{plan:#?}");
        let saved = |line: &&String| line.starts_with("SEARCH i ") && line.contains("parent_id=?");
        assert!(plan.iter().any(|line| saved(&line)), "{plan:#?}");
        assert!(
            !plan
                .iter()
                .any(|line| line.starts_with("SCAN o") || line.starts_with("SCAN i")),
            "{plan:#?}"
        );
    }
}
