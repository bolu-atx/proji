//! Test data only: small builders for issues, links and frames. No test runs inside this crate
//! here; the coordinator runs them.

use crate::blockers::LinkInput;
use crate::day::Day;
use crate::timeline::{
    DatePosition, FrameQuery, Range, RowFilter, Timeline, TimelineInput, TimelineIssue, Zoom,
};

/// The fixed current day of the tests: 2026-06-15, a Monday.
pub(crate) fn today() -> Day {
    day("2026-06-15")
}

/// Reads a plain day, and fails loudly when the test's literal is wrong.
pub(crate) fn day(text: &str) -> Day {
    Day::parse(text).expect("a real test day")
}

/// An open issue with no dates, in the `APP` project, with a known open status.
pub(crate) fn issue(id: &str) -> TimelineIssue {
    TimelineIssue {
        id: id.to_owned(),
        key: format!("APP-{id}"),
        title: format!("Issue {id}"),
        level: 1,
        status_category: Some("new".to_owned()),
        status_name: "To Do".to_owned(),
        start: None,
        due: None,
        parent: None,
        done: false,
        dimmed: false,
        open: true,
    }
}

/// Sets the two dates of an issue.
pub(crate) fn with_dates(
    mut issue: TimelineIssue,
    start: Option<&str>,
    due: Option<&str>,
) -> TimelineIssue {
    issue.start = start.map(day);
    issue.due = due.map(day);
    issue
}

/// An open issue with the given dates.
pub(crate) fn dated(id: &str, start: Option<&str>, due: Option<&str>) -> TimelineIssue {
    with_dates(issue(id), start, due)
}

/// A `Blocks` link from one issue ID to another.
pub(crate) fn link(id: &str, blocker: &str, blocked: &str) -> LinkInput {
    LinkInput {
        id: id.to_owned(),
        type_name: "Blocks".to_owned(),
        source: blocker.to_owned(),
        target: blocked.to_owned(),
    }
}

/// The input of a timeline with no links.
pub(crate) fn input(issues: Vec<TimelineIssue>, children: Vec<Vec<usize>>) -> TimelineInput {
    TimelineInput {
        issues,
        children,
        links: Vec::new(),
        others: Vec::new(),
    }
}

/// An issue outside the timeline, as a link's other end. `key` is `None` when it is not known.
pub(crate) fn other(
    id: &str,
    key: Option<&str>,
    start: Option<&str>,
    due: Option<&str>,
) -> crate::blockers::IssueInput {
    crate::blockers::IssueInput {
        id: id.to_owned(),
        key: key.map(str::to_owned),
        status_category: Some("new".to_owned()),
        start: start.map(day),
        due: due.map(day),
    }
}

/// A timeline for the fixed today.
pub(crate) fn timeline(issues: Vec<TimelineIssue>, children: Vec<Vec<usize>>) -> Timeline {
    Timeline::build(input(issues, children), today())
}

/// The `children` lists of a simple tree where every issue's parent is given: an issue's parent
/// index, `None` for a root.
pub(crate) fn family(parents: &[Option<usize>]) -> Vec<Vec<usize>> {
    let mut children = vec![Vec::new(); parents.len()];
    for (at, parent) in parents.iter().enumerate() {
        if let Some(parent) = parent
            && *parent < parents.len()
            && *parent != at
        {
            children[*parent].push(at);
        }
    }
    children
}

/// A frame query that shows everything, from the first day of the range, with a 1,000-point lane.
pub(crate) fn frame_query(timeline: &Timeline) -> FrameQuery {
    FrameQuery {
        zoom: Zoom::Month,
        position: DatePosition::from_day(timeline.range().first),
        width: 1_000.0,
        first_row: 0,
        row_count: 1_000,
        selected: None,
        show_all_blockers: false,
        filter: RowFilter::All,
    }
}

/// A range over the whole of 2026, for the scroll tests.
pub(crate) fn year_2026() -> Range {
    Range {
        first: day("2026-01-01"),
        last: day("2026-12-31"),
    }
}
