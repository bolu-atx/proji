//! What the screen shows while a change is open.
//!
//! Given the synced value and the open change, each helper returns the value
//! to show, the synced value kept below it, and whether it is pending or
//! unclear. A sync never overwrites an open change: the synced value is kept
//! below and shows again if the change is rejected or not sent.
//!
//! After `Done`, the new value keeps showing until a read that STARTED after
//! `Done` is saved. An older read must not bring back the old value, so the
//! caller passes the `read_started` time (seconds) of the read that produced
//! the synced value, or `None` when it is not known. A comment never changes
//! a synced value: [`shown_comment_flag`] always says `Synced`.

use super::PendingState;
use super::change::{ChangeKind, PendingChange};

/// Whether the shown value is the synced one or ours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShowFlag {
    /// The shown value is the synced value.
    Synced,
    /// The shown value is the change's value, still waiting.
    Pending,
    /// The shown value is the change's value, outcome not known.
    Unclear,
}

/// The value to show next to the value the sync saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown<T> {
    /// The value to draw.
    pub shown: T,
    /// The synced value kept below it.
    pub synced: T,
    /// Whether the shown value is pending or unclear.
    pub flag: ShowFlag,
}

/// The core overlay. `Done` trusts only a read that started after `done_at`;
/// an older read, or none, keeps showing the new value.
pub fn shown_value<T: Clone + PartialEq>(
    new_value: &T,
    synced: &T,
    state: PendingState,
    done_at: Option<i64>,
    read_started: Option<i64>,
) -> Shown<T> {
    let below = synced.clone();
    match state {
        PendingState::Saved | PendingState::Sending => Shown {
            shown: new_value.clone(),
            synced: below,
            flag: ShowFlag::Pending,
        },
        PendingState::Unclear => Shown {
            shown: new_value.clone(),
            synced: below,
            flag: ShowFlag::Unclear,
        },
        PendingState::Rejected | PendingState::NotSent => Shown {
            shown: synced.clone(),
            synced: below,
            flag: ShowFlag::Synced,
        },
        PendingState::Done => match (done_at, read_started) {
            (Some(done), Some(started)) if started > done => Shown {
                shown: synced.clone(),
                synced: below,
                flag: ShowFlag::Synced,
            },
            _ => Shown {
                shown: new_value.clone(),
                synced: below,
                flag: ShowFlag::Pending,
            },
        },
    }
}

/// What to show for a status change: the wanted status ID over the synced
/// one. `None` for another site or account, or a change that is not a
/// status change: those are never shown.
pub fn shown_status(
    change: &PendingChange,
    synced_status: &str,
    site: &str,
    account: &str,
    read_started: Option<i64>,
) -> Option<Shown<String>> {
    if !super::change::in_scope(change, site, account) {
        return None;
    }
    let ChangeKind::Status(status) = &change.kind else {
        return None;
    };
    Some(shown_value(
        &status.to_status,
        &synced_status.to_owned(),
        change.state,
        change.done_at,
        read_started,
    ))
}

/// What to show for an assignee change: the wanted account ID (or none for
/// unassigned) over the synced one. `None` for another site or account, or
/// a change that is not an assignee change.
pub fn shown_assignee(
    change: &PendingChange,
    synced_assignee: Option<&str>,
    site: &str,
    account: &str,
    read_started: Option<i64>,
) -> Option<Shown<Option<String>>> {
    if !super::change::in_scope(change, site, account) {
        return None;
    }
    let ChangeKind::Assignee(assignee) = &change.kind else {
        return None;
    };
    Some(shown_value(
        &assignee.to,
        &synced_assignee.map(str::to_owned),
        change.state,
        change.done_at,
        read_started,
    ))
}

/// What to show for one issue of a move: the wanted place over the synced
/// one. `None` for another site or account, a change that is not a move, or
/// an issue that is not part of the move.
pub fn shown_move_place(
    change: &PendingChange,
    issue_id: &str,
    synced_place: &str,
    site: &str,
    account: &str,
    read_started: Option<i64>,
) -> Option<Shown<String>> {
    if !super::change::in_scope(change, site, account) {
        return None;
    }
    let ChangeKind::Move(moved) = &change.kind else {
        return None;
    };
    if !moved.issues.iter().any(|id| id == issue_id) {
        return None;
    }
    Some(shown_value(
        &moved.to_place,
        &synced_place.to_owned(),
        change.state,
        change.done_at,
        read_started,
    ))
}

