//! Settling an unclear status, assignee or move from a later read.
//!
//! The read is by issue ID and carries two times (seconds): when the read
//! started and when the request ended. A read that started less than 60
//! seconds after the request ended settles nothing, because Jira may still
//! be working. Missing, unreadable or failed reads are passed as `None` and
//! also settle nothing: the change stays unclear.
//!
//! A move counts its order only when a COMPLETE list shows the issues in the
//! right order next to the anchor (`ordering_ok`). A partial list proves
//! nothing, so without it the issue stays unclear even when its place
//! matches.

/// How long after the request ends a read still settles nothing. Seconds.
pub const UNCLEAR_GRACE_SECONDS: i64 = 60;

/// What a later read says about an unclear change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldCheck {
    /// The read shows the new value: the change was made.
    Done,
    /// Still not known: read too early, or missing, unreadable or failed.
    StillUnclear,
    /// A late read shows the old value: the change was not made.
    NotMade,
    /// A late read shows another value: the issue changed somewhere else.
    /// Show Jira's value, and say it is not known whether our change was made.
    ChangedElsewhere {
        /// The value Jira shows now. For the screen, not for words.
        jira_value: String,
    },
}

/// Checks an unclear status or assignee value from a later read. `old` is
/// the synced value before the change, `new` the value the change asked for,
/// and `read` what the read found (`None` when missing, unreadable or
/// failed).
pub fn check_field(
    old: &str,
    new: &str,
    read: Option<&str>,
    read_started: i64,
    request_ended: i64,
) -> FieldCheck {
    let Some(read) = read else {
        return FieldCheck::StillUnclear;
    };
    if read == new {
        return FieldCheck::Done;
    }
    if read_started < request_ended.saturating_add(UNCLEAR_GRACE_SECONDS) {
        return FieldCheck::StillUnclear;
    }
    if read == old {
        FieldCheck::NotMade
    } else {
        FieldCheck::ChangedElsewhere {
            jira_value: read.to_owned(),
        }
    }
}

/// Checks one issue of an unclear move from a later read. `old_place` and
/// `new_place` are the sprint or backlog before and after, `observed` is the
/// place the read found (`None` when missing, unreadable or failed), and
/// `ordering_ok` is true only when a complete list shows the issues in the
/// right order next to the anchor. Without that list the issue stays
/// unclear: a partial list proves nothing.
pub fn check_move_issue(
    old_place: &str,
    new_place: &str,
    observed: Option<&str>,
    ordering_ok: bool,
    read_started: i64,
    request_ended: i64,
) -> FieldCheck {
    if !ordering_ok {
        return FieldCheck::StillUnclear;
    }
    check_field(old_place, new_place, observed, read_started, request_ended)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_value_is_done() {
        assert_eq!(
            check_field("1", "2", Some("2"), 1000, 900),
            FieldCheck::Done
        );
    }

    #[test]
    fn missing_unreadable_or_failed_reads_stay_unclear() {
        assert_eq!(
            check_field("1", "2", None, 10_000, 900),
            FieldCheck::StillUnclear
        );
    }

    #[test]
    fn fifty_nine_seconds_is_still_unclear() {
        assert_eq!(
            check_field("1", "2", Some("1"), 900 + 59, 900),
            FieldCheck::StillUnclear
        );
        assert_eq!(
            check_field("1", "2", Some("3"), 900 + 59, 900),
            FieldCheck::StillUnclear
        );
    }

    #[test]
    fn sixty_seconds_decides() {
        assert_eq!(
            check_field("1", "2", Some("1"), 900 + 60, 900),
            FieldCheck::NotMade
        );
        assert_eq!(
            check_field("1", "2", Some("3"), 900 + 60, 900),
            FieldCheck::ChangedElsewhere {
                jira_value: "3".to_owned()
            }
        );
    }

    #[test]
    fn another_value_after_the_wait_changed_somewhere_else() {
        let checked = check_field("1", "2", Some("9"), 10_000, 900);
        assert_eq!(
            checked,
            FieldCheck::ChangedElsewhere {
                jira_value: "9".to_owned()
            }
        );
    }

    #[test]
    fn new_value_wins_even_after_the_wait() {
        assert_eq!(
            check_field("1", "2", Some("2"), 10_000, 900),
            FieldCheck::Done
        );
    }

    #[test]
    fn move_without_a_complete_ordered_list_proves_nothing() {
        assert_eq!(
            check_move_issue("backlog", "sprint-1", Some("sprint-1"), false, 10_000, 900),
            FieldCheck::StillUnclear
        );
        assert_eq!(
            check_move_issue("backlog", "sprint-1", Some("backlog"), false, 10_000, 900),
            FieldCheck::StillUnclear
        );
    }

    #[test]
    fn move_with_a_complete_list_follows_the_same_rule() {
        assert_eq!(
            check_move_issue("backlog", "sprint-1", Some("sprint-1"), true, 10_000, 900),
            FieldCheck::Done
        );
        assert_eq!(
            check_move_issue("backlog", "sprint-1", Some("backlog"), true, 900 + 59, 900),
            FieldCheck::StillUnclear
        );
        assert_eq!(
            check_move_issue("backlog", "sprint-1", Some("backlog"), true, 900 + 60, 900),
            FieldCheck::NotMade
        );
        assert_eq!(
            check_move_issue("backlog", "sprint-1", Some("sprint-9"), true, 900 + 60, 900),
            FieldCheck::ChangedElsewhere {
                jira_value: "sprint-9".to_owned()
            }
        );
    }
}
