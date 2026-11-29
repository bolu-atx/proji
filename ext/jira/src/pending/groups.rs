//! Moves in groups of at most 50: order, gating, and undo.
//!
//! [`group_issues`] cuts an ordered issue list into groups of at most
//! [`MAX_GROUP`], keeping the order. Groups are sent first to last, each
//! against the anchor the plan gives it; every group after the first leans
//! on the group before it. So [`gate_groups`] sends a group only when every
//! group before it is completely done. A group that is not completely done
//! holds every group after it: those become `NotSent`, with words that say
//! the anchor is not certain.
//!
//! [`undo_issues`] lists the issues to undo: the rejected and not-sent ones.
//! An unclear issue is never undone: its outcome is not known.

/// The most issues in one move group. Same cap as the endpoints.
pub const MAX_GROUP: usize = 50;

/// What one issue of a sent group came to: done, rejected, not sent, or
/// unclear. A 207 reply maps to one of these per issue; a 207 is never done
/// as a whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueGate {
    /// The issue clearly moved.
    Done,
    /// Jira clearly said no before changing anything.
    Rejected,
    /// Nothing was sent for the issue.
    NotSent,
    /// It is not known whether the issue moved.
    Unclear,
}

/// Whether a move group may be sent or is held back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupGate {
    /// Send the group.
    Send,
    /// Do not send: an earlier group is not all done. The group becomes
    /// `NotSent`, with words that say the anchor is not certain.
    Hold,
}

/// Cuts `ids` into ordered groups of at most [`MAX_GROUP`], keeping the
/// caller's order inside each group and across groups. Empty input gives no
/// groups.
pub fn group_issues(ids: &[String]) -> Vec<Vec<String>> {
    ids.chunks(MAX_GROUP).map(<[String]>::to_vec).collect()
}

/// Decides each group in order: the first group sends, and each later group
/// sends only when EVERY issue of EVERY earlier group is `Done`. One output
/// per input group.
pub fn gate_groups(groups: &[Vec<IssueGate>]) -> Vec<GroupGate> {
    let mut gates = Vec::with_capacity(groups.len());
    let mut blocked = false;
    for group in groups {
        if blocked {
            gates.push(GroupGate::Hold);
            continue;
        }
        if group.iter().all(|issue| *issue == IssueGate::Done) {
            gates.push(GroupGate::Send);
        } else {
            gates.push(GroupGate::Hold);
            blocked = true;
        }
    }
    gates
}

/// The positions of the issues to undo: the rejected and not-sent ones.
/// Done issues stay, and unclear issues are never undone.
pub fn undo_issues(gates: &[IssueGate]) -> Vec<usize> {
    gates
        .iter()
        .enumerate()
        .filter(|(_, gate)| matches!(gate, IssueGate::Rejected | IssueGate::NotSent))
        .map(|(index, _)| index)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(count: usize) -> Vec<String> {
        (0..count).map(|n| format!("{}", 10_000 + n)).collect()
    }

    fn done(count: usize) -> Vec<IssueGate> {
        vec![IssueGate::Done; count]
    }

    #[test]
    fn one_issue_is_one_group() {
        assert_eq!(group_issues(&ids(1)).len(), 1);
    }

    #[test]
    fn fifty_issues_are_one_group() {
        let groups = group_issues(&ids(50));
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].len(), 50);
    }

    #[test]
    fn fifty_one_issues_are_two_groups() {
        let groups = group_issues(&ids(51));
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].len(), 50);
        assert_eq!(groups[1].len(), 1);
    }

    #[test]
    fn one_hundred_twenty_issues_are_three_groups_in_order() {
        let all = ids(120);
        let groups = group_issues(&all);
        assert_eq!(groups.len(), 3);
        assert_eq!(
            [groups[0].len(), groups[1].len(), groups[2].len()],
            [50, 50, 20]
        );
        let flat: Vec<String> = groups.into_iter().flatten().collect();
        assert_eq!(flat, all);
    }

    #[test]
    fn all_done_groups_send() {
        assert_eq!(
            gate_groups(&[done(50), done(50), done(20)]),
            vec![GroupGate::Send, GroupGate::Send, GroupGate::Send]
        );
    }

    #[test]
    fn rejected_group_holds_later_groups() {
        let mut first = done(50);
        first[3] = IssueGate::Rejected;
        assert_eq!(
            gate_groups(&[first, done(50)]),
            vec![GroupGate::Hold, GroupGate::Hold]
        );
    }

    #[test]
    fn not_sent_group_holds_later_groups() {
        let mut first = done(50);
        first[49] = IssueGate::NotSent;
        assert_eq!(
            gate_groups(&[first, done(1)]),
            vec![GroupGate::Hold, GroupGate::Hold]
        );
    }

    #[test]
    fn unclear_group_holds_later_groups() {
        let mut first = done(50);
        first[0] = IssueGate::Unclear;
        assert_eq!(
            gate_groups(&[first, done(50), done(20)]),
            vec![GroupGate::Hold, GroupGate::Hold, GroupGate::Hold]
        );
    }

    #[test]
    fn single_group_with_a_reject_is_held() {
        assert_eq!(
            gate_groups(&[vec![IssueGate::Rejected]]),
            vec![GroupGate::Hold]
        );
    }

    #[test]
    fn undo_lists_rejected_and_not_sent_only() {
        let gates = vec![
            IssueGate::Done,
            IssueGate::Rejected,
            IssueGate::NotSent,
            IssueGate::Unclear,
        ];
        assert_eq!(undo_issues(&gates), vec![1, 2]);
    }

    #[test]
    fn unclear_is_never_undone() {
        assert!(undo_issues(&[IssueGate::Unclear, IssueGate::Done]).is_empty());
    }
}
