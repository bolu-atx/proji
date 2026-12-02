//! The thread of the queue (story 8.10): it settles what may not go out any more, and sends the rest,
//! one change at a time. The rules are in the text of `queue.rs`.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

use super::Engine;
use super::details::Mode;
use super::queue::{Pass, QueueState, action_of};
use super::queue_ask::Asked;
use super::writes::{Need, Scope, Sender as SendWith, on_outbox, take_lock};
use crate::pending::Words;
use crate::pending::queue_time::{InTime, in_time};
use crate::store::StoreError;
use crate::store::outbox::queue::{Queued, Which};
use crate::store::outbox::{Message, Outbox};
use crate::sync::lock;
use crate::writes_view::say;

/// The wait when another process sends, or the outbox cannot be read.
pub(super) const BUSY_WAIT: Duration = Duration::from_millis(250);

/// The wait before a refusal that could not be saved is saved again. It makes no request.
const SAVE_WAIT: Duration = Duration::from_secs(5);

/// The waits after connection problems: the last one repeats.
const LATER_WAITS: [u64; 4] = [2, 5, 15, 30];

/// What the thread does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Next {
    Again,
    Wait(Duration),
    Idle,
}

impl Engine {
    /// Starts the thread, once. The caller holds the mutex.
    pub(super) fn start_queue(self: &Arc<Self>, queue: &mut QueueState) -> Result<(), StoreError> {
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
        *self.signals.poke.lock().unwrap_or_else(|p| p.into_inner()) = Some(poke);
        queue.worker = Some(worker);
        Ok(())
    }

    fn queue_loop(self: &Arc<Self>, runtime: &tokio::runtime::Runtime, receiver: &Receiver<()>) {
        let run = std::panic::AssertUnwindSafe(|| self.queue_run(runtime, receiver));
        let panicked = std::panic::catch_unwind(run).is_err();
        self.end_queue(panicked);
    }

    fn queue_run(self: &Arc<Self>, runtime: &tokio::runtime::Runtime, receiver: &Receiver<()>) {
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
    }

    /// The last clean-up. See "The end" in the module text. After a panic, the unwinding has freed the
    /// write lock, and a claimed row can still say `Saved` or `Sending`. It is recovered only if that
    /// lock is free. If it is not, whoever holds it next recovers the row.
    fn end_queue(&self, panicked: bool) {
        // First, so that nothing more is queued, whatever happens below.
        self.queue().ended = true;
        let outbox = self.writes().outbox.clone();
        if let (true, Some(outbox)) = (panicked, &outbox)
            && let Ok(Some(_held)) = lock::try_lock(outbox.path())
        {
            let _ = outbox.recover(self.now_secs());
        }
        let mut queue = self.queue();
        for pass in queue.passes.values() {
            pass.revoked.store(true, Ordering::SeqCst);
        }
        queue.passes.clear();
        queue.refused.clear();
        self.count_waiting(&queue);
        let (Some(owner), Some(outbox)) = (queue.owner.take(), outbox) else {
            return;
        };
        let message = Message::of(if panicked {
            say::queue_broken()
        } else {
            say::queue_closed()
        });
        let which = Which::Owner(owner.id());
        if outbox
            .settle_queued(which, &message, self.now_secs())
            .is_ok()
        {
            owner.retire();
        }
        // Else it is dropped: the lock is free, and its file is the proof that it is gone.
        drop(queue);
        self.changes_updated();
    }

    /// Whether a queued change may still go out: it was not refused, and the saved files, the settings
    /// generation, the pauses, the quit and the time allow it. Asked before the claim, and again
    /// right before the request. The saved files are read first, because that can wait.
    pub(super) async fn pass_ok(&self, pass: &Pass) -> Result<(), Words> {
        let stamp = self.stamp().await;
        if pass.revoked.load(Ordering::SeqCst)
            || stamp.as_ref() != Some(&pass.guard)
            || pass.mine.is_set()
            || pass.mine.generation() != self.generation()
        {
            return Err(say::queue_changed());
        }
        let pauses = self.signals.pauses.load(Ordering::SeqCst);
        if pass.pauses != pauses || self.pause_why().is_some() {
            return Err(say::queue_paused());
        }
        if self.signals.quitting.load(Ordering::SeqCst) {
            return Err(say::queue_closed());
        }
        match in_time(pass.queued, self.moment()) {
            InTime::Yes { .. } => Ok(()),
            InTime::TooOld => Err(say::queue_too_old()),
            InTime::NotKnown => Err(say::queue_clock()),
        }
    }

