//! The state of one part of a change, and the state of the whole.
//!
//! A status, assignee or comment change has one part. A move has one part for
//! each issue, so a partial result (a 207) is stored, shown, checked and
//! undone for each issue. [`whole_state`] is the ONE place that works out the
//! state of the whole change from its parts.

use super::{PendingState, is_open};

/// One part: its state and the two times that checks and display need.
///
/// - `request_ended`: when the request ended (seconds). Set for `Unclear`,
///   `Done` and `ClosedUnknown`; after a restart it is the restart time.
///   `None` on an `Unclear` or `ClosedUnknown` part means the end is not
///   known, and then no check can prove anything.
/// - `fresh_from`: set for `Done`. A read that started at or after this time
///   shows what Jira holds after the change; an earlier read must never bring
///   back the old value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    /// What this part has come to. Never `Partial`.
    pub state: PendingState,
    /// When the request ended, seconds.
    pub request_ended: Option<i64>,
    /// Reads that started at or after this are newer than the change.
    pub fresh_from: Option<i64>,
}

impl Part {
    /// A new part: written down, not sent.
    pub const fn saved() -> Self {
        Self {
            state: PendingState::Saved,
            request_ended: None,
            fresh_from: None,
        }
    }

    /// A new part that waits for its turn.
    pub const fn queued() -> Self {
        Self {
            state: PendingState::Queued,
            ..Self::saved()
        }
    }

    /// True when the state and times fit together. A saved change must
    /// never come back with times that only a later state can have.
    pub fn is_consistent(&self) -> bool {
        match self.state {
            PendingState::Queued
            | PendingState::Saved
            | PendingState::Sending
            | PendingState::Rejected
            | PendingState::NotSent
            | PendingState::NotMade => self.request_ended.is_none() && self.fresh_from.is_none(),
            PendingState::Unclear | PendingState::ClosedUnknown => self.fresh_from.is_none(),
            PendingState::Done => match (self.request_ended, self.fresh_from) {
                (Some(ended), Some(fresh)) => fresh > ended,
                _ => false,
            },
            PendingState::Partial => false,
        }
    }
}

/// The state of the whole change. Equal parts give that state. Mixed parts
/// give, in this order: `Sending`, `Unclear`, `Saved` (a later group still
/// waits), `Queued`, and otherwise `Partial`. So the whole is open exactly when some
/// part is open.
pub fn whole_state(parts: &[Part]) -> PendingState {
    let Some(first) = parts.first() else {
        return PendingState::NotSent;
    };
    if parts.iter().all(|part| part.state == first.state) {
        return first.state;
    }
    for state in [
        PendingState::Sending,
        PendingState::Unclear,
        PendingState::Saved,
        PendingState::Queued,
    ] {
        if parts.iter().any(|part| part.state == state) {
            return state;
        }
    }
    PendingState::Partial
}

/// True when any part is open.
pub fn any_open(parts: &[Part]) -> bool {
    parts.iter().any(|part| is_open(part.state))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(state: PendingState) -> Part {
        Part {
            state,
            request_ended: None,
            fresh_from: None,
        }
    }

    #[test]
    fn equal_parts_give_that_state() {
        let parts = [part(PendingState::Rejected), part(PendingState::Rejected)];
        assert_eq!(whole_state(&parts), PendingState::Rejected);
    }

    #[test]
    fn open_parts_win_in_order() {
        let mix = [
            part(PendingState::Done),
            part(PendingState::Saved),
            part(PendingState::Unclear),
            part(PendingState::Sending),
        ];
        assert_eq!(whole_state(&mix), PendingState::Sending);
        assert_eq!(whole_state(&mix[..3]), PendingState::Unclear);
        assert_eq!(whole_state(&mix[..2]), PendingState::Saved);
    }

    #[test]
    fn mixed_final_parts_are_partial_and_not_open() {
        let mix = [part(PendingState::Done), part(PendingState::Rejected)];
        assert_eq!(whole_state(&mix), PendingState::Partial);
        assert!(!any_open(&mix));
        assert!(any_open(&[
            part(PendingState::Done),
            part(PendingState::Unclear)
        ]));
    }

    #[test]
    fn times_must_fit_the_state() {
        assert!(part(PendingState::Saved).is_consistent());
        let early_end = Part {
            request_ended: Some(5),
            ..part(PendingState::Saved)
        };
        assert!(!early_end.is_consistent());
        assert!(part(PendingState::Unclear).is_consistent());
        let done = Part {
            state: PendingState::Done,
            request_ended: Some(5),
            fresh_from: Some(6),
        };
        assert!(done.is_consistent());
        assert!(
            !Part {
                fresh_from: Some(5),
                ..done
            }
            .is_consistent()
        );
        assert!(
            !Part {
                fresh_from: None,
                ..done
            }
            .is_consistent()
        );
        assert!(!part(PendingState::Partial).is_consistent());
    }
}
