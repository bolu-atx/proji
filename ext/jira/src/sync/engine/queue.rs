//! Sends changes in the background (story 8.10). A choice is saved as `Queued`, and the person goes
//! on. A thread of this session then sends its own queued changes, one at a time, oldest first.
//!
//! **Adding** ([`Engine::queue_begin`], [`Engine::queue_add`]) makes no request. On a real site it
//! needs the saved permission, and the change keeps what it began under (its [`Pass`]).
//!
//! **Sending** (`queue_send.rs`): the write lock, then the client and its checks, then what
//! Jira shows now (`queue_ask.rs`), then the time and the saved files, and only then the claim
//! (`Queued` becomes `Saved`). From there it is the one way to send of `writes.rs`: `Sending` is
//! saved first, then the permit, the pass once more, the gate, and ONE request. Until the claim, a
//! connection problem or a hold only makes the change wait. After it, nothing is ever tried again.
//!
//! **A refusal is final.** It is kept in memory first (`QueueState::refused`), and the pass is revoked.
//! Only then is it saved. If the save fails, only the save is tried again, with the first reason and
//! with no request. What was wrong can become right again, but that never brings a change back. For
//! the same reason a pass has the NUMBER of pauses, not only whether there is one now.
//!
//! **No save holds up the UI.** [`Signals`] has what the UI's thread needs (the question before
//! quitting, the stop, and the wake of the thread). Nothing there is held during a save. The
//! queue's own mutex is, so nothing on the UI's thread may take it.
//!
//! **The end.** [`Engine::stop`] sets the stop signal. Adding and the last clean-up use one mutex, and
//! adding checks the signal while it holds it. So each change is either refused, or settled by
//! the clean-up. If the clean-up cannot save, the owner's file stays, and another session proves
//! later that this owner is gone. A pass is only in memory, so no other session can ever send the change.
//!
//! **The thread** (`queue_send.rs`) waits on its own channel. Its runtime has a thread of its own and
//! lives as long as the queue: the client is shared, and a connection must not end because the queue
//! waits. If the thread panics, the same clean-up runs, and no change is accepted after it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, UNIX_EPOCH};

use super::Engine;
use super::details::on_blocking;
use super::real::Real;
use super::writes::{Plan, Scope, answer, on_outbox, refused, take_lock};
use crate::endpoint;
use crate::pending::queue_time::Moment;
use crate::pending::{ChangeKind, Owner, PendingChange, Words};
use crate::permission::{Action, Refusal};
use crate::store::outbox::owner::{Life, QueueOwner, life};
use crate::store::outbox::queue::{Ticket, Which};
use crate::store::outbox::{Message, Outbox};
use crate::store::{StoreError, name};
use crate::sync::cancel::Cancel;
use crate::sync::lock::SyncLock;
use crate::writes_view::{AnswerKind, QuitQuestion, WriteAnswer, say};

/// Gives the stamp of the saved settings, token file and permission (`permission/stamp.rs`).
/// `None`: it cannot be told, and nothing is queued or sent. Blocking.
pub type StampSource = Arc<dyn Fn() -> Option<String> + Send + Sync>;

/// How often something that is not queued tries to get the write lock: for 30 seconds.
const QUEUE_TURN: Duration = Duration::from_millis(50);
const QUEUE_TRIES: u32 = 600;

/// What a queued change began under. Only in memory: without it a change is never sent.
#[derive(Debug, Clone)]
pub(super) struct Pass {
    pub(super) queued: Moment,
    pub(super) guard: String,
    /// Made when the change began: it has the settings generation of that moment.
    pub(super) mine: Arc<Cancel>,
    /// On a real site: the permission and the settings of that moment.
    pub(super) real: Option<Real>,
    /// How many pauses there were. One that began and ended since then still counts.
    pub(super) pauses: u64,
    /// True once the change was refused or cancelled. It never becomes false again.
    pub(super) revoked: Arc<AtomicBool>,
    /// A comment only: the person said yes to posting it without the read of the comment IDs
    /// (`queue_comment.rs`). Only for this post.
    pub(super) unchecked: bool,
}

