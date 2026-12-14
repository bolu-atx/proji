//! What crosses between the relation map and TSX (stories 10.1 and 10.3). TSX sends choices, a camera and canvas
//! points; Rust sends the lanes, the columns, positions, card sizes, curves, states, words, label texts and hit tests.

use nsh_core::prelude::*;

use crate::views::choices::FilterInfo;
use crate::views::filter::Filters;

/// What TSX asks `prepare` for. Choices only, never data.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct MapQuery {
    /// The project ID of the view, if any: the project scope, and the project when nothing is selected.
    pub project: Option<String>,
    /// The selected issue's ID: the centre of the group.
    pub center: Option<String>,
    /// `group` or `project`. Anything else reads as `group`.
    pub scope: String,
    /// Every done issue in scope shows, not only the ones that block open work.
    pub closed: bool,
    /// Blocker links draw.
    pub blocks: bool,
    /// Parent links draw.
    pub parents: bool,
    /// Other links draw.
    pub others: bool,
    /// The label and epic filters. Other types are ignored.
    pub filters: Filters,
    /// How deep the tree goes: `full` (epic, story, subtask), `stories` (epic, story) or `blockers`
    /// (blocker order only). Anything else reads as `full`.
    pub hierarchy: String,
    /// Lanes a person opened (lane IDs), whatever their default.
    pub opened: Vec<String>,
    /// Lanes a person folded (lane IDs), whatever their default.
    pub folded: Vec<String>,
}

/// How a node reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum NodeKind {
    /// Jira's status category is done.
    Done,
    /// An open blocker holds it back.
    Blocked,
    /// Open, and nothing holds it back.
    Ready,
    /// The status or a blocker is not known.
    Other,
}

/// How an edge is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum EdgeLook {
    /// It holds a blocker link: an arrow at the blocked end.
    Blocks,
    /// It holds a parent link and no blocker link.
    Parent,
    /// Only other links: a dashed line.
    Other,
}

/// How strong a "blocks N" pill is: it gets stronger as N grows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum PillTone {
    /// It blocks one or two open issues.
    Low,
    /// It blocks three to five.
    Mid,
    /// It blocks six or more.
    High,
}

/// One node, ready to draw.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct MapNodeView {
    /// Jira's issue ID.
    pub id: String,
    /// The issue key.
    pub key: String,
    /// The title.
    pub title: String,
    /// How it reads.
    pub state: NodeKind,
    /// The state in a word.
    pub state_word: String,
    /// The centre of its card, in world units (points at zoom 1).
    pub x: f64,
    /// The centre of its card.
    pub y: f64,
    /// The width of its card (0 for a lane head, which the lane header shows).
    pub w: f64,
    /// The height of its card.
    pub h: f64,
    /// The ID of its lane.
    pub lane: String,
    /// Its column.
    pub column: u32,
    /// A subtask in a row under its story: a smaller card with one line.
    pub sub: bool,
    /// Its lane's epic: the lane header shows it, and it has no card.
    pub head: bool,
    /// The assignee's initials, or empty for nobody.
    pub initials: String,
    /// The color of the initials' circle: `avatar-1` to `avatar-6`, or 0 for nobody.
    pub avatar: u32,
    /// How many open issues it blocks, directly or through a chain.
    pub blocks: u32,
    /// The bottleneck pill: `blocks 3`, when it blocks open work.
    pub pill: Option<String>,
    /// How strong the pill is.
    pub pill_tone: PillTone,
    /// It is on the critical path (the longest open chain of blockers).
    pub critical: bool,
    /// The subtasks folded into it: `3 subtasks` (the epic → story hierarchy).
    pub subtasks: Option<String>,
    /// What a screen reader says for it in the node list.
    pub spoken: String,
    /// The pull request marker (story 6.11).
    pub pulls: Option<crate::pull_mark::PullMark>,
}

/// One edge, ready to draw.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct MapEdgeView {
    /// One end, as a place in `nodes`. A blocker edge starts at the blocker.
    pub from: u32,
    /// The other end. A blocker edge ends at the blocked issue.
    pub to: u32,
    /// How it is drawn.
    pub look: EdgeLook,
    /// An arrow at `to`.
    pub arrow_to: bool,
    /// An arrow at `from` too (each end blocks the other).
    pub arrow_from: bool,
    /// The edge in words: `APP-16 blocks APP-17`.
    pub words: String,
    /// The curve in world units: start, two control points and end (8 numbers), or empty when it is
    /// not drawn (an end is a lane head).
    pub path: Vec<f64>,
    /// A blocker link that closes a loop: drawn red and dashed, and it does not count for the columns.
    pub broken: bool,
    /// A blocker link on the critical path: drawn thicker, in the accent color.
    pub critical: bool,
}

