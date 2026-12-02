//! The rows of changes: write a new one, save a step, read the ones in scope, recover after a
//! restart, and prune.

use rusqlite::{Transaction, params};

use super::codec::{field_name, kind_from_json, kind_to_json, parts_from_json, parts_to_json};
use super::{CommentDone, Extra, Message, Outbox, WriteStep};
use crate::pending::{ChangeKind, Owner, PendingChange, PendingState, after_restart};
use crate::store::StoreError;
use crate::writes_view::say;

/// One change that was read back, with what the screen needs.
#[derive(Debug, Clone)]
pub struct Row {
    /// The change.
    pub change: PendingChange,
    /// Display names.
    pub extra: Extra,
    /// The message of a change that did not work or is not known, until dismissed.
    pub message: Option<Message>,
    /// True once a person dismissed the message.
    pub dismissed: bool,
    /// When the row was made, seconds.
    pub created_at: i64,
    /// When the change became final, seconds.
    pub finished_at: Option<i64>,
    /// The run of the app that last checked this change by itself.
    pub auto_boot: Option<String>,
    /// When the change was last checked, seconds.
    pub last_check_at: Option<i64>,
    /// The edit number of the draft that a comment change posts.
    pub draft_edit: Option<i64>,
}

/// A row in scope that cannot be restored. It is kept, never sent, and reported with words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreadable {
    /// The local ID.
    pub local_id: String,
    /// The issue it was for.
    pub issue_id: String,
    /// `status`, `assignee`, `comment` or `move`.
    pub field: String,
}

/// Everything in scope.
#[derive(Debug, Clone, Default)]
pub struct Loaded {
    /// The rows that restored, oldest first.
    pub rows: Vec<Row>,
    /// The rows that did not restore.
    pub unreadable: Vec<Unreadable>,
}

impl Loaded {
    /// The changes that are still open.
    pub fn open_changes(&self) -> Vec<PendingChange> {
        self.rows
            .iter()
            .filter(|row| row.change.is_open())
            .map(|row| row.change.clone())
            .collect()
    }
}

fn shown_json(extra: &Extra) -> String {
    serde_json::json!({"to_name": extra.to_name, "to_category": extra.to_category}).to_string()
}

fn extra_of(text: &str) -> Extra {
    let value: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
    let get = |key: &str| value.get(key).and_then(|v| v.as_str()).map(str::to_owned);
    Extra {
        to_name: get("to_name"),
        to_category: get("to_category"),
    }
}

pub(super) fn insert(
    outbox: &Outbox,
    change: &PendingChange,
    extra: &Extra,
    draft_edit: Option<i64>,
    now: i64,
) -> Result<(), StoreError> {
    outbox.store.write(|tx| {
        insert_in(tx, change, extra, draft_edit, now)?;
        outbox.at(WriteStep::Saved)
    })
}

/// Adds the row of a new change, in the caller's transaction.
pub(super) fn insert_in(
    tx: &Transaction<'_>,
    change: &PendingChange,
    extra: &Extra,
    draft_edit: Option<i64>,
    now: i64,
) -> Result<(), StoreError> {
    tx.execute(
        "INSERT INTO changes (local_id, site, account, issue_id, field, kind, parts, shown,
             created_at, updated_at, draft_edit)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9, ?10)",
        params![
            change.local_id(),
            change.site(),
            change.account(),
            change.issue_id(),
            field_name(change.kind()),
            kind_to_json(change.kind()),
            parts_to_json(change.parts()),
            shown_json(extra),
            now,
            draft_edit,
        ],
    )?;
    Ok(())
}

impl Outbox {
    /// Saves the state of one change after a step. `step` names the hook that may fail it. A
    /// message is saved with the state, and `finished` is the time a final state came. For a
    /// comment that is done, the draft is deleted only if its edit number is the posted one, and
    /// the new comment's ID is recorded: all in this one transaction.
    pub fn save(
        &self,
        step: WriteStep,
        change: &PendingChange,
        message: Option<&Message>,
        now: i64,
        done: Option<&CommentDone>,
    ) -> Result<(), StoreError> {
        self.save_row(step, change, message, false, now, done)
    }

    /// Saves a change after a check. Like [`Outbox::save`], but if every part is done, `message`
    /// takes the place of the old one, also when it is `None`: "not confirmed" is not true any more.
    pub fn save_checked(
        &self,
        change: &PendingChange,
        message: Option<&Message>,
        now: i64,
    ) -> Result<(), StoreError> {
        let done = |part: &crate::pending::Part| part.state == crate::pending::PendingState::Done;
        let replace = change.parts().iter().all(done);
        self.save_row(WriteStep::Result, change, message, replace, now, None)
    }

