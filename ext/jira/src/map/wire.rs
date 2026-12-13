//! What crosses between the relation map and TSX (stories 10.1 and 10.2). TSX sends choices, a camera and canvas
//! points; Rust sends positions, states, words, label texts with their box widths, and hit tests.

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
    /// The world position.
    pub x: f64,
    /// The world position.
    pub y: f64,
    /// True if a person pinned it.
    pub pinned: bool,
    /// What a screen reader says for it in the node list.
    pub spoken: String,
    /// The pull request marker (story 6.11): a dot in its color on the node, when it has a label.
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

/// The label of every node at a zoom, and its box.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct MapLabels {
    /// The prepared map is not the current one: prepare again.
    pub stale: bool,
    /// `title`, `key` or `dot`. TSX asks again only when the zoom changes.
    pub level: String,
    /// The text of each node, in the order of `nodes`. Empty for a dot.
    pub texts: Vec<String>,
    /// The width of each node's box, in points. 0 for a dot.
    pub widths: Vec<f64>,
    /// The height of a box, in points.
    pub height: f64,
    /// The points per world unit at this zoom.
    pub scale: f64,
}

/// A point on the canvas, for a hit test or a pin.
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
    /// The places in `nodes` of the selected node's chain of blockers.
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

/// A node dropped at a canvas point: it moves there and is pinned.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct PinRequest {
    /// The prepared map, the camera and the canvas point.
    pub at: HitRequest,
    /// The issue ID of the node.
    pub id: String,
}

/// A node to unpin.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct UnpinRequest {
    /// The prepared map.
    pub prepared: u32,
    /// The issue ID of the node.
    pub id: String,
}

/// A value of the layout that the dialog tunes (story 10.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum MapParam {
    /// How hard every pair of issues pushes apart.
    Repulsion,
    /// The length a link pulls toward.
    SpringLength,
    /// How hard a link pulls.
    SpringStrength,
    /// The pull toward the middle.
    Gravity,
    /// The side where blocked issues go: off, left, up, right or down.
    Growth,
    /// How hard a blocker link pushes the blocked issue to that side.
    GrowthStrength,
    /// How much speed each step keeps.
    Damping,
}

/// One row of the layout dialog.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct MapTuningRow {
    /// The value.
    pub param: MapParam,
    /// Its name: `Repulsion`.
    pub label: String,
    /// The value now: `60`, `0.08`, `Right`.
    pub value: String,
    /// The range: `0 to 300`, `Off, Left, Up, Right or Down`.
    pub range: String,
    /// It is at the bottom of its range: a step down does nothing.
    pub at_min: bool,
    /// It is at the top of its range: a step up does nothing.
    pub at_max: bool,
}

/// The layout dialog: every value, and the text to save.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct MapTuning {
    /// The rows, in order.
    pub rows: Vec<MapTuningRow>,
    /// The values as text for `Storage` (`map.layout`). Rust reads it back with `loadLayout`.
    pub saved: String,
    /// Every value is its default.
    pub defaults: bool,
}

/// A change in the layout dialog.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct TuneRequest {
    /// The value to step, or `null` to reset every value to its default.
    pub param: Option<MapParam>,
    /// How many steps: 1 up, -1 down. The growth direction goes round.
    pub steps: i32,
}