/// The queue of this session.
#[derive(Default)]
pub(super) struct QueueState {
    pub(super) owner: Option<QueueOwner>,
    pub(super) passes: HashMap<String, Pass>,
    /// The changes that must not be sent, with the first reason, until that is saved.
    pub(super) refused: HashMap<String, Message>,
    /// True after the last clean-up: there is no thread any more.
    pub(super) ended: bool,
    pub(super) worker: Option<JoinHandle<()>>,
    /// How many times in a row the account could not be checked. That is a problem of every change.
    pub(super) failures: usize,
    /// The changes that could not go on for a reason of their own: how many times, and when the next
    /// try is due (steady milliseconds). They hold up no other change.
    pub(super) tries: HashMap<String, (usize, i64)>,
    /// A save after the claim may have failed: a row can still say `Saved` or `Sending`, and no
    /// answer tells the person. The thread recovers it before it does anything else.
    pub(super) unsettled: bool,
}

/// What other threads, also the UI's, may touch at any time. Nothing here is held during a save.
#[derive(Default)]
pub(super) struct Signals {
    /// Wakes the queue's thread.
    pub(super) poke: Mutex<Option<Sender<()>>>,
    /// How many changes have a pass.
    waiting: AtomicUsize,
    /// How many changes are being added or sent now.
    sending: AtomicUsize,
    /// How many times a pause began.
    pub(super) pauses: AtomicU64,
    /// True once the person chose to quit. See `Engine::stopping`.
    pub(super) quitting: AtomicBool,
}

/// Why a change was not added.
enum AddNo {
    Words(Words),
    /// The rules for a second open change, with their reason.
    Refused(crate::pending::PendingError),
}

/// A change that may be queued, before its details are known.
pub(super) struct Begun {
    /// Where it is saved.
    pub(super) scope: Scope,
    pass: Pass,
}

impl Begun {
    /// A comment that the person said yes to posting without the read of the comment IDs.
    pub(super) fn accept_unchecked(&mut self) {
        self.pass.unchecked = true;
    }
}

/// A change that is being added or sent. See [`Engine::count_sending`].
pub(super) struct Sending(Arc<Engine>);

impl Drop for Sending {
    fn drop(&mut self) {
        self.0.signals.sending.fetch_sub(1, Ordering::SeqCst);
    }
}

pub(super) fn action_of(kind: &ChangeKind) -> Option<Action> {
    match kind {
        ChangeKind::Status(_) => Some(Action::Status),
        ChangeKind::Assignee(_) => Some(Action::Assignee),
        ChangeKind::Label(_) => Some(Action::Labels),
        ChangeKind::Parent(_) => Some(Action::Parent),
        ChangeKind::Move(_) => Some(Action::Move),
        ChangeKind::Comment(_) => Some(Action::Comment),
    }
}

fn no(issue_id: &str, words: Words, unavailable: bool) -> Box<WriteAnswer> {
    Box::new(answer(
        AnswerKind::NotSent,
        None,
        issue_id,
        words,
        unavailable,
    ))
}

impl Engine {
    pub(super) fn queue(&self) -> MutexGuard<'_, QueueState> {
        self.queue.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub(super) fn moment(&self) -> Moment {
        let millis = |d: Duration| i64::try_from(d.as_millis()).unwrap_or(i64::MAX);
        Moment {
            // A clock before 1970 gives 0: it was set back, so nothing can be proved with it.
            wall: (self.clock)().duration_since(UNIX_EPOCH).map_or(0, millis),
            steady: millis((self.steady)()),
        }
    }

    pub(super) async fn stamp(&self) -> Option<String> {
        let source = self.stamp_source.clone();
        on_blocking(move || source()).await.ok().flatten()
    }

