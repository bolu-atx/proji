//! What crosses from Rust to TSX for Planning and Sprint (stories 7.2 and 7.3). Plain data, with
//! every sentence ready. TSX never builds a group, a row, an order, a total or a word from data.
//!
//! The big lists do not cross. A read answers with the IDs of the visible items (Planning) or of the
//! cards of each lane (Sprint): a few kilobytes even for 2,000 backlog issues or 500 cards. Then TSX
//! asks for the items near the screen one at a time (`planning_item`, `sprint_card`), from memory,
//! when its `List` builds a row. Scrolling asks nothing: only a row that gets built costs one call.

use nsh_core::prelude::*;

use crate::agile::fields::BoardFields;
use crate::store::boards::read::BoardSummary;
use crate::views::StatusKind;
use crate::views::blocks::Marker;
use crate::views::choices::FilterInfo;
use crate::views::filter::Filters;

/// What the screen of a board can be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum ScreenKind {
    /// Saved data shows. A problem, if any, is a banner above it.
    Ready,
    /// No saved board has the ID.
    NotFound,
    /// The board type is not supported yet.
    Unsupported,
    /// Jira refused access (403) and nothing is saved.
    NoPermission,
    /// Jira says the board is not available (404) and nothing is saved.
    NotAvailable,
    /// The board is not read yet, or not wanted.
    NeverSynced,
    /// The first read failed, so nothing is saved.
    Failed,
    /// The board has no sprints (a team-managed board may have none) and nothing is saved.
    NoSprints,
}

/// The state of the chosen board, in Rust's words.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct BoardScreen {
    /// What shows.
    pub kind: ScreenKind,
    /// The board ID.
    pub board: u32,
    /// The board name. Empty if not saved.
    pub name: String,
    /// The project key of the board, if it has one.
    pub project: Option<String>,
    /// True if the board is synced.
    pub wanted: bool,
    /// The sentence of the state.
    pub text: String,
    /// A problem above saved data (a failed try, an old board), with the age of the data.
    pub banner: Option<String>,
    /// How old the data is, as words. Empty if nothing is saved.
    pub age_text: String,
    /// What to say while the first read runs.
    pub syncing_text: String,
}

/// One project that can have boards.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct ProjectChoice {
    /// The project key.
    pub key: String,
    /// The project name, or the key.
    pub name: String,
}

/// The projects, the boards of one project and the boards that are synced now.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct BoardPicker {
    /// The revision these answers belong to.
    pub revision: u32,
    /// The saved projects.
    pub projects: Vec<ProjectChoice>,
    /// The project of `boards`, if it is a saved one.
    pub project: Option<String>,
    /// The boards that Jira listed for the project, with Rust's sentence for each.
    pub boards: Vec<BoardSummary>,
    /// The sentence about the list of the project, if there is one.
    pub list_text: Option<String>,
    /// Every board that is synced now, of any project.
    pub wanted: Vec<BoardSummary>,
    /// The most boards that are synced at once.
    pub limit: u32,
    /// The words when no project is saved.
    pub no_project_text: String,
    /// The words when the project has no board.
    pub no_boards_text: String,
}

/// What a step of the keyboard decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum BoardStepKind {
    /// The next item (Planning) or card in the lane (Sprint).
    Next,
    /// The previous one.
    Previous,
    /// The first one.
    First,
    /// The last one.
    Last,
    /// Open or close the selected group.
    Toggle,
    /// Planning: open a group, or go into it. Sprint: the next lane.
    Right,
    /// Planning: close a group, or go to its header. Sprint: the previous lane.
    Left,
    /// Where an issue is, if the view shows it.
    Locate,
}

/// A group to open or close.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct BoardStepToggle {
    /// The group ID.
    pub id: String,
    /// True to open it.
    pub open: bool,
}

/// What a step decided.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct BoardStepResult {
    /// The prepared data is old: read again.
    pub stale: bool,
    /// The item or card to select.
    pub select: Option<String>,
    /// The issue it holds, if it holds one.
    pub issue_id: Option<String>,
    /// Planning: its place among the items. Sprint: its place in its lane.
    pub index: Option<u32>,
    /// Sprint: its lane (the number a card has).
    pub lane: Option<u32>,
    /// A group to open or close.
    pub toggle: Option<BoardStepToggle>,
}

/// What TSX asks for a step.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct BoardStepRequest {
    /// The prepared number.
    pub prepared: u32,
    /// What to do.
    pub kind: BoardStepKind,
    /// The item or card that is selected now.
    pub selected: Option<String>,
    /// For `locate`: the issue ID.
    pub issue: Option<String>,
}

/// What kind of group a Planning group is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum GroupWire {
    /// An active sprint.
    Active,
    /// A future sprint.
    Future,
    /// The backlog.
    Backlog,
}

