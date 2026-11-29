//! Reads from the store, for TSX. They need no network, no token and no config check.
//!
//! One read is one SQLite read transaction, so the revision and the rows always match. A read
//! never waits for a write.

use nsh_core::prelude::*;

use crate::store::{Store, StoreError};

/// One saved issue.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct IssueRow {
    /// Jira's issue ID. It never changes.
    pub id: String,
    /// The issue key. A move changes it.
    pub key: String,
    /// The project ID.
    pub project_id: Option<String>,
    /// The project key.
    pub project_key: Option<String>,
    /// The title.
    pub summary: Option<String>,
    /// The status name.
    pub status_name: Option<String>,
    /// The status category: `new`, `indeterminate` or `done`.
    pub status_category: Option<String>,
    /// The issue type ID.
    pub type_id: Option<String>,
    /// The issue type name. Sites can rename types: never use it for logic.
    pub type_name: Option<String>,
    /// Jira's `hierarchyLevel` of the type, if Jira sent it.
    pub type_level: Option<i32>,
    /// True if the type is a subtask type, if Jira said.
    pub type_subtask: Option<bool>,
    /// The parent's issue ID, also if the parent is not available.
    pub parent_id: Option<String>,
    /// True if Jira said that the parent is not available.
    pub parent_unavailable: bool,
    /// The labels.
    pub labels: Vec<String>,
    /// The assignee's account ID.
    pub assignee_account_id: Option<String>,
    /// The assignee's display name.
    pub assignee_name: Option<String>,
    /// When it was created, as UTC `YYYY-MM-DDTHH:MM:SSZ`.
    pub created: Option<String>,
    /// When it last changed, as UTC `YYYY-MM-DDTHH:MM:SSZ`.
    pub updated: Option<String>,
    /// The due date, as `YYYY-MM-DD`.
    pub due_date: Option<String>,
    /// The start date, as `YYYY-MM-DD`.
    pub start_date: Option<String>,
    /// The ID of the field the start date came from.
    pub start_field: Option<String>,
    /// True if the issue is saved only as a parent of other issues.
    pub is_context: bool,
}

/// One end of a link. A saved issue's own data wins over what the link said.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct LinkEnd {
    /// The issue ID.
    pub id: String,
    /// The issue key, if known.
    pub key: Option<String>,
    /// The title, if known.
    pub summary: Option<String>,
    /// The status name, if known.
    pub status_name: Option<String>,
    /// The status category, if known.
    pub status_category: Option<String>,
    /// True if this issue is a saved issue, and the data above is its own.
    pub saved: bool,
}

/// One saved link, stored once.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct LinkRow {
    /// Jira's link ID.
    pub id: String,
    /// The link type ID.
    pub type_id: Option<String>,
    /// The link type name, such as `Blocks`.
    pub type_name: String,
    /// The type's inward text, such as `is blocked by`.
    pub inward: String,
    /// The type's outward text, such as `blocks`.
    pub outward: String,
    /// The issue the link starts at.
    pub source: LinkEnd,
    /// The issue the link points to.
    pub target: LinkEnd,
}

/// The saved sync state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredState {
    /// The revision. It grows with every committed sync.
    pub revision: i64,
    /// The account whose data the file holds.
    pub account_id: Option<String>,
    /// That account's display name.
    pub account_name: Option<String>,
    /// The start date field the saved start dates come from.
    pub start_field: Option<String>,
    /// When the last successful sync started.
    pub last_started_at: Option<String>,
    /// When the last successful sync's network work ended.
    pub last_finished_at: Option<String>,
    /// Issues that sync returned.
    pub issue_count: Option<i64>,
    /// Context issues after it.
    pub context_count: Option<i64>,
    /// Projects it synced.
    pub project_count: Option<i64>,
    /// Link entries it could not read.
    pub unreadable_links: i64,
    /// Issues whose link list was not complete.
    pub incomplete_link_lists: i64,
    /// When the last FULL sync's network work ended. `None` if no full sync was saved.
    pub last_full_finished_at: Option<String>,
    /// The project keys, as written in the settings, of the last full sync (sorted). `None` for a
    /// file that has no full sync, or an unreadable list: both need a full sync.
    pub full_projects: Option<Vec<String>>,
}

/// Reads the sync state.
pub fn state(store: &Store) -> Result<StoredState, StoreError> {
    store.read(|tx| {
        Ok(tx.query_row(
            "SELECT revision, account_id, account_name, start_field, last_started_at,
                    last_finished_at, issue_count, context_count, project_count,
                    unreadable_links, incomplete_link_lists, last_full_finished_at, full_projects
             FROM sync_state WHERE id = 1",
            [],
            |row| {
                Ok(StoredState {
                    revision: row.get(0)?,
                    account_id: row.get(1)?,
                    account_name: row.get(2)?,
                    start_field: row.get(3)?,
                    last_started_at: row.get(4)?,
                    last_finished_at: row.get(5)?,
                    issue_count: row.get(6)?,
                    context_count: row.get(7)?,
                    project_count: row.get(8)?,
                    unreadable_links: row.get(9)?,
                    incomplete_link_lists: row.get(10)?,
                    last_full_finished_at: row.get(11)?,
                    full_projects: row
                        .get::<_, Option<String>>(12)?
                        .and_then(|text| serde_json::from_str(&text).ok()),
                })
            },
        )?)
    })
}

