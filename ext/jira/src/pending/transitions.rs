//! One function for each step. Each takes a change by reference and returns
//! the new change or a clear error, never a panic. A refused step changes
//! nothing: either every part in the range takes the step, or none does.
//!
//! Every step works on a range of parts. A status, assignee or comment change
//! has one part, so pass [`PendingChange::all_parts`]. A move has one part for
//! each issue, so a group of issues is the range of its positions.
//!
//! The protocol for sending, which the engine must follow in this order:
//!
//! 1. Call [`mark_sending`] on the `Saved` change.
//! 2. SAVE the returned `Sending` change.
//! 3. Only if saving worked, send the request. If saving fails, do not send.
//! 4. When the request ends, call a step below and save the result again.
//!
//! "Sending" is saved before the request, so that a restart in the middle
//! leaves `Sending`, which [`after_restart`] turns into `Unclear`.
//!
//! From `Unclear` there is no way back to sending: a new try is a new change
//! that a person starts (see [`super::words::unclear_blocks`]). Nothing is
//! ever sent or retried on its own.

use std::ops::Range;

use super::change::PendingChange;
use super::groups::IssueResult;
use super::parts::Part;
use super::words;
use super::{PendingError, PendingState};

fn wrong_state() -> PendingError {
    PendingError::new(words::wrong_state())
}

/// Applies `step` to each part in `range`. `step` gives `None` for a part
/// that may not take the step. Then the whole step is refused.
pub(super) fn edit(
    change: &PendingChange,
    range: Range<usize>,
    mut step: impl FnMut(usize, &Part) -> Option<Part>,
) -> Result<PendingChange, PendingError> {
    if range.is_empty() || range.end > change.parts().len() {
        return Err(wrong_state());
    }
    let mut parts = change.parts().to_vec();
    for index in range {
        let Some(part) = parts.get(index) else {
            return Err(wrong_state());
        };
        let Some(next) = step(index, part) else {
            return Err(wrong_state());
        };
        parts[index] = next;
    }
    Ok(change.with_parts(parts))
}

/// A part that holds only a state, with no times.
fn bare(state: PendingState) -> Part {
    Part {
        state,
        request_ended: None,
        fresh_from: None,
    }
}

/// A `Done` part for a request that ended at `at`: a read must start after
/// `at` to be newer than the change.
pub(super) fn done_part(at: i64) -> Part {
    Part {
        state: PendingState::Done,
        request_ended: Some(at),
        fresh_from: Some(at.saturating_add(1)),
    }
}

fn unclear_part(ended: i64) -> Part {
    Part {
        state: PendingState::Unclear,
        request_ended: Some(ended),
        fresh_from: None,
    }
}

fn from_sending(part: &Part, next: Part) -> Option<Part> {
    (part.state == PendingState::Sending).then_some(next)
}

/// Marks `Queued` parts as `Saved`: their turn has come. The caller holds the write lock, and saves
/// this only if the row is still queued (`store/outbox/queue.rs`). Any other state is refused.
pub fn mark_claimed(
    change: &PendingChange,
    parts: Range<usize>,
) -> Result<PendingChange, PendingError> {
    edit(change, parts, |_, part| {
        (part.state == PendingState::Queued).then(Part::saved)
    })
}

/// Marks `Saved` parts as `Sending`. Save the returned change, and only then
/// send. Any other state is refused with words.
pub fn mark_sending(
    change: &PendingChange,
    parts: Range<usize>,
) -> Result<PendingChange, PendingError> {
    edit(change, parts, |_, part| {
        (part.state == PendingState::Saved).then(|| bare(PendingState::Sending))
    })
}

/// Marks `Sending` parts as `Done`. `at` is when the request ended (seconds).
pub fn mark_done(
    change: &PendingChange,
    parts: Range<usize>,
    at: i64,
) -> Result<PendingChange, PendingError> {
    edit(change, parts, |_, part| from_sending(part, done_part(at)))
}

