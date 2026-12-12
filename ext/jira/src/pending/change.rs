//! The six changes: status, assignee, comment, one label, move or rank, and parent.
//!
//! Every change has its own local ID and the site and account it belongs to.
//! A change for another site or account is never shown, checked or sent:
//! [`in_scope`] is the one test for that, and every show helper returns
//! `None` for a change outside the given site and account.
//!
//! The fields are private. A change moves only through the steps in
//! [`super::transitions`] and [`super::settle`], and a saved one comes back
//! only through [`PendingChange::restore`], which refuses states and times
//! that do not fit together.
//!
//! A comment holds its body as ADF, never the raw text, so `Debug` output
//! cannot leak comment text.

use serde_json::Value;

use super::check_comment::is_plain_doc;
use super::parts::{Part, whole_state};
use super::place::Place;
use super::words;
use super::{PendingError, PendingState, is_open};
use crate::writes::batches::MAX_BATCH;
use crate::writes::ids::{
    check_issue_list, is_account_id, is_change_id, is_issue_id, is_numeric_id,
};
use crate::writes::labels::change_problem;
use crate::writes::text::{TextError, comment_adf};

/// The most issues one move change may hold: 20 groups of [`MAX_BATCH`]. The
/// groups go out one by one (see [`super::groups`]).
pub const MAX_MOVE_ISSUES: usize = MAX_BATCH * 20;

/// Which field of an issue a change writes. A comment never changes a synced
/// value; the other three do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeField {
    /// A status change, sent with a transition (change) ID.
    Status,
    /// An assignee change, to an account ID or to none.
    Assignee,
    /// A new comment, built from a local draft.
    Comment,
    /// A move or rank of up to 50 issues in one order.
    Move,
    /// One label added to or removed from an issue.
    Labels,
    /// The parent of one issue: set, moved to another parent, or cleared (story 8.12).
    Parent,
}

/// Who a change belongs to: its own local ID, the site and the account.
#[derive(Debug, Clone, Copy)]
pub struct Owner<'a> {
    /// The change's own local ID.
    pub local_id: &'a str,
    /// The site the change belongs to.
    pub site: &'a str,
    /// The account the change belongs to.
    pub account: &'a str,
}

/// A status change: the transition ID that sends it, and the old and new
/// status IDs the screen compares against. The two status IDs must differ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusChange {
    /// The issue ID.
    pub issue_id: String,
    /// The transition (change) ID for the request. Digits only.
    pub transition_id: String,
    /// The synced status ID before the change.
    pub from_status: String,
    /// The status ID the change asks for.
    pub to_status: String,
}

/// An assignee change: the old and new account ID, or none for unassigned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssigneeChange {
    /// The issue ID.
    pub issue_id: String,
    /// The synced assignee before the change, or none.
    pub from: Option<String>,
    /// The assignee the change asks for, or none to unassign.
    pub to: Option<String>,
}

/// A label change: ONE label, added or removed. It never holds the issue's list of labels, so it
/// cannot replace another person's labels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelChange {
    /// The issue ID.
    pub issue_id: String,
    /// The label, exactly as Jira spells it.
    pub label: String,
    /// True to add it, false to remove it.
    pub add: bool,
}

/// A parent change (story 8.12): the issue and the old and new parent IDs, `None` for no parent.
/// The two must differ, and the issue is never its own parent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParentChange {
    /// The issue ID.
    pub issue_id: String,
    /// The parent the person saw before the change, or none.
    pub from: Option<String>,
    /// The parent the change asks for, or none to clear it.
    pub to: Option<String>,
}

/// A comment change. The body is the ADF built from the draft text, so the
/// same clean-up as `comment_adf` is baked in. `Debug` hides the body.
#[derive(Clone, PartialEq)]
pub struct CommentChange {
    /// The issue ID.
    pub issue_id: String,
    /// The local draft ID.
    pub draft_id: String,
    /// The ADF body built from the draft text.
    pub body: Value,
    /// The IDs of ALL comments known before sending, or `None` when that
    /// list is not known. `None` means the change can never be proved.
    pub known_ids: Option<Vec<String>>,
}

