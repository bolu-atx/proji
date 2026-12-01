//! The send protocol for changes to Jira (stories 8.1 to 8.6).
//!
//! A change goes to a local test server, or, only with the person's permission, to a real site.
//!
//! **A test server.** Layers, every one checked again before a request:
//!
//! 1. `name::is_test_name(db_name)`: the data file belongs to a test server.
//! 2. `prepared.client.endpoint().local`.
//! 3. `WriteClient::for_test_server`.
//! 4. Each `WriteClient` method checks `endpoint().local` again.
//! 5. `Client::send_once` takes a test server only at a loopback address.
//!
//! **A real site** (story 8.6, `real.rs`, `permission.rs`). The data file is not a test one and the
//! endpoint is not local. With no readable permission nothing happens at all: the outbox is not
//! used, nothing is saved and no request goes out, not even `/myself`. Then:
//!
//! 1. before anything is saved: the permission names this site, account, project of the saved issue
//!    and action;
//! 2. after "Sending" is saved, right before the request: the file is read again, Jira is asked who
//!    is signed in and which project the issue is in, and everything must match, with no hold and no
//!    change of the settings;
//! 3. `WriteClient::with_permit` takes the permit for this one request;
//! 4. `Client::send_once` takes a real address only with a permit for exactly its method and path.
//!
//! A move or a rank never has a permit. Checking an unclear change only reads, and needs the same
//! site and account, not the permission. A local test server ignores the permission.
//!
//! The order of one change (each step is a durable commit unless it says otherwise):
//!
//! | # | Step | A crash right after leaves |
//! | --- | --- | --- |
//! | 1 | check: local, account, site, no hold, input, no other open change for it | nothing |
//! | 2 | take the write lock (a lock file; one write at a time for all windows and processes) | nothing |
//! | 3 | recover orphans, check again under the lock (also that a comment's draft is still the same) | rows made final, see below |
//! | 4 | save `Saved` | `Saved`: at the next start `NotSent` |
//! | 5 | `mark_sending`, save `Sending` | `Sending`: at the next start `Unclear` |
//! | 6 | gate again (hold, stop). Closed: save `NotSent`, send nothing | `Sending`: `Unclear` |
//! | 7 | send ONCE | `Sending`: `Unclear` (the request may have arrived) |
//! | 8 | save the result (and for a comment: the used comment ID, and delete the draft if its edit number is the posted one, in the same commit) | `Sending`: `Unclear` |
//!
//! If any save before step 7 fails, nothing is sent. If the save of step 8 fails, the file still
//! says `Sending`: the answer is "not known", and nothing is ever sent again (a part that is not
//! `Saved` cannot be marked `Sending`). Nothing is ever retried or sent again by itself.
//!
//! The write lock is held from step 2 to the end of step 8. A `Saved` or `Sending` row exists only
//! while its writer holds the lock. So whoever gets the lock knows that every `Saved` or `Sending`
//! row in the file belongs to a process that is gone (the system frees a lock when its process
//! dies), and `after_restart` runs for exactly those rows (`Outbox::recover`). A live process that
//! sends keeps the lock, so a second process cannot recover, check or send the same change.
//!
//! Closing the session or quitting during a send drops the future. The row stays `Sending`, and the
//! next start makes it `Unclear`. A cancel never turns a started request into "not sent".

use std::sync::Arc;

use crate::api::{ApiError, Client};
use crate::pending::{
    ChangeKind, CommentChange, Owner, PendingChange, PendingError, RefuseReason, Words, mark_done,
    mark_not_sent, mark_rejected, mark_sending, mark_unclear, refuse_if_open,
};
use crate::permission::{Action, Refusal};
use crate::store::outbox::codec::field_name;
use crate::store::outbox::{CommentDone, Extra, Message, Outbox, WriteStep};
use crate::store::{StoreError, name, read};
use crate::sync::{SyncError, Where, lock};
use crate::writes::{WriteClient, WriteOutcome, WriteResult};
use crate::writes_view::{AnswerKind, QuestionKind, WriteAnswer, say};

