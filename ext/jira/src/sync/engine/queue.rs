//! Sends changes in the background (story 8.10). A choice is saved as `Queued`, and the person goes
//! on. A thread of this session then sends its own queued changes, one at a time, oldest first.
//!
//! **Adding** ([`Engine::queue_begin`], [`Engine::queue_add`]) makes no request. On a real site it
//! needs the saved permission, and the change keeps what it began under (its [`Pass`]).
//!
//! **Sending** ([`Engine::queue_step`]): the write lock, then the client and its checks, then what
//! Jira shows now (`queue_ask.rs`), then the time and the saved files, and only then the claim
//! (`Queued` becomes `Saved`). From there it is the one way to send of `writes.rs`: `Sending` is
//! saved first, then the permit, the pass once more, the gate, and ONE request. Until the claim, a
//! connection problem or a hold only makes the change wait. After it, nothing is ever tried again.
//!
//! **The end.** [`Engine::stop`] sets the stop signal. Adding and the last clean-up use one mutex, and
//! adding checks the signal while it holds it. So each change is either refused, or settled by
//! the clean-up. If the clean-up cannot save, the owner's file stays, and another session proves
//! later that this owner is gone. A pass is only in memory, so no other session can ever send the change.
//!
//! **The thread** never waits on the shared stop signal: `Cancel` wakes ONE waiter, and the queue could
//! take the wake of a sync. It has its own channel. Its runtime has a thread of its own and lives as
//! long as the queue: the client is shared, and a connection must not end because the queue waits.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, UNIX_EPOCH};

use super::Engine;
use super::details::{Mode, on_blocking};
use super::queue_ask::Asked;
use super::real::Real;
use super::writes::{Need, Plan, Scope, Sender as SendWith, answer, on_outbox, take_lock};
use crate::endpoint;
use crate::pending::queue_time::{InTime, Moment, in_time};
use crate::pending::{ChangeKind, Owner, PendingChange, Words};
use crate::permission::{Action, Refusal};
use crate::store::outbox::owner::{Life, QueueOwner, life};
use crate::store::outbox::queue::{Queued, Ticket, Which};
use crate::store::outbox::{Message, Outbox};
use crate::store::{StoreError, name};
use crate::sync::cancel::Cancel;
use crate::sync::lock::SyncLock;
use crate::writes_view::{AnswerKind, QuitQuestion, WriteAnswer, say};

/// Gives the stamp of the saved settings, token file and permission (`permission/stamp.rs`).
/// `None`: it cannot be told, and nothing is queued or sent. Blocking.
pub type StampSource = Arc<dyn Fn() -> Option<String> + Send + Sync>;

/// The wait when another process sends, or the outbox cannot be read.
const BUSY_WAIT: Duration = Duration::from_millis(250);

/// How often something that is not queued tries to get the write lock: for 30 seconds.
const QUEUE_TURN: Duration = Duration::from_millis(50);
const QUEUE_TRIES: u32 = 600;

/// The waits after connection problems: the last one repeats.
const LATER_WAITS: [u64; 4] = [2, 5, 15, 30];

/// What a queued change began under. Only in memory: without it a change is never sent.
#[derive(Debug, Clone)]
pub(super) struct Pass {
    queued: Moment,
    guard: String,
    /// Made when the change began: it has the settings generation of that moment.
    mine: Arc<Cancel>,
    /// On a real site: the permission and the settings of that moment.
    real: Option<Real>,
}

/// The queue of this session.
#[derive(Default)]
pub(super) struct QueueState {
    owner: Option<QueueOwner>,
    passes: HashMap<String, Pass>,
    poke: Option<Sender<()>>,
    worker: Option<JoinHandle<()>>,
    /// How many times in a row the connection did not work.
    failures: usize,
    /// A save after the claim may have failed: a row can still say `Saved` or `Sending`, and no
    /// answer tells the person. The thread recovers it before it does anything else.
    unsettled: bool,
}

/// A change that may be queued, before its details are known.
pub(super) struct Begun {
    /// Where it is saved.
    pub(super) scope: Scope,
    pass: Pass,
}

/// A change that is being sent. See [`Engine::count_sending`].
pub(super) struct Sending(Arc<Engine>);

impl Drop for Sending {
    fn drop(&mut self) {
        self.0.sending.fetch_sub(1, Ordering::SeqCst);
    }
}

/// What the thread does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    Again,
    Wait(Duration),
    Idle,
}

