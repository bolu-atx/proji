//! The queue of changes (story 8.10): add one, read the ones of an owner, claim one, and settle
//! the ones that will not be sent.
//!
//! Each function reads and writes in ONE transaction, and each step needs the row to be queued at
//! that moment. So two steps never both win: a change is either cancelled or claimed, and two
//! processes cannot both queue changes that stand in each other's way.
//!
//! The order is the order of the rows, never the time: a clock that was set back changes no order.
//!
//! Nothing here sends anything. A claim needs the write lock (`sync/engine/queue.rs` holds it).

use rusqlite::{OptionalExtension, Transaction, params};

use super::codec::{field_name, kind_to_json, parts_to_json};
use super::rows::{insert_in, load_in, restore};
use super::{Extra, Message, Outbox, WriteStep};
use crate::pending::{
    ChangeKind, PendingChange, PendingError, PendingState, mark_claimed, mark_not_sent,
    refuse_if_open, words,
};
use crate::store::StoreError;

/// What a change is queued with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ticket {
    /// The ID of the owner. Its lock is already held.
    pub owner: String,
    /// When it was queued, in milliseconds since 1970.
    pub queued_at: i64,
    /// The saved settings and permission that it was queued under, as file identities.
    pub guard: String,
}

/// A queued change of one owner.
#[derive(Debug, Clone)]
pub struct Queued {
    /// The change, in state `Queued`.
    pub change: PendingChange,
    /// What it was queued with.
    pub ticket: Ticket,
    /// The edit number of the draft that a comment posts.
    pub draft_edit: Option<i64>,
}

/// Which queued changes to settle.
#[derive(Debug, Clone, Copy)]
pub enum Which<'a> {
    /// One change, if it belongs to this site and account: a person cancels it.
    One {
        /// The change's local ID.
        local_id: &'a str,
        /// The site of the open data.
        site: &'a str,
        /// The account of the open data.
        account: &'a str,
    },
    /// Every change of one owner, of any account.
    Owner(&'a str),
}

fn is_queued(change: &PendingChange) -> bool {
    change
        .parts()
        .iter()
        .all(|part| part.state == PendingState::Queued)
}

impl Outbox {
    /// Saves a new change as queued, durably. The rules for a second open change are checked in the
    /// same transaction, so the inner error means that nothing was saved.
    pub fn enqueue(
        &self,
        change: &PendingChange,
        extra: &Extra,
        draft_edit: Option<i64>,
        warning: bool,
        ticket: &Ticket,
    ) -> Result<Result<(), PendingError>, StoreError> {
        if !is_queued(change) {
            return Ok(Err(PendingError::new(words::wrong_state())));
        }
        self.store().write(|tx| {
            let loaded = load_in(tx, change.site(), change.account())?;
            let field = field_name(change.kind());
            let lost = loaded.unreadable.iter().any(|row| {
                row.field == field && (field == "move" || row.issue_id == change.issue_id())
            });
            if lost && field == "move" {
                // Its issues are not known: it stops every new move.
                return Ok(Err(PendingError::new(
                    crate::pending::move_words::unreadable_move(),
                )));
            }
            if lost {
                return Ok(Err(PendingError::new(words::bad_input())));
            }
            if let Err(error) = refuse_if_open(&loaded.open_changes(), change, warning) {
                return Ok(Err(error));
            }
            insert_in(tx, change, extra, draft_edit, ticket.queued_at / 1000)?;
            tx.execute(
                "UPDATE changes SET queue_owner = ?2, queued_at = ?3, queue_guard = ?4
                 WHERE local_id = ?1",
                params![
                    change.local_id(),
                    ticket.owner,
                    ticket.queued_at,
                    ticket.guard
                ],
            )?;
            self.at(WriteStep::Queued)?;
            Ok(Ok(()))
        })
    }

    /// The queued changes of one owner in one site and account, oldest first.
    pub fn queued(
        &self,
        owner: &str,
        site: &str,
        account: &str,
    ) -> Result<Vec<Queued>, StoreError> {
        self.store().read(|tx| {
            let mut statement = tx.prepare(
                "SELECT local_id, kind, parts, queued_at, queue_guard, draft_edit FROM changes
                 WHERE queue_owner = ?1 AND site = ?2 AND account = ?3
                     AND queued_at IS NOT NULL AND queue_guard IS NOT NULL
                 ORDER BY rowid",
            )?;
            let mut rows = statement.query(params![owner, site, account])?;
            let mut found = Vec::new();
            while let Some(row) = rows.next()? {
                let local_id: String = row.get(0)?;
                let kind: String = row.get(1)?;
                let parts: String = row.get(2)?;
                let Some(change) = restore(&local_id, site, account, &kind, &parts) else {
                    continue;
                };
                if !is_queued(&change) {
                    continue;
                }
                found.push(Queued {
                    change,
                    ticket: Ticket {
                        owner: owner.to_owned(),
                        queued_at: row.get(3)?,
                        guard: row.get(4)?,
                    },
                    draft_edit: row.get(5)?,
                });
            }
            Ok(found)
        })
    }

    /// Every owner that a queued change names. A row that cannot be read never counts: it is kept
    /// as it is.
    pub fn queue_owners(&self) -> Result<Vec<String>, StoreError> {
        self.store().read(|tx| {
            let mut owners: Vec<String> = Vec::new();
            for (owner, _) in queued_rows(tx, None)? {
                if !owners.contains(&owner) {
                    owners.push(owner);
                }
            }
            Ok(owners)
        })
    }