impl CommentChange {
    /// Builds the comment from plain draft text. Empty and over-long text is
    /// refused (see `comment_adf`).
    pub fn from_text(
        issue_id: &str,
        draft_id: &str,
        text: &str,
        known_ids: Option<Vec<String>>,
    ) -> Result<Self, PendingError> {
        let body = comment_adf(text).map_err(|error| match error {
            TextError::Empty | TextError::TooLong => bad_input(),
        })?;
        Ok(Self {
            issue_id: issue_id.to_owned(),
            draft_id: draft_id.to_owned(),
            body,
            known_ids,
        })
    }
}

/// Where a move or rank puts its issues: before one issue, after one issue,
/// or first with no anchor. Never both anchors at once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveAnchor {
    /// Rank or move before this issue ID, if set.
    pub before: Option<String>,
    /// Rank or move after this issue ID, if set.
    pub after: Option<String>,
}

/// A move or rank: the issues in order, where each one was, where they go,
/// and the anchor. Up to [`MAX_MOVE_ISSUES`] issues, sent in groups of
/// [`MAX_BATCH`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveChange {
    /// The board (its ID, digits only) that the person saw. Every list, every check and every
    /// refresh of a move belongs to this board.
    pub board: String,
    /// The issue IDs in the order they should end up in.
    pub issues: Vec<String>,
    /// Where each issue was: one place per issue, in the same order. A place
    /// is `backlog` or `sprint-<digits>` (see [`super::place::Place`]).
    pub from_place: Vec<String>,
    /// Where the issues go: `backlog` or `sprint-<digits>`.
    pub to_place: String,
    /// The anchor the first issue goes next to.
    pub anchor: MoveAnchor,
}

/// The details of one change. Matches [`ChangeField`].
#[derive(Clone, PartialEq)]
pub enum ChangeKind {
    /// A status change.
    Status(StatusChange),
    /// An assignee change.
    Assignee(AssigneeChange),
    /// A comment change. `Debug` hides the body.
    Comment(CommentChange),
    /// A move or rank.
    Move(MoveChange),
    /// A label added or removed.
    Label(LabelChange),
    /// A parent set, moved or cleared.
    Parent(ParentChange),
}

/// One pending change: its identity, its kind, and the state of its parts.
#[derive(Clone, PartialEq)]
pub struct PendingChange {
    local_id: String,
    site: String,
    account: String,
    kind: ChangeKind,
    parts: Vec<Part>,
}

impl std::fmt::Debug for CommentChange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommentChange")
            .field("issue_id", &self.issue_id)
            .field("draft_id", &self.draft_id)
            .field("body", &"<comment body hidden>")
            .field("known_ids", &self.known_ids)
            .finish()
    }
}

impl std::fmt::Debug for ChangeKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Status(inner) => f.debug_tuple("Status").field(inner).finish(),
            Self::Assignee(inner) => f.debug_tuple("Assignee").field(inner).finish(),
            Self::Comment(inner) => f.debug_tuple("Comment").field(inner).finish(),
            Self::Move(inner) => f.debug_tuple("Move").field(inner).finish(),
            Self::Label(inner) => f.debug_tuple("Label").field(inner).finish(),
            Self::Parent(inner) => f.debug_tuple("Parent").field(inner).finish(),
        }
    }
}

impl std::fmt::Debug for PendingChange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingChange")
            .field("local_id", &self.local_id)
            .field("site", &self.site)
            .field("account", &self.account)
            .field("kind", &self.kind)
            .field("parts", &self.parts)
            .finish()
    }
}

/// True when the change belongs to this site and account. Anything else is
/// never shown, checked or sent.
pub fn in_scope(change: &PendingChange, site: &str, account: &str) -> bool {
    change.site == site && change.account == account
}

fn bad_input() -> PendingError {
    PendingError::new(words::bad_input())
}