/// What kind of item a Planning item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum ItemKind {
    /// A group header.
    Group,
    /// A person's heading inside a group. It cannot be selected.
    Person,
    /// An issue row.
    Row,
    /// A sentence under an open group that shows no row.
    Empty,
}

/// A Planning group header.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct BoardGroup {
    /// The group ID.
    pub id: String,
    /// The place for `moveIssues`: `backlog` or `sprint-<ID>`. The group ID uses a colon
    /// (`sprint:<ID>`); this is the exact place text, so TSX builds `from_places` and `to_place`
    /// with no conversion. Every Planning group (active sprints, future sprints, the backlog) can
    /// be a target: closed sprints are never groups.
    pub place: String,
    /// What it is.
    pub kind: GroupWire,
    /// The sprint name, or `Backlog`.
    pub title: String,
    /// The line next to the title: state, dates and count.
    pub meta_text: String,
    /// The points line: the matching and the whole amount with a filter on.
    pub points_text: String,
    /// True if it is closed.
    pub collapsed: bool,
    /// The name a screen reader says.
    pub name: String,
}

/// A Planning issue row.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct BoardRow {
    /// `<group>/<issue>`.
    pub id: String,
    /// The status name.
    pub status: String,
    /// The assignee, due date and labels, shown if a person chose them.
    pub fields: BoardFields,
    /// The status icon.
    pub status_kind: StatusKind,
    /// The key.
    pub key: String,
    /// The title.
    pub title: String,
    /// The blocked marker.
    pub blocked: Option<Marker>,
    /// The unknown blocked marker.
    pub blocked_unknown: Option<Marker>,
    /// The blocking marker.
    pub blocking: Option<Marker>,
    /// The pull request marker (story 6.11). The screen adds its words to `name` when it shows.
    pub pulls: Option<crate::pull_mark::PullMark>,
    /// The epic's title, `No epic` or `Epic not known`.
    pub epic: String,
    /// The points text, if the board shows one per issue.
    pub points: Option<String>,
    /// True for an issue that is not saved.
    pub unavailable: bool,
    /// The move words, if an open move shows on this row. The row stays in its synced group.
    pub move_note: Option<String>,
    /// The name a screen reader says. It holds the same move words as `move_note`.
    pub name: String,
}

/// The heading of one person inside a group, while Planning is grouped by person.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct PersonHeading {
    /// The person's name, `Unassigned`, `Assignee unknown` or `Not available`.
    pub title: String,
    /// The rows under it.
    pub count: u32,
    /// The name a screen reader says.
    pub name: String,
}

/// One item of the Planning list.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct PlanItem {
    /// The ID. It is in the read's `items`.
    pub id: String,
    /// What it is.
    pub kind: ItemKind,
    /// The day changed since this was prepared: read again.
    pub stale: bool,
    /// The issue of a row, if it can be shown in the details.
    pub issue_id: Option<String>,
    /// The header of a group.
    pub group: Option<BoardGroup>,
    /// The heading of a person.
    pub person: Option<PersonHeading>,
    /// A row.
    pub row: Option<BoardRow>,
    /// The sentence of an empty group.
    pub text: Option<String>,
}

/// One epic of the sidebar.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct BoardEpic {
    /// `epic:<issue ID>`, `epic:none` or `epic:unknown`.
    pub id: String,
    /// The filter choice: `epic:<issue ID>` or `none`. `None` for the unknown group: no filter finds it.
    pub filter: Option<String>,
    /// The title.
    pub title: String,
    /// The key.
    pub key: Option<String>,
    /// `1/4`, with what is not known.
    pub progress_text: String,
    /// The line below the bar, if the number can be too low.
    pub note: Option<String>,
    /// The done share, 0 to 100, for the bar.
    pub percent: u32,
    /// The name a screen reader says.
    pub name: String,
}

/// What TSX asks to prepare Planning.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct PlanningQuery {
    /// The board.
    pub board: u32,
    /// The filters. Types that Planning does not offer never filter.
    pub filters: Filters,
    /// The group IDs that are closed.
    pub collapsed: Vec<String>,
    /// Group the issues of each sprint and the backlog by person.
    pub by_person: bool,
    /// Hide the completed issues that are not epics.
    pub hide_issues: bool,
    /// Hide the completed epics.
    pub hide_epics: bool,
    /// The item that is selected now.
    pub selected: Option<String>,
    /// Its place among the items, to find a neighbour when it is gone.
    pub selected_index: Option<u32>,
}