use super::Engine;
use super::details::{Flow, Mode, on_blocking};
use super::real::Real;

/// The outbox, the site and the account that a flow works in.
#[derive(Clone)]
pub struct Scope {
    /// The open outbox.
    pub outbox: Arc<Outbox>,
    /// The site key: the name of the issue cache file (a hash of the site).
    pub site: String,
    /// The account ID that the saved issues belong to.
    pub account: String,
    /// That account's display name, if saved.
    pub account_name: Option<String>,
}

/// Everything a write needs, checked.
pub struct Ready {
    /// The scope.
    pub scope: Scope,
    /// The kept client, with the engine's gate. Its account was checked.
    pub client: Client,
    /// How the change is sent.
    pub sender: Sender,
    /// Made before the client: it says if the settings or the token were saved since.
    pub mine: Arc<crate::sync::cancel::Cancel>,
}

/// How a ready change is sent.
pub enum Sender {
    /// To a local test server.
    Test(WriteClient),
    /// To a real site: checked again, and permitted, right before the request.
    Real(Real),
    /// Nothing is sent: a check of an unclear change on a real site only reads.
    ReadOnly,
}

/// What the caller wants to be ready for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    /// The check of an unclear change. It only reads.
    Check,
    /// A list for a menu: the choices of one action.
    Read(Action),
    /// A change.
    Write(Action),
    /// A move or a rank.
    Move,
}

/// What to write.
pub struct Plan {
    /// The change.
    pub kind: ChangeKind,
    /// Names for the screen.
    pub extra: Extra,
    /// The edit number of the draft that a comment posts.
    pub draft_edit: Option<i64>,
    /// True if a person accepted the warning about an earlier unclear post of the same draft.
    pub warning: bool,
}

/// An answer from ready words.
pub fn answer(
    kind: AnswerKind,
    local_id: Option<&str>,
    issue_id: &str,
    words: Words,
    unavailable: bool,
) -> WriteAnswer {
    WriteAnswer {
        kind,
        question: None,
        local_id: local_id.map(str::to_owned),
        issue_id: issue_id.to_owned(),
        title: words.title.to_owned(),
        what_to_do: words.what_to_do.to_owned(),
        screen_name: words.screen_name.to_owned(),
        unavailable,
    }
}

/// An answer from a title and a sentence (the words of a problem or a result).
pub fn text_answer(kind: AnswerKind, issue_id: &str, title: &str, what_to_do: &str) -> WriteAnswer {
    WriteAnswer {
        kind,
        question: None,
        local_id: None,
        issue_id: issue_id.to_owned(),
        title: title.to_owned(),
        what_to_do: what_to_do.to_owned(),
        screen_name: title.to_owned(),
        unavailable: false,
    }
}

fn refused(issue_id: &str, error: &PendingError) -> WriteAnswer {
    // Only the one exact confirmation becomes a question. Everything else is a plain refusal.
    let (kind, question) = match error.reason {
        RefuseReason::Repost { .. } => (AnswerKind::NeedsConfirmation, Some(QuestionKind::Repost)),
        _ => (AnswerKind::NotSent, None),
    };
    WriteAnswer {
        kind,
        question,
        local_id: None,
        issue_id: issue_id.to_owned(),
        title: error.title.to_owned(),
        what_to_do: error.what_to_do.to_owned(),
        screen_name: error.screen_name.to_owned(),
        unavailable: false,
    }
}

/// Runs blocking work on the outbox.
pub async fn on_outbox<T: Send + 'static>(
    outbox: &Arc<Outbox>,
    work: impl FnOnce(&Outbox) -> Result<T, StoreError> + Send + 'static,
) -> Result<T, StoreError> {
    let outbox = outbox.clone();
    on_blocking(move || work(&outbox)).await.and_then(|r| r)
}