fn validate_kind(kind: &ChangeKind) -> Result<(), PendingError> {
    let ok = match kind {
        ChangeKind::Status(status) => {
            is_issue_id(&status.issue_id)
                && is_change_id(&status.transition_id)
                && !status.from_status.is_empty()
                && !status.to_status.is_empty()
                && status.from_status != status.to_status
        }
        ChangeKind::Assignee(assignee) => {
            is_issue_id(&assignee.issue_id)
                && assignee
                    .from
                    .iter()
                    .chain(assignee.to.iter())
                    .all(|id| is_account_id(id) && id != "-1")
                && assignee.from != assignee.to
        }
        ChangeKind::Comment(comment) => {
            is_issue_id(&comment.issue_id)
                && !comment.draft_id.is_empty()
                && comment
                    .known_ids
                    .iter()
                    .flatten()
                    .all(|id| is_numeric_id(id))
                && is_plain_doc(&comment.body)
        }
        ChangeKind::Move(moved) => validate_move(moved),
        ChangeKind::Label(change) => {
            is_issue_id(&change.issue_id) && change_problem(&change.label, change.add).is_none()
        }
        ChangeKind::Parent(change) => {
            is_issue_id(&change.issue_id)
                && change
                    .from
                    .iter()
                    .chain(change.to.iter())
                    .all(|id| is_issue_id(id) && *id != change.issue_id)
                && change.from != change.to
        }
    };
    if ok { Ok(()) } else { Err(bad_input()) }
}

fn validate_move(moved: &MoveChange) -> bool {
    if check_issue_list(&moved.issues, MAX_MOVE_ISSUES).is_err() || !is_numeric_id(&moved.board) {
        return false;
    }
    if moved.from_place.len() != moved.issues.len()
        || Place::parse(&moved.to_place).is_none()
        || moved
            .from_place
            .iter()
            .any(|place| Place::parse(place).is_none())
    {
        return false;
    }
    let anchors: Vec<&String> = moved
        .anchor
        .before
        .iter()
        .chain(moved.anchor.after.iter())
        .collect();
    if anchors.len() > 1
        || anchors
            .iter()
            .any(|id| !is_issue_id(id) || moved.issues.contains(id))
    {
        return false;
    }
    // Same places and no anchor: the request would do nothing.
    !(anchors.is_empty()
        && moved
            .from_place
            .iter()
            .all(|place| *place == moved.to_place))
}

fn part_count(kind: &ChangeKind) -> usize {
    match kind {
        ChangeKind::Move(moved) => moved.issues.len(),
        _ => 1,
    }
}

impl PendingChange {
    /// Builds a change in state `Saved`, after checking the owner and the
    /// details. Status IDs must differ, an assignee must change, a comment
    /// body must be plain, and a move must hold 1 or more distinct issues
    /// with one place each. IDs use the checks in `writes::ids`.
    pub fn new(owner: Owner<'_>, kind: ChangeKind) -> Result<Self, PendingError> {
        let parts = vec![Part::saved(); part_count(&kind)];
        Self::restore(owner, kind, parts)
    }

    /// The same in state `Queued`: it waits for its turn.
    pub fn queued(owner: Owner<'_>, kind: ChangeKind) -> Result<Self, PendingError> {
        let parts = vec![Part::queued(); part_count(&kind)];
        Self::restore(owner, kind, parts)
    }

    /// Rebuilds a saved change for the saved-data code. It runs every check
    /// that [`PendingChange::new`] runs, and it refuses a number of parts that
    /// does not match the issues, and states and times that do not fit
    /// together (see [`Part::is_consistent`]).
    pub fn restore(
        owner: Owner<'_>,
        kind: ChangeKind,
        parts: Vec<Part>,
    ) -> Result<Self, PendingError> {
        if owner.local_id.is_empty() || owner.site.is_empty() || owner.account.is_empty() {
            return Err(bad_input());
        }
        validate_kind(&kind)?;
        if parts.len() != part_count(&kind) || !parts.iter().all(Part::is_consistent) {
            return Err(bad_input());
        }
        Ok(Self {
            local_id: owner.local_id.to_owned(),
            site: owner.site.to_owned(),
            account: owner.account.to_owned(),
            kind,
            parts,
        })
    }

    /// The change's own local ID.
    pub fn local_id(&self) -> &str {
        &self.local_id
    }

    /// The site the change belongs to.
    pub fn site(&self) -> &str {
        &self.site
    }

