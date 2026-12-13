//! Plain input for the agile tests.

use std::time::{Duration, SystemTime};

use crate::agile::{AgileIssue, Assignee, BoardSettings, Times};
use crate::boards::issues::Estimate;
use crate::boards::{BoardColumn, ConstraintType, Estimation, EstimationType, Sprint, SprintState};
use crate::sync::clock::fixed_zone;
use crate::views::blocks::{Block, Marker};

/// 2026-11-29T12:00:00Z.
pub(crate) const NOW: u64 = 1_795_953_600;

/// Today is Nov 29, 2026 in UTC.
pub(crate) fn times() -> Times {
    Times {
        now: SystemTime::UNIX_EPOCH + Duration::from_secs(NOW),
        zone: fixed_zone(0),
    }
}

/// One issue with the defaults that most tests want: status `1` ("To do"), type
/// level 0, no parent, no estimate, no assignee and no blockers.
pub(crate) fn issue(id: &str) -> AgileIssue {
    AgileIssue {
        id: id.to_owned(),
        key: format!("APP-{id}"),
        title: format!("Issue {id}"),
        status_id: Some("1".to_owned()),
        status_name: Some("To do".to_owned()),
        status_category: Some("new".to_owned()),
        type_level: Some(0),
        parent: None,
        parent_unavailable: false,
        assignee: Assignee::Unassigned,
        labels: Vec::new(),
        due: None,
        due_known: true,
        labels_known: true,
        labels_note: None,
        estimate: Estimate::Null,
        blockers: Block::default(),
        pulls: crate::pull_summary::PullField::Absent,
        status_note: None,
        reopened: false,
        assignee_note: None,
        move_note: None,
        move_waiting: false,
        move_waiting_to: Vec::new(),
        lane_status_id: None,
    }
}

/// One column with no limits.
pub(crate) fn column(name: &str, statuses: &[&str]) -> BoardColumn {
    BoardColumn {
        name: name.to_owned(),
        status_ids: statuses.iter().map(|id| (*id).to_owned()).collect(),
        min: None,
        max: None,
    }
}

/// One column with limits.
pub(crate) fn limited(
    name: &str,
    statuses: &[&str],
    min: Option<u32>,
    max: Option<u32>,
) -> BoardColumn {
    BoardColumn {
        min,
        max,
        ..column(name, statuses)
    }
}

/// A board with a Story Points field and issue-count limits.
pub(crate) fn board(columns: Vec<BoardColumn>) -> BoardSettings {
    BoardSettings {
        columns,
        constraint: Some(ConstraintType::IssueCount),
        estimation: Estimation {
            kind: EstimationType::Field,
            field_id: Some("customfield_1".to_owned()),
            field_name: Some("Story Points".to_owned()),
        },
    }
}

/// One sprint with UTC dates as text.
pub(crate) fn sprint(
    id: u64,
    name: &str,
    state: SprintState,
    start: Option<&str>,
    end: Option<&str>,
) -> Sprint {
    Sprint {
        id,
        name: name.to_owned(),
        state,
        start: start.map(str::to_owned),
        end: end.map(str::to_owned),
        complete: None,
        origin_board_id: None,
        goal: None,
    }
}

/// A blocked marker with the words that `views::blocks` makes.
pub(crate) fn blocked() -> Block {
    Block {
        blocked: Some(Marker {
            label: "1".to_owned(),
            tip: "1 open blocker. Blocked by APP-9".to_owned(),
        }),
        unknown: None,
        blocking: None,
    }
}

/// A blocked state that is not known.
pub(crate) fn unknown_block() -> Block {
    Block {
        blocked: None,
        unknown: Some(Marker {
            label: String::new(),
            tip: "It is not known whether APP-9 is done".to_owned(),
        }),
        blocking: None,
    }
}
