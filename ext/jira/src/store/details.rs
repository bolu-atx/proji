//! The saved details of issues (story 4.1): the properties, the description and the comments.
//!
//! - One save is ONE transaction: the details row and every comment, written only after every
//!   request worked. Anything that fails, or is stopped at a step, changes nothing.
//! - A save never touches an `issues` row, the links or the sync revision. The list does not read
//!   again because of it.
//! - A save is refused if the file's account is not the account of the fetch (or no account is
//!   saved yet), and if the issue is no longer known: a row of `issues`, or an end of a saved link
//!   (story 4.2: the pane can open an issue that a link names but that is not saved). The details of a
//!   link end stay while the link stays (`remove_orphans`), and go with it in a full sync.
//! - The description and each comment are saved as the RAW ADF JSON and converted when they are
//!   read, so a fix of the converter also applies to saved details. A document past
//!   [`MAX_DOCUMENT_BYTES`] is not saved: its kind is `large`.
//! - When an issue leaves the store, a full sync deletes its details in the same save
//!   ([`remove_orphans`]), unless the issue is still an issue or an end of a saved link. A delta
//!   removes none.
//! - Blocking: call it inside `blocking(...)`. A save waits at most [`SAVE_WAIT`] for the writer,
//!   so it never holds up a sync's save.

use std::time::Duration;

use rusqlite::{OptionalExtension, Transaction, params};
use serde_json::{Map, Value};

use crate::detail::{Doc, IssueDetail};
use crate::pull_requests::{PullRequest, PullRequests, PullState};
use crate::store::{Store, StoreError};

/// The largest saved document (a description or one comment), in bytes of its JSON.
pub const MAX_DOCUMENT_BYTES: usize = 1_000_000;
/// The longest a details save waits for the writer connection or for SQLite's lock.
pub const SAVE_WAIT: Duration = Duration::from_secs(2);

/// One step of a details save. The hook runs after the step's work, and may stop the save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetailStep {
    /// The file's account is the account of the fetch.
    Account,
    /// The issue is a saved issue.
    Issue,
    /// The details row is written.
    Details,
    /// The comments are written.
    Comments,
    /// The pull requests are written (story 4.6).
    PullRequests,
    /// Everything is written. Only the commit is left.
    BeforeCommit,
}

/// Every step, in order.
pub const DETAIL_STEPS: [DetailStep; 6] = [
    DetailStep::Account,
    DetailStep::Issue,
    DetailStep::Details,
    DetailStep::Comments,
    DetailStep::PullRequests,
    DetailStep::BeforeCommit,
];

/// What a save did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saved {
    /// The details are saved.
    Saved,
    /// The details are saved, and they changed the issue's pull request summary (story 6.11): the
    /// new revision, for the screens to read again.
    Marked(i64),
    /// The issue is not a saved issue (it was removed meanwhile). Nothing was written.
    IssueGone,
}

/// What a saved document is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyKind {
    /// Jira did not say.
    Unknown,
    /// Jira said there is none.
    None,
    /// Raw ADF JSON is saved.
    Doc,
    /// It was past the size limit and is not saved.
    Large,
}

impl BodyKind {
    fn name(self) -> &'static str {
        match self {
            BodyKind::Unknown => "unknown",
            BodyKind::None => "none",
            BodyKind::Doc => "doc",
            BodyKind::Large => "large",
        }
    }

    fn of(name: &str) -> Self {
        match name {
            "none" => BodyKind::None,
            "doc" => BodyKind::Doc,
            "large" => BodyKind::Large,
            _ => BodyKind::Unknown,
        }
    }
}

/// A saved document: its kind and, for `Doc`, the raw JSON text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Body {
    /// What it is.
    pub kind: BodyKind,
    /// The raw ADF JSON, for [`BodyKind::Doc`].
    pub raw: Option<String>,
}

fn body_of(doc: &Doc) -> Body {
    match doc {
        Doc::Unknown => Body {
            kind: BodyKind::Unknown,
            raw: None,
        },
        Doc::None => Body {
            kind: BodyKind::None,
            raw: None,
        },
        Doc::Doc(value) => {
            let text = serde_json::to_string(value).unwrap_or_default();
            if text.is_empty() {
                Body {
                    kind: BodyKind::Unknown,
                    raw: None,
                }
            } else if text.len() > MAX_DOCUMENT_BYTES {
                Body {
                    kind: BodyKind::Large,
                    raw: None,
                }
            } else {
                Body {
                    kind: BodyKind::Doc,
                    raw: Some(text),
                }
            }
        }
    }
}

/// One saved comment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedComment {
    /// The comment ID.
    pub id: String,
    /// The author's account ID.
    pub author_id: Option<String>,
    /// The author's display name.
    pub author_name: Option<String>,
    /// When it was written (UTC).
    pub created: Option<String>,
    /// The body.
    pub body: Body,
}

