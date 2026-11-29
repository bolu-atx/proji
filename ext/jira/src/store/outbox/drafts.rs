//! Drafts of comments: one for each site, account and issue. They are saved after each edit, and
//! they survive errors, restarts and rebuilds of the issue cache (they live in the outbox file).
//! An older save never replaces a newer one: every save carries an edit number that only grows.
//! `Debug` output never shows the text.

use rusqlite::{OptionalExtension, params};

use super::Outbox;
use crate::store::StoreError;
use crate::writes::MAX_COMMENT_CHARS;

/// A saved draft.
#[derive(Clone, PartialEq, Eq)]
pub struct Draft {
    /// The issue the draft is for.
    pub issue_id: String,
    /// The text. Never printed.
    pub text: String,
    /// The edit number of this text.
    pub edit_no: i64,
    /// When it was saved, seconds.
    pub updated_at: i64,
}

impl std::fmt::Debug for Draft {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Draft")
            .field("issue_id", &self.issue_id)
            .field("text", &"<draft text hidden>")
            .field("edit_no", &self.edit_no)
            .finish()
    }
}

/// What a save of a draft did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftSave {
    /// The text is saved with this edit number.
    Saved,
    /// A newer edit is saved already. This text was dropped.
    Stale {
        /// The edit number that is saved.
        current: i64,
    },
    /// The text is over the limit ([`MAX_COMMENT_CHARS`] characters). Nothing was saved.
    TooLong,
}

impl Outbox {
    /// Saves a draft, unless a newer edit is saved already.
    pub fn save_draft(
        &self,
        site: &str,
        account: &str,
        issue_id: &str,
        text: &str,
        edit_no: i64,
        now: i64,
    ) -> Result<DraftSave, StoreError> {
        if text.chars().count() > MAX_COMMENT_CHARS {
            return Ok(DraftSave::TooLong);
        }
        self.store().write(|tx| {
            let changed = tx.execute(
                "INSERT INTO drafts (site, account, issue_id, body, edit_no, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (site, account, issue_id) DO UPDATE SET
                     body = excluded.body, edit_no = excluded.edit_no,
                     updated_at = excluded.updated_at
                 WHERE excluded.edit_no > drafts.edit_no",
                params![site, account, issue_id, text, edit_no, now],
            )?;
            if changed == 1 {
                return Ok(DraftSave::Saved);
            }
            let (current, body): (i64, String) = tx.query_row(
                "SELECT edit_no, body FROM drafts WHERE site = ?1 AND account = ?2
                     AND issue_id = ?3",
                params![site, account, issue_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            Ok(if current == edit_no && body == text {
                DraftSave::Saved
            } else {
                DraftSave::Stale { current }
            })
        })
    }

    /// Reads the draft of an issue, if there is one.
    pub fn read_draft(
        &self,
        site: &str,
        account: &str,
        issue_id: &str,
    ) -> Result<Option<Draft>, StoreError> {
        self.store().read(|tx| {
            Ok(tx
                .query_row(
                    "SELECT body, edit_no, updated_at FROM drafts
                     WHERE site = ?1 AND account = ?2 AND issue_id = ?3",
                    params![site, account, issue_id],
                    |row| {
                        Ok(Draft {
                            issue_id: issue_id.to_owned(),
                            text: row.get(0)?,
                            edit_no: row.get(1)?,
                            updated_at: row.get(2)?,
                        })
                    },
                )
                .optional()?)
        })
    }
}
