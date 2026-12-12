//! Checks of unclear changes, closing them, and dismissing messages (stories 8.1 to 8.3).
//!
//! **The recovery comes first, under the write lock.** Before a check looks at any row it runs
//! `Outbox::recover` while it holds the change file's write lock, exactly as the engine does at
//! start and before a send: with the lock held no live process is sending, so a `Sending` row is a
//! dead process's row and becomes `Unclear` (ended at the recovery second), and a `Saved` row
//! becomes `NotSent`. Without it, a move whose result could not be saved stayed `Sending` and its
//! "Check again" was refused as "not open". A recovery never sends, and a check whose lock is taken
//! refuses with "busy" (it never treats a change that is still going out as unclear).
//!
//! A change is unclear when it may or may not have been made. A check is a READ by issue ID (or a
//! complete comment list) that STARTS after the request ended. `pending::check_field` and
//! `pending::check_comment` decide. A check that proves nothing leaves the change unclear: not
//! found is never "not posted". When a check runs:
//!
//! - when a person asks (`Session.checkChange`), also during a pause, never during a hold;
//! - by itself, ONCE for each run of the app and each change, after a sync that worked (a good
//!   connection), and only when at least 60 seconds passed since the request ended (so a check can
//!   also say "not made"). A change that is unclear from an earlier run is checked once after the
//!   restart time plus 60 seconds. Never during a hold or a pause, never in a loop: the run of the
//!   app is saved with the change before the next one is looked at.
//!
//! Times are wall clock seconds. The read start and the request end are exact: the read start is
//! taken before the request, the end of a request that was cut by a restart is the restart time. If
//! the clock jumps BACK, a check whose read starts at or before the end proves nothing and the
//! change stays unclear (the person can check again later or close it with a warning). A jump
//! FORWARD can make the 60 seconds pass early: then a read that shows the old value may say "not
//! made" too soon. The proof of "done" never depends on that wait.

use std::sync::Arc;

use serde_json::Value;

use super::Engine;
use super::details::Mode;
use super::writes::{Need, answer, on_outbox, take_lock, text_answer};
use crate::detail::Doc;
use crate::pending::moves::unclear_end;
use crate::pending::{
    ChangeField, ChangeKind, CommentCheck, CommentCheckInput, CommentFact, FieldCheck,
    PendingState, RefuseReason, apply_comment_check, apply_field_check, check_comment, check_field,
    close_all_unclear,
    words::{self},
};
use crate::store::outbox::{CommentDone, Message, Row, WriteStep};
use crate::writes_view::{AnswerKind, QuestionKind, WriteAnswer, say};

/// Seconds after the end of a request before a check may run by itself.
pub const AUTO_CHECK_AFTER: i64 = 60;

/// A label's presence as the two values that [`check_field`] compares.
fn presence(has: bool) -> &'static str {
    if has { "present" } else { "absent" }
}