    /// The first half of adding a change: whether one may be queued now. It makes no request and no
    /// client. On a real site with no permission it does not even open the outbox.
    pub(super) async fn queue_begin(
        self: &Arc<Self>,
        issue_id: &str,
        action: Action,
    ) -> Result<Begun, Box<WriteAnswer>> {
        if self.cancel.is_set() {
            return Err(no(issue_id, self.gate_words(), false));
        }
        // The generation, the pauses and the stamp first: a save during the next steps makes them old.
        let mine = self.new_cancel();
        let pauses = self.signals.pauses.load(Ordering::SeqCst);
        let guard = self.stamp().await;
        let test = name::is_test_name(&self.db_name);
        let mut found = None;
        if !test {
            let read = self.permission().await;
            let read = read.map_err(|words| no(issue_id, words, true))?;
            if read.permission.is_none() {
                let words = say::real_refused(Refusal::NoPermission);
                return Err(no(issue_id, words, true));
            }
            found = Some(read);
        }
        let Some(guard) = guard else {
            return Err(no(issue_id, say::settings_unknown(), false));
        };
        if self.pause_why().is_some() {
            return Err(no(issue_id, say::queue_paused(), false));
        }
        let scope = self.scope().await.map_err(|words| {
            let unavailable = words.title == say::outbox_unavailable().title;
            no(issue_id, words, unavailable)
        })?;
        // A crashed copy must not stand in the way, and its changes must not count as what the
        // person sees: the caller reads that next. A failure leaves them, which only refuses more.
        let (engine, outbox) = (self.clone(), scope.outbox.clone());
        let _ = on_blocking(move || engine.settle_abandoned(&outbox)).await;
        let mut real = None;
        if let Some(found) = found
            && let Some(permission) = found.permission.clone()
        {
            let changed = || no(issue_id, say::real_refused(Refusal::OtherSite), true);
            let site = endpoint::resolve(&permission.site, None).map_err(|_| changed())?;
            self.real_before(&found, &site, &scope.account, issue_id, action)
                .await
                .map_err(|words| no(issue_id, words, true))?;
            let source = self.settings_source.clone();
            let settings = on_blocking(move || source()).await.ok();
            let Some(Ok(settings)) = settings else {
                return Err(no(issue_id, say::settings_unknown(), false));
            };
            real = Some(Real {
                action,
                settings,
                permission,
            });
        }
        if self.stamp().await.as_ref() != Some(&guard) {
            return Err(no(issue_id, say::real_refused(Refusal::Changed), false));
        }
        let pass = Pass {
            queued: self.moment(),
            guard,
            mine,
            real,
            pauses,
            revoked: Arc::default(),
            unchecked: false,
        };
        Ok(Begun { scope, pass })
    }

    /// The second half: saves the change as `Queued`, durably, and wakes the thread. Any answer but
    /// `Queued` means that nothing was queued.
    pub(super) async fn queue_add(self: &Arc<Self>, begun: Begun, plan: Plan) -> WriteAnswer {
        let Begun { scope, mut pass } = begun;
        let local = self.new_local_id();
        let owner = Owner {
            local_id: &local,
            site: &scope.site,
            account: &scope.account,
        };
        let change = match PendingChange::queued(owner, plan.kind.clone()) {
            Ok(change) if action_of(change.kind()).is_some() => change,
            _ => return *no("", crate::pending::words::bad_input(), false),
        };
        let issue_id = change.issue_id().to_owned();
        pass.queued = self.moment();
        let engine = self.clone();
        let outbox = scope.outbox.clone();
        let saved = on_blocking(move || engine.add_now(&outbox, &change, &plan, pass))
            .await
            .and_then(|saved| saved);
        match saved {
            Ok(Ok(())) => {
                self.changes_updated();
                answer(
                    AnswerKind::Queued,
                    Some(&local),
                    &issue_id,
                    say::queued(),
                    false,
                )
            }
            Ok(Err(AddNo::Words(words))) => *no(&issue_id, words, false),
            // The rules for a second open change: the one exact confirmation is a question.
            Ok(Err(AddNo::Refused(error))) => refused(&issue_id, &error),
            Err(_) => *no(&issue_id, say::save_failed(), false),
        }
    }

