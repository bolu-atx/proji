//! The data rules of the Planning (story 7.2) and Sprint (story 7.3) views
//! (`docs/views.md`, "Planning and Sprint").
//!
//! Pure data logic: no SQL, no I/O, no network, no clock and no TSX. The store
//! fills the plain input, the current moment and the time zone; TSX draws what
//! this returns and handles input, focus and layout. Every rule here is linear
//! in the issues (plus the sort of the epic sidebar) and none of it recurses.
//!
//! The rules, as implemented:
//!
//! 1. **Points** (`points`): the unit comes from the board's estimation. A
//!    `null` estimate is "No estimate", an absent or unreadable one is
//!    "Estimate not known", and zero is 0. Every issue of a group counts,
//!    subtasks included: neither the board's estimation nor the docs exclude
//!    any. Amounts add in millionths, so `0.1 + 0.2` is `0.3`.
//! 2. **Columns** (`columns`): statuses are matched by status ID. The status
//!    category is never used for columns, but it says what is done. An
//!    unmapped status is in no column; an unknown status ID is
//!    shown separately and is not known to be unmapped.
//! 3. **Planning** (`planning`): active sprints in Jira's order, then future
//!    sprints, then the backlog, with issues in Jira's order. With a filter on,
//!    only matching rows show and every total has both amounts. An issue in two
//!    groups is a row in both, and a row ID names its group. An issue that is
//!    not available is a "not available" row with no made-up data.
//! 4. **Epics** (`epics`): the nearest parent at issue type level 1, through the
//!    saved parents and stopping at a loop. With no level anywhere, the
//!    top-level parent. An unknown chain is unknown, not "No epic". The sidebar
//!    counts each epic's done and total issues of the board (`planning`).
//! 5. **The Sprint board** (`board`, `limits`, `nav`): the board's columns in
//!    its order, cards in the sprint's order, then the unmapped, unknown and
//!    not-available groups. Column limits follow the board's constraint type,
//!    and unknown issue type levels make a "without subtasks" verdict unknown
//!    when it could change.
//! 6. **Which sprint to show** (`sprints`): the current choice first (any
//!    state), then the last active one, then the first active one in Jira's
//!    order, then none with a sentence. The sidebar lists active, future and
//!    recent closed sprints.
//! 7. **The Sprint header** (`header`): dates and days left in the given zone,
//!    done and total points, the blocked issues and the closed-sprint warning.
//! 8. **Keyboard targets** (`nav`): next and previous card in a lane, and the
//!    card to go to in the next or previous lane that is not empty (the same
//!    place, or its last card). A selected card is followed by ID first.
//! 9. Every word and accessible name that depends on data is made here.
//!
//! Files: `columns` (the board's columns), `epics` (one epic per issue),
//! `points` (units, amounts and words), `days` (dates, days left),
//! `limits` (column limits), `index` (one board read, prepared once), `text`
//! (words shared by rows and cards), `planning` (the Planning view), `sprints`
//! (the sprint choice and sidebar), `header` (the Sprint header), `nav` (the
//! keyboard targets) and `board` (the Sprint view).

use std::collections::HashSet;

use crate::boards::issues::Estimate;
use crate::boards::{BoardColumn, BoardConfig, ConstraintType, Estimation};
use crate::day::Day;
use crate::views::blocks::Block;

pub mod assemble;
pub mod board;
pub mod columns;
pub mod days;
pub mod epics;
pub mod fields;
pub mod filters;
pub mod hide;
pub mod limits;
pub mod planning;
pub mod points;
pub mod sprints;

mod header;
mod index;
mod nav;
mod pending;
mod text;

#[cfg(test)]
#[path = "agile/test_data.rs"]
mod test_data;

pub use board::{
    BoardSelection, Card, CardGroup, ColumnView, SelectedCard, SprintBoard, SprintInput,
};
pub use columns::{Columns, Place};
pub use days::{Dates, DaysLeft, Times};
pub use epics::Epic;
pub use header::Header;
pub use limits::{Limit, LimitVerdict};
pub use planning::{EpicItem, GroupKind, PlanGroup, PlanRow, Planning, PlanningInput};
pub use points::{PointsTotal, PointsUnit};
pub use sprints::{SprintItem, SprintList, SprintPick};

/// An issue's assignee, in the three states the data can have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Assignee {
    /// The person's display name, as Jira gives it.
    Named(String),
    /// Jira says the issue has no assignee.
    Unassigned,
    /// The assignee is not known: the issue is not saved, or the field was not
    /// read.
    Unknown,
}

