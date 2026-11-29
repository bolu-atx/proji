//! Pending Jira changes for milestone M8 (stories #21, #22, #23, #34).
//!
//! Pure rules only: plain data in, plain data out. No SQL, no network, no
//! engine, no clock, no files. Every time is an `i64` of seconds that the
//! caller passes in, so tests use made-up numbers and production passes real
//! ones. Nothing here sends or retries anything.
//!
//! Layout: [`change`] builds each change, [`transitions`] moves it between
//! states, [`show`] decides what the screen shows, [`check`] and
//! [`check_comment`] settle an unclear change from a later read, [`groups`]
//! batches moves, and [`words`] holds every user-facing sentence.

pub mod change;
pub mod check;
pub mod check_comment;
pub mod groups;
pub mod show;
pub mod transitions;
pub mod words;

pub use change::{
    AssigneeChange, ChangeField, ChangeKind, CommentChange, MoveAnchor, MoveChange, PendingChange,
    StatusChange, in_scope, refuse_if_open,
};
pub use check::{FieldCheck, check_field, check_move_issue};
pub use check_comment::{CommentCheck, CommentFact, bodies_equal, check_comment};
pub use groups::{GroupGate, IssueGate, MAX_GROUP, gate_groups, group_issues, undo_issues};
pub use show::{
    ShowFlag, Shown, shown_assignee, shown_comment_flag, shown_move_place, shown_status,
};
pub use transitions::{
    after_restart, mark_done, mark_not_sent, mark_rejected, mark_sending, mark_unclear,
};
pub use words::Words;

/// What a pending change has come to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingState {
    /// Written down, not sent. After a restart it becomes `NotSent`.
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
    /// Nothing was sent.
    NotSent,
}

/// True while the change still hides the synced value: saved, sending, or
/// unclear. Done, rejected and not-sent changes hide nothing.
pub fn is_open(state: PendingState) -> bool {
    matches!(
        state,
        PendingState::Saved | PendingState::Sending | PendingState::Unclear
    )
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
}

impl PendingError {
    /// Builds an error from ready-made words.
    pub fn new(words: Words) -> Self {
        Self {
            title: words.title,
            what_to_do: words.what_to_do,
            screen_name: words.screen_name,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_states_hide_the_synced_value() {
        assert!(is_open(PendingState::Saved));
        assert!(is_open(PendingState::Sending));
        assert!(is_open(PendingState::Unclear));
        assert!(!is_open(PendingState::Done));
        assert!(!is_open(PendingState::Rejected));
        assert!(!is_open(PendingState::NotSent));
    }

    #[test]
    fn errors_hold_no_request_data() {
        let error = PendingError::new(words::duplicate_change());
        let shown = format!("{error:?}");
        assert!(!shown.is_empty());
        assert!(error.title.len() > 3);
    }
}
