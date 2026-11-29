//! Applying a later read to an `Unclear` part: the way out of `Unclear`.
//!
//! A check that proves the change was made gives `Done`. A check that proves
//! it was not made gives `NotMade` (it may have been sent, so never `NotSent`). A check
//! that shows another value gives `ClosedUnknown`: the change closes with its
//! result still not known, and Jira's value shows. A check that proves
//! nothing changes nothing. A person can also close an unclear change: see
//! [`super::transitions::close_unclear`].

use super::change::{ChangeKind, PendingChange};
use super::check::FieldCheck;
use super::check_comment::CommentCheck;
use super::parts::Part;
use super::transitions::edit;
use super::words;
use super::{PendingError, PendingState};

fn wrong_state() -> PendingError {
    PendingError::new(words::wrong_state())
}

/// The part after a proof: `Done`, with the read that proved it as the first
/// read that may be shown. An older read that is saved later must not bring
/// back the old value, and the proving read itself shows at once.
fn proved(part: &Part, read_started: i64) -> Option<Part> {
    let ended = part.request_ended?;
    (read_started > ended).then_some(Part {
        state: PendingState::Done,
        request_ended: Some(ended),
        fresh_from: Some(read_started),
    })
}

fn apply(
    change: &PendingChange,
    index: usize,
    read_started: i64,
    outcome: Outcome,
) -> Result<PendingChange, PendingError> {
    edit(change, index..index.saturating_add(1), |_, part| {
        if part.state != PendingState::Unclear {
            return None;
        }
        match outcome {
            Outcome::Proved => proved(part, read_started),
            Outcome::NotMade => Some(Part {
                state: PendingState::NotMade,
                request_ended: None,
                fresh_from: None,
            }),
            Outcome::Closed => Some(Part {
                state: PendingState::ClosedUnknown,
                request_ended: part.request_ended,
                fresh_from: None,
            }),
        }
    })
}

#[derive(Clone, Copy)]
enum Outcome {
    Proved,
    NotMade,
    Closed,
}

/// Applies a status, assignee or move check to one part: part 0, or the
/// position of the issue in a move. `read_started` is when the proving read
/// started. A check that proves nothing returns the change as it is. A part
/// that is not `Unclear`, or a comment change, is refused.
pub fn apply_field_check(
    change: &PendingChange,
    part: usize,
    check: &FieldCheck,
    read_started: i64,
) -> Result<PendingChange, PendingError> {
    if matches!(change.kind(), ChangeKind::Comment(_)) {
        return Err(wrong_state());
    }
    let outcome = match check {
        FieldCheck::StillUnclear => {
            return match change.parts().get(part) {
                Some(found) if found.state == PendingState::Unclear => Ok(change.clone()),
                _ => Err(wrong_state()),
            };
        }
        FieldCheck::Done => Outcome::Proved,
        FieldCheck::NotMade => Outcome::NotMade,
        FieldCheck::ChangedElsewhere { .. } => Outcome::Closed,
    };
    apply(change, part, read_started, outcome)
}

/// Applies a comment check. `Posted` gives `Done`. `CannotTell` changes
/// nothing: not found is never "not posted". Refused for any other change.
pub fn apply_comment_check(
    change: &PendingChange,
    check: &CommentCheck,
    list_started: i64,
) -> Result<PendingChange, PendingError> {
    if !matches!(change.kind(), ChangeKind::Comment(_)) {
        return Err(wrong_state());
    }
    match check {
        CommentCheck::Posted { .. } => apply(change, 0, list_started, Outcome::Proved),
        CommentCheck::CannotTell => match change.parts().first() {
            Some(found) if found.state == PendingState::Unclear => Ok(change.clone()),
            _ => Err(wrong_state()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pending::change::fixtures::*;
    use crate::pending::transitions::{mark_sending, mark_unclear};

    fn unclear_status() -> PendingChange {
        let sending = mark_sending(&status("l", "10001", "1", "2"), 0..1).unwrap();
        mark_unclear(&sending, 0..1, 100).unwrap()
    }

    #[test]
    fn a_proving_read_leaves_unclear_for_done_and_shows_at_once() {
        let done = apply_field_check(&unclear_status(), 0, &FieldCheck::Done, 170).unwrap();
        assert_eq!(done.state(), PendingState::Done);
        assert_eq!(done.parts()[0].fresh_from, Some(170));
        assert_eq!(done.parts()[0].request_ended, Some(100));
    }

    #[test]
    fn a_read_that_did_not_start_after_the_end_cannot_prove() {
        assert!(apply_field_check(&unclear_status(), 0, &FieldCheck::Done, 100).is_err());
    }

    #[test]
    fn not_made_and_changed_elsewhere_close_differently() {
        let not_made = apply_field_check(&unclear_status(), 0, &FieldCheck::NotMade, 170).unwrap();
        assert_eq!(not_made.state(), PendingState::NotMade);
        let other = FieldCheck::ChangedElsewhere {
            jira_value: "9".to_owned(),
        };
        let closed = apply_field_check(&unclear_status(), 0, &other, 170).unwrap();
        assert_eq!(closed.state(), PendingState::ClosedUnknown);
        assert_eq!(closed.parts()[0].request_ended, Some(100));
        assert!(!closed.is_open());
    }

    #[test]
    fn still_unclear_changes_nothing() {
        let same = apply_field_check(&unclear_status(), 0, &FieldCheck::StillUnclear, 170);
        assert_eq!(same.unwrap(), unclear_status());
    }

    #[test]
    fn only_unclear_parts_take_a_check() {
        let saved = status("l", "10001", "1", "2");
        assert!(apply_field_check(&saved, 0, &FieldCheck::Done, 170).is_err());
        assert!(apply_field_check(&saved, 0, &FieldCheck::StillUnclear, 170).is_err());
        assert!(apply_field_check(&unclear_status(), 3, &FieldCheck::Done, 170).is_err());
        let done = apply_field_check(&unclear_status(), 0, &FieldCheck::Done, 170).unwrap();
        assert!(apply_field_check(&done, 0, &FieldCheck::NotMade, 999).is_err());
    }

    #[test]
    fn a_move_check_settles_one_issue_and_leaves_the_others() {
        let change = mark_sending(&moved("m", &["10001", "10002"], "sprint-1"), 0..2).unwrap();
        let change = mark_unclear(&change, 0..2, 100).unwrap();
        let next = apply_field_check(&change, 1, &FieldCheck::Done, 200).unwrap();
        assert_eq!(next.parts()[0].state, PendingState::Unclear);
        assert_eq!(next.parts()[1].state, PendingState::Done);
        assert_eq!(next.state(), PendingState::Unclear);
    }

    #[test]
    fn a_comment_leaves_unclear_only_when_posted() {
        let sending = mark_sending(&comment("c", "10001", "d", "hi"), 0..1).unwrap();
        let unclear = mark_unclear(&sending, 0..1, 100).unwrap();
        let posted = CommentCheck::Posted {
            matches: vec!["6".to_owned()],
        };
        let done = apply_comment_check(&unclear, &posted, 150).unwrap();
        assert_eq!(done.state(), PendingState::Done);
        let same = apply_comment_check(&unclear, &CommentCheck::CannotTell, 150).unwrap();
        assert_eq!(same, unclear);
        assert!(apply_field_check(&unclear, 0, &FieldCheck::NotMade, 150).is_err());
        assert!(apply_comment_check(&unclear_status(), &posted, 150).is_err());
    }
}
