//! One function for each step: each takes a change and returns the new
//! change or a clear error, never a panic.
//!
//! The protocol for sending: persist the `Saved` change FIRST, then call
//! [`mark_sending`], then send the request. "Sending" is saved before the
//! request so that a restart in the middle leaves `Sending`, which
//! [`after_restart`] turns into `Unclear`.
//!
//! From `Unclear` there is no way back to sending: a new try is a new change
//! that a person starts (see [`super::words::unclear_needs_check`]). Nothing
//! is ever sent or retried on its own.

use super::change::PendingChange;
use super::words;
use super::{PendingError, PendingState};

/// Marks a `Saved` change as `Sending`. Save the change first, then call
/// this, then send. Any other state is refused with words.
pub fn mark_sending(mut change: PendingChange) -> Result<PendingChange, PendingError> {
    if change.state != PendingState::Saved {
        return Err(PendingError::new(words::wrong_state()));
    }
    change.state = PendingState::Sending;
    Ok(change)
}

/// Marks a `Sending` change as `Done` at time `at` (seconds). Any other state
/// is refused.
pub fn mark_done(mut change: PendingChange, at: i64) -> Result<PendingChange, PendingError> {
    if change.state != PendingState::Sending {
        return Err(PendingError::new(words::wrong_state()));
    }
    change.state = PendingState::Done;
    change.done_at = Some(at);
    Ok(change)
}

/// Marks a `Sending` change as `Rejected`. Any other state is refused.
pub fn mark_rejected(mut change: PendingChange) -> Result<PendingChange, PendingError> {
    if change.state != PendingState::Sending {
        return Err(PendingError::new(words::wrong_state()));
    }
    change.state = PendingState::Rejected;
    change.request_ended = None;
    Ok(change)
}

/// Marks a `Sending` change as `NotSent`: nothing went out. Any other state
/// is refused.
pub fn mark_not_sent(mut change: PendingChange) -> Result<PendingChange, PendingError> {
    if change.state != PendingState::Sending {
        return Err(PendingError::new(words::wrong_state()));
    }
    change.state = PendingState::NotSent;
    change.request_ended = None;
    Ok(change)
}

/// Marks a `Sending` change as `Unclear`: the request ended at
/// `request_ended` (seconds) and it is not known whether it was made. Any
/// other state is refused.
pub fn mark_unclear(
    mut change: PendingChange,
    request_ended: i64,
) -> Result<PendingChange, PendingError> {
    if change.state != PendingState::Sending {
        return Err(PendingError::new(words::wrong_state()));
    }
    change.state = PendingState::Unclear;
    change.request_ended = Some(request_ended);
    Ok(change)
}

/// Maps a state over a restart: `Sending` becomes `Unclear` (the request may
/// have gone out), `Saved` becomes `NotSent` (it never did), and every other
/// state stays. Nothing is re-sent.
pub fn after_restart(state: PendingState) -> PendingState {
    match state {
        PendingState::Sending => PendingState::Unclear,
        PendingState::Saved => PendingState::NotSent,
        rest => rest,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pending::change::MoveAnchor;

    const SITE: &str = "https://team.atlassian.net";
    const ACCOUNT: &str = "account-1";

    fn saved() -> PendingChange {
        PendingChange::status("l", SITE, ACCOUNT, "10001", "21", "1", "2").unwrap()
    }

    fn sending() -> PendingChange {
        mark_sending(saved()).unwrap()
    }

    #[test]
    fn saved_goes_to_sending() {
        assert_eq!(mark_sending(saved()).unwrap().state, PendingState::Sending);
    }

    #[test]
    fn sending_cannot_be_marked_sending_again() {
        assert!(mark_sending(sending()).is_err());
    }

    #[test]
    fn sending_reaches_each_end_state() {
        assert_eq!(mark_done(sending(), 100).unwrap().state, PendingState::Done);
        assert_eq!(
            mark_rejected(sending()).unwrap().state,
            PendingState::Rejected
        );
        assert_eq!(
            mark_not_sent(sending()).unwrap().state,
            PendingState::NotSent
        );
        let unclear = mark_unclear(sending(), 100).unwrap();
        assert_eq!(unclear.state, PendingState::Unclear);
        assert_eq!(unclear.request_ended, Some(100));
    }

    #[test]
    fn done_marks_its_time() {
        let done = mark_done(sending(), 555).unwrap();
        assert_eq!(done.done_at, Some(555));
    }

    #[test]
    fn saved_cannot_skip_to_an_end_state() {
        assert!(mark_done(saved(), 1).is_err());
        assert!(mark_rejected(saved()).is_err());
        assert!(mark_not_sent(saved()).is_err());
        assert!(mark_unclear(saved(), 1).is_err());
    }

    #[test]
    fn unclear_has_no_way_back_to_sending() {
        let unclear = mark_unclear(sending(), 100).unwrap();
        let error = mark_sending(unclear).unwrap_err();
        assert_eq!(error.title, words::wrong_state().title);
    }

    #[test]
    fn end_states_allow_no_further_step() {
        for end in [
            mark_done(sending(), 1).unwrap(),
            mark_rejected(sending()).unwrap(),
            mark_not_sent(sending()).unwrap(),
        ] {
            assert!(mark_sending(end.clone()).is_err());
            assert!(mark_done(end.clone(), 2).is_err());
            assert!(mark_rejected(end.clone()).is_err());
            assert!(mark_not_sent(end.clone()).is_err());
            assert!(mark_unclear(end, 2).is_err());
        }
    }

    #[test]
    fn restart_maps_each_state() {
        assert_eq!(after_restart(PendingState::Sending), PendingState::Unclear);
        assert_eq!(after_restart(PendingState::Saved), PendingState::NotSent);
        assert_eq!(after_restart(PendingState::Unclear), PendingState::Unclear);
        assert_eq!(after_restart(PendingState::Done), PendingState::Done);
        assert_eq!(
            after_restart(PendingState::Rejected),
            PendingState::Rejected
        );
        assert_eq!(after_restart(PendingState::NotSent), PendingState::NotSent);
    }

    #[test]
    fn restart_applies_to_every_kind() {
        let comment = PendingChange::comment("l", SITE, ACCOUNT, "10001", "d", "hi", None).unwrap();
        assert_eq!(after_restart(comment.state), PendingState::NotSent);
        let moved = PendingChange::move_issues(
            "l",
            SITE,
            ACCOUNT,
            "10001",
            vec!["10001".to_owned()],
            vec!["backlog".to_owned()],
            "sprint-1",
            MoveAnchor {
                before: None,
                after: None,
            },
        )
        .unwrap();
        assert_eq!(after_restart(moved.state), PendingState::NotSent);
        let assignee =
            PendingChange::assignee("l", SITE, ACCOUNT, "10001", None, Some("a-9")).unwrap();
        assert_eq!(
            after_restart(mark_sending(assignee).unwrap().state),
            PendingState::Unclear
        );
    }
}
