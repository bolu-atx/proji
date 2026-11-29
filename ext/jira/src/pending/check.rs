//! Settling an unclear status, assignee or move from a later read.
//!
//! The read is by issue ID and carries two times (seconds): when the read
//! started and when the request ended. A read proves something only if it
//! STARTED AFTER the request ended, also when it shows the new value: an
//! earlier read may show a value from before. A read that started less than
//! 60 seconds after the end settles nothing unless it shows the new value,
//! because Jira may still be working. Missing, unreadable or failed reads are
//! passed as `None` and also settle nothing. A change with no known end time
//! is always `StillUnclear`.
//!
//! A move counts its order only when a COMPLETE list shows the issues in the
//! right order next to the anchor. The caller says that with [`Order`].

/// How long after the request ends a read still cannot say "not made" or
/// "changed elsewhere". Seconds.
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

/// What is known about the order of a move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// The change asked for a place only, so there is no order to prove.
    NotAsked,
    /// A complete list shows the issues in the right order next to the anchor.
    Proved,
    /// Asked for, but no complete list proves it.
    NotProved,
}

/// The end time, if a read that started at `read_started` is after it.
fn end_before(read_started: i64, request_ended: Option<i64>) -> Option<i64> {
    request_ended.filter(|ended| read_started > *ended)
}

/// Checks an unclear status or assignee value from a later read. `old` is
/// the synced value before the change, `new` the value the change asked for,
/// and `read` what the read found (`None` when missing, unreadable or
/// failed). Equal `old` and `new` can never be proved: `StillUnclear`.
pub fn check_field(
    old: &str,
    new: &str,
    read: Option<&str>,
    read_started: i64,
    request_ended: Option<i64>,
) -> FieldCheck {
    if old == new {
        return FieldCheck::StillUnclear;
    }
    decide(old, new, read, read_started, request_ended)
}