    /// Settles what a failed save left behind. The caller holds the write lock, and this thread has
    /// no request out. False: it could not be saved, and the thread tries again.
    pub(super) async fn recover_own(self: &Arc<Self>, outbox: &Arc<Outbox>) -> bool {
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

    /// This one change could not go on. It is tried again later, with longer waits each time. The
    /// other changes go on.
    pub(super) fn later_for(&self, id: &str) -> Next {
        let now = self.moment().steady;
        let mut queue = self.queue();
        let (count, due) = queue.tries.entry(id.to_owned()).or_default();
        let seconds = LATER_WAITS[(*count).min(LATER_WAITS.len() - 1)];
        *count += 1;
        *due = now.saturating_add(i64::try_from(seconds * 1000).unwrap_or(i64::MAX));
        Next::Again
    }

    /// The wait after the account could not be checked: every change waits.
    fn later(&self) -> Duration {
        let mut queue = self.queue();
        let index = queue.failures.min(LATER_WAITS.len() - 1);
        queue.failures += 1;
        Duration::from_secs(LATER_WAITS[index])
    }

    /// Refuses one queued change for good, and makes it `NotSent` unless it is not queued any more.
    /// The FIRST reason stays. If the save fails, the thread tries only the save again.
    pub(super) async fn drop_queued(
        self: &Arc<Self>,
        outbox: &Arc<Outbox>,
        queued: &Queued,
        why: Message,
    ) -> Next {
        let id = queued.change.local_id();
        let why = {
            let mut queue = self.queue();
            if let Some(pass) = queue.passes.remove(id) {
                pass.revoked.store(true, Ordering::SeqCst);
            }
            self.count_waiting(&queue);
            let first = queue.refused.entry(id.to_owned()).or_insert(why);
            first.clone()
        };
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
            return Next::Wait(SAVE_WAIT);
        }
        self.queue().refused.remove(id);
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
        let before: Vec<String> = {
            let queue = self.queue();
            let refused = queue.refused.keys();
            queue.passes.keys().chain(refused).cloned().collect()
        };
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
                    queue.refused.remove(&id);
                    queue.tries.remove(&id);
                }
            }
            self.count_waiting(&queue);
        }
        // Each change is looked at, so that one that is too old never waits behind another.
        // Of those that are due, the one whose turn came first is sent: a change that was never tried
        // has had its turn since it was queued. So changes that are slow to fail cannot starve others.
        let mut first: Option<(i64, Queued, Pass)> = None;
        let mut soonest = Duration::MAX;
        let now = self.moment().steady;
        for queued in listed {
            let (pass, refused, due) = {
                let (queue, id) = (self.queue(), queued.change.local_id());
                (
                    queue.passes.get(id).cloned(),
                    queue.refused.get(id).cloned(),
                    queue.tries.get(id).map(|(_, due)| *due),
                )
            };
            // Only its save is missing: no check and no request.
            if let Some(why) = refused {
                return self.drop_queued(&scope.outbox, &queued, why).await;
            }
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
            let due = due.unwrap_or(pass.queued.steady);
            if due > now {
                let wait = Duration::from_millis((due - now).unsigned_abs());
                soonest = soonest.min(wait);
                continue;
            }
            // Equal turns keep the order of the rows.
            if first.as_ref().is_none_or(|(turn, _, _)| due < *turn) {
                first = Some((due, queued, pass));
            }
        }
        let Some((_, queued, pass)) = first else {
            // Nothing is queued, or nothing is due.
            return if soonest == Duration::MAX {
                Next::Idle
            } else {
                Next::Wait(soonest)
            };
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
        self.queue().failures = 0;
        ready.mine = pass.mine.clone();
        if let crate::pending::ChangeKind::Move(moved) = change.kind() {
            let moved = moved.clone();
            return self
                .send_queued_move(queued, pass, ready, held, moved)
                .await;
        }
        let generation = pass.mine.generation();
        // A comment has its own checks, and its claim saves the comment IDs that they read.
        let mut new_kind = None;
        let asked = async {
            if matches!(change.kind(), crate::pending::ChangeKind::Comment(_)) {
                match self
                    .comment_ask(&ready, change, queued.draft_edit, pass)
                    .await
                {
                    Ok(kind) => {
                        new_kind = Some(kind);
                        Asked::Same
                    }
                    Err(asked) => asked,
                }
            } else {
                self.queue_ask(&ready.client, change.kind(), generation)
                    .await
            }
        };
        // It only reads, so a stop may end it.
        let Ok(asked) = self.cancel.guard(asked).await else {
            return Next::Again;
        };
        match asked {
            Asked::Same => {}
            Asked::Later => return self.later_for(change.local_id()),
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
        let claimed = on_outbox(outbox, move |outbox| {
            outbox.claim(&wanted, new_kind.as_ref(), now)
        })
        .await;
        let claimed = match claimed {
            Ok(Some(claimed)) => claimed,
            // A person cancelled it just now.
            Ok(None) => return Next::Again,
            // Jira is asked again before the next try, so the waits grow. The save can also have
            // worked and only its answer failed, so the row is recovered first.
            Err(_) => {
                self.queue().unsettled = true;
                return self.later_for(change.local_id());
            }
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
        {
            let mut queue = self.queue();
            queue.passes.remove(change.local_id());
            queue.tries.remove(change.local_id());
            self.count_waiting(&queue);
        }
        // The next change does not wait for the read of the details.
        let (engine, scope, issue) = (self.clone(), scope.clone(), issue_id.to_owned());
        tokio::spawn(async move {
            engine.after_change(&scope, &issue, sent.kind, true).await;
        });
        Next::Again
    }
}
