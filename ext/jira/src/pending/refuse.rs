//! One open change for each issue and field at a time.
//!
//! [`refuse_if_open`] decides whether a new change may start while others are
//! open. Changes for another site or account never count. Changes to
//! different fields are independent: a status change and a move of the same
//! issue do not block each other.
//!
//! - Status and assignee: refused while another one for the same issue is open.
//! - Move: refused if ANY issue is also in an open part of another move. Two
//!   moves with no shared issue are fine, unless one of them goes next to an
//!   issue (an anchor) on the same board: that needs a settled order, so any
//!   open move of the board is in the way.
//! - Comment: only the SAME draft counts. Another draft is independent. A
//!   same-draft post that is saved or sending is refused. While a same-draft
//!   post is unclear, a new post needs the warning accepted first. Saving or
//!   editing a draft is not a change and is never blocked here.
//!
//! The words say only what is really possible: wait for a change that is
//! saved or sending, and for an unclear one, check it or close it.

use super::change::{ChangeKind, PendingChange};
use super::parts::Part;
use super::words;
use super::{PendingError, PendingState, RefuseReason, is_open};

/// What stands in the way of the candidate, from the open changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Block {
    /// A change that is saved or sending.
    Waiting,
    /// A change that is unclear.
    Unclear,
}

/// A block, with the local ID of the change that makes it.
#[derive(Debug, Clone, Copy)]
struct Hit<'a> {
    block: Block,
    local_id: &'a str,
}

fn worst<'a>(first: Option<Hit<'a>>, hit: Hit<'a>) -> Option<Hit<'a>> {
    match first {
        Some(found) if found.block == Block::Unclear => Some(found),
        Some(found) if hit.block == Block::Waiting => Some(found),
        _ => Some(hit),
    }
}

/// The strongest block from the open parts of `other`, where `hit` says
/// whether a part (by position) is in the way.
fn block_of(other: &PendingChange, hit: impl Fn(usize, &Part) -> bool) -> Option<Hit<'_>> {
    other
        .parts()
        .iter()
        .enumerate()
        .filter(|(index, part)| is_open(part.state) && hit(*index, part))
        .fold(None, |found, (_, part)| {
            worst(
                found,
                Hit {
                    block: if part.state == PendingState::Unclear {
                        Block::Unclear
                    } else {
                        Block::Waiting
                    },
                    local_id: other.local_id(),
                },
            )
        })
}

fn anchored(moved: &super::MoveChange) -> bool {
    moved.anchor.before.is_some() || moved.anchor.after.is_some()
}