    fn save_row(
        &self,
        step: WriteStep,
        change: &PendingChange,
        message: Option<&Message>,
        replace: bool,
        now: i64,
        done: Option<&CommentDone>,
    ) -> Result<(), StoreError> {
        let finished = (!change.is_open()).then_some(now);
        self.store.write(|tx| {
            let changed = tx.execute(
                "UPDATE changes SET parts = ?2, updated_at = ?3,
                     finished_at = COALESCE(finished_at, ?4),
                     message_title = CASE WHEN ?8 THEN ?5 ELSE COALESCE(?5, message_title) END,
                     message_todo = CASE WHEN ?8 THEN ?6 ELSE COALESCE(?6, message_todo) END,
                     message_screen = CASE WHEN ?8 THEN ?7 ELSE COALESCE(?7, message_screen) END
                 WHERE local_id = ?1",
                params![
                    change.local_id(),
                    parts_to_json(change.parts()),
                    now,
                    finished,
                    message.map(|m| m.title.as_str()),
                    message.map(|m| m.what_to_do.as_str()),
                    message.map(|m| m.screen_name.as_str()),
                    replace,
                ],
            )?;
            if changed != 1 {
                return Err(StoreError::Io {
                    what: "the change is not in the outbox".to_owned(),
                });
            }
            if let Some(done) = done {
                tx.execute(
                    "DELETE FROM drafts WHERE site = ?1 AND account = ?2 AND issue_id = ?3
                         AND edit_no = ?4",
                    params![
                        change.site(),
                        change.account(),
                        done.issue_id,
                        done.draft_edit
                    ],
                )?;
                if let Some(id) = &done.comment_id {
                    tx.execute(
                        "INSERT OR IGNORE INTO used_comments
                             (site, account, comment_id, change_id, used_at)
                         VALUES (?1, ?2, ?3, ?4, ?5)",
                        params![change.site(), change.account(), id, change.local_id(), now],
                    )?;
                }
            }
            self.at(step)
        })
    }

    /// Records that a change was checked, and by which run of the app (`None` for a person's check).
    pub fn mark_checked(
        &self,
        local_id: &str,
        boot: Option<&str>,
        now: i64,
    ) -> Result<(), StoreError> {
        self.store.write(|tx| {
            tx.execute(
                "UPDATE changes SET last_check_at = ?2, auto_boot = COALESCE(?3, auto_boot)
                 WHERE local_id = ?1",
                params![local_id, now, boot],
            )?;
            Ok(())
        })
    }

    /// A person dismissed the message of a change.
    pub fn dismiss(&self, site: &str, account: &str, local_id: &str) -> Result<bool, StoreError> {
        self.store.write(|tx| {
            let n = tx.execute(
                "UPDATE changes SET message_dismissed = 1
                 WHERE local_id = ?1 AND site = ?2 AND account = ?3",
                params![local_id, site, account],
            )?;
            Ok(n == 1)
        })
    }

    /// Reads every row of this site and account. Rows of other accounts are not read at all.
    pub fn load(&self, site: &str, account: &str) -> Result<Loaded, StoreError> {
        self.store.read(|tx| load_in(tx, site, account))
    }

    /// The comment IDs that already proved a posted comment.
    pub fn used_comment_ids(&self, site: &str, account: &str) -> Result<Vec<String>, StoreError> {
        self.store.read(|tx| {
            let mut statement = tx
                .prepare("SELECT comment_id FROM used_comments WHERE site = ?1 AND account = ?2")?;
            Ok(statement
                .query_map(params![site, account], |row| row.get(0))?
                .collect::<rusqlite::Result<Vec<String>>>()?)
        })
    }