/// One epic lane (or `No epic`).
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct MapLane {
    /// The lane ID: `epic:<issue ID>`, or `none`.
    pub id: String,
    /// The epic's issue ID, if it is on the map: its card is the lane header.
    pub head: Option<String>,
    /// The epic's key, or empty for `No epic`.
    pub key: String,
    /// The epic's name, cut to fit the header.
    pub name: String,
    /// `42 issues · 3 blocked`.
    pub counts: String,
    /// `60% done`.
    pub done_text: String,
    /// The part done, 0 to 1, for the progress bar.
    pub progress: f64,
    /// A folded lane's row: `42 issues · 3 blocked · 60% done`.
    pub summary: String,
    /// The lane is open; a folded lane is one summary row.
    pub open: bool,
    /// Its top, in world units.
    pub top: f64,
    /// Its height, in world units.
    pub height: f64,
    /// What a screen reader says for it.
    pub spoken: String,
}

/// One column of blocker depth.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct MapColumn {
    /// The left edge of its cards, in world units.
    pub left: f64,
    /// The right edge of its cards.
    pub right: f64,
    /// Where its faint guide runs: the middle of the gap before it.
    pub guide: f64,
    /// `Start now`, `Next`, `Then +2`, … or `Done`.
    pub label: String,
}

/// One row of the rank strip.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct StripItem {
    /// The issue ID.
    pub id: String,
    /// What the row says: `APP-16 Fix the login · unblocks 3`.
    pub text: String,
}

/// The longest open chain of blockers of one epic.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct StripChain {
    /// The epic: `APP-100 Faster sync`.
    pub title: String,
    /// The chain: `APP-1 → APP-2 → APP-3`.
    pub text: String,
    /// The issue IDs of the chain, blocker first.
    pub ids: Vec<String>,
}

/// Why the map has nothing to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum MapEmptyKind {
    /// No issue is saved.
    NoIssues,
    /// The filters leave no issue.
    NoMatches,
}

/// Nothing to draw, and why.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct MapEmpty {
    /// Why.
    pub kind: MapEmptyKind,
    /// The sentence to show.
    pub text: String,
}

/// What `prepare` answers: the whole map, laid out.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct MapRead {
    /// The number of this prepared map. Every other call names it.
    pub prepared: u32,
    /// The revision of the saved data.
    pub revision: u32,
    /// The project ID the map used, if any.
    pub project: Option<String>,
    /// The project's name, or its key, or nothing.
    pub title: String,
    /// The scope that applies: `group` or `project`.
    pub scope: String,
    /// The scope in words: `Connected to APP-16`, `Project App`.
    pub scope_text: String,
    /// `12 issues, 15 links`.
    pub count_text: String,
    /// `40 more issues are not shown`, past the node limit.
    pub more_text: Option<String>,
    /// The selected issue has no link on the map.
    pub alone_text: Option<String>,
    /// A loop of blockers on the map: `A loop of blockers: APP-1 → APP-2 → APP-1`.
    pub loop_text: Option<String>,
    /// Set when there is nothing to draw.
    pub empty: Option<MapEmpty>,
    /// The selected issue, if it is on the map.
    pub center: Option<String>,
    /// The hierarchy that applies: `full`, `stories` or `blockers`.
    pub hierarchy: String,
    /// The hierarchy in words: `Full tree`.
    pub hierarchy_text: String,
    /// The map has epic lanes (not in blocker order only).
    pub banded: bool,
    /// The lanes, from top to bottom.
    pub lanes: Vec<MapLane>,
    /// The columns, from left to right.
    pub columns: Vec<MapColumn>,
    /// The nodes, by key.
    pub nodes: Vec<MapNodeView>,
    /// The edges.
    pub edges: Vec<MapEdgeView>,
    /// Ready work.
    pub ready: Vec<StripItem>,
    /// Issues that block the most open work.
    pub bottlenecks: Vec<StripItem>,
    /// The longest open chain of each epic.
    pub chains: Vec<StripChain>,
    /// The IDs that the strip keys step through, in order: ready work, then bottlenecks.
    pub strip: Vec<String>,
    /// What the strip says with no ready work.
    pub ready_none: String,
    /// What the strip says with no bottleneck.
    pub bottlenecks_none: String,
    /// The filters that are on, and the types the map offers (label and epic).
    pub filters: FilterInfo,
}