impl Engine {
    /// Checks one unclear change. `explicit` is true when a person asked.
    pub async fn check_change(self: &Arc<Self>, local_id: String, explicit: bool) -> WriteAnswer {
        let mode = if explicit { Mode::Explicit } else { Mode::Auto };
        let scope = match self.scope().await {
            Ok(scope) => scope,
            Err(words) => return answer(AnswerKind::NotSent, None, "", words, true),
        };
        let (site, account) = (scope.site.clone(), scope.account.clone());
        // A row that one process is sending is never treated as "not known" while it may still be
        // going out: that would tell the person a change is unclear when it is about to land, and
        // hide it from the result. So the recovery that `Engine` already runs at every start runs
        // here too, under the SAME write lock and BEFORE the row is looked at: with the lock held,
        // no live process sends, so every `Saved` and `Sending` row belongs to a process that is
        // gone (`Outbox::recover`: `Saved` becomes `NotSent`, `Sending` becomes `Unclear`, ended at
        // the recovery second). It only changes rows: it never sends a request. A process that is
        // sending keeps the lock, so this refuses with "busy" instead.
        let at = self.now_secs();
        // An automatic check runs in the sync's thread. It never waits: the next sync tries again.
        let held = if explicit {
            self.lock_after_queue(&scope.outbox).await
        } else {
            take_lock(&scope.outbox).await
        };
        let held = match held {
            Ok(Some(held)) => held,
            Ok(None) => return answer(AnswerKind::NotSent, None, "", say::busy(), false),
            Err(_) => {
                return answer(
                    AnswerKind::NotSent,
                    None,
                    "",
                    say::outbox_unavailable(),
                    true,
                );
            }
        };
        let (site, account) = (site.clone(), account.clone());
        let loaded = on_outbox(&scope.outbox, move |outbox| {
            outbox.recover(at)?;
            outbox.load(&site, &account)
        })
        .await;
        drop(held);
        let Ok(loaded) = loaded else {
            return answer(
                AnswerKind::NotSent,
                None,
                "",
                say::outbox_unavailable(),
                true,
            );
        };
        let Some(row) = loaded
            .rows
            .into_iter()
            .find(|row| row.change.local_id() == local_id)
            .filter(|row| row.change.state() == PendingState::Unclear)
        else {
            return answer(AnswerKind::NotSent, None, "", say::no_such_change(), false);
        };
        let issue_id = row.change.issue_id().to_owned();
        let ready = match self.ready(&issue_id, mode, Need::Check).await {
            Ok(ready) => ready,
            Err(no) => return *no,
        };
        if self.hold().is_some() || (mode == Mode::Auto && self.pause_why().is_some()) {
            return answer(
                AnswerKind::NotSent,
                None,
                &issue_id,
                say::gate_closed(),
                false,
            );
        }
        // The check is a request: save its run first, so that nothing loops.
        let boot = (!explicit).then(|| self.writes().boot.clone());
        let (id, now) = (local_id.clone(), self.now_secs());
        let _ = on_outbox(&scope.outbox, move |outbox| {
            outbox.mark_checked(&id, boot.as_deref(), now)
        })
        .await;
        let started = self.now_secs();
        // A move has several parts and its own read (the lists of its places). It never goes down
        // the path below, which settles part 0 only.
        if matches!(row.change.kind(), ChangeKind::Move(_)) {
            return self.check_move(&scope, &ready, row, started).await;
        }
        let check = match row.change.kind() {
            ChangeKind::Comment(comment) => {
                let found = ready.client.all_comments(&issue_id).await;
                let list = match found {
                    Ok(list) => Some(list),
                    Err(error) => {
                        self.read_failed_at(error, ready.mine.generation());
                        None
                    }
                };
                let used = {
                    let (site, account) = (scope.site.clone(), scope.account.clone());
                    on_outbox(&scope.outbox, move |outbox| {
                        outbox.used_comment_ids(&site, &account)
                    })
                    .await
                    .unwrap_or_default()
                };
                let facts: Vec<CommentFact> = list
                    .iter()
                    .flatten()
                    .map(|c| CommentFact {
                        id: c.id.clone(),
                        author: c.author_id.clone(),
                        body: match &c.body {
                            Doc::Doc(value) => value.clone(),
                            _ => Value::Null,
                        },
                    })
                    .collect();
                let part = row.change.parts().first().copied();
                let verdict = check_comment(CommentCheckInput {
                    draft_body: &comment.body,
                    known_ids: comment.known_ids.as_deref(),
                    account: &scope.account,
                    comments: &facts,
                    list_complete: list.is_some(),
                    list_started: started,
                    request_ended: part.and_then(|p| p.request_ended),
                    already_used: &used,
                });
                Verdict::Comment(verdict)
            }
            // One label is there or it is not. A label that is there does not prove that our
            // request added it, so the words of a found result never say that (see `apply_verdict`).
            ChangeKind::Label(change) => {
                let read = match ready.client.issue_labels(&issue_id).await {
                    Ok(labels) => Some(presence(labels.contains(&change.label))),
                    Err(error) => {
                        self.read_failed_at(error, ready.mine.generation());
                        None
                    }
                };
                let ended = row.change.parts().first().and_then(|p| p.request_ended);
                let (old, new) = (presence(!change.add), presence(change.add));
                Verdict::Field(check_field(old, new, read, started, ended))
            }
            // A parent that is there does not prove that our request set it either.
            ChangeKind::Parent(change) => {
                let read = match ready.client.issue_parent(&issue_id).await {
                    Ok(parent) => Some(parent.unwrap_or_default()),
                    Err(error) => {
                        self.read_failed_at(error, ready.mine.generation());
                        None
                    }
                };
                let ended = row.change.parts().first().and_then(|p| p.request_ended);
                let (old, new) = (
                    change.from.clone().unwrap_or_default(),
                    change.to.clone().unwrap_or_default(),
                );
                Verdict::Field(check_field(&old, &new, read.as_deref(), started, ended))
            }
            kind => {
                let (old, new) = match kind {
                    ChangeKind::Status(s) => (s.from_status.clone(), s.to_status.clone()),
                    ChangeKind::Assignee(a) => (
                        a.from.clone().unwrap_or_default(),
                        a.to.clone().unwrap_or_default(),
                    ),
                    _ => {
                        return answer(
                            AnswerKind::Unclear,
                            None,
                            &issue_id,
                            words::wrong_state(),
                            false,
                        );
                    }
                };
                let read = match ready.client.issue_current(&issue_id).await {
                    Ok(current) => Some(match row.change.field() {
                        ChangeField::Status => current.status_id,
                        _ => current.assignee.unwrap_or_default(),
                    }),
                    Err(error) => {
                        self.read_failed_at(error, ready.mine.generation());
                        None
                    }
                };
                let ended = row.change.parts().first().and_then(|p| p.request_ended);
                Verdict::Field(check_field(&old, &new, read.as_deref(), started, ended))
            }
        };
        let answer = self.apply_verdict(&scope, row, check, started).await;
        self.changes_updated();
        if answer.kind == AnswerKind::Done {
            let _ = self.refresh_details(issue_id, Mode::Explicit).await;
            self.changes_updated();
        }
        answer
    }