/// Marks `Sending` parts as `Rejected`.
pub fn mark_rejected(
    change: &PendingChange,
    parts: Range<usize>,
) -> Result<PendingChange, PendingError> {
    edit(change, parts, |_, part| {
        from_sending(part, bare(PendingState::Rejected))
    })
}

/// Marks parts as `NotSent`: nothing went out. `Saved` parts take this step too: a group that is
/// held because an earlier group is not all done must not stay open (and block its issues). So do
/// `Queued` parts: they were cancelled, waited too long, or lost their owner.
pub fn mark_not_sent(
    change: &PendingChange,
    parts: Range<usize>,
) -> Result<PendingChange, PendingError> {
    edit(change, parts, |_, part| {
        matches!(
            part.state,
            PendingState::Queued | PendingState::Saved | PendingState::Sending
        )
        .then(|| bare(PendingState::NotSent))
    })
}

/// Marks `Sending` parts as `Unclear`: the request ended at `request_ended`
/// (seconds) and it is not known whether it was made.
pub fn mark_unclear(
    change: &PendingChange,
    parts: Range<usize>,
    request_ended: i64,
) -> Result<PendingChange, PendingError> {
    edit(change, parts, |_, part| {
        from_sending(part, unclear_part(request_ended))
    })
}

/// Settles one group of a move from its reply, one result for each issue
/// (also from a 207: a 207 is never done as a whole). `at` is when the
/// request ended. `results` has one entry for each part of the range.
pub fn settle_group(
    change: &PendingChange,
    parts: Range<usize>,
    results: &[IssueResult],
    at: i64,
) -> Result<PendingChange, PendingError> {
    if results.len() != parts.len() {
        return Err(wrong_state());
    }
    let first = parts.start;
    edit(change, parts, |index, part| {
        let next = match results.get(index - first)? {
            IssueResult::Done => done_part(at),
            IssueResult::Rejected => bare(PendingState::Rejected),
            IssueResult::NotSent => bare(PendingState::NotSent),
            IssueResult::Unclear => unclear_part(at),
        };
        from_sending(part, next)
    })
}

/// A person closes `Unclear` parts without a check. The result stays not
/// known: the parts become `ClosedUnknown`, never `Done` and never `NotSent`.
/// This is refused unless the person accepted the warning words first.
pub fn close_unclear(
    change: &PendingChange,
    parts: Range<usize>,
    warning_accepted: bool,
) -> Result<PendingChange, PendingError> {
    if !warning_accepted {
        return Err(PendingError::with_reason(
            words::close_needs_warning(),
            super::RefuseReason::CloseWarning,
        ));
    }
    edit(change, parts, |_, part| {
        (part.state == PendingState::Unclear).then_some(Part {
            state: PendingState::ClosedUnknown,
            request_ended: part.request_ended,
            fresh_from: None,
        })
    })
}

/// A person closes every `Unclear` part of a change, and leaves the parts in other states as they
/// are (a move can hold done, rejected and unclear issues at once). The unclear parts become
/// `ClosedUnknown`, never `Done` and never `NotSent`. Refused unless the warning was accepted, and
/// refused if no part is unclear.
pub fn close_all_unclear(
    change: &PendingChange,
    warning_accepted: bool,
) -> Result<PendingChange, PendingError> {
    if !warning_accepted {
        return Err(PendingError::with_reason(
            words::close_needs_warning(),
            super::RefuseReason::CloseWarning,
        ));
    }
    if !change
        .parts()
        .iter()
        .any(|part| part.state == PendingState::Unclear)
    {
        return Err(wrong_state());
    }
    edit(change, change.all_parts(), |_, part| {
        Some(match part.state {
            PendingState::Unclear => Part {
                state: PendingState::ClosedUnknown,
                request_ended: part.request_ended,
                fresh_from: None,
            },
            _ => *part,
        })
    })
}