/// The camera: the world point at the centre of the canvas, and the zoom.
#[derive(Debug, Clone, Copy, PartialEq, JsObject)]
pub struct MapCamera {
    /// The world point at the centre.
    pub x: f64,
    /// The world point at the centre.
    pub y: f64,
    /// The zoom.
    pub zoom: f64,
}

/// The labels at a zoom.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct LabelsRequest {
    /// The prepared map.
    pub prepared: u32,
    /// The zoom.
    pub zoom: f64,
}

/// The label of every node at a zoom.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct MapLabels {
    /// The prepared map is not the current one: prepare again.
    pub stale: bool,
    /// `title`, `key` or `dot`. TSX asks again only when the zoom changes.
    pub level: String,
    /// The title of each node cut to fit its card, in the order of `nodes`. Empty below `title`.
    pub texts: Vec<String>,
    /// The points per world unit at this zoom.
    pub scale: f64,
    /// The width of the lane headers at the left of the canvas, in points (0 with no lanes).
    pub lane_header: f64,
    /// The height of the column headers at the top of the canvas, in points.
    pub column_header: f64,
}

/// A point on the canvas, for a hit test.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct HitRequest {
    /// The prepared map.
    pub prepared: u32,
    /// The camera.
    pub camera: MapCamera,
    /// The canvas size.
    pub width: f64,
    /// The canvas size.
    pub height: f64,
    /// The point.
    pub x: f64,
    /// The point.
    pub y: f64,
    /// The selected issue: it and its blockers are drawn in front, so they are found first.
    pub selected: Option<String>,
}

/// What to say about the selection.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct FocusRequest {
    /// The prepared map.
    pub prepared: u32,
    /// The selected issue.
    pub selected: Option<String>,
    /// The chosen edge, as a place in `edges`.
    pub edge: Option<u32>,
}

/// The card of the selected node: the same facts as the drawing.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct MapCard {
    /// The issue ID.
    pub id: String,
    /// The key.
    pub key: String,
    /// The title.
    pub title: String,
    /// `Status: In Progress`, `State: Blocked`, `Epic: APP-100 Faster sync`, `Assignee: Bo`.
    pub lines: Vec<String>,
    /// Each edge of the node in words.
    pub links: Vec<String>,
    /// The pull request marker (story 6.11). Its words are in `spoken`.
    pub pulls: Option<crate::pull_mark::PullMark>,
    /// All of it in one sentence, for a screen reader.
    pub spoken: String,
}

/// The selection, in words and in what draws in front.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct MapFocus {
    /// The prepared map is not the current one.
    pub stale: bool,
    /// The places in `nodes` of the selected node's blocker chain, upstream and downstream: they stay
    /// in full color, and the rest of the map dims.
    pub chain: Vec<u32>,
    /// The card of the selected node.
    pub card: Option<MapCard>,
    /// The chosen edge in words.
    pub edge_words: Option<String>,
}

/// Which way to step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum MapStepKind {
    /// The next node, by key.
    Next,
    /// The previous node.
    Previous,
    /// The next edge of the selected node.
    NextEdge,
    /// The previous edge of the selected node.
    PreviousEdge,
}

/// A step through the nodes or the edges of the selected node.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct MapStepRequest {
    /// The prepared map.
    pub prepared: u32,
    /// The selected issue.
    pub selected: Option<String>,
    /// The chosen edge.
    pub edge: Option<u32>,
    /// Which way.
    pub kind: MapStepKind,
}

/// Where a step went.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct MapStep {
    /// The prepared map is not the current one.
    pub stale: bool,
    /// The issue to select.
    pub select: Option<String>,
    /// The edge to choose, or none.
    pub edge: Option<u32>,
    /// What to say when nothing moved: `APP-5 has no links on the map`.
    pub note: Option<String>,
}

/// A fit of the whole map.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct FitRequest {
    /// The prepared map.
    pub prepared: u32,
    /// The canvas size.
    pub width: f64,
    /// The canvas size.
    pub height: f64,
}

/// A zoom about a canvas point.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ZoomRequest {
    /// The camera now.
    pub camera: MapCamera,
    /// More than 1 zooms in.
    pub factor: f64,
    /// The point that stays where it is.
    pub x: f64,
    /// The point that stays where it is.
    pub y: f64,
    /// The canvas size.
    pub width: f64,
    /// The canvas size.
    pub height: f64,
}
