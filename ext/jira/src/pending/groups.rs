//! Moves in groups of at most 50: order, gating, and undo.
//!
//! [`group_issues`] cuts an ordered issue list into groups with
//! `writes::batches::split_groups`, keeping the order. Groups go first to
//! last, and every group after the first leans on the group before it as its
//! anchor. So [`gate_groups`] lets a group go out only when every issue of
//! every group before it is `Done`. A group that finished without being
//! completely done STOPS everything after it: those groups become `NotSent`,
//! and [`super::words::group_held`] says why.
//!
//! [`undo_issues`] lists the issues to undo: the rejected, not-sent and not-made ones.
//! An unclear issue is never undone: its outcome is not known.

use super::PendingState;
use super::change::{ChangeKind, PendingChange};
use crate::writes::batches::{MAX_BATCH, split_groups};

/// What one issue of a sent group came to. A 207 reply maps to one of these
/// for each issue; a 207 is never done as a whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueResult {
    /// The issue clearly moved.
    Done,
    /// Jira clearly said no before changing anything.
    Rejected,
    /// Nothing was sent for the issue.
    NotSent,
    /// It is not known whether the issue moved.
    Unclear,
}

/// What a group has come to. The caller gives one for each group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupInput {
    /// Not sent yet, and nothing of it started.
    NotStarted,
    /// Sent, with no answer yet (or only partly answered).
    InFlight,
    /// Answered: the result for each issue, in order.
    Results(Vec<IssueResult>),
}

/// What to do with one group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupGate {
    /// Send this group now. Only one group is ever `Send` at a time.
    Send,
    /// Nothing to do: the group was already sent. Never sent twice.
    Sent,
    /// Wait: an earlier group is not finished yet. Do not send, and do not
    /// mark it `NotSent` yet.
    Wait,
    /// Stop: an earlier group finished without being completely done. The
    /// group becomes `NotSent`, with [`super::words::group_held`].
    Hold,
}

/// Cuts `ids` into ordered groups of at most [`MAX_BATCH`], keeping the
/// caller's order inside each group and across groups. Empty input gives no
/// groups.
pub fn group_issues(ids: &[String]) -> Vec<Vec<String>> {
    split_groups(ids, MAX_BATCH)
}

/// How far the groups so far allow the next one to go. Later is worse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Way {
    Clear,
    Wait,
    Stop,
}

/// Decides each group in order, one output for each input. The first group
/// that is not started goes out, and only when every issue of every group
/// before it is `Done`. A group that was sent gives `Sent`, whatever its
/// results. Every group after one that is not completely done is held:
/// `Wait` while the earlier group is not finished, `Hold` when it finished
/// with a result that is not `Done`.
pub fn gate_groups(groups: &[GroupInput]) -> Vec<GroupGate> {
    let mut way = Way::Clear;
    let mut gates = Vec::with_capacity(groups.len());
    for group in groups {
        match group {
            GroupInput::Results(results) => {
                if !results.iter().all(|result| *result == IssueResult::Done) {
                    way = Way::Stop;
                }
                gates.push(GroupGate::Sent);
            }
            GroupInput::InFlight => {
                way = way.max(Way::Wait);
                gates.push(GroupGate::Sent);
            }
            GroupInput::NotStarted => {
                gates.push(match way {
                    Way::Clear => GroupGate::Send,
                    Way::Wait => GroupGate::Wait,
                    Way::Stop => GroupGate::Hold,
                });
                way = way.max(Way::Wait);
            }
        }
    }
    gates
}

/// The input of each group of a move, worked out from the state of its
/// parts. All `Saved` is `NotStarted`. Any `Sending`, or `Saved` mixed with
/// other states, is `InFlight`. Otherwise the results: `Done`, `Rejected`,
/// `NotSent`, and for `Unclear` or `ClosedUnknown` `Unclear` (not known, so
/// never `Done`). A change that is not a move is one group of one part.
pub fn group_inputs(change: &PendingChange) -> Vec<GroupInput> {
    let size = match change.kind() {
        ChangeKind::Move(_) => MAX_BATCH,
        _ => 1,
    };
    change
        .parts()
        .chunks(size)
        .map(|group| {
            let states: Vec<PendingState> = group.iter().map(|part| part.state).collect();
            if states.iter().all(|state| *state == PendingState::Saved) {
                return GroupInput::NotStarted;
            }
            if states
                .iter()
                .any(|state| matches!(state, PendingState::Saved | PendingState::Sending))
            {
                return GroupInput::InFlight;
            }
            GroupInput::Results(
                states
                    .iter()
                    .map(|state| match state {
                        PendingState::Done => IssueResult::Done,
                        // Not made, like rejected: nothing changed. Both stop the next groups.
                        PendingState::Rejected | PendingState::NotMade => IssueResult::Rejected,
                        PendingState::NotSent => IssueResult::NotSent,
                        _ => IssueResult::Unclear,
                    })
                    .collect(),
            )
        })
        .collect()
}

