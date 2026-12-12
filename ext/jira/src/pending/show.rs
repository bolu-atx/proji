//! What the screen shows while a change is open.
//!
//! Given the synced value and the change, each helper returns the value to
//! show, the synced value kept below it, and whether it is pending or
//! unclear. A sync never overwrites an open change: the synced value is kept
//! below and shows again if the change is rejected, not sent or closed with
//! its result not known.
//!
//! After `Done`, the new value keeps showing until a read that STARTED at or
//! after the part's `fresh_from` is saved (see [`super::Part`]). An older
//! read must not bring back the old value.
//!
//! The facts the caller must keep, because this module has no memory:
//!
//! 1. The whole change, with `fresh_from` set by the step that made it `Done`.
//!    A request that ended at `t` sets `t + 1`. A check that proved it sets
//!    the start of the proving read, so that read shows at once, and any read
//!    that started before it never does.
//! 2. For each issue, the start time of the read that made the stored synced
//!    values. Pass it as `read_started`.
//! 3. The rule for saving a read: [`read_replaces`]. A read that started
//!    earlier than the stored one must not replace its values. Then once a
//!    newer read is saved, a later-saved older read cannot change what shows.
//!
//! A comment never changes a synced value: [`shown_comment_flag`] always says
//! `Synced`.

use super::PendingState;
use super::change::{ChangeKind, PendingChange, in_scope};
use super::parts::Part;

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

/// True when a read that started at `incoming` may replace the stored synced
/// values of an issue that a read started at `stored` made (`None` when there
/// is none). An older read never replaces a newer one. Use it in the code
/// that saves a sync.
pub fn read_replaces(stored: Option<i64>, incoming: i64) -> bool {
    match stored {
        Some(stored) => incoming >= stored,
        None => true,
    }
}