fn action_of(kind: &ChangeKind) -> Option<Action> {
    match kind {
        ChangeKind::Status(_) => Some(Action::Status),
        ChangeKind::Assignee(_) => Some(Action::Assignee),
        ChangeKind::Label(_) => Some(Action::Labels),
        // Not queued yet (story 8.10, steps 2 and 3).
        ChangeKind::Comment(_) | ChangeKind::Move(_) => None,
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
    fn queue(&self) -> MutexGuard<'_, QueueState> {
        self.queue.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn moment(&self) -> Moment {
        let millis = |d: Duration| i64::try_from(d.as_millis()).unwrap_or(i64::MAX);
        Moment {
            // A clock before 1970 gives 0: it was set back, so nothing can be proved with it.
            wall: (self.clock)().duration_since(UNIX_EPOCH).map_or(0, millis),
            mono: millis((self.mono)()),
        }
    }

    async fn stamp(&self) -> Option<String> {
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
            return Err(no(issue_id, say::gate_closed(), false));
        }
        // The generation and the stamp first: a save during the next steps makes them old.
        let mine = self.new_cancel();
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
            Ok(Err(words)) => *no(&issue_id, words, false),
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
    ) -> Result<Result<(), Words>, StoreError> {
        let mut queue = self.queue();
        if self.cancel.is_set() {
            return Ok(Err(say::gate_closed()));
        }
        if pass.mine.generation() != self.generation() {
            return Ok(Err(say::real_refused(Refusal::Changed)));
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
            return Ok(Err(Words {
                title: error.title,
                what_to_do: error.what_to_do,
                screen_name: error.screen_name,
            }));
        }
        queue.passes.insert(change.local_id().to_owned(), pass);
        if let Some(poke) = &queue.poke {
            let _ = poke.send(());
        }
        Ok(Ok(()))
    }

    /// Wakes the thread, if there is one: it looks at everything again.
    pub(super) fn poke_queue(&self) {
        if let Some(poke) = &self.queue().poke {
            let _ = poke.send(());
        }
    }

    /// What the person is asked before proji quits, or `None` if nothing would be lost: a change of
    /// this session waits, or any change is being sent. From memory only, so it cannot fail or wait.
    pub fn quit_question(&self) -> Option<QuitQuestion> {
        let sending = self.sending.load(Ordering::SeqCst) > 0;
        (sending || !self.queue().passes.is_empty()).then(QuitQuestion::words)
    }

    /// Takes the write lock for something that is not queued: a comment, a move or a check. If it is
    /// taken while this session's queue is at work, this waits for its turn. The person made both, so
    /// "Another change is being sent" would refuse them for their own change. `Ok(None)`: another
    /// copy of proji sends, or the wait was too long.
    pub(super) async fn lock_after_queue(
        self: &Arc<Self>,
        outbox: &Arc<Outbox>,
    ) -> Result<Option<SyncLock>, StoreError> {
        let mut tries = QUEUE_TRIES;
        loop {
            let taken = take_lock(outbox).await?;
            // Only for the queue. A move or a comment that is being sent still refuses the next one.
            let at_work = !self.queue().passes.is_empty() && !self.cancel.is_set();
            if taken.is_some() || !at_work || tries == 0 {
                return Ok(taken);
            }
            tries -= 1;
            tokio::time::sleep(QUEUE_TURN).await;
        }
    }

    /// Counts a change as being sent until the result is dropped.
    pub(super) fn count_sending(self: &Arc<Self>) -> Sending {
        self.sending.fetch_add(1, Ordering::SeqCst);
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
    /// sent after the cause (`Engine::pass_ok`). Blocking.
    pub(super) fn cancel_queue(&self, words: Words) {
        let Some(outbox) = self.writes().outbox.clone() else {
            return;
        };
        let owner = self.queue().owner.as_ref().map(|o| o.id().to_owned());
        if let Some(owner) = owner {
            let which = Which::Owner(&owner);
            let settled = outbox.settle_queued(which, &Message::of(words), self.now_secs());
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

    // ---- the thread ----------------------------------------------------------------------------

    /// Starts the thread, once. The caller holds the mutex.
    fn start_queue(self: &Arc<Self>, queue: &mut QueueState) -> Result<(), StoreError> {
        if queue.worker.is_some() {
            return Ok(());
        }
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()?;
        let (poke, receiver) = channel();
        let engine = self.clone();
        let worker = std::thread::Builder::new()
            .name("proji-queue".to_owned())
            .spawn(move || engine.queue_loop(&runtime, &receiver))?;
        queue.poke = Some(poke);
        queue.worker = Some(worker);
        Ok(())
    }

    fn queue_loop(self: &Arc<Self>, runtime: &tokio::runtime::Runtime, receiver: &Receiver<()>) {
        while !self.cancel.is_set() {
            let outcome = match runtime.block_on(self.queue_step()) {
                Next::Again => Ok(()),
                Next::Wait(wait) => receiver.recv_timeout(wait),
                Next::Idle => receiver.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            if matches!(outcome, Err(RecvTimeoutError::Disconnected)) {
                break;
            }
            while receiver.try_recv().is_ok() {}
        }
        self.end_queue();
    }

    /// The last clean-up. See "The end" in the module text.
    fn end_queue(&self) {
        let outbox = self.writes().outbox.clone();
        let mut queue = self.queue();
        queue.passes.clear();
        let (Some(owner), Some(outbox)) = (queue.owner.take(), outbox) else {
            return;
        };
        let message = Message::of(say::queue_closed());
        let which = Which::Owner(owner.id());
        if outbox
            .settle_queued(which, &message, self.now_secs())
            .is_ok()
        {
            owner.retire();
        }
        // Else it is dropped: the lock is free, and its file is the proof that it is gone.
    }

    /// Whether a queued change may still go out: the time, the settings generation, a pause, and the
    /// saved files. Asked before the claim, and again right before the request.
    pub(super) async fn pass_ok(&self, pass: &Pass) -> Result<(), Words> {
        let stamp = self.stamp().await;
        if stamp.as_ref() != Some(&pass.guard)
            || pass.mine.is_set()
            || pass.mine.generation() != self.generation()
        {
            return Err(say::queue_changed());
        }
        if self.pause_why().is_some() {
            return Err(say::queue_paused());
        }
        match in_time(pass.queued, self.moment()) {
            InTime::Yes { .. } => Ok(()),
            InTime::TooOld => Err(say::queue_too_old()),
            InTime::NotKnown => Err(say::queue_clock()),
        }
    }

    /// Settles what a failed save left behind. The caller holds the write lock, and this thread has
    /// no request out. False: it could not be saved, and the thread tries again.
    async fn recover_own(self: &Arc<Self>, outbox: &Arc<Outbox>) -> bool {
        let now = self.now_secs();
        let Ok(count) = on_outbox(outbox, move |outbox| outbox.recover(now)).await else {
            return false;
        };
        self.queue().unsettled = false;
        if count > 0 {
            self.changes_updated();
        }
        true
    }

    /// The wait after a connection problem.
    fn later(&self) -> Duration {
        let mut queue = self.queue();
        let index = queue.failures.min(LATER_WAITS.len() - 1);
        queue.failures += 1;
        Duration::from_secs(LATER_WAITS[index])
    }

    /// Makes one queued change `NotSent`, unless it is not queued any more.
    async fn drop_queued(
        self: &Arc<Self>,
        outbox: &Arc<Outbox>,
        queued: &Queued,
        why: Message,
    ) -> Next {
        let (change, now) = (queued.change.clone(), self.now_secs());
        let settled = on_outbox(outbox, move |outbox| {
            let which = Which::One {
                local_id: change.local_id(),
                site: change.site(),
                account: change.account(),
            };
            outbox.settle_queued(which, &why, now)
        })
        .await;
        if settled.is_err() {
            return Next::Wait(BUSY_WAIT);
        }
        self.queue().passes.remove(queued.change.local_id());
        self.changes_updated();
        Next::Again
    }

    /// One step: settles what may not go out any more, or sends the oldest change, or says how long
    /// to wait.
    async fn queue_step(self: &Arc<Self>) -> Next {
        let Some(owner) = self.queue().owner.as_ref().map(|o| o.id().to_owned()) else {
            return Next::Idle;
        };
        let Ok(scope) = self.scope().await else {
            return Next::Wait(BUSY_WAIT);
        };
        if self.queue().unsettled {
            let Ok(Some(_held)) = take_lock(&scope.outbox).await else {
                return Next::Wait(BUSY_WAIT);
            };
            if !self.recover_own(&scope.outbox).await {
                return Next::Wait(BUSY_WAIT);
            }
        }
        // A pass is added after its row is saved. So if a pass was there BEFORE this read and its row is
        // not in it, the row is not queued any more (another copy of proji can cancel it too).
        let before: Vec<String> = self.queue().passes.keys().cloned().collect();
        let (site, account) = (scope.site.clone(), scope.account.clone());
        let listed = on_outbox(&scope.outbox, move |outbox| {
            outbox.queued(&owner, &site, &account)
        })
        .await;
        let Ok(listed) = listed else {
            return Next::Wait(BUSY_WAIT);
        };
        {
            let mut queue = self.queue();
            for id in before {
                if !listed.iter().any(|one| one.change.local_id() == id) {
                    queue.passes.remove(&id);
                }
            }
        }
        // Each change is looked at, so that one that is too old never waits behind another.
        let mut first = None;
        let mut soonest = Duration::MAX;
        for queued in listed {
            let pass = {
                let queue = self.queue();
                queue.passes.get(queued.change.local_id()).cloned()
            };
            let Some(pass) = pass else {
                let why = Message::of(say::queue_changed());
                return self.drop_queued(&scope.outbox, &queued, why).await;
            };
            if let Err(words) = self.pass_ok(&pass).await {
                let why = Message::of(words);
                return self.drop_queued(&scope.outbox, &queued, why).await;
            }
            if let InTime::Yes { left } = in_time(pass.queued, self.moment()) {
                soonest = soonest.min(Duration::from_millis(left.unsigned_abs()));
            }
            first.get_or_insert((queued, pass));
        }
        let Some((queued, pass)) = first else {
            return Next::Idle;
        };
        if let Some(hold) = self.hold() {
            let left = hold.mono.saturating_sub((self.mono)());
            return Next::Wait(left.max(BUSY_WAIT).min(soonest));
        }
        match self.send_queued(&scope, &queued, &pass).await {
            Next::Wait(wait) => Next::Wait(wait.min(soonest)),
            next => next,
        }
    }

    /// Sends one queued change, with the write lock held from before its checks to its result.
    async fn send_queued(self: &Arc<Self>, scope: &Scope, queued: &Queued, pass: &Pass) -> Next {
        let outbox = &scope.outbox;
        let change = &queued.change;
        let issue_id = change.issue_id();
        let Some(action) = action_of(change.kind()) else {
            let why = Message::of(crate::pending::words::bad_input());
            return self.drop_queued(outbox, queued, why).await;
        };
        let Ok(Some(held)) = take_lock(outbox).await else {
            return Next::Wait(BUSY_WAIT);
        };
        let now = self.now_secs();
        if on_outbox(outbox, move |outbox| outbox.recover(now))
            .await
            .is_err()
        {
            return Next::Wait(BUSY_WAIT);
        }
        let mut later = false;
        let ready = self
            .ready_or_later(issue_id, Mode::Explicit, Need::Write(action), &mut later)
            .await;
        let mut ready = match ready {
            Ok(ready) => ready,
            Err(_) if later => return Next::Wait(self.later()),
            Err(no) => {
                let why = Message {
                    title: no.title,
                    what_to_do: no.what_to_do,
                    screen_name: no.screen_name,
                };
                return self.drop_queued(outbox, queued, why).await;
            }
        };
        // It is checked against what the change BEGAN under, never against what is true now.
        let same_kind = match (&mut ready.sender, &pass.real) {
            (SendWith::Real(real), Some(began)) => {
                *real = began.clone();
                true
            }
            (SendWith::Test(_), None) => true,
            _ => false,
        };
        if !same_kind || ready.scope.account != change.account() {
            let why = Message::of(say::queue_changed());
            return self.drop_queued(outbox, queued, why).await;
        }
        ready.mine = pass.mine.clone();
        match self.queue_ask(&ready.client, change.kind()).await {
            Asked::Same => self.queue().failures = 0,
            Asked::Later => return Next::Wait(self.later()),
            Asked::No(words) => {
                return self.drop_queued(outbox, queued, Message::of(words)).await;
            }
        }
        if self.cancel.is_set() {
            return Next::Again;
        }
        if self.hold().is_some() {
            return Next::Wait(BUSY_WAIT);
        }
        if let Err(words) = self.pass_ok(pass).await {
            return self.drop_queued(outbox, queued, Message::of(words)).await;
        }
        let (wanted, now) = (queued.clone(), self.now_secs());
        let claimed = on_outbox(outbox, move |outbox| outbox.claim(&wanted, now)).await;
        let claimed = match claimed {
            Ok(Some(claimed)) => claimed,
            // A person cancelled it just now.
            Ok(None) => return Next::Again,
            Err(_) => return Next::Wait(BUSY_WAIT),
        };
        self.changes_updated();
        let sent = self
            .send_saved(&ready, queued.draft_edit, claimed, Some(pass))
            .await;
        // If a save failed, the row still says `Saved` or `Sending`. The request is over and the
        // lock is held, so it is settled now as after a restart. Usually there is nothing to do.
        self.queue().unsettled = true;
        self.recover_own(outbox).await;
        drop(held);
        self.queue().passes.remove(change.local_id());
        self.after_change(scope, issue_id, sent.kind).await;
        Next::Again
    }
}

/// The queue of a new engine.
pub(super) fn new_queue() -> Mutex<QueueState> {
    Mutex::new(QueueState::default())
}