/// Maps the whole change over a restart at `restart_at` (seconds). `Sending`
/// parts become `Unclear` (the request may have gone out) and the restart time
/// is their earliest end: a read that started after it is after the request.
/// `Saved` parts become `NotSent` (they never went out). Every other part
/// stays, also a `Queued` one: the write lock proves nothing about its owner,
/// which can still be running. Nothing is re-sent.
pub fn after_restart(change: &PendingChange, restart_at: i64) -> PendingChange {
    let parts = change
        .parts()
        .iter()
        .map(|part| match part.state {
            PendingState::Sending => unclear_part(restart_at),
            PendingState::Saved => bare(PendingState::NotSent),
            _ => *part,
        })
        .collect();
    change.with_parts(parts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pending::change::fixtures::*;
    use crate::pending::groups::{GroupGate, gate_groups, group_inputs};
    use crate::pending::refuse_if_open;

    fn saved() -> PendingChange {
        status("l", "10001", "1", "2")
    }

    fn sending() -> PendingChange {
        mark_sending(&saved(), 0..1).unwrap()
    }

    #[test]
    fn saved_goes_to_sending_and_nothing_else_does() {
        assert_eq!(sending().state(), PendingState::Sending);
        assert!(mark_sending(&sending(), 0..1).is_err());
        assert!(mark_done(&saved(), 0..1, 1).is_err());
        assert!(mark_rejected(&saved(), 0..1).is_err());
        assert_eq!(
            mark_not_sent(&saved(), 0..1).unwrap().state(),
            PendingState::NotSent
        );
        assert!(mark_unclear(&saved(), 0..1, 1).is_err());
    }

    #[test]
    fn sending_reaches_each_end_state_with_exact_times() {
        let done = mark_done(&sending(), 0..1, 100).unwrap();
        assert_eq!(done.state(), PendingState::Done);
        assert_eq!(done.parts()[0].request_ended, Some(100));
        assert_eq!(done.parts()[0].fresh_from, Some(101));
        assert_eq!(
            mark_rejected(&sending(), 0..1).unwrap().state(),
            PendingState::Rejected
        );
        assert_eq!(
            mark_not_sent(&sending(), 0..1).unwrap().state(),
            PendingState::NotSent
        );
        let unclear = mark_unclear(&sending(), 0..1, 100).unwrap();
        assert_eq!(unclear.state(), PendingState::Unclear);
        assert_eq!(unclear.parts()[0].request_ended, Some(100));
        assert_eq!(unclear.parts()[0].fresh_from, None);
    }

    #[test]
    fn a_refused_step_changes_nothing_and_a_bad_range_is_refused() {
        let before = saved();
        assert!(mark_done(&before, 0..1, 1).is_err());
        assert_eq!(before, saved());
        assert!(mark_sending(&before, 0..2).is_err());
        assert!(mark_sending(&before, 0..0).is_err());
    }

    #[test]
    fn a_held_group_becomes_not_sent_and_its_issues_can_move_again() {
        let ids: Vec<String> = (1..=51).map(|n| (10_000 + n).to_string()).collect();
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        let change = mark_sending(&moved("m", &ids, "sprint-1"), 0..50).unwrap();
        let change = mark_rejected(&change, 0..50).unwrap();
        let gates = gate_groups(&group_inputs(&change));
        assert_eq!(gates, [GroupGate::Sent, GroupGate::Hold]);
        let again = moved("again", &ids[50..], "sprint-1");
        let open = [change.clone()];
        assert!(refuse_if_open(&open, &again, false).is_err());
        let change = mark_not_sent(&change, 50..51).unwrap();
        assert!(!change.is_open());
        assert!(refuse_if_open(&[change], &again, false).is_ok());
    }

    #[test]
    fn unclear_has_no_way_back_to_sending() {
        let unclear = mark_unclear(&sending(), 0..1, 100).unwrap();
        let error = mark_sending(&unclear, 0..1).unwrap_err();
        assert_eq!(error.title, words::wrong_state().title);
        assert!(mark_done(&unclear, 0..1, 5).is_err());
    }

    #[test]
    fn final_states_allow_no_further_step() {
        let unclear = mark_unclear(&sending(), 0..1, 5).unwrap();
        for end in [
            mark_done(&sending(), 0..1, 1).unwrap(),
            mark_rejected(&sending(), 0..1).unwrap(),
            mark_not_sent(&sending(), 0..1).unwrap(),
            close_unclear(&unclear, 0..1, true).unwrap(),
        ] {
            assert!(mark_sending(&end, 0..1).is_err());
            assert!(mark_done(&end, 0..1, 2).is_err());
            assert!(mark_rejected(&end, 0..1).is_err());
            assert!(mark_not_sent(&end, 0..1).is_err());
            assert!(mark_unclear(&end, 0..1, 2).is_err());
            assert!(close_unclear(&end, 0..1, true).is_err());
        }
    }

    #[test]
    fn a_person_closes_unclear_only_after_the_warning() {
        let unclear = mark_unclear(&sending(), 0..1, 100).unwrap();
        let refused = close_unclear(&unclear, 0..1, false).unwrap_err();
        assert_eq!(refused.title, words::close_needs_warning().title);
        let closed = close_unclear(&unclear, 0..1, true).unwrap();
        assert_eq!(closed.state(), PendingState::ClosedUnknown);
        assert!(!closed.is_open());
        assert_eq!(closed.parts()[0].request_ended, Some(100));
        assert!(close_unclear(&sending(), 0..1, true).is_err());
        assert!(close_unclear(&saved(), 0..1, true).is_err());
    }

    #[test]
    fn restart_maps_every_state_and_sets_the_earliest_end() {
        let restarted = |change: &PendingChange| after_restart(change, 777);
        assert_eq!(restarted(&saved()).state(), PendingState::NotSent);
        let unclear = restarted(&sending());
        assert_eq!(unclear.state(), PendingState::Unclear);
        assert_eq!(unclear.parts()[0].request_ended, Some(777));
        let old = mark_unclear(&sending(), 0..1, 5).unwrap();
        assert_eq!(restarted(&old).parts()[0].request_ended, Some(5));
        let done = mark_done(&sending(), 0..1, 5).unwrap();
        assert_eq!(restarted(&done), done);
        let rejected = mark_rejected(&sending(), 0..1).unwrap();
        assert_eq!(restarted(&rejected), rejected);
    }

    #[test]
    fn restart_covers_every_kind_and_every_part() {
        let comment = comment("l", "10001", "d", "hi");
        assert_eq!(after_restart(&comment, 1).state(), PendingState::NotSent);
        let group = moved("m", &["10001", "10002", "10003"], "sprint-1");
        let group = mark_sending(&group, 0..2).unwrap();
        let restarted = after_restart(&group, 50);
        let states: Vec<_> = restarted.parts().iter().map(|part| part.state).collect();
        assert_eq!(
            states,
            [
                PendingState::Unclear,
                PendingState::Unclear,
                PendingState::NotSent
            ]
        );
        assert_eq!(restarted.state(), PendingState::Unclear);
    }

    #[test]
    fn a_group_settles_for_each_issue() {
        let change = moved("m", &["10001", "10002", "10003", "10004"], "sprint-1");
        let change = mark_sending(&change, 0..3).unwrap();
        let results = [
            IssueResult::Done,
            IssueResult::Rejected,
            IssueResult::Unclear,
        ];
        let settled = settle_group(&change, 0..3, &results, 90).unwrap();
        let states: Vec<_> = settled.parts().iter().map(|part| part.state).collect();
        assert_eq!(
            states,
            [
                PendingState::Done,
                PendingState::Rejected,
                PendingState::Unclear,
                PendingState::Saved
            ]
        );
        assert_eq!(settled.parts()[0].fresh_from, Some(91));
        assert_eq!(settled.parts()[2].request_ended, Some(90));
        // Each issue is shown and checked on its own, and the whole is open.
        assert_eq!(settled.state(), PendingState::Unclear);
        assert!(settle_group(&change, 0..3, &results[..2], 90).is_err());
        assert!(settle_group(&settled, 0..3, &results, 90).is_err());
    }

    #[test]
    fn a_207_with_only_final_mixed_results_is_partial() {
        let change = mark_sending(&moved("m", &["10001", "10002"], "sprint-1"), 0..2).unwrap();
        let results = [IssueResult::Done, IssueResult::NotSent];
        let settled = settle_group(&change, 0..2, &results, 9).unwrap();
        assert_eq!(settled.state(), PendingState::Partial);
        assert!(!settled.is_open());
    }

    #[test]
    fn closing_a_move_closes_only_its_unclear_issues() {
        let change = moved("m", &["10001", "10002", "10003"], "sprint-1");
        let change = mark_sending(&change, 0..3).unwrap();
        let settled = settle_group(
            &change,
            0..3,
            &[
                IssueResult::Done,
                IssueResult::Unclear,
                IssueResult::Rejected,
            ],
            90,
        )
        .unwrap();
        // The step for a range refuses, because one part in the range is not unclear.
        assert!(close_unclear(&settled, 0..3, true).is_err());
        let refused = close_all_unclear(&settled, false).unwrap_err();
        assert_eq!(refused.reason, crate::pending::RefuseReason::CloseWarning);
        assert_eq!(refused.title, words::close_needs_warning().title);
        let closed = close_all_unclear(&settled, true).unwrap();
        let states: Vec<_> = closed.parts().iter().map(|part| part.state).collect();
        assert_eq!(
            states,
            [
                PendingState::Done,
                PendingState::ClosedUnknown,
                PendingState::Rejected
            ]
        );
        assert_eq!(closed.parts()[1].request_ended, Some(90));
        assert!(!closed.is_open());
        // Nothing unclear: refused. One part that is unclear: closed, as `close_unclear` does.
        assert!(close_all_unclear(&closed, true).is_err());
        assert!(close_all_unclear(&saved(), true).is_err());
        let unclear = mark_unclear(&sending(), 0..1, 100).unwrap();
        assert_eq!(
            close_all_unclear(&unclear, true).unwrap(),
            close_unclear(&unclear, 0..1, true).unwrap()
        );
    }

    #[test]
    fn a_crash_between_groups_leaves_exactly_the_right_states() {
        let change = crate::pending::change::fixtures::moved_many("m", 120);
        let at = |change: &PendingChange| -> Vec<PendingState> {
            let restarted = after_restart(change, 500);
            [0, 50, 100]
                .iter()
                .map(|i| restarted.parts()[*i].state)
                .collect()
        };
        // Before any group is marked: all three never went out.
        assert_eq!(at(&change), [PendingState::NotSent; 3]);
        // Group 1 is sending: its parts are unclear, the others never went out.
        let g1 = mark_sending(&change, 0..50).unwrap();
        assert_eq!(
            at(&g1),
            [
                PendingState::Unclear,
                PendingState::NotSent,
                PendingState::NotSent
            ]
        );
        // Group 1 done, group 2 not marked yet: done stays done.
        let done1 = settle_group(&g1, 0..50, &[IssueResult::Done; 50], 10).unwrap();
        assert_eq!(
            at(&done1),
            [
                PendingState::Done,
                PendingState::NotSent,
                PendingState::NotSent
            ]
        );
        // Group 2 is sending.
        let g2 = mark_sending(&done1, 50..100).unwrap();
        assert_eq!(
            at(&g2),
            [
                PendingState::Done,
                PendingState::Unclear,
                PendingState::NotSent
            ]
        );
        let restarted = after_restart(&g2, 500);
        assert_eq!(restarted.parts()[0], done1.parts()[0], "done is untouched");
        assert_eq!(restarted.parts()[50].request_ended, Some(500));
        assert_eq!(restarted.state(), PendingState::Unclear);
        // Group 2 done and group 3 not sent: the move is final and mixed.
        let done2 = settle_group(
            &mark_sending(&done1, 50..100).unwrap(),
            50..100,
            &[IssueResult::Done; 50],
            20,
        )
        .unwrap();
        let end = after_restart(&done2, 500);
        assert_eq!(end.state(), PendingState::Partial);
        assert!(!end.is_open());
    }
}
