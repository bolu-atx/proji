//! The saved labels, for the label picker (story 8.5): the labels of one issue, and every label of
//! the saved issues and board issues. Read only.

use rusqlite::OptionalExtension;

use crate::store::{Store, StoreError};

/// The saved labels of one issue, or `None` if the issue is not saved or its list cannot be read.
pub fn of_issue(store: &Store, issue_id: &str) -> Result<Option<Vec<String>>, StoreError> {
    let text: Option<String> = store.read(|tx| {
        Ok(tx
            .query_row(
                "SELECT labels FROM issues WHERE id = ?1",
                [issue_id],
                |row| row.get(0),
            )
            .optional()?)
    })?;
    Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
}

/// Every label of every saved issue and board issue, each one once, in no useful order. A saved
/// value that is not a list is skipped.
pub fn all(store: &Store) -> Result<Vec<String>, StoreError> {
    store.read(|tx| {
        let mut statement = tx.prepare(
            "SELECT label.value FROM issues, json_each(
                 CASE WHEN json_valid(issues.labels) THEN issues.labels ELSE '[]' END) AS label
             WHERE label.type = 'text'
             UNION
             SELECT label.value FROM board_issues, json_each(
                 CASE WHEN json_valid(board_issues.labels) THEN board_issues.labels ELSE '[]' END) AS label
             WHERE label.type = 'text'",
        )?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    })
}
