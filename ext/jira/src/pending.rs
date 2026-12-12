//! Pending Jira changes for milestone M8 (stories #21, #22, #23, #34).
//!
//! Pure rules only: plain data in, plain data out. No SQL, no network, no
//! engine, no clock, no files. Every time is an `i64` of seconds that the
//! caller passes in, so tests use made-up numbers and production passes real
//! ones. Nothing here sends or retries anything.
//!
//! Layout: [`change`] builds and checks each change, [`parts`] holds the
//! state of each part (a move has one part for each issue), [`transitions`]
//! and [`settle`] move parts between states, [`refuse`] stops a second open
//! change, [`show`] decides what the screen shows, [`check`] and
//! [`check_comment`] read the later evidence, [`groups`] gates move groups,
//! [`moves`] holds the rules of moves and ranks (story 8.4: which request, the checks before
//! sending, the proof of an unclear move), [`place`] names a sprint or the backlog, and [`words`]
//! and [`move_words`] hold every user-facing sentence.
//!
//! State table for one part (a step that is not listed is refused):
//!
//! | From | Step | To |
//! | --- | --- | --- |
//! | Queued | `mark_claimed` (with the write lock held) | Saved |
//! | Queued | `mark_not_sent` (cancelled, too old, or its owner is gone) | NotSent |
//! | Saved | `mark_sending` | Sending |
//! | Saved | `mark_not_sent` (a held group, or it could not be saved as Sending) | NotSent |
//! | Sending | `mark_done`, or `settle_group` with Done | Done |
//! | Sending | `mark_rejected`, or `settle_group` with Rejected | Rejected |
//! | Sending | `mark_not_sent`, or `settle_group` with NotSent | NotSent |
//! | Sending | `mark_unclear`, or `settle_group` with Unclear | Unclear |
//! | Unclear | `apply_field_check` / `apply_comment_check` proved | Done |
//! | Unclear | `apply_field_check` NotMade | NotMade |
//! | Unclear | `apply_field_check` ChangedElsewhere | ClosedUnknown |
//! | Unclear | `close_unclear` with the warning accepted | ClosedUnknown |
//! | Saved | `after_restart` | NotSent |
//! | Sending | `after_restart` | Unclear (ended at the restart time) |
//!
//! `after_restart` never changes `Queued`: such a change waits with no write lock, so the lock says
//! nothing about its owner (`store/outbox/owner.rs`).
//!
//! `Done`, `Rejected`, `NotSent`, `NotMade` and `ClosedUnknown` are final. `Partial` is
//! only the answer for a whole move whose parts ended in different final
//! states. Never a part of a change.
//!
//! What the engine must save: the whole change after EVERY step (see
//! [`PendingChange::parts`] and [`PendingChange::restore`]), and for each
//! issue the start time of the read that made the stored synced values.

pub mod change;
pub mod check;
pub mod check_comment;
pub mod groups;
pub mod move_words;
pub mod moves;
pub mod parts;
pub mod place;
pub mod queue_time;
pub mod refuse;
pub mod settle;
pub mod show;
pub mod transitions;
pub mod words;

pub use change::{
    AssigneeChange, ChangeField, ChangeKind, CommentChange, LabelChange, MoveAnchor, MoveChange,
    Owner, ParentChange, PendingChange, StatusChange, in_scope,
};
pub use check::{FieldCheck, Order, check_field, check_move_issue};
pub use check_comment::{
    CommentCheck, CommentCheckInput, CommentFact, bodies_equal, check_comment,
};
pub use groups::{GroupGate, GroupInput, IssueResult, gate_groups, group_issues, undo_issues};
pub use parts::Part;
pub use place::Place;
pub use refuse::refuse_if_open;
pub use settle::{apply_comment_check, apply_field_check};
pub use show::{
    ShowFlag, Shown, read_replaces, shown_assignee, shown_comment_flag, shown_label,
    shown_move_place, shown_parent, shown_status,
};
pub use transitions::{
    after_restart, close_all_unclear, close_unclear, mark_claimed, mark_done, mark_not_sent,
    mark_rejected, mark_sending, mark_unclear, settle_group,
};
pub use words::Words;

/// What a pending change, or one part of it, has come to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingState {
    /// Waits for its turn, not sent (story 8.10). It belongs to one open session, and only that
    /// session may claim it. A person can still cancel it.
    Queued,
    /// Written down with the write lock held, not sent. After a restart it becomes `NotSent`.
    Saved,
    /// Sent, still waiting for the answer. After a restart it is `Unclear`.
    Sending,
    /// Sent, but it is not known whether it was made. There is no way back
    /// to sending: a new try is a new change that a person starts.
    Unclear,
    /// Clearly made.
    Done,
    /// Jira clearly said no before changing anything.
    Rejected,
    /// Nothing went out.
    NotSent,
    /// The request may have gone out, and a later check showed that Jira did not make the change.
    /// Never `NotSent`: that would say that nothing was sent.
    NotMade,
    /// A person or a check closed it while the result is still not known.
    /// Never `Done`, never `NotSent`. It hides nothing, and it never goes
    /// back to sending.
    ClosedUnknown,
    /// Only for a whole move whose parts ended in different final states.
    Partial,
}

/// True while the state still hides the synced value or blocks a new change:
/// queued, saved, sending, or unclear.
pub fn is_open(state: PendingState) -> bool {
    matches!(
        state,
        PendingState::Queued | PendingState::Saved | PendingState::Sending | PendingState::Unclear
    )
}

/// Why a change was refused, as data. TSX never compares words: it reads the answer's `question`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefuseReason {
    /// A change for the same issue and field is saved or sending.
    Duplicate,
    /// A post of the same draft that is not known to have been made: posting again needs its warning
    /// accepted, and the warning is about `unclear`, the local ID of that unclear change.
    Repost { unclear: String },
    /// An unclear change stands in the way of this one.
    Unclear,
    /// Closing an unclear change needs its warning accepted first.
    CloseWarning,
    /// No reason a screen acts on: bad input, or a step that this state does not take.
    Plain,
}

/// A refused step. Holds only ready-made words: never Jira's reply, comment
/// text, a name, an email or a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingError {
    /// A short title for the screen.
    pub title: &'static str,
    /// What to do next.
    pub what_to_do: &'static str,
    /// The name screen readers announce.
    pub screen_name: &'static str,
    /// Why, as data.
    pub reason: RefuseReason,
}

impl PendingError {
    /// Builds an error from ready-made words, with no reason a screen acts on.
    pub fn new(words: Words) -> Self {
        Self::with_reason(words, RefuseReason::Plain)
    }

    /// Builds an error from ready-made words and the reason for it.
    pub fn with_reason(words: Words, reason: RefuseReason) -> Self {
        Self {
            title: words.title,
            what_to_do: words.what_to_do,
            screen_name: words.screen_name,
            reason,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_states_hide_the_synced_value() {
        assert!(is_open(PendingState::Queued));
        assert!(is_open(PendingState::Saved));
        assert!(is_open(PendingState::Sending));
        assert!(is_open(PendingState::Unclear));
        assert!(!is_open(PendingState::Done));
        assert!(!is_open(PendingState::Rejected));
        assert!(!is_open(PendingState::NotSent));
        assert!(!is_open(PendingState::ClosedUnknown));
        assert!(!is_open(PendingState::Partial));
    }

    #[test]
    fn errors_hold_only_ready_made_words() {
        let error = PendingError::new(words::duplicate_change());
        assert_eq!(error.title, words::duplicate_change().title);
    }
}