/// The normal rules, for values that may be equal only for a rank.
fn decide(
    old: &str,
    new: &str,
    read: Option<&str>,
    read_started: i64,
    request_ended: Option<i64>,
) -> FieldCheck {
    let (Some(read), Some(ended)) = (read, end_before(read_started, request_ended)) else {
        return FieldCheck::StillUnclear;
    };
    if read == new {
        return FieldCheck::Done;
    }
    if read_started < ended.saturating_add(UNCLEAR_GRACE_SECONDS) {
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
/// place the read found (`None` when missing, unreadable or failed).
///
/// - A matching place is `Done` only when the order is proved or was not
///   asked for. With the order not proved it stays unclear.
/// - A different place follows the normal rules of [`check_field`], and the
///   order does not matter.
/// - When the old and new place are the same (a rank only), only a proved
///   order means `Done`. The place alone proves nothing, so it never gives
///   `NotMade` for a read that shows that same place.
pub fn check_move_issue(
    old_place: &str,
    new_place: &str,
    observed: Option<&str>,
    order: Order,
    read_started: i64,
    request_ended: Option<i64>,
) -> FieldCheck {
    let (Some(place), Some(_)) = (observed, end_before(read_started, request_ended)) else {
        return FieldCheck::StillUnclear;
    };
    if old_place == new_place && place == new_place {
        return match order {
            Order::Proved => FieldCheck::Done,
            Order::NotAsked | Order::NotProved => FieldCheck::StillUnclear,
        };
    }
    if place == new_place {
        return match order {
            Order::Proved | Order::NotAsked => FieldCheck::Done,
            Order::NotProved => FieldCheck::StillUnclear,
        };
    }
    // A different place: the normal rules.
    decide(old_place, new_place, observed, read_started, request_ended)
}

#[cfg(test)]
mod tests {
    use super::*;

    const END: Option<i64> = Some(900);

    fn changed(value: &str) -> FieldCheck {
        FieldCheck::ChangedElsewhere {
            jira_value: value.to_owned(),
        }
    }

    #[test]
    fn new_value_is_done_only_after_the_request_ended() {
        assert_eq!(
            check_field("1", "2", Some("2"), 1000, END),
            FieldCheck::Done
        );
        assert_eq!(check_field("1", "2", Some("2"), 901, END), FieldCheck::Done);
        // Started before or at the end: it may show a value from before.
        assert_eq!(
            check_field("1", "2", Some("2"), 900, END),
            FieldCheck::StillUnclear
        );
        assert_eq!(
            check_field("1", "2", Some("2"), 800, END),
            FieldCheck::StillUnclear
        );
    }

    #[test]
    fn no_end_time_is_always_still_unclear() {
        assert_eq!(
            check_field("1", "2", Some("2"), 99_999, None),
            FieldCheck::StillUnclear
        );
        assert_eq!(
            check_move_issue("a", "b", Some("b"), Order::NotAsked, 99_999, None),
            FieldCheck::StillUnclear
        );
    }

    #[test]
    fn missing_unreadable_or_failed_reads_stay_unclear() {
        assert_eq!(
            check_field("1", "2", None, 10_000, END),
            FieldCheck::StillUnclear
        );
    }

    #[test]
    fn fifty_nine_seconds_is_still_unclear_and_sixty_decides() {
        assert_eq!(
            check_field("1", "2", Some("1"), 959, END),
            FieldCheck::StillUnclear
        );
        assert_eq!(
            check_field("1", "2", Some("3"), 959, END),
            FieldCheck::StillUnclear
        );
        assert_eq!(
            check_field("1", "2", Some("1"), 960, END),
            FieldCheck::NotMade
        );
        assert_eq!(check_field("1", "2", Some("3"), 960, END), changed("3"));
    }

    #[test]
    fn same_old_and_new_value_proves_nothing() {
        assert_eq!(
            check_field("2", "2", Some("2"), 10_000, END),
            FieldCheck::StillUnclear
        );
    }

    #[test]
    fn a_move_place_can_say_not_made_without_any_order() {
        // Before the fix, a move needed a proved order even to say "not made".
        for order in [Order::NotAsked, Order::NotProved, Order::Proved] {
            assert_eq!(
                check_move_issue("backlog", "sprint-1", Some("backlog"), order, 960, END),
                FieldCheck::NotMade
            );
            assert_eq!(
                check_move_issue("backlog", "sprint-1", Some("backlog"), order, 959, END),
                FieldCheck::StillUnclear
            );
            assert_eq!(
                check_move_issue("backlog", "sprint-1", Some("sprint-9"), order, 960, END),
                changed("sprint-9")
            );
        }
    }

    #[test]
    fn a_matching_place_needs_the_order_proved_or_not_asked() {
        let check =
            |order| check_move_issue("backlog", "sprint-1", Some("sprint-1"), order, 1000, END);
        assert_eq!(check(Order::Proved), FieldCheck::Done);
        assert_eq!(check(Order::NotAsked), FieldCheck::Done);
        assert_eq!(check(Order::NotProved), FieldCheck::StillUnclear);
    }

    #[test]
    fn a_rank_inside_one_place_needs_a_proved_order() {
        let check = |order, started| {
            check_move_issue(
                "sprint-1",
                "sprint-1",
                Some("sprint-1"),
                order,
                started,
                END,
            )
        };
        assert_eq!(check(Order::Proved, 1000), FieldCheck::Done);
        for order in [Order::NotAsked, Order::NotProved] {
            // The place alone never proves done, and never proves not made.
            assert_eq!(check(order, 1000), FieldCheck::StillUnclear);
            assert_eq!(check(order, 100_000), FieldCheck::StillUnclear);
        }
        assert_eq!(
            check_move_issue(
                "sprint-1",
                "sprint-1",
                Some("backlog"),
                Order::NotProved,
                960,
                END
            ),
            changed("backlog")
        );
    }

    #[test]
    fn a_move_read_before_the_end_proves_nothing_even_with_a_proved_order() {
        assert_eq!(
            check_move_issue("a", "b", Some("b"), Order::Proved, 900, END),
            FieldCheck::StillUnclear
        );
    }
}
