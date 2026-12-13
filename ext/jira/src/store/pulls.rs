//! What the store keeps for story 6.11: the site's Development field (`sync_state.pull_field`, saved
//! with a sync's batch), and the pull request summary of one issue when its details refresh it.

use rusqlite::{OptionalExtension, Transaction, params};

use crate::pull_summary::{PullField, columns};
use crate::store::{Store, StoreError};

/// The saved Development field: `None` if the field list was never read, `Some(None)` if the site
/// has no such field.
pub fn saved_field(store: &Store) -> Result<Option<Option<String>>, StoreError> {
    store.read(|tx| {
        let row: Option<(Option<String>, Option<String>)> = tx
            .query_row(
                "SELECT pull_field, pull_field_checked_at FROM sync_state WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        Ok(match row {
            Some((field, Some(_))) => Some(field),
            _ => None,
        })
    })
}

/// Sets the summary of the issue `id` from a details read at `read_at` (milliseconds), in `issues`
/// and `board_issues`. The read is live, not Jira's cache, so its time is saved (`pr_updated`): a
/// sync's cached value replaces it only if that value is newer (`store/save/upsert.rs`). An older
/// read never replaces a newer one. `Absent` changes nothing, and "none" does not replace "no summary
/// saved" (both show no marker, and the screens need not read the rows again). Returns true if a
/// row shows something else now.
pub fn set_summary(
    tx: &Transaction<'_>,
    id: &str,
    field: PullField,
    read_at: Option<i64>,
) -> Result<bool, StoreError> {
    let Some(saved) = columns(field) else {
        return Ok(false);
    };
    let mut changed = 0;
    for table in ["issues", "board_issues"] {
        let shown = "id = ?1 AND (pr_state IS NOT ?2 OR pr_count IS NOT ?3 OR pr_open IS NOT ?4)";
        let differs: bool = tx.query_row(
            &format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE {shown})"),
            params![id, saved.state, saved.count, saved.open],
            |row| row.get(0),
        )?;
        let wrote = tx.execute(
            &format!(
                "UPDATE {table} SET pr_state = ?2, pr_count = ?3, pr_open = ?4, pr_updated = ?5
                 WHERE id = ?1 AND (pr_updated IS NULL OR ?5 >= pr_updated)
                     AND NOT (pr_state IS NULL AND ?2 = 'none')"
            ),
            params![id, saved.state, saved.count, saved.open, read_at],
        )?;
        if differs && wrote > 0 {
            changed += 1;
        }
    }
    Ok(changed > 0)
}

#[cfg(test)]
#[path = "pulls_tests.rs"]
mod tests;