    /// Takes a queued change out of the queue: it becomes `Saved`. The CALLER must hold the write
    /// lock, as for every `Saved` row. `None`: it is not queued by this owner any more (for example,
    /// a person cancelled it), and nothing was changed.
    ///
    /// `new_kind` is a new body for the same change, saved in the same transaction: a comment records
    /// the comment IDs that its checks read (story 8.10, step 3). It must be the same kind of change
    /// for the same issue, or nothing is claimed.
    pub fn claim(
        &self,
        queued: &Queued,
        new_kind: Option<&ChangeKind>,
        now: i64,
    ) -> Result<Option<PendingChange>, StoreError> {
        let wanted = &queued.change;
        self.store().write(|tx| {
            let row: Option<(String, String)> = tx
                .query_row(
                    "SELECT kind, parts FROM changes
                     WHERE local_id = ?1 AND site = ?2 AND account = ?3
                         AND queue_owner = ?4 AND queued_at = ?5 AND queue_guard = ?6",
                    params![
                        wanted.local_id(),
                        wanted.site(),
                        wanted.account(),
                        queued.ticket.owner,
                        queued.ticket.queued_at,
                        queued.ticket.guard,
                    ],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()?;
            let Some((kind, parts)) = row else {
                return Ok(None);
            };
            let saved = restore(
                wanted.local_id(),
                wanted.site(),
                wanted.account(),
                &kind,
                &parts,
            );
            // What was checked is what is claimed: exactly the same change.
            let Some(saved) = saved.filter(|saved| saved == wanted) else {
                return Ok(None);
            };
            // A comment: the saved draft must still be the queued one, checked again here, in the
            // same transaction as the claim (story 8.10, step 3). An edit during the checks' reads
            // then stops it, and the queue says why at its next look.
            if let ChangeKind::Comment(comment) = saved.kind() {
                let draft: Option<(String, i64)> = tx
                    .query_row(
                        "SELECT body, edit_no FROM drafts
                         WHERE site = ?1 AND account = ?2 AND issue_id = ?3",
                        params![wanted.site(), wanted.account(), comment.issue_id],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .optional()?;
                let same = draft.is_some_and(|(text, edit_no)| {
                    Some(edit_no) == queued.draft_edit
                        && crate::pending::CommentChange::from_text(
                            &comment.issue_id,
                            &comment.draft_id,
                            &text,
                            None,
                        )
                        .is_ok_and(|now| now.body == comment.body)
                });
                if !same {
                    return Ok(None);
                }
            }
            let Ok(mut claimed) = mark_claimed(&saved, saved.all_parts()) else {
                return Ok(None);
            };
            if let Some(kind) = new_kind {
                // Only the comment IDs that the checks read may differ: the same issue, draft and body.
                let same = matches!(
                    (kind, saved.kind()),
                    (ChangeKind::Comment(new), ChangeKind::Comment(old))
                        if new.issue_id == old.issue_id
                            && new.draft_id == old.draft_id
                            && new.body == old.body
                );
                let Some(next) = same.then(|| claimed.with_kind(kind.clone())).flatten() else {
                    return Ok(None);
                };
                claimed = next;
            }
            tx.execute(
                "UPDATE changes SET parts = ?2, kind = ?4, updated_at = ?3 WHERE local_id = ?1",
                params![
                    claimed.local_id(),
                    parts_to_json(claimed.parts()),
                    now,
                    kind_to_json(claimed.kind())
                ],
            )?;
            self.at(WriteStep::Claimed)?;
            Ok(Some(claimed))
        })
    }

    /// Makes queued changes `NotSent`, with the reason. A change that is not queued any more is
    /// never touched. Returns how many changed. It needs no write lock.
    pub fn settle_queued(
        &self,
        which: Which<'_>,
        message: &Message,
        now: i64,
    ) -> Result<usize, StoreError> {
        self.store().write(|tx| {
            let mut settled = 0;
            for (owner, change) in queued_rows(tx, Some(which))? {
                let Ok(next) = mark_not_sent(&change, change.all_parts()) else {
                    continue;
                };
                settled += tx.execute(
                    "UPDATE changes SET parts = ?2, updated_at = ?3, finished_at = ?3,
                         message_title = ?4, message_todo = ?5, message_screen = ?6
                     WHERE local_id = ?1 AND queue_owner = ?7",
                    params![
                        next.local_id(),
                        parts_to_json(next.parts()),
                        now,
                        message.title,
                        message.what_to_do,
                        message.screen_name,
                        owner,
                    ],
                )?;
            }
            if settled > 0 {
                self.at(WriteStep::NotSent)?;
            }
            Ok(settled)
        })
    }
}

/// The rows that are queued now, with their owners, oldest first.
fn queued_rows(
    tx: &Transaction<'_>,
    which: Option<Which<'_>>,
) -> Result<Vec<(String, PendingChange)>, StoreError> {
    let mut statement = tx.prepare(
        "SELECT queue_owner, local_id, site, account, kind, parts FROM changes
         WHERE queue_owner IS NOT NULL ORDER BY rowid",
    )?;
    let mut rows = statement.query([])?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        let owner: String = row.get(0)?;
        let local_id: String = row.get(1)?;
        let site: String = row.get(2)?;
        let account: String = row.get(3)?;
        let wanted = match which {
            None => true,
            Some(Which::Owner(id)) => owner == id,
            Some(Which::One {
                local_id: id,
                site: in_site,
                account: of,
            }) => local_id == id && site == in_site && account == of,
        };
        if !wanted {
            continue;
        }
        let (kind, parts): (String, String) = (row.get(4)?, row.get(5)?);
        if let Some(change) = restore(&local_id, &site, &account, &kind, &parts)
            && is_queued(&change)
        {
            found.push((owner, change));
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests;