    /// Makes every `Saved` and `Sending` row final, as after a restart (`after_restart`): `Saved`
    /// becomes `NotSent`, `Sending` becomes `Unclear` with the end time `now`. The CALLER must hold
    /// the write lock: then no live process sends, so every such row belongs to a process that is
    /// gone. A row that does not restore is left as it is. Returns how many rows changed.
    pub fn recover(&self, now: i64) -> Result<usize, StoreError> {
        self.store.write(|tx| {
            let mut rows = Vec::new();
            {
                let mut statement = tx.prepare(
                    "SELECT local_id, site, account, kind, parts FROM changes
                     WHERE parts LIKE '%\"saved\"%' OR parts LIKE '%\"sending\"%'",
                )?;
                let mut found = statement.query([])?;
                while let Some(row) = found.next()? {
                    rows.push((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                    ));
                }
            }
            let mut changed = 0;
            for (local_id, site, account, kind, parts) in rows {
                let Some(change) = restore(&local_id, &site, &account, &kind, &parts) else {
                    continue;
                };
                let next = after_restart(&change, now);
                if next == change {
                    continue;
                }
                let finished = (!next.is_open()).then_some(now);
                tx.execute(
                    "UPDATE changes SET parts = ?2, updated_at = ?3,
                         finished_at = COALESCE(finished_at, ?4) WHERE local_id = ?1",
                    params![local_id, parts_to_json(next.parts()), now, finished],
                )?;
                // Nobody waits for the answer of a change that was queued. Without a reason, one that
                // was not sent would just disappear from the screens.
                if next.state() == PendingState::NotSent {
                    let why = say::queue_stopped();
                    tx.execute(
                        "UPDATE changes SET message_title = ?2, message_todo = ?3,
                             message_screen = ?4
                         WHERE local_id = ?1 AND queue_owner IS NOT NULL
                             AND message_title IS NULL",
                        params![local_id, why.title, why.what_to_do, why.screen_name],
                    )?;
                }
                changed += 1;
            }
            Ok(changed)
        })
    }

    /// Removes final rows that `keep` does not want, finished before `before`. Open rows are never
    /// removed. Returns how many went. Used comment IDs older than `before` go too.
    pub fn prune(
        &self,
        site: &str,
        account: &str,
        before: i64,
        keep: &dyn Fn(&Row) -> bool,
    ) -> Result<usize, StoreError> {
        let loaded = self.load(site, account)?;
        let old: Vec<String> = loaded
            .rows
            .iter()
            .filter(|row| !row.change.is_open())
            .filter(|row| row.finished_at.is_some_and(|at| at < before))
            .filter(|row| !keep(row))
            .map(|row| row.change.local_id().to_owned())
            .collect();
        self.store.write(|tx| {
            for id in &old {
                tx.execute("DELETE FROM changes WHERE local_id = ?1", params![id])?;
            }
            tx.execute(
                "DELETE FROM used_comments WHERE site = ?1 AND account = ?2 AND used_at < ?3",
                params![site, account, before],
            )?;
            Ok(old.len())
        })
    }
}

pub(super) fn restore(
    local_id: &str,
    site: &str,
    account: &str,
    kind: &str,
    parts: &str,
) -> Option<PendingChange> {
    let kind: ChangeKind = kind_from_json(kind)?;
    let parts = parts_from_json(parts)?;
    PendingChange::restore(
        Owner {
            local_id,
            site,
            account,
        },
        kind,
        parts,
    )
    .ok()
}

pub(super) fn load_in(
    tx: &Transaction<'_>,
    site: &str,
    account: &str,
) -> Result<Loaded, StoreError> {
    let mut statement = tx.prepare(
        "SELECT local_id, issue_id, field, kind, parts, shown, message_title, message_todo,
                message_screen, message_dismissed, created_at, finished_at, auto_boot,
                last_check_at, draft_edit
         FROM changes WHERE site = ?1 AND account = ?2 ORDER BY created_at, rowid",
    )?;
    let mut found = statement.query(params![site, account])?;
    let mut loaded = Loaded::default();
    while let Some(row) = found.next()? {
        let local_id: String = row.get(0)?;
        let issue_id: String = row.get(1)?;
        let field: String = row.get(2)?;
        let kind: String = row.get(3)?;
        let parts: String = row.get(4)?;
        let Some(change) = restore(&local_id, site, account, &kind, &parts) else {
            loaded.unreadable.push(Unreadable {
                local_id,
                issue_id,
                field,
            });
            continue;
        };
        let title: Option<String> = row.get(6)?;
        let todo: Option<String> = row.get(7)?;
        let screen: Option<String> = row.get(8)?;
        let message = match (title, todo) {
            (Some(title), Some(what_to_do)) => Some(Message {
                screen_name: screen.unwrap_or_else(|| title.clone()),
                title,
                what_to_do,
            }),
            _ => None,
        };
        loaded.rows.push(Row {
            change,
            extra: extra_of(&row.get::<_, String>(5)?),
            message,
            dismissed: row.get::<_, i64>(9)? == 1,
            created_at: row.get(10)?,
            finished_at: row.get(11)?,
            auto_boot: row.get(12)?,
            last_check_at: row.get(13)?,
            draft_edit: row.get(14)?,
        });
    }
    Ok(loaded)
}