/// The saved details of one issue.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedDetail {
    /// The issue ID.
    pub issue_id: String,
    /// The issue key at the time of the fetch.
    pub key: String,
    /// When the fetch started (UTC).
    pub fetched_at: String,
    /// The `updated` value of the issue that was fetched.
    pub issue_updated: Option<String>,
    /// The known properties (see `detail.rs`).
    pub props: Map<String, Value>,
    /// The IDs of the site's priorities, in its order.
    pub priority_order: Vec<String>,
    /// The description.
    pub description: Body,
    /// Every comment, oldest first.
    pub comments: Vec<SavedComment>,
    /// The GitHub pull requests, in the order to show (story 4.6).
    pub pull_requests: PullRequests,
}

/// Saves `detail` in one transaction. `account_id` is the account of the fetch and `fetched_at`
/// when the fetch started. `hook` runs after each step and may stop the save.
pub fn save(
    store: &Store,
    account_id: &str,
    fetched_at: &str,
    detail: &IssueDetail,
    hook: &mut dyn FnMut(DetailStep) -> Result<(), StoreError>,
) -> Result<Saved, StoreError> {
    store.write_quick(SAVE_WAIT, |tx| {
        let stored: Option<String> = tx.query_row(
            "SELECT account_id FROM sync_state WHERE id = 1",
            [],
            |row| row.get(0),
        )?;
        if stored.as_deref() != Some(account_id) {
            return Err(StoreError::AccountMismatch);
        }
        hook(DetailStep::Account)?;

        let saved: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM issues WHERE id = ?1)
                 OR EXISTS (SELECT 1 FROM links WHERE source_id = ?1)
                 OR EXISTS (SELECT 1 FROM links WHERE target_id = ?1)",
            [&detail.id],
            |row| row.get(0),
        )?;
        hook(DetailStep::Issue)?;
        if !saved {
            return Ok(Saved::IssueGone);
        }

        // The comments go with the old row (ON DELETE CASCADE).
        tx.execute("DELETE FROM details WHERE issue_id = ?1", [&detail.id])?;
        let description = body_of(&detail.description);
        tx.execute(
            "INSERT INTO details (issue_id, key, fetched_at, issue_updated, props,
                 description_kind, description, pull_requests)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                detail.id,
                detail.key,
                fetched_at,
                detail.updated,
                serde_json::to_string(&detail.props).unwrap_or_else(|_| "{}".to_owned()),
                description.kind.name(),
                description.raw,
                match detail.pull_requests {
                    PullRequests::NotRead => None,
                    PullRequests::Read(_) => Some("read"),
                    PullRequests::Unavailable => Some("unavailable"),
                },
            ],
        )?;
        hook(DetailStep::Details)?;

        let mut insert = tx.prepare_cached(
            "INSERT INTO comments (issue_id, id, position, author_id, author_name, created,
                 body_kind, body)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )?;
        for (position, comment) in detail.comments.iter().enumerate() {
            let body = body_of(&comment.body);
            insert.execute(params![
                detail.id,
                comment.id,
                i64::try_from(position).unwrap_or(i64::MAX),
                comment.author_id,
                comment.author_name,
                comment.created,
                body.kind.name(),
                body.raw,
            ])?;
        }
        drop(insert);
        hook(DetailStep::Comments)?;
        if let PullRequests::Read(pulls) = &detail.pull_requests {
            let mut insert = tx.prepare_cached(
                "INSERT INTO pull_requests (issue_id, position, number, title, state, url,
                     repository, updated)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )?;
            for (position, pull) in pulls.iter().enumerate() {
                insert.execute(params![
                    detail.id,
                    i64::try_from(position).unwrap_or(i64::MAX),
                    pull.number,
                    pull.title,
                    pull.state.name(),
                    pull.url,
                    pull.repository,
                    pull.updated,
                ])?;
            }
        }
        hook(DetailStep::PullRequests)?;
        let marked = crate::store::pulls::set_summary(
            tx,
            &detail.id,
            detail.pull_summary,
            crate::pull_summary::millis(fetched_at),
        )?;
        hook(DetailStep::BeforeCommit)?;
        if !marked {
            return Ok(Saved::Saved);
        }
        tx.execute(
            "UPDATE sync_state SET revision = revision + 1 WHERE id = 1",
            [],
        )?;
        let revision = tx.query_row("SELECT revision FROM sync_state WHERE id = 1", [], |row| {
            row.get(0)
        })?;
        Ok(Saved::Marked(revision))
    })
}