    /// Adds the change while holding the queue's mutex. See "The end" in the module text. Blocking.
    fn add_now(
        self: &Arc<Self>,
        outbox: &Arc<Outbox>,
        change: &PendingChange,
        plan: &Plan,
        pass: Pass,
    ) -> Result<Result<(), AddNo>, StoreError> {
        // Before the mutex: the question before quitting counts this change already.
        let _adding = self.count_sending();
        let mut queue = self.queue();
        if queue.ended && !self.cancel.is_set() {
            return Ok(Err(AddNo::Words(say::queue_broken())));
        }
        if self.stopping() {
            return Ok(Err(AddNo::Words(self.gate_words())));
        }
        if pass.pauses != self.signals.pauses.load(Ordering::SeqCst) {
            return Ok(Err(AddNo::Words(say::queue_paused())));
        }
        if pass.mine.generation() != self.generation() {
            return Ok(Err(AddNo::Words(say::real_refused(Refusal::Changed))));
        }
        self.start_queue(&mut queue)?;
        let owner = match &queue.owner {
            Some(owner) => owner.id().to_owned(),
            None => {
                // Its lock is held before any change names it.
                let owner = QueueOwner::start(outbox.path())?;
                let id = owner.id().to_owned();
                queue.owner = Some(owner);
                id
            }
        };
        let ticket = Ticket {
            owner,
            queued_at: pass.queued.wall,
            guard: pass.guard.clone(),
        };
        // The thread looks for the pass with the same mutex, so it never sees a row without one.
        let added = outbox.enqueue(change, &plan.extra, plan.draft_edit, plan.warning, &ticket)?;
        if let Err(error) = added {
            return Ok(Err(AddNo::Refused(error)));
        }
        queue.passes.insert(change.local_id().to_owned(), pass);
        self.count_waiting(&queue);
        self.poke_queue();
        Ok(Ok(()))
    }

    /// Wakes the thread, if there is one: it looks at everything again. It never waits for a save.
    pub(super) fn poke_queue(&self) {
        let poke = self.signals.poke.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(poke) = &*poke {
            let _ = poke.send(());
        }
    }

    /// Keeps the number of passes where nothing waits for a save. Call it after each change of them.
    pub(super) fn count_waiting(&self, queue: &QueueState) {
        let count = queue.passes.len();
        self.signals.waiting.store(count, Ordering::SeqCst);
    }

    /// Call it for each new pause, before others can see the pause. What was queued before it is
    /// never sent, also if the pause has ended when the thread looks.
    pub(super) fn count_pause(&self) {
        self.signals.pauses.fetch_add(1, Ordering::SeqCst);
        self.poke_queue();
    }

    /// The person chose to quit. From now on no change of any kind is sent, queued or not, and no
    /// gated read starts, also while the draft is still being saved. A request that is already out
    /// is not interrupted. It never waits.
    pub fn stop_queue(&self) {
        self.signals.quitting.store(true, Ordering::SeqCst);
        self.poke_queue();
    }

    /// True once the session stops or the person chose to quit. The last gate before EVERY change
    /// asks this, not only the stop signal: that one is set only after the draft was saved.
    pub(super) fn stopping(&self) -> bool {
        self.cancel.is_set() || self.signals.quitting.load(Ordering::SeqCst)
    }

    /// Why a closed gate stops a change: proji is ending, or requests are on hold.
    pub(super) fn gate_words(&self) -> Words {
        if self.stopping() {
            say::closing()
        } else {
            say::gate_closed()
        }
    }

    /// What the person is asked before proji quits, or `None` if nothing would be lost: a change of
    /// this session waits, or any change is being added or sent. It reads two numbers in memory, so it
    /// cannot fail, and it never waits for a save.
    pub fn quit_question(&self) -> Option<QuitQuestion> {
        let some = |number: &AtomicUsize| number.load(Ordering::SeqCst) > 0;
        (some(&self.signals.sending) || some(&self.signals.waiting)).then(QuitQuestion::words)
    }

    /// Takes the write lock for something that a PERSON asked for and that is not queued: a comment, a
    /// move or a check. While this session has queued changes, it waits for its turn: the person made
    /// both. It cannot tell who holds the lock, so it can also wait for another copy of proji then.
    /// `Ok(None)`: this session has no queued change, the wait was too long, or proji is ending.
    pub(super) async fn lock_after_queue(
        self: &Arc<Self>,
        outbox: &Arc<Outbox>,
    ) -> Result<Option<SyncLock>, StoreError> {
        let mut tries = QUEUE_TRIES;
        loop {
            if self.stopping() {
                return Ok(None);
            }
            let taken = take_lock(outbox).await?;
            // Only for the queue. A move or a comment that is being sent still refuses the next one.
            let waiting = self.signals.waiting.load(Ordering::SeqCst);
            let at_work = waiting > 0;
            if taken.is_some() || !at_work || tries == 0 {
                return Ok(taken);
            }
            tries -= 1;
            tokio::time::sleep(QUEUE_TURN).await;
        }
    }