/// The core overlay for one part. `read_started` is when the read that made
/// the stored synced value started (`None` when not known).
pub fn shown_value<T: Clone>(
    new_value: &T,
    synced: &T,
    part: &Part,
    read_started: Option<i64>,
) -> Shown<T> {
    let over = |shown: &T, flag| Shown {
        shown: shown.clone(),
        synced: synced.clone(),
        flag,
    };
    match part.state {
        PendingState::Queued | PendingState::Saved | PendingState::Sending => {
            over(new_value, ShowFlag::Pending)
        }
        PendingState::Unclear => over(new_value, ShowFlag::Unclear),
        PendingState::Done => match (part.fresh_from, read_started) {
            (Some(fresh), Some(started)) if started >= fresh => over(synced, ShowFlag::Synced),
            _ => over(new_value, ShowFlag::Pending),
        },
        PendingState::Rejected
        | PendingState::NotSent
        | PendingState::NotMade
        | PendingState::ClosedUnknown
        | PendingState::Partial => over(synced, ShowFlag::Synced),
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
    if !in_scope(change, site, account) {
        return None;
    }
    let ChangeKind::Status(status) = change.kind() else {
        return None;
    };
    Some(shown_value(
        &status.to_status,
        &synced_status.to_owned(),
        change.parts().first()?,
        read_started,
    ))
}

/// What to show for a label change: whether the issue has THIS label, wanted over synced. The other
/// labels of the issue are not touched. `None` for another site or account, or a change that is
/// not a label change.
pub fn shown_label(
    change: &PendingChange,
    synced_has: bool,
    site: &str,
    account: &str,
    read_started: Option<i64>,
) -> Option<Shown<bool>> {
    if !in_scope(change, site, account) {
        return None;
    }
    let ChangeKind::Label(label) = change.kind() else {
        return None;
    };
    Some(shown_value(
        &label.add,
        &synced_has,
        change.parts().first()?,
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
    if !in_scope(change, site, account) {
        return None;
    }
    let ChangeKind::Assignee(assignee) = change.kind() else {
        return None;
    };
    Some(shown_value(
        &assignee.to,
        &synced_assignee.map(str::to_owned),
        change.parts().first()?,
        read_started,
    ))
}

/// What to show for a parent change (story 8.12): the wanted parent ID (or none) over the synced
/// one. `None` for another site or account, or a change that is not a parent change.
pub fn shown_parent(
    change: &PendingChange,
    synced_parent: Option<&str>,
    site: &str,
    account: &str,
    read_started: Option<i64>,
) -> Option<Shown<Option<String>>> {
    if !in_scope(change, site, account) {
        return None;
    }
    let ChangeKind::Parent(parent) = change.kind() else {
        return None;
    };
    Some(shown_value(
        &parent.to,
        &synced_parent.map(str::to_owned),
        change.parts().first()?,
        read_started,
    ))
}

/// What to show for one issue of a move, from the part of that issue: the
/// wanted place over the synced one. Done issues keep showing the new place
/// even when other issues of the move failed. `None` for another site or
/// account, a change that is not a move, or an issue that is not part of it.
pub fn shown_move_place(
    change: &PendingChange,
    issue_id: &str,
    synced_place: &str,
    site: &str,
    account: &str,
    read_started: Option<i64>,
) -> Option<Shown<String>> {
    if !in_scope(change, site, account) {
        return None;
    }
    let ChangeKind::Move(moved) = change.kind() else {
        return None;
    };
    let index = moved.issues.iter().position(|id| id == issue_id)?;
    Some(shown_value(
        &moved.to_place,
        &synced_place.to_owned(),
        change.parts().get(index)?,
        read_started,
    ))
}

/// A comment never changes a synced value: the flag is always `Synced`.
/// Open or not, the screen keeps showing what the sync saved.
pub fn shown_comment_flag(change: &PendingChange) -> Option<ShowFlag> {
    matches!(change.kind(), ChangeKind::Comment(_)).then_some(ShowFlag::Synced)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pending::change::fixtures::*;
    use crate::pending::check::FieldCheck;
    use crate::pending::groups::IssueResult;
    use crate::pending::settle::apply_field_check;
    use crate::pending::transitions::{
        close_unclear, mark_done, mark_not_sent, mark_rejected, mark_sending, mark_unclear,
        settle_group,
    };

    const OTHER_SITE: &str = "https://other.atlassian.net";

    fn sending() -> PendingChange {
        mark_sending(&status("l", "10001", "1", "2"), 0..1).unwrap()
    }

    #[test]
    fn sync_before_and_during_a_change_shows_pending_over_synced() {
        let saved = status("l", "10001", "1", "2");
        let shown = shown_status(&saved, "1", SITE, ACCOUNT, None).unwrap();
        assert_eq!((shown.shown.as_str(), shown.synced.as_str()), ("2", "1"));
        assert_eq!(shown.flag, ShowFlag::Pending);
        let shown = shown_status(&sending(), "1", SITE, ACCOUNT, Some(5)).unwrap();
        assert_eq!(shown.shown, "2");
        assert_eq!(shown.flag, ShowFlag::Pending);
    }

    #[test]
    fn unclear_shows_unclear() {
        let unclear = mark_unclear(&sending(), 0..1, 100).unwrap();
        let shown = shown_status(&unclear, "1", SITE, ACCOUNT, Some(200)).unwrap();
        assert_eq!(shown.shown, "2");
        assert_eq!(shown.flag, ShowFlag::Unclear);
    }

    #[test]
    fn rejected_not_sent_and_closed_unknown_show_synced_again() {
        let closed =
            close_unclear(&mark_unclear(&sending(), 0..1, 100).unwrap(), 0..1, true).unwrap();
        for change in [
            mark_rejected(&sending(), 0..1).unwrap(),
            mark_not_sent(&sending(), 0..1).unwrap(),
            closed,
        ] {
            let shown = shown_status(&change, "1", SITE, ACCOUNT, None).unwrap();
            assert_eq!(shown.shown, "1");
            assert_eq!(shown.flag, ShowFlag::Synced);
        }
    }

    #[test]
    fn old_read_after_done_keeps_new_value() {
        let done = mark_done(&sending(), 0..1, 500).unwrap();
        let old = shown_status(&done, "1", SITE, ACCOUNT, Some(500)).unwrap();
        assert_eq!(old.shown, "2");
        let unknown = shown_status(&done, "1", SITE, ACCOUNT, None).unwrap();
        assert_eq!(unknown.shown, "2");
        let fresh = shown_status(&done, "2", SITE, ACCOUNT, Some(501)).unwrap();
        assert_eq!(fresh.flag, ShowFlag::Synced);
    }

    #[test]
    fn a_change_found_done_by_a_check_shows_the_proving_read_at_once() {
        let unclear = mark_unclear(&sending(), 0..1, 100).unwrap();
        let done = apply_field_check(&unclear, 0, &FieldCheck::Done, 170).unwrap();
        // An older read (before the proving one) that is saved later: still new.
        let older = shown_status(&done, "1", SITE, ACCOUNT, Some(165)).unwrap();
        assert_eq!((older.shown.as_str(), older.flag), ("2", ShowFlag::Pending));
        // The proving read itself shows at once.
        let proving = shown_status(&done, "2", SITE, ACCOUNT, Some(170)).unwrap();
        assert_eq!(proving.flag, ShowFlag::Synced);
        assert_eq!(proving.shown, "2");
    }

    #[test]
    fn a_later_saved_older_read_cannot_replace_a_newer_one() {
        assert!(read_replaces(None, 5));
        assert!(read_replaces(Some(170), 170));
        assert!(read_replaces(Some(170), 171));
        assert!(!read_replaces(Some(170), 169));
    }

    #[test]
    fn another_site_or_account_is_never_shown() {
        let change = status("l", "10001", "1", "2");
        assert!(shown_status(&change, "1", OTHER_SITE, ACCOUNT, None).is_none());
        assert!(shown_status(&change, "1", SITE, "account-9", None).is_none());
        assert!(shown_assignee(&change, None, SITE, ACCOUNT, None).is_none());
        assert!(shown_move_place(&change, "10001", "backlog", SITE, ACCOUNT, None).is_none());
    }

    #[test]
    fn assignee_overlay_handles_none() {
        let change = assignee("l", "10001", Some(ACCOUNT), None);
        let shown = shown_assignee(&change, Some(ACCOUNT), SITE, ACCOUNT, None).unwrap();
        assert_eq!(shown.shown, None);
        assert_eq!(shown.synced, Some(ACCOUNT.to_owned()));
        assert_eq!(shown.flag, ShowFlag::Pending);
    }

    #[test]
    fn move_overlay_follows_each_issue() {
        let change = moved("m", &["10001", "10002", "10003"], "sprint-1");
        let change = mark_sending(&change, 0..3).unwrap();
        let results = [
            IssueResult::Done,
            IssueResult::Rejected,
            IssueResult::Unclear,
        ];
        let change = settle_group(&change, 0..3, &results, 50).unwrap();
        let place = |issue: &str, read: Option<i64>| {
            shown_move_place(&change, issue, "backlog", SITE, ACCOUNT, read).unwrap()
        };
        // The done issue keeps the new place although the others failed.
        assert_eq!(place("10001", Some(40)).shown, "sprint-1");
        assert_eq!(place("10001", Some(51)).shown, "backlog");
        assert_eq!(place("10002", None).shown, "backlog");
        assert_eq!(place("10003", None).flag, ShowFlag::Unclear);
        assert!(shown_move_place(&change, "10009", "backlog", SITE, ACCOUNT, None).is_none());
    }

    #[test]
    fn comment_never_changes_the_synced_value() {
        let change = comment("l", "10001", "d", "hello");
        assert_eq!(shown_comment_flag(&change), Some(ShowFlag::Synced));
        assert_eq!(shown_comment_flag(&status("s", "10001", "1", "2")), None);
    }
}
