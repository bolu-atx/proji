//! The four changes: status, assignee, comment, and move or rank.
//!
//! Every change has its own local ID and the site and account it belongs to.
//! A change for another site or account is never shown, checked or sent:
//! [`in_scope`] is the one test for that, and every show and check helper
//! returns `None` for a change outside the given site and account.
//!
//! A comment holds its body as ADF, never the raw text, so `Debug` output
//! cannot leak comment text. Times stay with [`super::transitions`].

use serde_json::Value;

use super::words;
use super::{PendingError, PendingState, is_open};
use crate::writes::text::{TextError, comment_adf};

/// The most issues one move or rank change may hold. Same cap as the
/// endpoints: at most 50 issues go in one request.
pub const MAX_MOVE_ISSUES: usize = 50;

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
}

/// A status change: the transition ID that sends it, and the old and new
/// status IDs the screen compares against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusChange {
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
    /// The synced assignee before the change, or none.
    pub from: Option<String>,
    /// The assignee the change asks for, or none to unassign.
    pub to: Option<String>,
}

/// A comment change. The body is the ADF built from the draft text, so the
/// same clean-up as `comment_adf` is baked in. `Debug` hides the body.
#[derive(Clone, PartialEq)]
pub struct CommentChange {
    /// The local draft ID.
    pub draft_id: String,
    /// The ADF body built from the draft text.
    pub body: Value,
    /// How many chars of draft text the body holds. For tests, not words.
    pub body_chars: usize,
    /// The IDs of ALL comments known before sending, or `None` when that
    /// list is not known. `None` means the change can never be proved.
    pub known_ids: Option<Vec<String>>,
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
/// and the anchor. One change holds at most [`MAX_MOVE_ISSUES`] issues.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveChange {
    /// The issue IDs in the order they should end up in.
    pub issues: Vec<String>,
    /// Where each issue was: one place per issue, in the same order. A place
    /// is a sprint or the backlog, named by the caller.
    pub from_place: Vec<String>,
    /// Where the issues go: one sprint or the backlog.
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
}

/// One pending change: its identity, its kind, and its state.
#[derive(Clone, PartialEq)]
pub struct PendingChange {
    /// The change's own local ID.
    pub local_id: String,
    /// The site the change belongs to.
    pub site: String,
    /// The account the change belongs to.
    pub account: String,
    /// The issue the change belongs to. For a move, the first issue.
    pub issue_id: String,
    /// Which field the change writes.
    pub field: ChangeField,
    /// The details for that field.
    pub kind: ChangeKind,
    /// What the change has come to.
    pub state: PendingState,
    /// When the request ended, set when leaving `Sending`. Seconds.
    pub request_ended: Option<i64>,
    /// When the change was marked done. Seconds.
    pub done_at: Option<i64>,
}

impl std::fmt::Debug for CommentChange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommentChange")
            .field("draft_id", &self.draft_id)
            .field("body", &"<comment body hidden>")
            .field("body_chars", &self.body_chars)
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
        }
    }
}

impl std::fmt::Debug for PendingChange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingChange")
            .field("local_id", &self.local_id)
            .field("site", &self.site)
            .field("account", &self.account)
            .field("issue_id", &self.issue_id)
            .field("field", &self.field)
            .field("kind", &self.kind)
            .field("state", &self.state)
            .field("request_ended", &self.request_ended)
            .field("done_at", &self.done_at)
            .finish()
    }
}

/// True when the change belongs to this site and account. Anything else is
/// never shown, checked or sent.
pub fn in_scope(change: &PendingChange, site: &str, account: &str) -> bool {
    change.site == site && change.account == account
}

/// Refuses a second open change for the same issue and field. Changes to
/// different fields are independent, and so are changes for another site or
/// account, which the open ones never see.
pub fn refuse_if_open(
    open: &[PendingChange],
    candidate: &PendingChange,
) -> Result<(), PendingError> {
    for other in open {
        if !is_open(other.state) {
            continue;
        }
        if other.site != candidate.site || other.account != candidate.account {
            continue;
        }
        if other.issue_id == candidate.issue_id && other.field == candidate.field {
            return Err(PendingError::new(words::duplicate_change()));
        }
    }
    Ok(())
}