/// The issue IDs of a move to undo: the parts that are `Rejected` or
/// `NotSent`. `Done` issues stay, and `Unclear` and `ClosedUnknown` issues are
/// never undone. Empty for a change that is not a move.
pub fn undo_issues(change: &PendingChange) -> Vec<String> {
    let ChangeKind::Move(moved) = change.kind() else {
        return Vec::new();
    };
    moved
        .issues
        .iter()
        .zip(change.parts())
        .filter(|(_, part)| {
            matches!(
                part.state,
                PendingState::Rejected | PendingState::NotSent | PendingState::NotMade
            )
        })
        .map(|(issue, _)| issue.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pending::change::fixtures::*;
    use crate::pending::transitions::{mark_sending, settle_group};

    fn ids(count: usize) -> Vec<String> {
        many_issues(count)
    }

    fn done(count: usize) -> GroupInput {
        GroupInput::Results(vec![IssueResult::Done; count])
    }

    #[test]
    fn groups_of_one_fifty_fifty_one_and_one_hundred_twenty() {
        assert_eq!(group_issues(&ids(1)).len(), 1);
        let fifty = group_issues(&ids(50));
        assert_eq!((fifty.len(), fifty[0].len()), (1, 50));
        let many = group_issues(&ids(51));
        assert_eq!((many.len(), many[0].len(), many[1].len()), (2, 50, 1));
        let all = ids(120);
        let groups = group_issues(&all);
        let sizes: Vec<usize> = groups.iter().map(Vec::len).collect();
        assert_eq!(sizes, [50, 50, 20]);
        let flat: Vec<String> = groups.into_iter().flatten().collect();
        assert_eq!(flat, all);
        assert!(group_issues(&[]).is_empty());
    }

    #[test]
    fn the_first_group_that_is_not_started_goes_out() {
        // Before the fix nothing could ever start.
        assert_eq!(gate_groups(&[GroupInput::NotStarted]), [GroupGate::Send]);
        assert_eq!(
            gate_groups(&[
                GroupInput::NotStarted,
                GroupInput::NotStarted,
                GroupInput::NotStarted
            ]),
            [GroupGate::Send, GroupGate::Wait, GroupGate::Wait]
        );
    }

    #[test]
    fn the_next_group_goes_out_only_after_every_issue_before_it_is_done() {
        assert_eq!(
            gate_groups(&[done(50), GroupInput::NotStarted, GroupInput::NotStarted]),
            [GroupGate::Sent, GroupGate::Send, GroupGate::Wait]
        );
        assert_eq!(
            gate_groups(&[done(50), done(50), GroupInput::NotStarted]),
            [GroupGate::Sent, GroupGate::Sent, GroupGate::Send]
        );
    }

    #[test]
    fn a_group_that_was_sent_is_never_sent_again() {
        for sent in [
            GroupInput::InFlight,
            done(1),
            GroupInput::Results(vec![IssueResult::Unclear]),
        ] {
            assert_eq!(gate_groups(&[sent])[0], GroupGate::Sent);
        }
    }

    #[test]
    fn a_group_in_flight_makes_later_groups_wait() {
        assert_eq!(
            gate_groups(&[GroupInput::InFlight, GroupInput::NotStarted]),
            [GroupGate::Sent, GroupGate::Wait]
        );
    }

    #[test]
    fn a_group_not_completely_done_holds_every_later_group() {
        for bad in [
            IssueResult::Rejected,
            IssueResult::NotSent,
            IssueResult::Unclear,
        ] {
            let mut first = vec![IssueResult::Done; 50];
            first[49] = bad;
            assert_eq!(
                gate_groups(&[
                    GroupInput::Results(first),
                    GroupInput::NotStarted,
                    GroupInput::NotStarted,
                ]),
                [GroupGate::Sent, GroupGate::Hold, GroupGate::Hold]
            );
        }
        assert_eq!(
            gate_groups(&[
                done(50),
                GroupInput::Results(vec![IssueResult::Rejected]),
                GroupInput::NotStarted,
            ]),
            [GroupGate::Sent, GroupGate::Sent, GroupGate::Hold]
        );
    }

    #[test]
    fn inputs_come_from_the_parts_of_a_move() {
        let change = moved_many("m", 120);
        assert_eq!(
            group_inputs(&change),
            [
                GroupInput::NotStarted,
                GroupInput::NotStarted,
                GroupInput::NotStarted
            ]
        );
        let sending = mark_sending(&change, 0..50).unwrap();
        assert_eq!(group_inputs(&sending)[0], GroupInput::InFlight);
        let results = vec![IssueResult::Done; 50];
        let settled = settle_group(&sending, 0..50, &results, 10).unwrap();
        let inputs = group_inputs(&settled);
        assert_eq!(inputs[0], done(50));
        assert_eq!(
            gate_groups(&inputs),
            [GroupGate::Sent, GroupGate::Send, GroupGate::Wait]
        );
    }

    #[test]
    fn undo_lists_rejected_and_not_sent_issues_only() {
        let change = moved("m", &["10001", "10002", "10003", "10004"], "sprint-1");
        let sending = mark_sending(&change, 0..4).unwrap();
        let results = [
            IssueResult::Done,
            IssueResult::Rejected,
            IssueResult::NotSent,
            IssueResult::Unclear,
        ];
        let settled = settle_group(&sending, 0..4, &results, 7).unwrap();
        assert_eq!(undo_issues(&settled), ["10002", "10003"]);
        assert!(undo_issues(&status("s", "10001", "1", "2")).is_empty());
    }
}