/// Prepared Planning.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct PlanningRead {
    /// The number of this prepared answer.
    pub prepared: u32,
    /// The revision of the saved data.
    pub revision: u32,
    /// The state of the board.
    pub screen: BoardScreen,
    /// The IDs of the items that show, in order.
    pub items: Vec<String>,
    /// The IDs of the groups, to close them all.
    pub groups: Vec<String>,
    /// The epic sidebar.
    pub epics: Vec<BoardEpic>,
    /// How many completed epics are hidden, in words, if any are.
    pub epics_hidden: Option<String>,
    /// The chips and the types of the filter menu.
    pub filters: FilterInfo,
    /// Why the rows cannot be reordered now, if they cannot: they are grouped by person.
    pub rank_off: Option<String>,
    /// What to select.
    pub selected: Option<String>,
    /// The issue of the selected item.
    pub selected_issue: Option<String>,
    /// Its place among the items.
    pub selected_index: Option<u32>,
    /// The line above the list: how many issues, and with a filter how many match.
    pub count_text: String,
    /// The milliseconds until this Mac's day ends.
    pub day_ends_in_ms: f64,
}

/// What TSX asks to prepare Sprint.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SprintQuery {
    /// The board.
    pub board: u32,
    /// The sprint that was chosen, of any state.
    pub current: Option<u32>,
    /// The last active sprint that was chosen.
    pub last_active: Option<u32>,
    /// The filters.
    pub filters: Filters,
    /// Group the cards of each lane by person.
    pub by_person: bool,
    /// The card that is selected now.
    pub selected: Option<String>,
    /// Its lane (the number its card had).
    pub selected_lane: Option<u32>,
    /// Its place in the lane.
    pub selected_index: Option<u32>,
}

/// One sprint of the sidebar.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct BoardSprint {
    /// The sprint ID.
    pub id: u32,
    /// The name.
    pub title: String,
    /// `Active`, `Planned` or `Closed`.
    pub state_text: String,
    /// The dates.
    pub dates_text: String,
    /// True for the sprint that shows.
    pub current: bool,
    /// True for an active sprint: only these are remembered as the last active one.
    pub active: bool,
    /// The name a screen reader says.
    pub name: String,
}

/// The header of the board.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct BoardHeader {
    /// The sprint name.
    pub title: String,
    /// The dates.
    pub dates_text: String,
    /// The days left. Empty if none.
    pub days_left_text: String,
    /// The points line.
    pub points_text: String,
    /// The blocked issues.
    pub blocked_text: String,
    /// The warning of a closed sprint.
    pub closed_warning: Option<String>,
    /// The issues that are not saved.
    pub not_available_text: Option<String>,
    /// The name a screen reader says.
    pub name: String,
}

/// What a lane is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum LaneKind {
    /// A column of the board.
    Column,
    /// The status is mapped to no column.
    Unmapped,
    /// The status is not known.
    Unknown,
    /// The issue is not saved.
    Unavailable,
}

/// What a column's limits say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum VerdictWire {
    /// Every limit holds.
    Passed,
    /// A limit is broken.
    Broken,
    /// A limit may be broken.
    Unknown,
    /// Shown, not checked.
    NotChecked,
}

/// A person's heading in a Sprint lane. It is lower than a card, and it cannot be selected.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct LaneHeading {
    /// `person:<lane ID>:<group ID>`. It is in the lane's `items`.
    pub id: String,
    /// Its place among the lane's items.
    pub at: u32,
    /// The name and the number of cards under it.
    pub person: PersonHeading,
}

/// One lane of the board.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct BoardLane {
    /// The lane number that its cards carry.
    pub lane: u32,
    /// What it is.
    pub kind: LaneKind,
    /// The group ID, or the column's number.
    pub id: String,
    /// The status IDs of this lane, for `columnMoves`. Empty for the unmapped, unknown and
    /// not-saved lanes, which hold no column: TSX sends these IDs with the issue to
    /// `columnMoves`, which answers the allowed status changes into them.
    pub status_ids: Vec<String>,
    /// The title.
    pub title: String,
    /// Why a group exists.
    pub note: Option<String>,
    /// `3 issues`, or `2 of 5 issues`.
    pub count_text: String,
    /// `Min 2, max 4`. Empty if none.
    pub limit_text: String,
    /// What the limits say.
    pub verdict: VerdictWire,
    /// The warning when a limit is broken or may be.
    pub warning: Option<String>,
    /// The name a screen reader says.
    pub name: String,
    /// The IDs of the cards that show, in order.
    pub cards: Vec<String>,
    /// What shows, in order: the cards, with a heading above the cards of each person while grouped.
    pub items: Vec<String>,
    /// The headings in `items`, in order. Empty when not grouped.
    pub people: Vec<LaneHeading>,
}