    /// The account the change belongs to.
    pub fn account(&self) -> &str {
        &self.account
    }

    /// The details of the change.
    pub fn kind(&self) -> &ChangeKind {
        &self.kind
    }

    /// Which field the change writes.
    pub fn field(&self) -> ChangeField {
        match self.kind {
            ChangeKind::Status(_) => ChangeField::Status,
            ChangeKind::Assignee(_) => ChangeField::Assignee,
            ChangeKind::Comment(_) => ChangeField::Comment,
            ChangeKind::Move(_) => ChangeField::Move,
            ChangeKind::Label(_) => ChangeField::Labels,
            ChangeKind::Parent(_) => ChangeField::Parent,
        }
    }

    /// The same change with another kind, and the same owner and parts. `None` if the kind does not
    /// fit the parts (every check of [`PendingChange::restore`] runs).
    pub fn with_kind(&self, kind: ChangeKind) -> Option<Self> {
        let owner = Owner {
            local_id: &self.local_id,
            site: &self.site,
            account: &self.account,
        };
        Self::restore(owner, kind, self.parts.clone()).ok()
    }

    /// The issue the change belongs to. For a move, the first issue.
    pub fn issue_id(&self) -> &str {
        match &self.kind {
            ChangeKind::Status(inner) => &inner.issue_id,
            ChangeKind::Assignee(inner) => &inner.issue_id,
            ChangeKind::Comment(inner) => &inner.issue_id,
            ChangeKind::Move(inner) => inner.issues.first().map_or("", String::as_str),
            ChangeKind::Label(inner) => &inner.issue_id,
            ChangeKind::Parent(inner) => &inner.issue_id,
        }
    }

    /// The state of each part: one for a status, assignee, comment or label, and one
    /// for each issue of a move, in the order of the issues.
    pub fn parts(&self) -> &[Part] {
        &self.parts
    }

    /// The range that covers every part, for the steps.
    pub fn all_parts(&self) -> std::ops::Range<usize> {
        0..self.parts.len()
    }

    /// The state of the whole change, worked out from the parts.
    pub fn state(&self) -> PendingState {
        whole_state(&self.parts)
    }

    /// True while any part is open.
    pub fn is_open(&self) -> bool {
        self.parts.iter().any(|part| is_open(part.state))
    }

    /// The same change with other parts. Only the steps call this, after they
    /// checked the new parts.
    pub(super) fn with_parts(&self, parts: Vec<Part>) -> Self {
        Self {
            parts,
            ..self.clone()
        }
    }
}

/// Test helpers shared by the sibling test modules.
#[cfg(test)]
pub(crate) mod fixtures {
    use super::*;

    pub const SITE: &str = "https://team.atlassian.net";
    pub const ACCOUNT: &str = "account-1";