    /// Applies a verdict under the write lock, on the freshest row.
    async fn apply_verdict(
        self: &Arc<Self>,
        scope: &super::writes::Scope,
        row: Row,
        verdict: Verdict,
        started: i64,
    ) -> WriteAnswer {
        let issue_id = row.change.issue_id().to_owned();
        let outbox = &scope.outbox;
        let path = outbox.path().to_path_buf();
        let held = super::details::on_blocking(move || crate::sync::lock::try_lock(&path))
            .await
            .and_then(|r| r);
        let Ok(Some(held)) = held else {
            return answer(AnswerKind::NotSent, None, &issue_id, say::busy(), false);
        };
        // The row may have changed (another window checked it): read it again.
        let (site, account, id) = (
            scope.site.clone(),
            scope.account.clone(),
            row.change.local_id().to_owned(),
        );
        let fresh = on_outbox(outbox, move |outbox| outbox.load(&site, &account))
            .await
            .ok()
            .and_then(|loaded| loaded.rows.into_iter().find(|r| r.change.local_id() == id));
        let Some(fresh) = fresh else {
            return answer(
                AnswerKind::NotSent,
                None,
                &issue_id,
                say::no_such_change(),
                false,
            );
        };
        let (next, message, done, result_words, kind) = match &verdict {
            Verdict::Field(check) => {
                let applied = apply_field_check(&fresh.change, 0, check, started);
                match (check, applied) {
                    (_, Err(error)) => {
                        drop(held);
                        return text_answer(
                            AnswerKind::NotSent,
                            &issue_id,
                            error.title,
                            error.what_to_do,
                        );
                    }
                    (FieldCheck::StillUnclear, Ok(next)) => (
                        next,
                        None,
                        None,
                        say::check_proved_nothing(),
                        AnswerKind::Unclear,
                    ),
                    (FieldCheck::Done, Ok(next)) => {
                        let found = match fresh.change.kind() {
                            ChangeKind::Label(_) => say::label_check_done(),
                            ChangeKind::Parent(_) => say::parent_check_done(),
                            _ => say::check_done(),
                        };
                        (next, None, None, found, AnswerKind::Done)
                    }
                    (FieldCheck::NotMade, Ok(next)) => (
                        next,
                        Some(Message::of(words::not_made())),
                        None,
                        words::not_made(),
                        AnswerKind::NotMade,
                    ),
                    (FieldCheck::ChangedElsewhere { .. }, Ok(next)) => (
                        next,
                        Some(Message::of(words::changed_elsewhere())),
                        None,
                        words::changed_elsewhere(),
                        AnswerKind::Closed,
                    ),
                }
            }
            Verdict::Comment(check) => {
                let applied = apply_comment_check(&fresh.change, check, started);
                match (check, applied) {
                    (_, Err(error)) => {
                        drop(held);
                        return text_answer(
                            AnswerKind::NotSent,
                            &issue_id,
                            error.title,
                            error.what_to_do,
                        );
                    }
                    (CommentCheck::Posted { matches }, Ok(next)) => {
                        let done = CommentDone {
                            issue_id: issue_id.clone(),
                            draft_edit: fresh.draft_edit.unwrap_or(-1),
                            comment_id: matches.first().cloned(),
                        };
                        (next, None, Some(done), say::check_done(), AnswerKind::Done)
                    }
                    (CommentCheck::CannotTell, Ok(next)) => (
                        next,
                        None,
                        None,
                        words::comment_cannot_tell(),
                        AnswerKind::Unclear,
                    ),
                }
            }
        };
        let changed = next != fresh.change;
        let now = self.now_secs();
        if changed {
            let saved = on_outbox(outbox, move |outbox| {
                outbox.save(
                    WriteStep::Result,
                    &next,
                    message.as_ref(),
                    now,
                    done.as_ref(),
                )
            })
            .await;
            if saved.is_err() {
                drop(held);
                return answer(
                    AnswerKind::NotSent,
                    None,
                    &issue_id,
                    say::save_failed(),
                    false,
                );
            }
        }
        drop(held);
        answer(
            kind,
            Some(fresh.change.local_id()),
            &issue_id,
            result_words,
            false,
        )
    }

