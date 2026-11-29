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
//! **The margin.** Jira counts a relative time from the moment of EACH request, so while pages are
//! read the window slides forward. The minutes therefore include a margin of 60: an issue that
//! was inside the 90 days when the sync started is still inside while one project is read, as
//! long as that read takes less than the margin. The read of each project is timed with a clock
//! that cannot go backwards (`Mono`), and if it takes longer than the margin the sync fails and
//! saves nothing (`SyncError::TooSlow`). The window can hold issues up to the margin older than
//! 90 days: that is more than needed, never less.
//!
//! **The cutoff.** It is one instant for the whole sync: the start time minus 90 days. It is sent
//! as a relative time in minutes (`"-129660m"` at the start: 90 days, ceiling, plus the margin): a relative time has no time zone, and an
//! absolute `yyyy/MM/dd HH:mm` time would be read in the time zone of the account's profile, which
//! proji does not know. Jira counts a relative time from the moment of the request, so each
//! project's query re-computes the minutes from the same fixed cutoff. The text is the same for
//! every page of one project, so the paging token stays valid. The cutoff can still move by the
//! time one project's paging takes (a few minutes at most).

use std::time::{Duration, SystemTime};

use crate::search::quote;

/// The margin in minutes. It is also the longest time that reading one project may take.
pub const MARGIN_MINUTES: u64 = 60;

/// The days a closed issue stays in scope.
pub const WINDOW_DAYS: u64 = 90;

/// The cutoff: the start time minus the window.
pub fn cutoff(started: SystemTime) -> SystemTime {
    started - Duration::from_secs(WINDOW_DAYS * 24 * 3600)
}

/// The minutes from `cutoff` to `now`, rounded up, plus [`MARGIN_MINUTES`].
pub fn window_minutes(cutoff: SystemTime, now: SystemTime) -> u64 {
    let seconds = now.duration_since(cutoff).map_or(0, |d| d.as_secs());
    seconds.div_ceil(60).max(1) + MARGIN_MINUTES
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
            full("APP", 129_660),
            "project = \"APP\" AND (statusCategory != Done OR statusCategoryChangedDate >= \
             \"-129660m\") ORDER BY created ASC, key ASC"
        );
    }

    #[test]
    fn the_window_is_ninety_days_of_minutes_plus_the_margin_at_the_start() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        assert_eq!(window_minutes(cutoff(start), start), 90 * 24 * 60 + 60);
    }

    #[test]
    fn a_later_request_keeps_the_same_cutoff() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let later = start + Duration::from_secs(10 * 60 + 1);
        // 10 minutes and 1 second later: 11 minutes more, rounded up.
        assert_eq!(window_minutes(cutoff(start), later), 90 * 24 * 60 + 11 + 60);
    }

    #[test]
    fn a_clock_before_the_cutoff_still_gives_one_minute_and_the_margin() {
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