/// One card.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct BoardCard {
    /// The ID.
    pub id: String,
    /// The issue, if it can be shown in the details.
    pub issue_id: Option<String>,
    /// The day changed since this was prepared: read again.
    pub stale: bool,
    /// The key.
    pub key: String,
    /// The title.
    pub title: String,
    /// The status name.
    pub status: String,
    /// The status icon.
    pub status_kind: StatusKind,
    /// The blocked marker.
    pub blocked: Option<Marker>,
    /// The unknown blocked marker.
    pub blocked_unknown: Option<Marker>,
    /// The blocking marker.
    pub blocking: Option<Marker>,
    /// The pull request marker (story 6.11). The screen adds its words to `name` when it shows.
    pub pulls: Option<crate::pull_mark::PullMark>,
    /// The epic.
    pub epic: String,
    /// The points text, if the board shows one per issue.
    pub points: Option<String>,
    /// The assignee.
    pub assignee: String,
    /// The assignee, due date and labels, shown if a person chose them.
    pub fields: BoardFields,
    /// True for an issue that is not saved.
    pub unavailable: bool,
    /// The move words, if an open move shows on this card. The card stays in its synced lane.
    pub move_note: Option<String>,
    /// The lane number.
    pub lane: u32,
    /// The place in the lane.
    pub place: u32,
    /// The name a screen reader says. It holds the same move words as `move_note`.
    pub name: String,
}

/// Prepared Sprint.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SprintRead {
    /// The number of this prepared answer.
    pub prepared: u32,
    /// The revision of the saved data.
    pub revision: u32,
    /// The state of the board.
    pub screen: BoardScreen,
    /// The sprints of the sidebar.
    pub sprints: Vec<BoardSprint>,
    /// The words about the closed sprints that are kept.
    pub limit_text: Option<String>,
    /// Why no sprint shows. `None` when one does.
    pub notice: Option<String>,
    /// The sentence of a sprint with no issue, or a filter that matches none.
    pub empty_text: Option<String>,
    /// The sprint that shows.
    pub sprint: Option<u32>,
    /// The header.
    pub header: Option<BoardHeader>,
    /// The lanes, in order.
    pub lanes: Vec<BoardLane>,
    /// The chips and the types of the filter menu.
    pub filters: FilterInfo,
    /// The card to select.
    pub selected: Option<String>,
    /// The issue of the selected card.
    pub selected_issue: Option<String>,
    /// Its lane.
    pub selected_lane: Option<u32>,
    /// Its place in the lane.
    pub selected_index: Option<u32>,
    /// The milliseconds until this Mac's day ends.
    pub day_ends_in_ms: f64,
}

/// What the details pane and the keys need about one issue of the board.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct IssueFacts {
    /// The key.
    pub key: String,
    /// The title.
    pub title: String,
    /// The status icon.
    pub status_kind: StatusKind,
    /// The status name.
    pub status_name: String,
    /// The parent's key, if known.
    pub parent_key: String,
    /// The creation date, or empty.
    pub date_text: String,
    /// The last change, or empty.
    pub updated_text: String,
    /// The due date, or empty.
    pub due_text: String,
    /// The labels as one text.
    pub labels_text: String,
    /// What to say about where the data comes from, for an issue that only the board holds.
    pub note: Option<String>,
}

/// What TSX asks for the values of one filter type. They come from the prepared view that shows.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct BoardChoicesQuery {
    /// The type.
    pub kind: crate::views::filter::FilterKind,
    /// The IDs chosen for this type now.
    pub selected: Vec<String>,
    /// The search text.
    pub text: String,
}

/// What to do with the selected rows of one Planning group (story 8.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum PlanningMoveKind {
    /// Past the next VISIBLE issue above. Hidden issues stay where they are.
    Up,
    /// Past the next VISIBLE issue below. Hidden issues stay where they are.
    Down,
    /// To the top of the group, past every hidden issue too: the anchor can be hidden.
    First,
    /// To the bottom of the group, past every hidden issue too: the anchor can be hidden.
    Last,
    /// To another group of the same board.
    Place,
}

/// What TSX asks `planning_move` for: the prepared Planning answer this selection was seen on,
/// the selected row IDs (`<group>/<issue>`) and what to do. For `Place`, `to_place` holds the
/// target place (`backlog` or `sprint-<ID>`); otherwise it is `None`.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct PlanningMoveRequest {
    /// The prepared number.
    pub prepared: u32,
    /// The revision of the saved data that the rows were seen on.
    pub revision: u32,
    /// The selected row IDs, in any order.
    pub rows: Vec<String>,
    /// What to do.
    pub kind: PlanningMoveKind,
    /// The target place, for `Place` only.
    pub to_place: Option<String>,
}

/// The answer of `planning_move`: either a request for `moveIssues`, or ready words that say why
/// not. TSX sends `request` with `moveIssues`, or shows the words. Nothing is sent by this call.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct PlanningMove {
    /// The prepared data is old: read again. The words say so.
    pub stale: bool,
    /// The request for `moveIssues`, if one was built.
    pub request: Option<crate::moves_view::IssueMoveRequest>,
    /// A short title.
    pub title: String,
    /// What to do next.
    pub what_to_do: String,
    /// The name for screen readers.
    pub screen_name: String,
}