    /// Closes an unclear change without a check. It stays "not known" forever: never done, never
    /// not sent. It needs the warning accepted first.
    pub async fn close_unclear_change(
        self: &Arc<Self>,
        local_id: String,
        warning_accepted: bool,
    ) -> WriteAnswer {
        let scope = match self.scope().await {
            Ok(scope) => scope,
            Err(words) => return answer(AnswerKind::NotSent, None, "", words, true),
        };
        let path = scope.outbox.path().to_path_buf();
        let held = super::details::on_blocking(move || crate::sync::lock::try_lock(&path))
            .await
            .and_then(|r| r);
        let Ok(Some(held)) = held else {
            return answer(AnswerKind::NotSent, None, "", say::busy(), false);
        };
        let (site, account) = (scope.site.clone(), scope.account.clone());
        let loaded = on_outbox(&scope.outbox, move |outbox| outbox.load(&site, &account)).await;
        let row = loaded
            .ok()
            .and_then(|l| l.rows.into_iter().find(|r| r.change.local_id() == local_id));
        let Some(row) = row else {
            return answer(AnswerKind::NotSent, None, "", say::no_such_change(), false);
        };
        let issue_id = row.change.issue_id().to_owned();
        // Every unclear part closes; a move may also hold done and rejected issues, which stay.
        let next = match close_all_unclear(&row.change, warning_accepted) {
            Ok(next) => next,
            Err(error) => {
                drop(held);
                // Only the missing warning asks a question. Every other error is a plain refusal.
                let (kind, question) = match error.reason {
                    RefuseReason::CloseWarning => {
                        (AnswerKind::NeedsConfirmation, Some(QuestionKind::Close))
                    }
                    _ => (AnswerKind::NotSent, None),
                };
                let mut no = text_answer(kind, &issue_id, error.title, error.what_to_do);
                no.question = question;
                return no;
            }
        };
        let message = Message::of(words::closed_unknown());
        let now = self.now_secs();
        let saved = on_outbox(&scope.outbox, move |outbox| {
            outbox.save(WriteStep::Result, &next, Some(&message), now, None)
        })
        .await;
        drop(held);
        self.changes_updated();
        if saved.is_err() {
            return answer(
                AnswerKind::NotSent,
                None,
                &issue_id,
                say::save_failed(),
                false,
            );
        }
        answer(
            AnswerKind::Closed,
            Some(row.change.local_id()),
            &issue_id,
            words::closed_unknown(),
            false,
        )
    }

    /// A person dismisses the message of a change that did not work or is not known.
    pub async fn dismiss_message(self: &Arc<Self>, local_id: String) -> bool {
        let Ok(scope) = self.scope().await else {
            return false;
        };
        let (site, account) = (scope.site.clone(), scope.account.clone());
        let done = on_outbox(&scope.outbox, move |outbox| {
            outbox.dismiss(&site, &account, &local_id)
        })
        .await
        .unwrap_or(false);
        if done {
            self.changes_updated();
        }
        done
    }

    /// After a sync that worked: checks the unclear changes that are due, one by one. Runs on the
    /// sync worker (it has no runtime of its own, so this makes one), never in a loop.
    pub(super) fn checks_after_sync(self: &Arc<Self>) {
        if self.cancel.is_set() || self.writes().outbox.is_none() {
            return;
        }
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return;
        };
        runtime.block_on(self.check_due());
    }

    /// Checks each unclear change once for this run of the app, if 60 seconds have passed.
    pub async fn check_due(self: &Arc<Self>) -> usize {
        let Ok(scope) = self.scope().await else {
            return 0;
        };
        let (site, account) = (scope.site.clone(), scope.account.clone());
        let Ok(loaded) = on_outbox(&scope.outbox, move |outbox| outbox.load(&site, &account)).await
        else {
            return 0;
        };
        // A sync can confirm a `Done` change (it waited for a newer read) without a new revision: the saved values
        // are the same. The screens must read again then, and only then: the event goes when the `Done` changes that
        // still wait for a newer read differ from what the screens were last told, never for a row that ended long
        // ago. It is sent before the checks below, so a check that runs never loses it.
        self.shown_after_sync(&loaded);
        let (boot, now) = (self.writes().boot.clone(), self.now_secs());
        let mut checked = 0;
        for row in loaded.rows {
            let ended = unclear_end(&row.change);
            let due = row.change.state() == PendingState::Unclear
                && row.auto_boot.as_deref() != Some(boot.as_str())
                && ended.is_some_and(|ended| now >= ended.saturating_add(AUTO_CHECK_AFTER));
            if due && !self.cancel.is_set() {
                self.check_change(row.change.local_id().to_owned(), false)
                    .await;
                checked += 1;
            }
        }
        checked
    }
}

/// What a read said about an unclear change.
enum Verdict {
    Field(FieldCheck),
    Comment(CommentCheck),
}