/// Everything one read returns. The revision belongs to these rows.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    /// The revision the rows were read at.
    pub revision: i64,
    /// Every saved issue, normal and context, oldest first.
    pub issues: Vec<IssueRow>,
    /// Every saved link.
    pub links: Vec<LinkRow>,
}

/// The query for all rows, ordered by `created, id`.
pub const ISSUES_SQL: &str = "
SELECT i.id, i.key, i.project_id, i.project_key, i.summary, i.status_name, i.status_category,
       i.type_id, i.type_name, i.type_level, i.type_subtask, i.parent_id,
       EXISTS (SELECT 1 FROM parent_unavailable p WHERE p.parent_id = i.parent_id),
       i.labels, i.assignee_account_id, i.assignee_name, i.created, i.updated, i.due_date,
       i.start_date, i.start_field, i.is_context
FROM issues i ORDER BY i.created, i.id";

/// The query for all links, with the data of both ends.
pub const LINKS_SQL: &str = "
SELECT l.id, l.type_id, l.type_name, l.inward, l.outward,
       l.source_id, COALESCE(s.key, st.key), COALESCE(s.summary, st.summary),
       COALESCE(s.status_name, st.status_name), COALESCE(s.status_category, st.status_category),
       s.id IS NOT NULL,
       l.target_id, COALESCE(t.key, tt.key), COALESCE(t.summary, tt.summary),
       COALESCE(t.status_name, tt.status_name), COALESCE(t.status_category, tt.status_category),
       t.id IS NOT NULL
FROM links l
LEFT JOIN issues s ON s.id = l.source_id
LEFT JOIN link_targets st ON st.id = l.source_id
LEFT JOIN issues t ON t.id = l.target_id
LEFT JOIN link_targets tt ON tt.id = l.target_id
ORDER BY l.id";

/// Reads the saved issues and links in one snapshot.
pub fn snapshot(store: &Store) -> Result<Snapshot, StoreError> {
    store
        .read(|tx| {
            let revision: i64 =
                tx.query_row("SELECT revision FROM sync_state WHERE id = 1", [], |row| {
                    row.get(0)
                })?;
            let issues = {
                let mut statement = tx.prepare_cached(ISSUES_SQL)?;
                statement
                    .query_map([], |row| {
                        let labels: String = row.get(13)?;
                        Ok(IssueRow {
                            id: row.get(0)?,
                            key: row.get(1)?,
                            project_id: row.get(2)?,
                            project_key: row.get(3)?,
                            summary: row.get(4)?,
                            status_name: row.get(5)?,
                            status_category: row.get(6)?,
                            type_id: row.get(7)?,
                            type_name: row.get(8)?,
                            type_level: row.get(9)?,
                            type_subtask: row.get(10)?,
                            parent_id: row.get(11)?,
                            parent_unavailable: row.get(12)?,
                            labels: serde_json::from_str(&labels).unwrap_or_default(),
                            assignee_account_id: row.get(14)?,
                            assignee_name: row.get(15)?,
                            created: row.get(16)?,
                            updated: row.get(17)?,
                            due_date: row.get(18)?,
                            start_date: row.get(19)?,
                            start_field: row.get(20)?,
                            is_context: row.get::<_, i64>(21)? == 1,
                        })
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?
            };
            let links = {
                let mut statement = tx.prepare_cached(LINKS_SQL)?;
                statement
                    .query_map([], |row| {
                        Ok(LinkRow {
                            id: row.get(0)?,
                            type_id: row.get(1)?,
                            type_name: row.get(2)?,
                            inward: row.get(3)?,
                            outward: row.get(4)?,
                            source: LinkEnd {
                                id: row.get(5)?,
                                key: row.get(6)?,
                                summary: row.get(7)?,
                                status_name: row.get(8)?,
                                status_category: row.get(9)?,
                                saved: row.get(10)?,
                            },
                            target: LinkEnd {
                                id: row.get(11)?,
                                key: row.get(12)?,
                                summary: row.get(13)?,
                                status_name: row.get(14)?,
                                status_category: row.get(15)?,
                                saved: row.get(16)?,
                            },
                        })
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?
            };
            Ok(Snapshot {
                revision,
                issues,
                links,
            })
        })
        .map(|mut snapshot| {
            if let Some(overlay) = store.overlay() {
                overlay.apply_rows(&mut snapshot.issues, &mut snapshot.links);
            }
            snapshot
        })
}
