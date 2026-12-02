//! The queue's thread sends a queued move (story 8.10, step 2). It has the order of `moves.rs` and
//! the checks of the queue (`queue_send.rs`):
//!
//! 1. The write lock is held (taken by `send_queued`), rows of dead processes are recovered, and the
//!    client is ready with every check.
//! 2. Fresh reads (`moves_read.rs`) and `check_before_send`: each issue is still where the person saw
//!    it. No connection or a rate limit lets the move wait for the rest of its time; anything else
//!    makes it `NotSent`, with the reason.
//! 3. The pass, then the claim: `Queued` becomes `Saved`, only if the row is still the one checked.
//! 4. `send_groups`: one request for each group, the pass again before each one.
//! 5. Rows that a failed save left `Saved` or `Sending` are recovered, under the same lock. Then the
//!    lock is RELEASED.
//! 6. On a real site the unclear issues are confirmed by reads only (`confirm_move`), on a task of
//!    their own. Other changes go on meanwhile. Each proof is saved on the freshest row, so a newer
//!    result (a check, a close) is never replaced. These reads are not counted by the question
//!    before quitting: if they stop, the issues stay unclear, which is true.

use std::sync::Arc;

use super::Engine;
use super::moves::done_count;
use super::queue::Pass;
use super::queue_send::{BUSY_WAIT, Next};
use super::writes::{Ready, Sender, on_outbox};
use crate::pending::MoveChange;
use crate::pending::moves::check_before_send;
use crate::store::outbox::queue::Queued;
use crate::store::outbox::{Message, WriteStep};
use crate::sync::lock::SyncLock;
use crate::writes_view::say;

impl Engine {
    /// Steps 2 to 6 for one queued move. `held` is the write lock; it is released before the
    /// confirming reads.
    pub(super) async fn send_queued_move(
        self: &Arc<Self>,
        queued: &Queued,
        pass: &Pass,
        ready: Ready,
        held: SyncLock,
        moved: MoveChange,
    ) -> Next {
        let outbox = ready.scope.outbox.clone();
        let local = queued.change.local_id().to_owned();
        // 2. Fresh reads. They only read, so a stop may end them.
        let Ok(read) = self
            .cancel
            .guard(self.read_before_move(&ready, &moved))
            .await
        else {
            return Next::Again;
        };
        let fresh = match read {
            Ok(fresh) => fresh,
            Err(fail) if fail.later => return self.later_for(&local),
            Err(fail) => {
                return self
                    .drop_queued(&outbox, queued, Message::of(fail.words))
                    .await;
            }
        };
        if let Err(words) = check_before_send(&moved, &fresh.open_sprints, &fresh.lists) {
            return self.drop_queued(&outbox, queued, Message::of(words)).await;
        }
        if self.cancel.is_set() {
            return Next::Again;
        }
        if self.hold().is_some() {
            return Next::Wait(BUSY_WAIT);
        }
        // 3. The pass, then the claim.
        if let Err(words) = self.pass_ok(pass).await {
            return self.drop_queued(&outbox, queued, Message::of(words)).await;
        }
        if outbox.at(WriteStep::Checked).is_err() {
            let why = Message::of(say::save_failed());
            return self.drop_queued(&outbox, queued, why).await;
        }
        let (wanted, now) = (queued.clone(), self.now_secs());
        let claimed = on_outbox(&outbox, move |outbox| outbox.claim(&wanted, None, now)).await;
        let claimed = match claimed {
            Ok(Some(claimed)) => claimed,
            // A person cancelled it just now.
            Ok(None) => return Next::Again,
            Err(_) => {
                self.queue().unsettled = true;
                return self.later_for(&local);
            }
        };
        self.changes_updated();
        // 4. The groups. A real site gets no rank field.
        let test = matches!(ready.sender, Sender::Test(_));
        let rank_field = fresh.rank_field.filter(|_| test);
        let (change, sent) = {
            let _sending = self.count_sending();
            self.send_groups(&ready, claimed, &moved, rank_field, Some(pass))
                .await
        };
        // 5. A save that failed is settled now, as after a restart. Then the lock is free.
        self.queue().unsettled = true;
        self.recover_own(&outbox).await;
        drop(held);
        {
            let mut queue = self.queue();
            queue.passes.remove(&local);
            queue.tries.remove(&local);
            self.count_waiting(&queue);
        }
        self.changes_updated();
        // 6. Confirm on a task of its own; the next change does not wait for it.
        let board: Option<u32> = moved.board.parse().ok();
        let engine = self.clone();
        tokio::spawn(async move {
            if done_count(&change) > 0
                && let Some(board) = board
            {
                engine.ask_board(board).await;
            }
            if !test && sent > 0 {
                engine.confirm_move(&ready, change).await;
            }
        });
        Next::Again
    }
}
