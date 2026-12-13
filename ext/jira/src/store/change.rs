//! A fingerprint of the saved data that a UI shows, to tell whether a delta sync really changed
//! anything. A delta reads the same issues again and again (the 3-minute overlap). If the fingerprint
//! is the same before and after the save, the revision stays the same and no change event is sent,
//! so the UI does not read the whole list again every 30 seconds.
//!
//! The fingerprint covers every column that a screen can show and leaves out the times of the last
//! fetch (`fetched_at`, `checked_at`): those change on every sync.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use rusqlite::Transaction;
use rusqlite::types::ValueRef;

use crate::store::StoreError;

const TABLES: [(&str, &str); 5] = [
    (
        "issues",
        "SELECT id, key, project_id, project_key, summary, status_name, status_category, type_id,
                type_name, type_level, type_subtask, parent_id, labels, assignee_account_id,
                assignee_name, created, updated, due_date, start_date, start_field, is_context,
                priority_id, priority_name, fix_versions, status_id, unknown_fields,
                reporter_account_id, reporter_name, pr_state, pr_count, pr_open
         FROM issues ORDER BY id",
    ),
    (
        "priorities",
        "SELECT id, name, position FROM priorities ORDER BY position, id",
    ),
    ("links", "SELECT * FROM links ORDER BY id"),
    (
        "link_targets",
        "SELECT id, key, summary, status_name, status_category, type_name
         FROM link_targets ORDER BY id",
    ),
    (
        "parent_unavailable",
        "SELECT parent_id FROM parent_unavailable ORDER BY parent_id",
    ),
];

fn feed(value: ValueRef<'_>, hasher: &mut DefaultHasher) {
    match value {
        ValueRef::Null => 0u8.hash(hasher),
        ValueRef::Integer(number) => (1u8, number).hash(hasher),
        ValueRef::Real(number) => (2u8, number.to_bits()).hash(hasher),
        ValueRef::Text(bytes) => (3u8, bytes).hash(hasher),
        ValueRef::Blob(bytes) => (4u8, bytes).hash(hasher),
    }
}

/// The fingerprint of the saved data. Equal values mean equal data (up to a hash collision, which
/// would only skip one UI refresh until the next change).
pub fn fingerprint(tx: &Transaction<'_>) -> Result<u64, StoreError> {
    hash_tables(tx, &TABLES)
}

/// The fingerprint of the rows that `tables` (`(name, query)`) select. The queries leave out times
/// of the last fetch and put the rows in a fixed order. Story 7.1 uses it for the board tables.
pub fn hash_tables(tx: &Transaction<'_>, tables: &[(&str, &str)]) -> Result<u64, StoreError> {
    let mut hasher = DefaultHasher::new();
    for (name, sql) in tables {
        name.hash(&mut hasher);
        let mut statement = tx.prepare(sql)?;
        let columns = statement.column_count();
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            for column in 0..columns {
                feed(row.get_ref(column)?, &mut hasher);
            }
            // A row ends here, so "ab","c" and "a","bc" differ.
            0xFFu8.hash(&mut hasher);
        }
    }
    Ok(hasher.finish())
}