fn conflict<'a>(other: &'a PendingChange, candidate: &PendingChange) -> Option<Hit<'a>> {
    match (other.kind(), candidate.kind()) {
        (ChangeKind::Status(_), ChangeKind::Status(_))
        | (ChangeKind::Assignee(_), ChangeKind::Assignee(_))
        | (ChangeKind::Label(_), ChangeKind::Label(_))
        | (ChangeKind::Parent(_), ChangeKind::Parent(_)) => {
            if other.issue_id() == candidate.issue_id() {
                block_of(other, |_, _| true)
            } else {
                None
            }
        }
        // A move next to an issue needs a settled order: any open move of the same board is in
        // the way, both ways (story 8.10).
        (ChangeKind::Move(open), ChangeKind::Move(wanted))
            if open.board == wanted.board && (anchored(open) || anchored(wanted)) =>
        {
            block_of(other, |_, _| true)
        }
        (ChangeKind::Move(open), ChangeKind::Move(wanted)) => block_of(other, |index, _| {
            open.issues
                .get(index)
                .is_some_and(|issue| wanted.issues.contains(issue))
        }),
        (ChangeKind::Comment(open), ChangeKind::Comment(wanted)) => {
            if open.draft_id == wanted.draft_id && open.issue_id == wanted.issue_id {
                block_of(other, |_, _| true)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Refuses a second open change for the same issue and field. See the module
/// text. `warning_accepted` matters only for a comment whose same draft has
/// an unclear post: with it, the new post may start.
pub fn refuse_if_open(
    open: &[PendingChange],
    candidate: &PendingChange,
    warning_accepted: bool,
) -> Result<(), PendingError> {
    let mut found: Option<Hit<'_>> = None;
    for other in open {
        if other.site() != candidate.site() || other.account() != candidate.account() {
            continue;
        }
        let blocked = conflict(other, candidate);
        found = match (found, blocked) {
            (Some(found), Some(hit)) => worst(Some(found), hit),
            (some, None) => some,
            (None, Some(hit)) => Some(hit),
        };
    }
    let is_comment = matches!(candidate.kind(), ChangeKind::Comment(_));
    match found.map(|hit| hit.block) {
        None => Ok(()),
        Some(Block::Waiting) => Err(PendingError::with_reason(
            words::duplicate_change(),
            RefuseReason::Duplicate,
        )),
        Some(Block::Unclear) if is_comment && warning_accepted => Ok(()),
        Some(Block::Unclear) if is_comment => Err(PendingError::with_reason(
            words::post_again_needs_warning(),
            RefuseReason::Repost {
                unclear: found.map(|hit| hit.local_id.to_owned()).unwrap_or_default(),
            },
        )),
        Some(Block::Unclear) => Err(PendingError::with_reason(
            words::unclear_blocks(),
            RefuseReason::Unclear,
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pending::change::Owner;
    use crate::pending::change::fixtures::*;
    use crate::pending::transitions::{close_unclear, mark_sending, mark_unclear};

    fn unclear(change: &PendingChange) -> PendingChange {
        let range = change.all_parts();
        let sending = mark_sending(change, range.clone()).unwrap();
        mark_unclear(&sending, range, 10).unwrap()
    }

    #[test]
    fn second_open_status_for_the_same_issue_is_refused() {
        let first = status("l1", "10001", "1", "2");
        let second = status("l2", "10001", "1", "3");
        let error = refuse_if_open(&[first], &second, false).unwrap_err();
        assert_eq!(error.title, words::duplicate_change().title);
    }

    #[test]
    fn different_fields_issues_and_scopes_are_independent() {
        let open_status = status("l1", "10001", "1", "2");
        let assign = assignee("l2", "10001", None, Some("a-2"));
        assert!(refuse_if_open(std::slice::from_ref(&open_status), &assign, false).is_ok());
        let other_issue = status("l3", "10002", "1", "2");
        assert!(refuse_if_open(std::slice::from_ref(&open_status), &other_issue, false).is_ok());
        let kind = open_status.kind().clone();
        let other_site = PendingChange::new(
            Owner {
                site: "https://other.atlassian.net",
                ..owner("l4")
            },
            kind,
        )
        .unwrap();
        assert!(refuse_if_open(std::slice::from_ref(&open_status), &other_site, false).is_ok());
        let sending = mark_sending(&open_status, 0..1).unwrap();
        let done = crate::pending::transitions::mark_done(&sending, 0..1, 9).unwrap();
        let retry = status("l5", "10001", "1", "2");
        assert!(refuse_if_open(&[done], &retry, false).is_ok());
    }

    #[test]
    fn a_status_change_and_a_move_of_the_same_issue_are_independent() {
        let open_move = moved("m", &["10001", "10002"], "sprint-1");
        let change = status("s", "10001", "1", "2");
        assert!(refuse_if_open(std::slice::from_ref(&open_move), &change, false).is_ok());
        assert!(refuse_if_open(&[change], &open_move, false).is_ok());
    }

    #[test]
    fn a_move_is_refused_if_any_issue_is_shared() {
        let open_move = moved("m1", &["10001", "10002", "10003"], "sprint-1");
        // The shared issue is the LAST one of the new move, not the first.
        let shared_last = moved("m2", &["10009", "10003"], "sprint-2");
        assert!(refuse_if_open(std::slice::from_ref(&open_move), &shared_last, false).is_err());
        let shared_middle = moved("m3", &["10002", "10009"], "sprint-2");
        assert!(refuse_if_open(std::slice::from_ref(&open_move), &shared_middle, false).is_err());
        let apart = moved("m4", &["10008", "10009"], "sprint-2");
        assert!(refuse_if_open(&[open_move], &apart, false).is_ok());
    }

    #[test]
    fn a_closed_issue_of_an_open_move_does_not_block() {
        let change = moved("m1", &["10001", "10002"], "sprint-1");
        let sending = mark_sending(&change, 0..2).unwrap();
        let settled = crate::pending::transitions::settle_group(
            &sending,
            0..2,
            &[
                crate::pending::IssueResult::Done,
                crate::pending::IssueResult::Unclear,
            ],
            5,
        )
        .unwrap();
        let first = moved("m2", &["10001"], "sprint-2");
        assert!(refuse_if_open(std::slice::from_ref(&settled), &first, false).is_ok());
        let second = moved("m3", &["10002"], "sprint-2");
        let error = refuse_if_open(&[settled], &second, false).unwrap_err();
        assert_eq!(error.title, words::unclear_blocks().title);
    }

    #[test]
    fn an_unclear_change_blocks_with_words_that_fit() {
        let open = unclear(&status("l1", "10001", "1", "2"));
        let again = status("l2", "10001", "1", "2");
        let error = refuse_if_open(std::slice::from_ref(&open), &again, true).unwrap_err();
        assert_eq!(error.title, words::unclear_blocks().title);
        // Closing it is the way out.
        let closed = close_unclear(&open, 0..1, true).unwrap();
        assert!(refuse_if_open(&[closed], &again, false).is_ok());
    }

    #[test]
    fn a_comment_needs_the_warning_only_for_the_same_draft_when_unclear() {
        let open = unclear(&comment("c1", "10001", "draft-1", "hello"));
        let same = comment("c2", "10001", "draft-1", "hello");
        let error = refuse_if_open(std::slice::from_ref(&open), &same, false).unwrap_err();
        assert_eq!(error.title, words::post_again_needs_warning().title);
        assert!(refuse_if_open(std::slice::from_ref(&open), &same, true).is_ok());
        let other = comment("c3", "10001", "draft-2", "hello");
        assert!(refuse_if_open(&[open], &other, false).is_ok());
    }

    #[test]
    fn a_same_draft_post_that_is_saved_or_sending_is_refused() {
        let open = comment("c1", "10001", "draft-1", "hello");
        let same = comment("c2", "10001", "draft-1", "hello");
        let error = refuse_if_open(std::slice::from_ref(&open), &same, true).unwrap_err();
        assert_eq!(error.title, words::duplicate_change().title);
        let sending = mark_sending(&open, 0..1).unwrap();
        assert!(refuse_if_open(&[sending], &same, true).is_err());
    }
}