    /// Counts a change as being added or sent until the result is dropped.
    pub(super) fn count_sending(self: &Arc<Self>) -> Sending {
        self.signals.sending.fetch_add(1, Ordering::SeqCst);
        Sending(self.clone())
    }

    /// Waits for the queue's thread. Call [`Engine::stop`] first. A request that went out is waited
    /// for (it has a time limit), so that its result is saved.
    pub(super) fn join_queue(&self) {
        let worker = self.queue().worker.take();
        if let Some(worker) = worker {
            let _ = worker.join();
        }
    }

    /// Cancels every change that this session queued. If that cannot be saved, they are still never
    /// sent. Blocking: never call it on the UI's thread.
    pub(super) fn cancel_queue(&self, words: Words) {
        let Some(outbox) = self.writes().outbox.clone() else {
            return;
        };
        let message = Message::of(words);
        let owner = {
            let mut queue = self.queue();
            // First in memory: from here on none of them can go out, whatever the save does.
            for (id, pass) in std::mem::take(&mut queue.passes) {
                pass.revoked.store(true, Ordering::SeqCst);
                queue.refused.entry(id).or_insert_with(|| message.clone());
            }
            self.count_waiting(&queue);
            queue.owner.as_ref().map(|o| o.id().to_owned())
        };
        if let Some(owner) = owner {
            let which = Which::Owner(&owner);
            let settled = outbox.settle_queued(which, &message, self.now_secs());
            if settled.is_ok_and(|count| count > 0) {
                self.changes_updated();
            }
        }
        self.poke_queue();
    }

    /// Call after the permission for a real site was saved or removed. Blocking.
    pub(crate) fn permission_saved(&self) {
        self.cancel_queue(say::queue_changed());
    }

    /// Settles the queued changes of owners that are proved to be gone. Others are left alone.
    /// Blocking.
    pub(super) fn settle_abandoned(&self, outbox: &Outbox) -> Result<(), StoreError> {
        let mut settled = 0;
        for owner in outbox.queue_owners()? {
            // Our own lock is held, so this never finds our own owner gone.
            if let Life::Gone(proof) = life(outbox.path(), &owner) {
                let message = Message::of(say::queue_abandoned());
                settled += outbox.settle_queued(Which::Owner(&owner), &message, self.now_secs())?;
                proof.forget();
            }
        }
        if settled > 0 {
            self.changes_updated();
        }
        Ok(())
    }

    /// A person cancels a queued change. It works for a change of another copy of proji too. If its
    /// turn came first, nothing is cancelled.
    pub async fn cancel_change(self: &Arc<Self>, local_id: String) -> WriteAnswer {
        let scope = match self.scope().await {
            Ok(scope) => scope,
            Err(words) => return *no("", words, true),
        };
        let (id, now) = (local_id.clone(), self.now_secs());
        let (site, account) = (scope.site.clone(), scope.account.clone());
        let settled = on_outbox(&scope.outbox, move |outbox| {
            let which = Which::One {
                local_id: &id,
                site: &site,
                account: &account,
            };
            let count = outbox.settle_queued(which, &Message::of(say::queue_cancelled()), now)?;
            if count > 0 {
                // The person did this, so there is no message for them to dismiss.
                let _ = outbox.dismiss(&site, &account, &id);
            }
            Ok(count)
        })
        .await;
        let words = match settled {
            Ok(0) => say::too_late_to_cancel(),
            Ok(_) => say::queue_cancelled(),
            Err(_) => say::cancel_failed(),
        };
        self.changes_updated();
        self.poke_queue();
        answer(AnswerKind::NotSent, Some(&local_id), "", words, false)
    }
}

/// The queue of a new engine.
pub(super) fn new_queue() -> Mutex<QueueState> {
    Mutex::new(QueueState::default())
}
