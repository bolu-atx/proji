//! The JQL of a full sync.
//!
//! `project = "KEY" AND (statusCategory != Done OR statusCategoryChangedDate >= "-Nm")
//! ORDER BY created ASC, key ASC`
//!
//! **The 90-day rule.** An issue is open if its status category is not Done. A closed issue is
//! kept if it became Done in the last 90 days. The field is `statusCategoryChangedDate`: Atlassian
//! documents it as the time the status category changed, and a closed issue changes category
//! when it is closed or reopened. `resolutiondate` is not used (a workflow may close an issue
//! without a resolution), and `updated` is not used (any edit, comment or link moves it, so an old
//! closed issue would stay in scope forever). Limits: the field moves only when the *category*
//! changes (a move between two Done statuses keeps the old date, which is right), and its date
//! for issues closed before Jira added the field depends on Jira.
//!
//! **The cutoff.** It is one instant for the whole sync: the start time minus 90 days. It is sent
//! as a relative time in minutes (`"-129600m"`, ceiling): a relative time has no time zone, and an
//! absolute `yyyy/MM/dd HH:mm` time would be read in the time zone of the account's profile, which
//! proji does not know. Jira counts a relative time from the moment of the request, so each
//! project's query re-computes the minutes from the same fixed cutoff. The text is the same for
//! every page of one project, so the paging token stays valid. The cutoff can still move by the
//! time one project's paging takes (a few minutes at most).

use std::time::{Duration, SystemTime};

use crate::search::quote;

/// The days a closed issue stays in scope.
pub const WINDOW_DAYS: u64 = 90;

/// The cutoff: the start time minus the window.
pub fn cutoff(started: SystemTime) -> SystemTime {
    started - Duration::from_secs(WINDOW_DAYS * 24 * 3600)
}

/// The minutes from `cutoff` to `now`, rounded up, so the cutoff is inside the window by up to a
/// minute rather than outside. At least 1.
pub fn window_minutes(cutoff: SystemTime, now: SystemTime) -> u64 {
    let seconds = now.duration_since(cutoff).map_or(0, |d| d.as_secs());
    seconds.div_ceil(60).max(1)
}

/// The JQL of one project.
pub fn full(project: &str, minutes: u64) -> String {
    format!(
        "project = {} AND (statusCategory != Done OR statusCategoryChangedDate >= {}) \
         ORDER BY created ASC, key ASC",
        quote(project),
        quote(&format!("-{minutes}m"))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_jql_has_the_filter_and_the_order() {
        assert_eq!(
            full("APP", 129_600),
            "project = \"APP\" AND (statusCategory != Done OR statusCategoryChangedDate >= \
             \"-129600m\") ORDER BY created ASC, key ASC"
        );
    }

    #[test]
    fn the_window_is_ninety_days_of_minutes_at_the_start() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        assert_eq!(window_minutes(cutoff(start), start), 90 * 24 * 60);
    }

    #[test]
    fn a_later_request_keeps_the_same_cutoff() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let later = start + Duration::from_secs(10 * 60 + 1);
        // 10 minutes and 1 second later: 11 minutes more, rounded up.
        assert_eq!(window_minutes(cutoff(start), later), 90 * 24 * 60 + 11);
    }

    #[test]
    fn a_clock_before_the_cutoff_still_gives_one_minute() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        assert_eq!(
            window_minutes(cutoff(start), start - Duration::from_secs(10_000_000)),
            1
        );
    }

    #[test]
    fn a_project_key_is_quoted() {
        assert!(full("A\"B", 1).starts_with("project = \"A\\\"B\" AND"));
    }
}