/// Takes the write lock without waiting. `Ok(None)`: someone else sends.
pub(super) async fn take_lock(outbox: &Arc<Outbox>) -> Result<Option<lock::SyncLock>, StoreError> {
    let path = outbox.path().to_path_buf();
    on_blocking(move || lock::try_lock(&path))
        .await
        .and_then(|r| r)
}

impl Engine {
    /// Opens the outbox once. On the first open, it recovers the rows of processes that are gone
    /// (only if no live process sends: see the module text) and removes old final rows. A failure
    /// is not remembered: the next call tries again, and the file is never changed.
    pub(super) async fn outbox(self: &Arc<Self>) -> Result<Arc<Outbox>, StoreError> {
        if let Some(open) = self.writes().outbox.clone() {
            return Ok(open);
        }
        let engine = self.clone();
        on_blocking(move || engine.open_outbox())
            .await
            .and_then(|r| r)
    }

    /// Opens the outbox now (blocking), so that open changes show from the first read. A failure
    /// is not fatal: reading issues works, and a change says that changes are not available.
    pub fn init_changes(&self) -> Result<(), StoreError> {
        if self.writes().outbox.is_some() {
            return Ok(());
        }
        self.open_outbox().map(|_| ())
    }

    fn open_outbox(&self) -> Result<Arc<Outbox>, StoreError> {
        let dir = self.store.path().parent().ok_or_else(|| StoreError::Io {
            what: "the data folder is not known".to_owned(),
        })?;
        let outbox = Outbox::open(dir, &self.db_name, self.write_hook.clone())?;
        if let Some(held) = lock::try_lock(outbox.path())? {
            outbox.recover(self.now_secs())?;
            drop(held);
        }
        let outbox = Arc::new(outbox);
        self.prune_outbox(&outbox);
        // What the screens show of the changes now, so the first check after this start can tell what changed.
        self.seed_shown(&outbox);
        // Every reader of this store now shows the open changes (see `overlay.rs`).
        self.store
            .set_overlay(crate::overlay::source(outbox.clone(), self.db_name.clone()));
        let mut state = self.writes();
        Ok(state.outbox.get_or_insert(outbox).clone())
    }

    /// Removes final rows after a week, but never one that a screen or a person still needs: a
    /// `Done` change until a read newer than it was saved, and a message until it was dismissed.
    fn prune_outbox(&self, outbox: &Outbox) {
        let Ok(state) = read::state(&self.store) else {
            return;
        };
        let Some(account) = state.account_id else {
            return;
        };
        let week = 7 * 24 * 3600;
        let keep = |row: &crate::store::outbox::Row| {
            (row.message.is_some() && !row.dismissed)
                || crate::overlay::needed_for_display(&self.store, row)
        };
        let _ = outbox.prune(&self.db_name, &account, self.now_secs() - week, &keep);
    }

    /// The outbox with the site and the account of the saved issues. No request and no live check:
    /// drafts and the list of changes work for a real site too.
    pub(super) async fn scope(self: &Arc<Self>) -> Result<Scope, Words> {
        let outbox = self.outbox().await.map_err(|_| say::outbox_unavailable())?;
        let store = self.store.clone();
        let saved = on_blocking(move || read::state(&store))
            .await
            .and_then(|r| r)
            .map_err(|_| say::read_failed())?;
        let account = saved.account_id.ok_or_else(say::no_account)?;
        Ok(Scope {
            outbox,
            site: self.db_name.clone(),
            account,
            account_name: saved.account_name,
        })
    }