    pub fn owner(id: &str) -> Owner<'_> {
        Owner {
            local_id: id,
            site: SITE,
            account: ACCOUNT,
        }
    }

    pub fn status(id: &str, issue: &str, from: &str, to: &str) -> PendingChange {
        let kind = ChangeKind::Status(StatusChange {
            issue_id: issue.to_owned(),
            transition_id: "21".to_owned(),
            from_status: from.to_owned(),
            to_status: to.to_owned(),
        });
        PendingChange::new(owner(id), kind).unwrap()
    }

    pub fn assignee(id: &str, issue: &str, from: Option<&str>, to: Option<&str>) -> PendingChange {
        let kind = ChangeKind::Assignee(AssigneeChange {
            issue_id: issue.to_owned(),
            from: from.map(str::to_owned),
            to: to.map(str::to_owned),
        });
        PendingChange::new(owner(id), kind).unwrap()
    }

    pub fn comment(id: &str, issue: &str, draft: &str, text: &str) -> PendingChange {
        let inner = CommentChange::from_text(issue, draft, text, Some(vec![])).unwrap();
        PendingChange::new(owner(id), ChangeKind::Comment(inner)).unwrap()
    }

    pub fn moved_kind(issues: &[&str], to: &str) -> ChangeKind {
        ChangeKind::Move(MoveChange {
            board: "1".to_owned(),
            issues: issues.iter().map(|id| (*id).to_owned()).collect(),
            from_place: issues.iter().map(|_| "backlog".to_owned()).collect(),
            to_place: to.to_owned(),
            anchor: MoveAnchor {
                before: None,
                after: None,
            },
        })
    }

    pub fn moved(id: &str, issues: &[&str], to: &str) -> PendingChange {
        PendingChange::new(owner(id), moved_kind(issues, to)).unwrap()
    }

    pub fn many_issues(count: usize) -> Vec<String> {
        (0..count).map(|n| format!("{}", 10_000 + n)).collect()
    }

    pub fn moved_many(id: &str, count: usize) -> PendingChange {
        let issues = many_issues(count);
        let kind = ChangeKind::Move(MoveChange {
            board: "1".to_owned(),
            from_place: issues.iter().map(|_| "backlog".to_owned()).collect(),
            issues,
            to_place: "sprint-1".to_owned(),
            anchor: MoveAnchor {
                before: None,
                after: None,
            },
        });
        PendingChange::new(owner(id), kind).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::*;
    use super::*;

    #[test]
    fn new_changes_start_saved_with_one_part_each() {
        let change = status("l", "10001", "1", "2");
        assert_eq!(change.state(), PendingState::Saved);
        assert_eq!(change.field(), ChangeField::Status);
        assert_eq!(change.parts().len(), 1);
        let moved = moved("m", &["10001", "10002"], "sprint-1");
        assert_eq!(moved.parts().len(), 2);
        assert_eq!(moved.issue_id(), "10001");
    }

    #[test]
    fn status_to_the_same_status_is_refused() {
        let kind = ChangeKind::Status(StatusChange {
            issue_id: "10001".to_owned(),
            transition_id: "21".to_owned(),
            from_status: "3".to_owned(),
            to_status: "3".to_owned(),
        });
        assert!(PendingChange::new(owner("l"), kind).is_err());
    }

    #[test]
    fn bad_ids_use_the_shared_checks() {
        let bad = |issue: &str, transition: &str, from: &str| {
            let kind = ChangeKind::Status(StatusChange {
                issue_id: issue.to_owned(),
                transition_id: transition.to_owned(),
                from_status: from.to_owned(),
                to_status: "2".to_owned(),
            });
            PendingChange::new(owner("l"), kind).is_err()
        };
        assert!(bad("PR-1", "21", "1"));
        assert!(bad("10001", "PR-1", "1"));
        assert!(bad("10001", "21", ""));
        assert!(bad(&"1".repeat(21), "21", "1"));
        let kind = ChangeKind::Status(StatusChange {
            issue_id: "10001".to_owned(),
            transition_id: "21".to_owned(),
            from_status: "1".to_owned(),
            to_status: "2".to_owned(),
        });
        assert!(PendingChange::new(owner(""), kind).is_err());
    }

    #[test]
    fn assignee_no_op_and_default_are_refused() {
        let make = |from: Option<&str>, to: Option<&str>| {
            let kind = ChangeKind::Assignee(AssigneeChange {
                issue_id: "10001".to_owned(),
                from: from.map(str::to_owned),
                to: to.map(str::to_owned),
            });
            PendingChange::new(owner("l"), kind)
        };
        assert!(make(Some("a"), Some("a")).is_err());
        assert!(make(None, None).is_err());
        assert!(make(None, Some("-1")).is_err());
        assert!(make(Some(ACCOUNT), None).is_ok());
    }

    #[test]
    fn comment_stores_adf_and_hides_it_in_debug() {
        let change = comment("l", "10001", "draft-9", "secret draft words");
        let shown = format!("{change:?}");
        assert!(!shown.contains("secret draft words"));
        assert!(shown.contains("<comment body hidden>"));
        assert!(CommentChange::from_text("10001", "d", "   ", None).is_err());
        let long = "x".repeat(30_001);
        assert!(CommentChange::from_text("10001", "d", &long, None).is_err());
    }

    #[test]
    fn a_comment_body_that_is_not_plain_is_refused() {
        let inner = CommentChange {
            issue_id: "10001".to_owned(),
            draft_id: "d".to_owned(),
            body: serde_json::json!({"type": "doc", "content": [{"type": "rule"}]}),
            known_ids: None,
        };
        assert!(PendingChange::new(owner("l"), ChangeKind::Comment(inner)).is_err());
    }

    #[test]
    fn move_checks_count_repeats_anchor_and_places() {
        let with = |issues: &[&str], anchor: MoveAnchor, to: &str| {
            let ChangeKind::Move(mut moved) = moved_kind(issues, to) else {
                return Err(bad_input());
            };
            moved.anchor = anchor;
            PendingChange::new(owner("l"), ChangeKind::Move(moved))
        };
        let none = || MoveAnchor {
            before: None,
            after: None,
        };
        let before = |id: &str| MoveAnchor {
            before: Some(id.to_owned()),
            after: None,
        };
        assert!(with(&["10001"], none(), "sprint-1").is_ok());
        assert!(with(&["10001"], before("10009"), "sprint-1").is_ok());
        assert!(with(&[], none(), "sprint-1").is_err());
        assert!(with(&["10001", "10001"], none(), "sprint-1").is_err());
        assert!(with(&["10001"], before("10001"), "sprint-1").is_err());
        assert!(with(&["10001"], before("x"), "sprint-1").is_err());
        let both = MoveAnchor {
            before: Some("1".to_owned()),
            after: Some("2".to_owned()),
        };
        assert!(with(&["10001"], both, "sprint-1").is_err());
        // Nowhere to go and nothing to rank: the request does nothing.
        assert!(with(&["10001"], none(), "backlog").is_err());
        assert!(with(&["10001"], before("10009"), "backlog").is_ok());
    }

    #[test]
    fn a_move_needs_a_board_and_real_places() {
        let with = |edit: &dyn Fn(&mut MoveChange)| {
            let ChangeKind::Move(mut moved) = moved_kind(&["10001"], "sprint-1") else {
                return false;
            };
            edit(&mut moved);
            PendingChange::new(owner("l"), ChangeKind::Move(moved)).is_ok()
        };
        assert!(with(&|_| {}));
        assert!(!with(&|m| m.board = String::new()));
        assert!(!with(&|m| m.board = "board-1".to_owned()));
        assert!(!with(&|m| m.to_place = "somewhere".to_owned()));
        assert!(!with(&|m| m.from_place = vec!["sprint-x".to_owned()]));
        assert!(with(&|m| m.from_place = vec!["sprint-9".to_owned()]));
    }

    #[test]
    fn a_move_may_hold_more_than_one_group() {
        let change = moved_many("m", 120);
        assert_eq!(change.parts().len(), 120);
        let too_many = many_issues(MAX_MOVE_ISSUES + 1);
        let refs: Vec<&str> = too_many.iter().map(String::as_str).collect();
        assert!(PendingChange::new(owner("m"), moved_kind(&refs, "sprint-1")).is_err());
    }

    #[test]
    fn restore_refuses_parts_that_do_not_fit() {
        let change = status("l", "10001", "1", "2");
        let kind = change.kind().clone();
        let saved_with_end = Part {
            request_ended: Some(5),
            ..Part::saved()
        };
        assert!(PendingChange::restore(owner("l"), kind.clone(), vec![saved_with_end]).is_err());
        assert!(PendingChange::restore(owner("l"), kind.clone(), vec![]).is_err());
        assert!(PendingChange::restore(owner("l"), kind.clone(), vec![Part::saved(); 2]).is_err());
        let unclear = Part {
            state: PendingState::Unclear,
            request_ended: None,
            fresh_from: None,
        };
        let back = PendingChange::restore(owner("l"), kind, vec![unclear]).unwrap();
        assert_eq!(back.state(), PendingState::Unclear);
    }

    #[test]
    fn scope_test_matches_site_and_account() {
        let change = status("l", "10001", "1", "2");
        assert!(in_scope(&change, SITE, ACCOUNT));
        assert!(!in_scope(&change, "https://other.atlassian.net", ACCOUNT));
        assert!(!in_scope(&change, SITE, "account-9"));
    }
}
