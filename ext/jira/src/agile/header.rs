//! The Sprint header (story 7.3, `docs/views.md`: "The header shows dates, days
//! left, done and total points, and the number of blocked issues. For a closed
//! sprint, warn that the totals may not match Jira's report").
//!
//! Days left counts whole calendar days in the given zone, with today not
//! counted: the end day is zero ("Last day") and a later day says how long ago
//! the sprint ended. A future or closed sprint has no days left, and a sprint
//! with no end day has none either: it says "No dates" only when both dates are
//! missing.
//!
//! Done points are the points of the issues that are done by Jira's status category. The
//! note about missing estimates describes the whole sprint, so the header never
//! hides an issue that has no estimate or one that is not known.

use crate::agile::days::{Dates, days_left};
use crate::agile::points::{PointsTotal, PointsUnit};
use crate::boards::issues::Estimate;
use crate::boards::{Sprint, SprintState};
use crate::day::Day;
use crate::views::text::issues;

/// What one sprint's header shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    /// The dates in the given zone, or `No dates`.
    pub dates_text: String,
    /// `4 days left`, `Last day` or `Ended 2 days ago`. Empty when the sprint is
    /// not active or has no end day.
    pub days_left_text: String,
    /// The done and total points, with what they leave out.
    pub points: PointsTotal,
    /// The points line: `3 of 14 Story Points done`.
    pub points_text: String,
    /// The blocked issues, and separately the ones whose blocked state is not
    /// known.
    pub blocked_text: String,
    /// The warning for a closed sprint.
    pub closed_warning: Option<String>,
    /// The issues on the sprint that are not saved, if any.
    pub not_available_text: Option<String>,
    /// The name a screen reader says.
    pub name: String,
}

/// What the header is built from: the sprint, its points, its blocked issues and
/// the moments that the dates need.
pub(crate) struct Facts<'a> {
    /// The sprint that the board shows.
    pub sprint: &'a Sprint,
    /// Its dates in the given zone.
    pub dates: Dates,
    /// The estimates of the issues that are done by Jira's status category.
    pub done: Vec<Estimate>,
    /// The estimates of every saved issue on the sprint.
    pub all: Vec<Estimate>,
    /// The saved issues whose status category is not known. They are not in `done`.
    pub status_unknown: usize,
    /// The issues that are blocked.
    pub blocked: usize,
    /// The issues whose blocked state is not known.
    pub blocked_unknown: usize,
    /// The issues on the sprint that are not saved.
    pub unavailable: usize,
    /// The board's points unit.
    pub unit: PointsUnit,
    /// Today in the given zone.
    pub today: Day,
}

/// Builds the header.
pub(crate) fn build(facts: Facts<'_>) -> Header {
    let days_left_text = if matches!(facts.sprint.state, SprintState::Active) {
        days_left(facts.dates.end, facts.today).map_or_else(String::new, |left| left.text)
    } else {
        String::new()
    };
    let points = facts.unit.part(&facts.done, &facts.all);
    let points_text = if points.supported {
        let mut text = format!("{} {} done", points.value_text, points.unit_text);
        if !points.note_text.is_empty() {
            text.push_str(", ");
            text.push_str(&points.note_text);
        }
        match facts.status_unknown {
            0 => {}
            1 => text.push_str(", 1 status not known"),
            more => text.push_str(&format!(", {more} statuses not known")),
        }
        text
    } else {
        points.text.clone()
    };
    let blocked_text = blocked_text(facts.blocked, facts.blocked_unknown);
    let closed_warning = matches!(facts.sprint.state, SprintState::Closed).then(|| {
        "This sprint is closed: the points and the counts may not match Jira's report".to_owned()
    });
    let not_available_text = not_available_text(facts.unavailable);
    let mut name = format!("{}.", facts.sprint.name);
    for part in [
        &facts.dates.text,
        &days_left_text,
        &points_text,
        &blocked_text,
    ] {
        if !part.is_empty() {
            name.push_str(&format!(" {part}."));
        }
    }
    for part in [&closed_warning, &not_available_text].into_iter().flatten() {
        name.push_str(&format!(" {part}."));
    }
    Header {
        dates_text: facts.dates.text,
        days_left_text,
        points,
        points_text,
        blocked_text,
        closed_warning,
        not_available_text,
        name,
    }
}