    /// Everything a write needs, or the answer that says why not. See the layers in the module
    /// text. The only request that can go out here is `/myself`, and only after the first checks.
    pub(super) async fn ready(
        self: &Arc<Self>,
        issue_id: &str,
        mode: Mode,
        need: Need,
    ) -> Result<Ready, Box<WriteAnswer>> {
        let no = |words: Words| answer(AnswerKind::NotSent, None, issue_id, words, false);
        let not_here = |words: Words| answer(AnswerKind::NotSent, None, issue_id, words, true);
        if self.cancel.is_set() {
            return Err(Box::new(no(say::gate_closed())));
        }
        let test = name::is_test_name(&self.db_name);
        // A real site, before anything: only with a permission. `move_issues` has already refused each
        // move that no permission can allow. A check of an unclear change only reads.
        // It is read once here, so that a difference from the one kept for the screens is not lost.
        let mut found = None;
        if !test && need != Need::Check {
            match self.permission().await {
                Ok(read) if read.permission.is_some() => found = Some(read),
                Ok(_) => {
                    return Err(Box::new(not_here(say::real_refused(Refusal::NoPermission))));
                }
                Err(words) => return Err(Box::new(not_here(words))),
            }
        }
        let prepare = self.prepare.clone();
        let prepared = on_blocking(move || prepare())
            .await
            .map_err(|_| Box::new(no(say::read_failed())))?;
        let prepared = match prepared {
            Ok(prepared) => prepared,
            Err(failure) => {
                return Err(Box::new(text_answer(
                    AnswerKind::NotSent,
                    issue_id,
                    &failure.problem.title,
                    &failure.problem.fix,
                )));
            }
        };
        // A test data file goes only to a test server, and a real one only to its site.
        if prepared.client.endpoint().local != test {
            return Err(Box::new(not_here(say::live_unavailable())));
        }
        if self.hold().is_some() {
            return Err(Box::new(no(say::gate_closed())));
        }
        let scope = self.scope().await.map_err(|words| {
            // An outbox that cannot be used makes changes unavailable, not just refused.
            let unavailable = words.title == say::outbox_unavailable().title;
            Box::new(answer(
                AnswerKind::NotSent,
                None,
                issue_id,
                words,
                unavailable,
            ))
        })?;
        // What is allowed on a real site is checked with the saved data, before any request.
        let action = match need {
            Need::Read(action) | Need::Write(action) => Some(action),
            Need::Move => Some(Action::Move),
            Need::Check => None,
        };
        if let (Some(found), Some(action)) = (&found, action) {
            let checked = self
                .real_before(found, &prepared.client, &scope.account, issue_id, action)
                .await;
            if let Err(words) = checked {
                return Err(Box::new(not_here(words)));
            }
        }
        let mine = self.new_cancel();
        let client = match self.details_client(&scope.account, None, mode, &mine).await {
            Ok((client, _)) => self.gated(&client, mode),
            Err(Flow::Halt(_)) => return Err(Box::new(no(say::gate_closed()))),
            Err(Flow::Done(parts)) => {
                return Err(Box::new(text_answer(
                    AnswerKind::NotSent,
                    issue_id,
                    "Jira could not be checked",
                    parts.text.as_deref().unwrap_or("Try again."),
                )));
            }
        };
        let sender = if test {
            match WriteClient::for_test_server(&client) {
                Some(writer) => Sender::Test(writer),
                None => return Err(Box::new(not_here(say::live_unavailable()))),
            }
        } else if client.endpoint().local {
            // The kept client must be one for the real site too.
            return Err(Box::new(not_here(say::live_unavailable())));
        } else if let Some(action) = action {
            let Some(permission) = found.and_then(|found| found.permission) else {
                return Err(Box::new(not_here(say::real_refused(Refusal::NoPermission))));
            };
            let source = self.settings_source.clone();
            let Some(settings) = on_blocking(move || source())
                .await
                .ok()
                .and_then(Result::ok)
            else {
                return Err(Box::new(no(say::read_failed())));
            };
            Sender::Real(Real {
                action,
                settings,
                permission,
            })
        } else {
            Sender::ReadOnly
        };
        Ok(Ready {
            scope,
            client,
            sender,
            mine,
        })
    }

    /// What a failed read does to the shared state: a 401 pauses, a 429 sets the hold.
    pub(super) fn read_failed_effects(&self, error: ApiError) {
        self.read_failed_at(error, self.generation());
    }