/// A comment never changes a synced value: the flag is always `Synced`.
/// Open or not, the screen keeps showing what the sync saved.
pub fn shown_comment_flag(change: &PendingChange) -> Option<ShowFlag> {
    if !matches!(change.kind, ChangeKind::Comment(_)) {
        return None;
    }
    Some(ShowFlag::Synced)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pending::change::MoveAnchor;

    const SITE: &str = "https://team.atlassian.net";
    const ACCOUNT: &str = "account-1";
    const OTHER_SITE: &str = "https://other.atlassian.net";

    fn status_change() -> PendingChange {
        PendingChange::status("l", SITE, ACCOUNT, "10001", "21", "1", "2").unwrap()
    }

    #[test]
    fn sync_before_change_shows_pending_over_synced() {
        let shown = shown_status(&status_change(), "1", SITE, ACCOUNT, None).unwrap();
        assert_eq!(shown.shown, "2");
        assert_eq!(shown.synced, "1");
        assert_eq!(shown.flag, ShowFlag::Pending);
    }

    #[test]
    fn sync_during_sending_still_shows_pending() {
        let sending = super::super::transitions::mark_sending(status_change()).unwrap();
        let shown = shown_status(&sending, "1", SITE, ACCOUNT, None).unwrap();
        assert_eq!(shown.shown, "2");
        assert_eq!(shown.flag, ShowFlag::Pending);
    }

    #[test]
    fn unclear_change_shows_unclear() {
        let sending = super::super::transitions::mark_sending(status_change()).unwrap();
        let unclear = super::super::transitions::mark_unclear(sending, 100).unwrap();
        let shown = shown_status(&unclear, "1", SITE, ACCOUNT, Some(200)).unwrap();
        assert_eq!(shown.shown, "2");
        assert_eq!(shown.flag, ShowFlag::Unclear);
    }

    #[test]
    fn rejected_and_not_sent_show_synced_again() {
        let sending = super::super::transitions::mark_sending(status_change()).unwrap();
        let rejected = super::super::transitions::mark_rejected(sending).unwrap();
        let shown = shown_status(&rejected, "1", SITE, ACCOUNT, None).unwrap();
        assert_eq!(shown.shown, "1");
        assert_eq!(shown.flag, ShowFlag::Synced);
        let sending = super::super::transitions::mark_sending(status_change()).unwrap();
        let not_sent = super::super::transitions::mark_not_sent(sending).unwrap();
        let shown = shown_status(&not_sent, "1", SITE, ACCOUNT, None).unwrap();
        assert_eq!(shown.shown, "1");
        assert_eq!(shown.flag, ShowFlag::Synced);
    }

    #[test]
    fn old_read_after_done_keeps_new_value() {
        let sending = super::super::transitions::mark_sending(status_change()).unwrap();
        let done = super::super::transitions::mark_done(sending, 500).unwrap();
        let late_old = shown_status(&done, "1", SITE, ACCOUNT, Some(499)).unwrap();
        assert_eq!(late_old.shown, "2");
        let unknown_start = shown_status(&done, "1", SITE, ACCOUNT, None).unwrap();
        assert_eq!(unknown_start.shown, "2");
    }

    #[test]
    fn read_started_after_done_shows_synced() {
        let sending = super::super::transitions::mark_sending(status_change()).unwrap();
        let done = super::super::transitions::mark_done(sending, 500).unwrap();
        let fresh = shown_status(&done, "2", SITE, ACCOUNT, Some(501)).unwrap();
        assert_eq!(fresh.shown, "2");
        assert_eq!(fresh.flag, ShowFlag::Synced);
    }

    #[test]
    fn another_site_or_account_is_never_shown() {
        let change = status_change();
        assert!(shown_status(&change, "1", OTHER_SITE, ACCOUNT, None).is_none());
        assert!(shown_status(&change, "1", SITE, "account-9", None).is_none());
        assert!(shown_assignee(&change, None, SITE, ACCOUNT, None).is_none());
        assert!(shown_move_place(&change, "10001", "backlog", SITE, ACCOUNT, None).is_none());
    }

    #[test]
    fn assignee_overlay_handles_none() {
        let change =
            PendingChange::assignee("l", SITE, ACCOUNT, "10001", Some(ACCOUNT), None).unwrap();
        let shown = shown_assignee(&change, Some(ACCOUNT), SITE, ACCOUNT, None).unwrap();
        assert_eq!(shown.shown, None);
        assert_eq!(shown.synced, Some(ACCOUNT.to_owned()));
        assert_eq!(shown.flag, ShowFlag::Pending);
    }

    #[test]
    fn move_overlay_covers_only_its_issues() {
        let change = PendingChange::move_issues(
            "l",
            SITE,
            ACCOUNT,
            "10001",
            vec!["10001".to_owned(), "10002".to_owned()],
            vec!["backlog".to_owned(), "backlog".to_owned()],
            "sprint-1",
            MoveAnchor {
                before: None,
                after: None,
            },
        )
        .unwrap();
        let shown = shown_move_place(&change, "10002", "backlog", SITE, ACCOUNT, None).unwrap();
        assert_eq!(shown.shown, "sprint-1");
        assert!(shown_move_place(&change, "10009", "backlog", SITE, ACCOUNT, None).is_none());
    }

    #[test]
    fn comment_never_changes_the_synced_value() {
        let change =
            PendingChange::comment("l", SITE, ACCOUNT, "10001", "d", "hello", None).unwrap();
        assert_eq!(shown_comment_flag(&change), Some(ShowFlag::Synced));
        assert_eq!(shown_comment_flag(&status_change()), None);
    }
}
