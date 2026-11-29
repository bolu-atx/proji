//! Removal of issues that a full sync found are no longer in scope or not available (story 3.3).
//!
//! The network half (`sync/removal.rs`) decides which saved issues go. This half only carries it out,
//! inside the one save transaction, with set-based SQL (a JSON array of IDs, read with `json_each`),
//! so a removal of thousands of issues is not quadratic. The steps, in order, are in `save.rs`:
//!
//! 1. [`mark_gone`] turns every issue that goes into a context issue. Its fresh data, if Jira sent
//!    any, was saved by the context step.
//! 2. The rows that nothing needs are deleted: an issue that Jira says is not available goes at the
//!    parents step (it cannot stay, even as a context issue), the others at the cleanup, which keeps
//!    every issue that a saved issue still has as its parent, directly or through other context
//!    issues. This is worked out in the same transaction, after all other changes.
//! 3. [`release_links`] runs before each deletion of an issue that went: a link stays if its other
//!    end is still a saved issue (and `link_targets` keeps the removed issue's last key, title and
//!    status, unless a newer copy is there). A link goes only if neither end is a saved issue.

use rusqlite::Transaction;

use crate::store::StoreError;

fn json(ids: &[String]) -> String {
    serde_json::to_string(ids).unwrap_or_else(|_| "[]".to_owned())
}

/// How many of `ids` are saved normal issues now.
pub fn count_normal(tx: &Transaction<'_>, ids: &[String]) -> Result<usize, StoreError> {
    if ids.is_empty() {
        return Ok(0);
    }
    let count: i64 = tx.query_row(
        "SELECT count(*) FROM issues
         WHERE is_context = 0 AND id IN (SELECT value FROM json_each(?1))",
        [json(ids)],
        |row| row.get(0),
    )?;
    Ok(usize::try_from(count).unwrap_or(0))
}

/// Turns the saved normal issues in `ids` into context issues. IDs that are not saved normal issues
/// are left alone.
pub fn mark_gone(tx: &Transaction<'_>, ids: &[String]) -> Result<(), StoreError> {
    if ids.is_empty() {
        return Ok(());
    }
    tx.execute(
        "UPDATE issues SET is_context = 1
         WHERE is_context = 0 AND id IN (SELECT value FROM json_each(?1))",
        [json(ids)],
    )?;
    Ok(())
}

/// The context issues that no normal issue needs, directly or through other context issues.
pub fn unneeded_context(tx: &Transaction<'_>) -> Result<Vec<String>, StoreError> {
    let mut statement = tx.prepare(
        "WITH RECURSIVE needed (id) AS (
             SELECT parent_id FROM issues WHERE is_context = 0 AND parent_id IS NOT NULL
             UNION
             SELECT i.parent_id FROM issues i JOIN needed n ON i.id = n.id
             WHERE i.parent_id IS NOT NULL)
         SELECT id FROM issues WHERE is_context = 1 AND id NOT IN (SELECT id FROM needed)",
    )?;
    let ids = statement
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(ids)
}

/// Deletes the issue rows in `ids`.
pub fn delete_issues(tx: &Transaction<'_>, ids: &[String]) -> Result<(), StoreError> {
    if ids.is_empty() {
        return Ok(());
    }
    tx.execute(
        "DELETE FROM issues WHERE id IN (SELECT value FROM json_each(?1))",
        [json(ids)],
    )?;
    Ok(())
}

/// Deals with the links of the issues in `ids`, which are about to be deleted. Call it BEFORE the
/// delete, while the rows are still there.
///
/// - A link with an end in `ids` goes only if its other end is also one of `ids`, or is not a saved
///   issue. Otherwise it stays.
/// - For an issue in `ids` that a link still names, `link_targets` gets the issue's last key, title
///   and status, unless it holds a newer copy already.
pub fn release_links(tx: &Transaction<'_>, ids: &[String]) -> Result<(), StoreError> {
    if ids.is_empty() {
        return Ok(());
    }
    let list = json(ids);
    tx.execute(
        "DELETE FROM links WHERE id IN (
             SELECT l.id FROM links l
             WHERE (l.source_id IN (SELECT value FROM json_each(?1))
                    OR l.target_id IN (SELECT value FROM json_each(?1)))
               AND (l.source_id IN (SELECT value FROM json_each(?1))
                    OR l.source_id NOT IN (SELECT id FROM issues))
               AND (l.target_id IN (SELECT value FROM json_each(?1))
                    OR l.target_id NOT IN (SELECT id FROM issues)))",
        [&list],
    )?;
    tx.execute(
        "INSERT INTO link_targets (id, key, summary, status_name, status_category, type_name,
             fetched_at)
         SELECT i.id, i.key, i.summary, i.status_name, i.status_category, i.type_name, i.fetched_at
         FROM issues i
         WHERE i.id IN (SELECT value FROM json_each(?1))
           AND (i.id IN (SELECT source_id FROM links) OR i.id IN (SELECT target_id FROM links))
         ON CONFLICT (id) DO UPDATE SET
             key = excluded.key,
             summary = COALESCE(excluded.summary, link_targets.summary),
             status_name = COALESCE(excluded.status_name, link_targets.status_name),
             status_category = COALESCE(excluded.status_category, link_targets.status_category),
             type_name = COALESCE(excluded.type_name, link_targets.type_name),
             fetched_at = excluded.fetched_at
         WHERE link_targets.fetched_at <= excluded.fetched_at",
        [&list],
    )?;
    Ok(())
}