/// Reads the saved details of one issue, in one read transaction. `None` if none are saved.
pub fn read(store: &Store, issue_id: &str) -> Result<Option<SavedDetail>, StoreError> {
    store.read(|tx| {
        let row = tx
            .query_row(
                "SELECT key, fetched_at, issue_updated, props, description_kind, description,
                     pull_requests
                 FROM details WHERE issue_id = ?1",
                [issue_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<String>>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, Option<String>>(5)?,
                        row.get::<_, Option<String>>(6)?,
                    ))
                },
            )
            .optional()?;
        let Some((key, fetched_at, issue_updated, props, kind, raw, pulls_read)) = row else {
            return Ok(None);
        };
        let mut statement = tx.prepare_cached(
            "SELECT id, author_id, author_name, created, body_kind, body
             FROM comments WHERE issue_id = ?1 ORDER BY position",
        )?;
        let comments = statement
            .query_map([issue_id], |row| {
                Ok(SavedComment {
                    id: row.get(0)?,
                    author_id: row.get(1)?,
                    author_name: row.get(2)?,
                    created: row.get(3)?,
                    body: Body {
                        kind: BodyKind::of(&row.get::<_, String>(4)?),
                        raw: row.get(5)?,
                    },
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let pull_requests = match pulls_read.as_deref() {
            Some("read") => {
                let mut statement = tx.prepare_cached(
                    "SELECT number, title, state, url, repository, updated
                     FROM pull_requests WHERE issue_id = ?1 ORDER BY position",
                )?;
                let rows = statement
                    .query_map([issue_id], |row| {
                        Ok(PullRequest {
                            number: row.get(0)?,
                            title: row.get(1)?,
                            state: PullState::of(&row.get::<_, String>(2)?),
                            url: row.get(3)?,
                            repository: row.get(4)?,
                            updated: row.get(5)?,
                        })
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                PullRequests::Read(rows)
            }
            Some(_) => PullRequests::Unavailable,
            None => PullRequests::NotRead,
        };
        let mut order = tx.prepare_cached("SELECT id FROM priorities ORDER BY position, id")?;
        let priority_order = order
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        Ok(Some(SavedDetail {
            issue_id: issue_id.to_owned(),
            priority_order,
            key,
            fetched_at,
            issue_updated,
            props: serde_json::from_str(&props).unwrap_or_default(),
            description: Body {
                kind: BodyKind::of(&kind),
                raw,
            },
            comments,
            pull_requests,
        }))
    })
}

/// What decides whether an automatic refresh sends a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Freshness {
    /// The account whose data the file holds, if a sync finished.
    pub account_id: Option<String>,
    /// True if the issue is a saved issue.
    pub issue_saved: bool,
    /// True if the issue is an end of a saved link (it may not be a saved issue).
    pub link_end: bool,
    /// The saved issue's `updated` value.
    pub issue_updated: Option<String>,
    /// When the saved details were fetched, if any are saved.
    pub fetched_at: Option<String>,
    /// The `updated` value of the issue when the details were fetched.
    pub details_updated: Option<String>,
}

/// Reads [`Freshness`] in one read transaction.
pub fn freshness(store: &Store, issue_id: &str) -> Result<Freshness, StoreError> {
    store.read(|tx| {
        let account_id: Option<String> = tx.query_row(
            "SELECT account_id FROM sync_state WHERE id = 1",
            [],
            |row| row.get(0),
        )?;
        let issue: Option<Option<String>> = tx
            .query_row(
                "SELECT updated FROM issues WHERE id = ?1",
                [issue_id],
                |row| row.get(0),
            )
            .optional()?;
        let link_end: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM links WHERE source_id = ?1)
                 OR EXISTS (SELECT 1 FROM links WHERE target_id = ?1)",
            [issue_id],
            |row| row.get(0),
        )?;
        let details: Option<(String, Option<String>)> = tx
            .query_row(
                "SELECT fetched_at, issue_updated FROM details WHERE issue_id = ?1",
                [issue_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        Ok(Freshness {
            account_id,
            issue_saved: issue.is_some(),
            link_end,
            issue_updated: issue.flatten(),
            fetched_at: details.as_ref().map(|d| d.0.clone()),
            details_updated: details.and_then(|d| d.1),
        })
    })
}

/// Deletes the details (and their comments) of issues that are no longer rows of `issues` and no
/// end of a saved link. Called by a FULL sync's save, in the same transaction as the removal.
pub fn remove_orphans(tx: &Transaction<'_>) -> Result<(), StoreError> {
    tx.execute_batch(
        "DELETE FROM details
         WHERE issue_id NOT IN (SELECT id FROM issues)
           AND issue_id NOT IN (SELECT source_id FROM links UNION SELECT target_id FROM links);",
    )?;
    Ok(())
}