    /// The same for a read that began under the settings generation `generation` (`fail_at`).
    pub(super) fn read_failed_at(&self, error: ApiError, generation: u64) {
        if matches!(error, ApiError::Unauthorized | ApiError::RateLimited { .. }) {
            self.fail_at(&SyncError::Api(error, Where::Account), generation);
            self.wake_status();
            let _ = self.poke.send(());
        }
    }

    /// A hold or a pause from the result of a write. A `Retry-After` sets the shared hold (the later
    /// end wins); a 401 pauses as a sync's 401 does.
    pub(super) fn write_result_effects(&self, result: &WriteResult) {
        let error = match (result.wait, result.status) {
            (Some(wait), _) => Some(ApiError::RateLimited { wait }),
            (None, Some(401)) => Some(ApiError::Unauthorized),
            _ => None,
        };
        if let Some(error) = error {
            self.read_failed_effects(error);
        }
    }

    /// Runs one change with the protocol of the module text. Never panics. Sends at most once.
    pub(super) async fn run_change(self: &Arc<Self>, ready: Ready, plan: Plan) -> WriteAnswer {
        // A move has its own flow (`moves.rs`): several groups, a result for each issue. It never
        // goes down this path, which settles ONE part.
        if matches!(plan.kind, ChangeKind::Move(_)) {
            return answer(
                AnswerKind::NotSent,
                None,
                "",
                crate::pending::words::bad_input(),
                false,
            );
        }
        let scope = &ready.scope;
        let local = self.new_local_id();
        let owner = Owner {
            local_id: &local,
            site: &scope.site,
            account: &scope.account,
        };
        let candidate = match PendingChange::new(owner, plan.kind.clone()) {
            Ok(candidate) => candidate,
            Err(error) => return refused("", &error),
        };
        let issue_id = candidate.issue_id().to_owned();
        let outbox = scope.outbox.clone();
        // 2. The write lock: one write at a time, for all windows and processes.
        let held = match take_lock(&outbox).await {
            Ok(Some(held)) => held,
            Ok(None) => {
                return answer(AnswerKind::NotSent, None, &issue_id, say::busy(), false);
            }
            Err(_) => {
                return answer(
                    AnswerKind::NotSent,
                    None,
                    &issue_id,
                    say::outbox_unavailable(),
                    true,
                );
            }
        };
        let answer = self.locked_change(&ready, &plan, candidate).await;
        drop(held);
        self.changes_updated();
        if answer.kind == AnswerKind::Done {
            // The new value is saved normally by the safe details code. A failure changes nothing:
            // the change is still done.
            let _ = self.refresh_details(issue_id, Mode::Explicit).await;
            self.changes_updated();
            // This `Done` may still wait for a newer read (the refresh failed, or the clock went back). Record what
            // the screens show, so that the next sync's check only tells them when it changes.
            let (site, account) = (scope.site.clone(), scope.account.clone());
            let loaded = on_outbox(&scope.outbox, move |outbox| outbox.load(&site, &account)).await;
            if let Ok(loaded) = loaded {
                self.remember_shown(&loaded);
            }
        }
        answer
    }

