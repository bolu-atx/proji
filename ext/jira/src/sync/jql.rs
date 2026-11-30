//! The JQL of a full sync.
//!
//! `project = "KEY" AND (statusCategory != Done OR statusCategoryChangedDate >= "-Nm")
//! ORDER BY created ASC, key ASC`
//!
//! **The closed-issue rule.** An issue is open if its status category is not Done. A closed issue is
//! kept if it became Done in the last N days (`closed_issue_days`, 90 by default; every "90" below
//! is that default). The field is `statusCategoryChangedDate`: Atlassian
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
//! **A delta** (story 3.1) adds `AND updated >= "-Nm"` to the same scope. `N` is the time since the
//! last successful sync STARTED, rounded up, plus [`DELTA_OVERLAP_MINUTES`] (3) and
//! [`DELTA_MARGIN_MINUTES`] (5). The overlap covers a search that lags and a small difference between
//! the clocks. The margin is for the sliding: Jira counts `-Nm` from each request, so while the pages
//! of one project are read, the start of the window moves forward by the time spent. A project read
//! is timed with the monotonic clock, and a read that takes longer than the margin fails with
//! `TooSlow`. So every request starts at most 5 minutes after the minutes were worked out, and the
//! window still reaches back to `since - 3 minutes`: nothing that changed at or after `since - 3
//! minutes` is missed (extra minutes are fine, missed ones are not). The margin of the 90-day rule
//! (60 minutes) is not used for `updated`: a 60-minute margin would make every 30-second delta read
//! more than an hour of changes. A change that Jira's search shows only after the overlap is missed
//! by the delta, and the next full sync corrects it.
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

/// The cutoff: the start time minus the days that a closed issue stays in scope (the setting
/// `closed_issue_days`, 90 by default).
pub fn cutoff(started: SystemTime, days: u32) -> SystemTime {
    started - Duration::from_secs(u64::from(days) * 24 * 3600)
}

/// The minutes from `cutoff` to `now`, rounded up, plus [`MARGIN_MINUTES`].
pub fn window_minutes(cutoff: SystemTime, now: SystemTime) -> u64 {
    let seconds = now.duration_since(cutoff).map_or(0, |d| d.as_secs());
    seconds.div_ceil(60).max(1) + MARGIN_MINUTES
}

/// The overlap of a delta, in minutes.
pub const DELTA_OVERLAP_MINUTES: u64 = 3;

/// The margin of a delta, in minutes. It is also the longest time that reading one project may take.
pub const DELTA_MARGIN_MINUTES: u64 = 5;

/// The minutes of a delta's `updated` filter: from `since` to `now`, rounded up (at least one), plus
/// the overlap and the margin.
pub fn delta_window_minutes(since: SystemTime, now: SystemTime) -> u64 {
    let seconds = now.duration_since(since).map_or(0, |d| d.as_secs());
    seconds.div_ceil(60).max(1) + DELTA_OVERLAP_MINUTES + DELTA_MARGIN_MINUTES
}

/// The JQL of one project in a delta. `scope_minutes` are those of [`window_minutes`], and
/// `delta_minutes` those of [`delta_window_minutes`].
pub fn delta(project: &str, scope_minutes: u64, delta_minutes: u64) -> String {
    format!(
        "project = {} AND (statusCategory != Done OR statusCategoryChangedDate >= {}) \
         AND updated >= {} ORDER BY created ASC, key ASC",
        quote(project),
        quote(&format!("-{scope_minutes}m")),
        quote(&format!("-{delta_minutes}m"))
    )
}

/// How old a closed issue's last category change must be before a full sync may remove it: the
/// widest window that any search uses, the `days` and the margin, plus the minute that the
/// rounding up can add. An issue that is older than this was never inside any search of this sync,
/// so it cannot come back.
pub fn removal_age(days: u32) -> Duration {
    Duration::from_secs(u64::from(days) * 24 * 3600 + (MARGIN_MINUTES + 1) * 60)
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
        assert_eq!(window_minutes(cutoff(start, 90), start), 90 * 24 * 60 + 60);
    }

    #[test]
    fn the_window_follows_the_days_of_the_setting() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        assert_eq!(window_minutes(cutoff(start, 7), start), 7 * 24 * 60 + 60);
        assert_eq!(
            window_minutes(cutoff(start, 365), start),
            365 * 24 * 60 + 60
        );
    }

    #[test]
    fn a_later_request_keeps_the_same_cutoff() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let later = start + Duration::from_secs(10 * 60 + 1);
        // 10 minutes and 1 second later: 11 minutes more, rounded up.
        assert_eq!(
            window_minutes(cutoff(start, 90), later),
            90 * 24 * 60 + 11 + 60
        );
    }

    #[test]
    fn a_clock_before_the_cutoff_still_gives_one_minute_and_the_margin() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        assert_eq!(
            window_minutes(cutoff(start, 90), start - Duration::from_secs(10_000_000)),
            1 + MARGIN_MINUTES
        );
    }

    #[test]
    fn the_delta_jql_has_the_scope_the_updated_filter_and_the_order() {
        assert_eq!(
            delta("APP", 129_660, 9),
            "project = \"APP\" AND (statusCategory != Done OR statusCategoryChangedDate >= \
             \"-129660m\") AND updated >= \"-9m\" ORDER BY created ASC, key ASC"
        );
    }

    #[test]
    fn the_delta_window_covers_the_time_since_the_last_start_plus_overlap_and_margin() {
        let since = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        // Right away: one minute (at least), the 3-minute overlap, the 5-minute margin.
        assert_eq!(delta_window_minutes(since, since), 1 + 3 + 5);
        // 30 seconds later still rounds up to one minute.
        assert_eq!(
            delta_window_minutes(since, since + Duration::from_secs(30)),
            1 + 3 + 5
        );
        // 61 seconds is two minutes.
        assert_eq!(
            delta_window_minutes(since, since + Duration::from_secs(61)),
            2 + 3 + 5
        );
        // A clock before `since` (the sync would be a full one) still gives a safe, small window.
        assert_eq!(
            delta_window_minutes(since, since - Duration::from_secs(500)),
            1 + 3 + 5
        );
    }

    #[test]
    fn a_removal_waits_for_the_widest_window_plus_the_rounding_minute() {
        assert_eq!(
            removal_age(90),
            Duration::from_secs((90 * 24 * 60 + 61) * 60)
        );
        assert_eq!(
            removal_age(30),
            Duration::from_secs((30 * 24 * 60 + 61) * 60)
        );
        // The widest window of a search starts at the cutoff minus the margin and the rounding.
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        for days in [7, 30, 90, 365] {
            let widest = Duration::from_secs(window_minutes(cutoff(start, days), start) * 60);
            assert!(removal_age(days) >= widest);
        }
    }

    #[test]
    fn a_project_key_is_quoted() {
        assert!(full("A\"B", 1).starts_with("project = \"A\\\"B\" AND"));
    }
}
