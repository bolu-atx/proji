//! Saved moves for the unit tests of a real site (`real/tests/moves.rs`). Only in unit tests.

use super::*;

impl Engine {
    /// A saved move whose request ended a while ago with no clear result, for the same tests.
    pub(in crate::sync::engine) async fn unclear_move(
        self: &Arc<Self>,
        ready: &Ready,
        request: IssueMoveRequest,
    ) -> PendingChange {
        let owner = Owner {
            local_id: "unclear",
            site: &ready.scope.site,
            account: &ready.scope.account,
        };
        let kind = ChangeKind::Move(change_of(request));
        let saved = PendingChange::new(owner, kind).unwrap();
        let (outbox, ended) = (&ready.scope.outbox, self.now_secs() - 5);
        outbox
            .insert(&saved, &Extra::default(), None, ended)
            .unwrap();
        let sending = mark_sending(&saved, saved.all_parts()).unwrap();
        outbox
            .save(WriteStep::Sending, &sending, None, ended, None)
            .unwrap();
        let unclear = crate::pending::mark_unclear(&sending, saved.all_parts(), ended).unwrap();
        outbox
            .save(WriteStep::Result, &unclear, None, ended, None)
            .unwrap();
        unclear
    }

    /// The same with the second issue refused, and the words of an answer that is not clear.
    pub(in crate::sync::engine) async fn mixed_move(
        self: &Arc<Self>,
        ready: &Ready,
        request: IssueMoveRequest,
    ) -> PendingChange {
        let owner = Owner {
            local_id: "mixed",
            site: &ready.scope.site,
            account: &ready.scope.account,
        };
        let kind = ChangeKind::Move(change_of(request));
        let saved = PendingChange::new(owner, kind).unwrap();
        let (outbox, ended) = (&ready.scope.outbox, self.now_secs() - 5);
        outbox
            .insert(&saved, &Extra::default(), None, ended)
            .unwrap();
        let sending = mark_sending(&saved, saved.all_parts()).unwrap();
        let results = [IssueResult::Unclear, IssueResult::Rejected];
        let mixed = settle_group(&sending, sending.all_parts(), &results, ended).unwrap();
        let words = Message::of(say::moves_partly_confirmed());
        outbox
            .save(WriteStep::Result, &mixed, Some(&words), ended, None)
            .unwrap();
        mixed
    }

    /// Steps 5 to 10 of a move, for the tests of a real site: the reads of step 4 need a network.
    pub(in crate::sync::engine) async fn send_saved_move(
        self: &Arc<Self>,
        ready: &Ready,
        request: IssueMoveRequest,
    ) -> MoveAnswer {
        let moved = change_of(request);
        let local = self.new_local_id();
        let owner = Owner {
            local_id: &local,
            site: &ready.scope.site,
            account: &ready.scope.account,
        };
        let candidate = PendingChange::new(owner, ChangeKind::Move(moved.clone())).unwrap();
        self.save_and_send(ready, candidate, &moved, None)
            .await
            .answer
    }
}