/// Digits only, not empty, at most 20 chars: an issue or transition ID.
fn is_digits(id: &str) -> bool {
    !id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit())
}

/// An account ID: not empty, at most 128 chars, no control characters.
fn is_account(id: &str) -> bool {
    if id.is_empty() || id.len() > 128 {
        return false;
    }
    !id.chars().any(|c| c.is_control())
}

fn bad_input() -> PendingError {
    PendingError::new(words::bad_input())
}

fn check_identity(
    local_id: &str,
    site: &str,
    account: &str,
    issue_id: &str,
) -> Result<(), PendingError> {
    if local_id.is_empty() || site.is_empty() || account.is_empty() {
        return Err(bad_input());
    }
    if !is_digits(issue_id) {
        return Err(bad_input());
    }
    Ok(())
}

impl PendingChange {
    /// Builds a status change in state `Saved`.
    pub fn status(
        local_id: &str,
        site: &str,
        account: &str,
        issue_id: &str,
        transition_id: &str,
        from_status: &str,
        to_status: &str,
    ) -> Result<Self, PendingError> {
        check_identity(local_id, site, account, issue_id)?;
        if !is_digits(transition_id) || from_status.is_empty() || to_status.is_empty() {
            return Err(bad_input());
        }
        Ok(Self {
            local_id: local_id.to_owned(),
            site: site.to_owned(),
            account: account.to_owned(),
            issue_id: issue_id.to_owned(),
            field: ChangeField::Status,
            kind: ChangeKind::Status(StatusChange {
                transition_id: transition_id.to_owned(),
                from_status: from_status.to_owned(),
                to_status: to_status.to_owned(),
            }),
            state: PendingState::Saved,
            request_ended: None,
            done_at: None,
        })
    }

    /// Builds an assignee change in state `Saved`. `to` is none to unassign.
    /// A change from a value to itself, and Jira's `-1` default assignee,
    /// are refused.
    pub fn assignee(
        local_id: &str,
        site: &str,
        account: &str,
        issue_id: &str,
        from: Option<&str>,
        to: Option<&str>,
    ) -> Result<Self, PendingError> {
        check_identity(local_id, site, account, issue_id)?;
        for id in from.into_iter().chain(to) {
            if !is_account(id) || id == "-1" {
                return Err(bad_input());
            }
        }
        if from == to {
            return Err(bad_input());
        }
        Ok(Self {
            local_id: local_id.to_owned(),
            site: site.to_owned(),
            account: account.to_owned(),
            issue_id: issue_id.to_owned(),
            field: ChangeField::Assignee,
            kind: ChangeKind::Assignee(AssigneeChange {
                from: from.map(str::to_owned),
                to: to.map(str::to_owned),
            }),
            state: PendingState::Saved,
            request_ended: None,
            done_at: None,
        })
    }

    /// Builds a comment change in state `Saved` from plain draft text. The
    /// text must fit `comment_adf`: empty and over-long drafts are refused.
    /// `known_ids` holds the IDs of ALL comments known before sending, or is
    /// `None` when that list is not known (then never provable).
    pub fn comment(
        local_id: &str,
        site: &str,
        account: &str,
        issue_id: &str,
        draft_id: &str,
        text: &str,
        known_ids: Option<Vec<String>>,
    ) -> Result<Self, PendingError> {
        check_identity(local_id, site, account, issue_id)?;
        if draft_id.is_empty() {
            return Err(bad_input());
        }
        if let Some(ids) = &known_ids {
            if ids.iter().any(|id| !is_digits(id)) {
                return Err(bad_input());
            }
        }
        let body = comment_adf(text).map_err(|error| match error {
            TextError::Empty | TextError::TooLong => bad_input(),
        })?;
        Ok(Self {
            local_id: local_id.to_owned(),
            site: site.to_owned(),
            account: account.to_owned(),
            issue_id: issue_id.to_owned(),
            field: ChangeField::Comment,
            kind: ChangeKind::Comment(CommentChange {
                draft_id: draft_id.to_owned(),
                body_chars: text.chars().count(),
                body,
                known_ids,
            }),
            state: PendingState::Saved,
            request_ended: None,
            done_at: None,
        })
    }