/// The blocked issues, with the unknown ones named separately.
fn blocked_text(blocked: usize, unknown: usize) -> String {
    let mut text = if blocked == 0 {
        "No issue is blocked".to_owned()
    } else {
        format!("{} blocked", issues(blocked))
    };
    if unknown > 0 {
        if blocked == 0 {
            text = "No issue is known to be blocked".to_owned();
        }
        text.push_str(&format!("; {}", unknown_text(unknown)));
    }
    text
}

/// `1 issue's blocked state is not known`, `2 issues' blocked state is not
/// known`.
fn unknown_text(unknown: usize) -> String {
    if unknown == 1 {
        "1 issue's blocked state is not known".to_owned()
    } else {
        format!("{unknown} issues' blocked state is not known")
    }
}

/// The issues of the sprint that are not saved.
fn not_available_text(unavailable: usize) -> Option<String> {
    match unavailable {
        0 => None,
        1 => Some("1 issue on this sprint is not available".to_owned()),
        count => Some(format!("{count} issues on this sprint are not available")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::Arc;
    use std::time::Duration;

    use crate::agile::days::Times;
    use crate::agile::test_data::{sprint, times};

    fn unit() -> PointsUnit {
        PointsUnit::Field("Story Points".to_owned())
    }

    fn facts<'a>(sprint: &'a Sprint, done: Vec<Estimate>, all: Vec<Estimate>) -> Facts<'a> {
        let times = times();
        Facts {
            sprint,
            today: times.today(),
            dates: times.dates(sprint.start.as_deref(), sprint.end.as_deref()),
            done,
            all,
            status_unknown: 0,
            blocked: 0,
            blocked_unknown: 0,
            unavailable: 0,
            unit: unit(),
        }
    }

    fn value(value: f64) -> Estimate {
        Estimate::Value(value)
    }

    #[test]
    fn an_active_sprint_shows_its_dates_days_left_points_and_blocked_issues() {
        let sprint = sprint(
            14,
            "Sprint 14",
            SprintState::Active,
            Some("2026-11-19T09:00:00Z"),
            Some("2026-12-02T17:00:00Z"),
        );
        let mut facts = facts(
            &sprint,
            vec![value(3.0)],
            vec![value(3.0), value(5.0), Estimate::Null],
        );
        facts.blocked = 1;
        let header = build(facts);
        assert_eq!(header.dates_text, "Nov 19 – Dec 2");
        assert_eq!(header.days_left_text, "3 days left");
        assert_eq!(
            header.points_text,
            "3 of 8 Story Points done, 1 issue has no estimate"
        );
        assert_eq!(header.points.no_estimate, 1);
        assert_eq!(header.blocked_text, "1 issue blocked");
        assert_eq!(header.closed_warning, None);
        assert_eq!(header.not_available_text, None);
        assert_eq!(
            header.name,
            "Sprint 14. Nov 19 – Dec 2. 3 days left. 3 of 8 Story Points done, 1 issue has no estimate. 1 issue blocked."
        );
    }

    #[test]
    fn a_future_or_closed_sprint_has_no_days_left() {
        let future = sprint(
            15,
            "Sprint 15",
            SprintState::Future,
            Some("2026-12-03T09:00:00Z"),
            Some("2026-12-16T17:00:00Z"),
        );
        assert_eq!(
            build(facts(&future, Vec::new(), Vec::new())).days_left_text,
            ""
        );
        let closed = sprint(
            13,
            "Sprint 13",
            SprintState::Closed,
            Some("2026-11-05T09:00:00Z"),
            Some("2026-11-18T17:00:00Z"),
        );
        let header = build(facts(&closed, Vec::new(), Vec::new()));
        assert_eq!(header.days_left_text, "");
        assert_eq!(
            header.closed_warning.as_deref(),
            Some("This sprint is closed: the points and the counts may not match Jira's report")
        );
        assert!(header.name.contains("may not match Jira's report"));
    }

    #[test]
    fn no_end_day_means_no_days_left_and_no_dates_says_so() {
        let start_only = sprint(
            14,
            "Sprint 14",
            SprintState::Active,
            Some("2026-11-19T09:00:00Z"),
            None,
        );
        let header = build(facts(&start_only, Vec::new(), Vec::new()));
        assert_eq!(header.dates_text, "Starts Nov 19");
        assert_eq!(header.days_left_text, "");
        let undated = sprint(14, "Sprint 14", SprintState::Active, None, None);
        let header = build(facts(&undated, Vec::new(), Vec::new()));
        assert_eq!(header.dates_text, "No dates");
        assert_eq!(header.days_left_text, "");
    }

    #[test]
    fn the_end_day_is_the_last_day_and_a_later_day_says_how_long_ago() {
        let last = sprint(
            14,
            "Sprint 14",
            SprintState::Active,
            None,
            Some("2026-11-29T17:00:00Z"),
        );
        assert_eq!(
            build(facts(&last, Vec::new(), Vec::new())).days_left_text,
            "Last day"
        );
        let past = sprint(
            14,
            "Sprint 14",
            SprintState::Active,
            None,
            Some("2026-11-27T17:00:00Z"),
        );
        assert_eq!(
            build(facts(&past, Vec::new(), Vec::new())).days_left_text,
            "Ended 2 days ago"
        );
    }

    #[test]
    fn a_zone_moves_the_end_day_and_therefore_the_days_left() {
        let zone_times = Times {
            now: std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_795_953_600),
            zone: Arc::new(|_| -5 * 3600),
        };
        let sprint = sprint(
            14,
            "Sprint 14",
            SprintState::Active,
            None,
            Some("2026-12-02T02:00:00Z"),
        );
        let dates = zone_times.dates(sprint.start.as_deref(), sprint.end.as_deref());
        assert_eq!(dates.text, "Ends Dec 1");
        let header = build(Facts {
            sprint: &sprint,
            dates,
            done: Vec::new(),
            all: Vec::new(),
            status_unknown: 0,
            blocked: 0,
            blocked_unknown: 0,
            unavailable: 0,
            unit: unit(),
            today: zone_times.today(),
        });
        assert_eq!(header.days_left_text, "2 days left");
    }

    #[test]
    fn blocked_and_unknown_blocked_issues_are_named_separately() {
        assert_eq!(blocked_text(0, 0), "No issue is blocked");
        assert_eq!(blocked_text(1, 0), "1 issue blocked");
        assert_eq!(blocked_text(3, 0), "3 issues blocked");
        assert_eq!(
            blocked_text(0, 1),
            "No issue is known to be blocked; 1 issue's blocked state is not known"
        );
        assert_eq!(
            blocked_text(2, 2),
            "2 issues blocked; 2 issues' blocked state is not known"
        );
    }

    #[test]
    fn an_issue_count_board_shows_issues_and_an_unavailable_issue_is_named() {
        let issue_count = PointsUnit::Issues;
        let sprint = sprint(
            14,
            "Sprint 14",
            SprintState::Active,
            None,
            Some("2026-12-02T17:00:00Z"),
        );
        let mut facts = facts(&sprint, vec![Estimate::Null], vec![Estimate::Null; 3]);
        facts.unit = issue_count;
        facts.unavailable = 1;
        let header = build(facts);
        assert_eq!(header.points_text, "1 of 3 issues done");
        assert_eq!(
            header.not_available_text.as_deref(),
            Some("1 issue on this sprint is not available")
        );
        assert!(
            header
                .name
                .contains("1 issue on this sprint is not available.")
        );
    }
}