/// The open moves of one board read, for the rule that refuses a move built on an unknown order
/// (story 8.4, `agile_view::planning_move`). It covers EVERY issue that the overlay names for this
/// board, not only the saved ones: a move of an issue that is not available still makes its
/// group's order unknown, and the board's order lists that issue.
///
/// Set in `agile::pending::apply` from the same overlay entries as the words, so the flags and the
/// sentences never disagree. Ended parts (`Rejected`, `NotSent`, `NotMade`, `ClosedUnknown`) are
/// never in it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MoveWaiting {
    /// The issues with any open move on this board (`Saved`, `Sending`, `Unclear`, `Partial`, or
    /// `Done` and still showing).
    pub ids: HashSet<String>,
    /// The issues among them whose open move is unclear (`Unclear` or `Partial`): its result is not
    /// known, so only a check or a close ends it. The words then say to check or close, not to wait
    /// for a sync.
    pub unclear: HashSet<String>,
    /// The places that those moves go to (`backlog` or `sprint-<ID>`). A rank in such a place
    /// builds on an unknown order.
    pub targets: HashSet<String>,
    /// The places that an UNCLEAR move goes to.
    pub unclear_targets: HashSet<String>,
}

/// One issue, as the Planning and Sprint rules need it. The store fills it from
/// saved issues, context issues and board issues; it is plain data, so these
/// rules never read SQLite.
#[derive(Debug, Clone, PartialEq)]
pub struct AgileIssue {
    /// Jira's issue ID. It never changes and identifies every row and card.
    pub id: String,
    /// The issue key, such as `APP-12`.
    pub key: String,
    /// The title.
    pub title: String,
    /// The status ID, if known. `None` means not known, not "no status".
    pub status_id: Option<String>,
    /// The status name, if known.
    pub status_name: Option<String>,
    /// The status category key (`new`, `indeterminate` or `done`), if known. It
    /// says what is done (epic progress, Sprint's points): columns follow the board's status IDs.
    pub status_category: Option<String>,
    /// Jira's issue type level: `-1` for a subtask, `0` for a base type and `1`
    /// for an epic (`docs/relationships.md`). `None` means not known.
    pub type_level: Option<i32>,
    /// The parent's issue ID, if it has one.
    pub parent: Option<String>,
    /// True when Jira says the parent is not available.
    pub parent_unavailable: bool,
    /// The assignee.
    pub assignee: Assignee,
    /// The labels. The store's filter picks the matching IDs; no rule here reads
    /// them.
    pub labels: Vec<String>,
    /// The due day, if the issue has one.
    pub due: Option<Day>,
    /// False when `due` is `None` because it is not known, not because there is none.
    pub due_known: bool,
    /// False when the labels are not known.
    pub labels_known: bool,
    /// Words for an open change of the labels (`pending`, `unclear`, ...).
    pub labels_note: Option<String>,
    /// The estimate on this board. An issue on two boards has one of these for
    /// each board, so each board's totals use its own.
    pub estimate: Estimate,
    /// The blocker markers and their tips (`crate::views::blocks`).
    pub blockers: Block,
    /// The pull request summary (story 6.11).
    pub pulls: crate::pull_summary::PullField,
    /// Words for an open change of the status (`pending`, `unclear`, ...). The name above is then the
    /// NEW status name, for the row or card text only. The status ID and the category stay the synced
    /// ones, so a lane, a limit, a total, a point count and a blocked state never move for it.
    pub status_note: Option<String>,
    /// True if an open change of the status leads to a known category that is not done. Only
    /// `hide.rs` reads it: a done issue that was just reopened stays visible.
    pub reopened: bool,
    /// The same as `status_note` for an open change of the assignee. The assignee above is then the new person.
    pub assignee_note: Option<String>,
    /// Words for an open move or rank of this issue, if any. The row or card stays in its synced
    /// place: this is only words, and the order, counts, points, limits and totals ignore it.
    pub move_note: Option<String>,
    /// True while ANY move of this issue on this board is still open: `Saved`, `Sending`,
    /// `Unclear`, or `Done` and still waiting for the next sync. Set apart from the words that
    /// `pick` chooses in `pending.rs`: ended parts (`Rejected`, `NotSent`, `NotMade`, closed)
    /// never set it. `planning_move` refuses a new move that would build on an unknown order
    /// while this is true.
    pub move_waiting: bool,
    /// Where those still-open moves go: the `to_place` of each waiting entry on this board
    /// (`backlog` or `sprint-<ID>`). Empty when `move_waiting` is false.
    pub move_waiting_to: Vec<String>,
    /// The status of an open status change (pending, unclear, or done and waiting for the next
    /// sync): the Sprint board shows the card in that status's lane (story 8.10). `status_id`
    /// stays the synced one, for the counts, the limits and the blocked markers.
    pub lane_status_id: Option<String>,
}

/// The parts of one board's configuration that these views use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardSettings {
    /// The columns in the board's order, also the ones with no statuses.
    pub columns: Vec<BoardColumn>,
    /// How the column limits count issues.
    pub constraint: Option<ConstraintType>,
    /// How the board estimates issues.
    pub estimation: Estimation,
}

impl BoardSettings {
    /// The settings that these views use, from one board's configuration. The
    /// rest of the configuration, such as the ranking field, is not needed here.
    pub fn of(config: &BoardConfig) -> BoardSettings {
        BoardSettings {
            columns: config.columns.clone(),
            constraint: config.constraint.clone(),
            estimation: config.estimation.clone(),
        }
    }
}

#[cfg(test)]
#[path = "agile/relocate_tests.rs"]
mod relocate_tests;