    /// Builds a move or rank in state `Saved`: 1 to 50 issues in order, with
    /// one `from_place` each, one `to_place`, and at most one anchor.
    #[allow(clippy::too_many_arguments)]
    pub fn move_issues(
        local_id: &str,
        site: &str,
        account: &str,
        issue_id: &str,
        issues: Vec<String>,
        from_place: Vec<String>,
        to_place: &str,
        anchor: MoveAnchor,
    ) -> Result<Self, PendingError> {
        check_identity(local_id, site, account, issue_id)?;
        if issues.is_empty() || issues.len() > MAX_MOVE_ISSUES {
            return Err(bad_input());
        }
        if from_place.len() != issues.len() || to_place.is_empty() {
            return Err(bad_input());
        }
        if from_place.iter().any(String::is_empty) {
            return Err(bad_input());
        }
        if issues.iter().any(|id| !is_digits(id)) {
            return Err(bad_input());
        }
        let mut seen = std::collections::HashSet::with_capacity(issues.len());
        if issues.iter().any(|id| !seen.insert(id)) {
            return Err(bad_input());
        }
        if let (Some(before), Some(after)) = (&anchor.before, &anchor.after) {
            if !is_digits(before) || !is_digits(after) {
                return Err(bad_input());
            }
            return Err(bad_input());
        }
        for id in anchor.before.iter().chain(anchor.after.iter()) {
            if !is_digits(id) {
                return Err(bad_input());
            }
        }
        Ok(Self {
            local_id: local_id.to_owned(),
            site: site.to_owned(),
            account: account.to_owned(),
            issue_id: issue_id.to_owned(),
            field: ChangeField::Move,
            kind: ChangeKind::Move(MoveChange {
                issues,
                from_place,
                to_place: to_place.to_owned(),
                anchor,
            }),
            state: PendingState::Saved,
            request_ended: None,
            done_at: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SITE: &str = "https://team.atlassian.net";
    const ACCOUNT: &str = "account-1";

    fn status_change() -> PendingChange {
        PendingChange::status("local-1", SITE, ACCOUNT, "10001", "21", "1", "2").unwrap()
    }

    #[test]
    fn status_change_starts_saved() {
        let change = status_change();
        assert_eq!(change.state, PendingState::Saved);
        assert_eq!(change.field, ChangeField::Status);
    }

    #[test]
    fn bad_transition_and_status_ids_are_refused() {
        assert!(PendingChange::status("l", SITE, ACCOUNT, "10001", "PR-1", "1", "2").is_err());
        assert!(PendingChange::status("l", SITE, ACCOUNT, "PR-1", "21", "1", "2").is_err());
        assert!(PendingChange::status("l", SITE, ACCOUNT, "10001", "21", "", "2").is_err());
        assert!(PendingChange::status("", SITE, ACCOUNT, "10001", "21", "1", "2").is_err());
    }

    #[test]
    fn assignee_change_allows_none_for_unassigned() {
        let change =
            PendingChange::assignee("l", SITE, ACCOUNT, "10001", Some(ACCOUNT), None).unwrap();
        assert_eq!(change.field, ChangeField::Assignee);
    }

    #[test]
    fn assignee_no_op_and_default_are_refused() {
        assert!(
            PendingChange::assignee("l", SITE, ACCOUNT, "10001", Some("a"), Some("a")).is_err()
        );
        assert!(PendingChange::assignee("l", SITE, ACCOUNT, "10001", None, None).is_err());
        assert!(PendingChange::assignee("l", SITE, ACCOUNT, "10001", None, Some("-1")).is_err());
    }

    #[test]
    fn comment_change_stores_adf_not_text() {
        let change = PendingChange::comment(
            "l",
            SITE,
            ACCOUNT,
            "10001",
            "draft-1",
            "hello",
            Some(vec!["1".to_owned()]),
        )
        .unwrap();
        assert_eq!(change.field, ChangeField::Comment);
    }

    #[test]
    fn empty_and_long_comments_are_refused() {
        assert!(
            PendingChange::comment("l", SITE, ACCOUNT, "10001", "d", "   ", Some(vec![])).is_err()
        );
        let long = "x".repeat(30_001);
        assert!(PendingChange::comment("l", SITE, ACCOUNT, "10001", "d", &long, None).is_err());
    }

    #[test]
    fn comment_debug_hides_the_text() {
        let change = PendingChange::comment(
            "l",
            SITE,
            ACCOUNT,
            "10001",
            "draft-9",
            "secret draft words",
            None,
        )
        .unwrap();
        let shown = format!("{change:?}");
        assert!(!shown.contains("secret draft words"));
        assert!(shown.contains("<comment body hidden>"));
    }

    #[test]
    fn move_change_checks_count_repeats_and_anchor() {
        let anchor = MoveAnchor {
            before: Some("10009".to_owned()),
            after: None,
        };
        let change = PendingChange::move_issues(
            "l",
            SITE,
            ACCOUNT,
            "10001",
            vec!["10001".to_owned(), "10002".to_owned()],
            vec!["backlog".to_owned(), "backlog".to_owned()],
            "sprint-1",
            anchor,
        )
        .unwrap();
        assert_eq!(change.field, ChangeField::Move);
        let both = MoveAnchor {
            before: Some("1".to_owned()),
            after: Some("2".to_owned()),
        };
        assert!(
            PendingChange::move_issues(
                "l",
                SITE,
                ACCOUNT,
                "10001",
                vec!["10001".to_owned()],
                vec!["backlog".to_owned()],
                "sprint-1",
                both,
            )
            .is_err()
        );
        assert!(
            PendingChange::move_issues(
                "l",
                SITE,
                ACCOUNT,
                "10001",
                vec!["10001".to_owned(), "10001".to_owned()],
                vec!["backlog".to_owned(), "backlog".to_owned()],
                "sprint-1",
                MoveAnchor {
                    before: None,
                    after: None
                },
            )
            .is_err()
        );
        assert!(
            PendingChange::move_issues(
                "l",
                SITE,
                ACCOUNT,
                "10001",
                vec![],
                vec![],
                "sprint-1",
                MoveAnchor {
                    before: None,
                    after: None
                },
            )
            .is_err()
        );
    }

    #[test]
    fn second_open_change_for_same_issue_and_field_is_refused() {
        let first = status_change();
        let second =
            PendingChange::status("local-2", SITE, ACCOUNT, "10001", "22", "1", "3").unwrap();
        let error = refuse_if_open(&[first], &second).unwrap_err();
        assert_eq!(error.title, words::duplicate_change().title);
    }

    #[test]
    fn different_fields_issues_and_scopes_are_independent() {
        let open_status = status_change();
        let assignee =
            PendingChange::assignee("local-2", SITE, ACCOUNT, "10001", None, Some("a-2")).unwrap();
        assert!(refuse_if_open(&[open_status.clone()], &assignee).is_ok());
        let other_issue =
            PendingChange::status("local-3", SITE, ACCOUNT, "10002", "21", "1", "2").unwrap();
        assert!(refuse_if_open(&[open_status.clone()], &other_issue).is_ok());
        let other_site = PendingChange::status(
            "local-4",
            "https://other.atlassian.net",
            ACCOUNT,
            "10001",
            "21",
            "1",
            "2",
        )
        .unwrap();
        assert!(refuse_if_open(&[open_status.clone()], &other_site).is_ok());
        let done = PendingChange {
            state: PendingState::Done,
            ..open_status.clone()
        };
        let retry =
            PendingChange::status("local-5", SITE, ACCOUNT, "10001", "21", "1", "2").unwrap();
        assert!(refuse_if_open(&[done], &retry).is_ok());
        assert!(!in_scope(&other_site, SITE, ACCOUNT));
        assert!(in_scope(&open_status, SITE, ACCOUNT));
    }
}