    /// Steps 3 to 8, with the write lock held.
    async fn locked_change(
        self: &Arc<Self>,
        ready: &Ready,
        plan: &Plan,
        candidate: PendingChange,
    ) -> WriteAnswer {
        let scope = &ready.scope;
        let outbox = &scope.outbox;
        let issue_id = candidate.issue_id().to_owned();
        let local = candidate.local_id().to_owned();
        let not_sent = |words: Words| answer(AnswerKind::NotSent, None, &issue_id, words, false);
        // 3. Rows of dead processes become final. Then the checks, with nothing else changing them.
        let (site, account, now) = (scope.site.clone(), scope.account.clone(), self.now_secs());
        let loaded = on_outbox(outbox, move |outbox| {
            outbox.recover(now)?;
            outbox.load(&site, &account)
        })
        .await;
        let Ok(loaded) = loaded else {
            return answer(
                AnswerKind::NotSent,
                None,
                &issue_id,
                say::outbox_unavailable(),
                true,
            );
        };
        let field = field_name(candidate.kind());
        if loaded
            .unreadable
            .iter()
            .any(|row| row.issue_id == issue_id && row.field == field)
        {
            return not_sent(crate::pending::words::bad_input());
        }
        if let Err(error) = refuse_if_open(&loaded.open_changes(), &candidate, plan.warning) {
            return refused(&issue_id, &error);
        }
        // A comment is posted only if its draft is still the one that was read: an earlier press may
        // have posted and deleted it while this one read the comments. Nothing is posted twice.
        if let (ChangeKind::Comment(comment), Some(edit)) = (candidate.kind(), plan.draft_edit) {
            let (site, account, issue) =
                (scope.site.clone(), scope.account.clone(), issue_id.clone());
            let draft = on_outbox(outbox, move |outbox| {
                outbox.read_draft(&site, &account, &issue)
            })
            .await;
            match draft {
                // The text too: edit numbers start again after a draft is deleted.
                Ok(Some(draft))
                    if draft.edit_no == edit
                        && CommentChange::from_text(&issue_id, &issue_id, &draft.text, None)
                            .is_ok_and(|now| now.body == comment.body) => {}
                Ok(_) => return not_sent(say::draft_changed()),
                Err(_) => return not_sent(say::read_failed()),
            }
        }
        if self.hold().is_some() || self.cancel.is_set() {
            return not_sent(say::gate_closed());
        }
        if outbox.at(WriteStep::Checked).is_err() {
            return not_sent(say::save_failed());
        }
        // 4. Saved.
        let (change, extra, edit) = (candidate.clone(), plan.extra.clone(), plan.draft_edit);
        let saved = on_outbox(outbox, move |outbox| {
            outbox.insert(&change, &extra, edit, now)
        })
        .await;
        if saved.is_err() {
            return not_sent(say::save_failed());
        }
        self.changes_updated();
        // 5. Sending, saved durably BEFORE the request.
        let Ok(sending) = mark_sending(&candidate, candidate.all_parts()) else {
            let words = say::gate_closed();
            return self
                .settle_not_sent(outbox, &candidate, &issue_id, words)
                .await;
        };
        let change = sending.clone();
        let saved = on_outbox(outbox, move |outbox| {
            outbox.save(WriteStep::Sending, &change, None, now, None)
        })
        .await;
        if saved.is_err() {
            // The row stays `Saved` (a crash makes it `NotSent`). Try to say so at once.
            let words = say::gate_closed();
            return self
                .settle_not_sent(outbox, &candidate, &issue_id, words)
                .await;
        }
        // 6. Just before the request: on a real site every check again, and the permit for this one
        // request. Then the gate.
        let writer = match &ready.sender {
            Sender::Test(writer) => writer.clone(),
            Sender::Real(real) => {
                let permit = self
                    .real_permit(
                        &ready.client,
                        &scope.account,
                        std::slice::from_ref(&issue_id),
                        real,
                        None,
                        &ready.mine,
                    )
                    .await;
                let writer = permit.and_then(|permit| {
                    WriteClient::with_permit(&ready.client, permit)
                        .ok_or_else(say::live_unavailable)
                });
                match writer {
                    Ok(writer) => writer,
                    Err(words) => {
                        return self
                            .settle_not_sent(outbox, &sending, &issue_id, words)
                            .await;
                    }
                }
            }
            Sender::ReadOnly => {
                let words = say::live_unavailable();
                return self
                    .settle_not_sent(outbox, &sending, &issue_id, words)
                    .await;
            }
        };
        if self.cancel.is_set() || self.hold().is_some() || outbox.at(WriteStep::Gate).is_err() {
            let words = say::gate_closed();
            return self
                .settle_not_sent(outbox, &sending, &issue_id, words)
                .await;
        }
        // 7. Send ONCE. From here on, never "not sent" for a request that may be out.
        let result = send(&writer, &sending).await;
        let at = self.now_secs();
        let _ = outbox.at(WriteStep::Sent);
        self.write_result_effects(&result);
        // 8. Save the result.
        let all = sending.all_parts();
        let (next, message) = match result.outcome {
            WriteOutcome::Done => (mark_done(&sending, all, at), None),
            WriteOutcome::Rejected => (mark_rejected(&sending, all), Some(plain(&result))),
            WriteOutcome::NotSent => (mark_not_sent(&sending, all), Some(plain(&result))),
            WriteOutcome::Unclear => (mark_unclear(&sending, all, at), Some(plain(&result))),
        };
        let kind = match result.outcome {
            WriteOutcome::Done => AnswerKind::Done,
            WriteOutcome::Rejected => AnswerKind::Rejected,
            WriteOutcome::NotSent => AnswerKind::NotSent,
            WriteOutcome::Unclear => AnswerKind::Unclear,
        };
        let not_saved = || {
            answer(
                AnswerKind::Unclear,
                Some(&local),
                &issue_id,
                say::result_not_saved(),
                false,
            )
        };
        let Ok(next) = next else {
            return not_saved();
        };
        let done = (result.outcome == WriteOutcome::Done)
            .then(|| match sending.kind() {
                ChangeKind::Comment(comment) => Some(CommentDone {
                    issue_id: comment.issue_id.clone(),
                    draft_edit: plan.draft_edit.unwrap_or(-1),
                    comment_id: result.comment_id.clone(),
                }),
                _ => None,
            })
            .flatten();
        let saved = on_outbox(outbox, move |outbox| {
            outbox.save(
                WriteStep::Result,
                &next,
                message.as_ref(),
                at,
                done.as_ref(),
            )
        })
        .await;
        if saved.is_err() {
            return not_saved();
        }
        WriteAnswer {
            kind,
            question: None,
            local_id: Some(local),
            issue_id,
            title: result.title.to_owned(),
            what_to_do: result.what_to_do.to_owned(),
            screen_name: result.title.to_owned(),
            unavailable: false,
        }
    }

    /// Nothing went out: save `NotSent` if the change can still take it. If that save fails, the
    /// row keeps `Saved` or `Sending`, and the next start makes it `NotSent` or `Unclear`.
    async fn settle_not_sent(
        self: &Arc<Self>,
        outbox: &Arc<Outbox>,
        change: &PendingChange,
        issue_id: &str,
        words: Words,
    ) -> WriteAnswer {
        if let Ok(next) = mark_not_sent(change, change.all_parts()) {
            let message = Message::of(words);
            let now = self.now_secs();
            let _ = on_outbox(outbox, move |outbox| {
                outbox.save(WriteStep::NotSent, &next, Some(&message), now, None)
            })
            .await;
        }
        answer(
            AnswerKind::NotSent,
            Some(change.local_id()),
            issue_id,
            words,
            false,
        )
    }
}

pub(super) fn plain(result: &WriteResult) -> Message {
    Message::plain(result.title, result.what_to_do)
}

/// Sends the change with the write client: one request.
async fn send(writer: &WriteClient, change: &PendingChange) -> WriteResult {
    match change.kind() {
        ChangeKind::Status(status) => {
            writer
                .transition_issue(&status.issue_id, &status.transition_id)
                .await
        }
        ChangeKind::Assignee(assignee) => {
            writer
                .assign_issue(&assignee.issue_id, assignee.to.as_deref())
                .await
        }
        ChangeKind::Comment(comment) => {
            writer
                .add_comment_adf(&comment.issue_id, &comment.body)
                .await
        }
        ChangeKind::Label(change) => {
            writer
                .change_label(&change.issue_id, &change.label, change.add)
                .await
        }
        // Never reached: `run_change` refuses a move before anything is saved.
        ChangeKind::Move(_) => WriteResult::not_sent(
            "Not a change of one issue",
            "A move is sent by its own flow. Nothing was sent.",
        ),
    }
}
