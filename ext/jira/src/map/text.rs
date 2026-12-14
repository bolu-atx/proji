//! Every word of the relation map (stories 10.1 and 10.3), and the read that `prepare` answers: the
//! nodes with their cards, the edges with their curves, the lanes, the columns, the rank strip, the
//! node list's spoken names and the card of the selected node.

use std::collections::HashMap;

use crate::views::choices::FilterInfo;

use super::build::{CardFacts, Prepared};
use super::camera::{curve, cut};
use super::graph::{LinkKind, MapGraph, MapScope, NodeState};
use super::lanes::Lane;
use super::layered::{CARD_W, COLUMN_W, Placed, column_left};
use super::rank::Ranking;
use super::tree::Hierarchy;
use super::wire::{
    EdgeLook, MapCard, MapColumn, MapEdgeView, MapEmpty, MapLane, MapNodeView, MapRead, NodeKind,
    PillTone, StripChain, StripItem,
};

/// The most characters of an epic's name in a lane header.
const LANE_NAME: usize = 22;

/// A lane, with what its header shows.
pub struct LaneParts {
    /// The lane.
    pub lane: Lane,
    /// The epic's key, or empty.
    pub key: String,
    /// The epic's name, or `No epic`.
    pub name: String,
    /// The epic's issue ID, if it is on the map.
    pub head: Option<String>,
}

/// What a node is in the layout.
#[derive(Debug, Clone, Copy, Default)]
pub struct NodeParts {
    /// Its lane, as a place in the lanes.
    pub lane: usize,
    /// Its lane's epic: the header shows it.
    pub head: bool,
    /// A subtask in a row under its story.
    pub sub: bool,
    /// The subtasks folded into it.
    pub subtasks: usize,
}

/// Everything `read_of` needs.
pub struct Parts<'a> {
    /// The prepared number.
    pub id: u32,
    /// The saved revision.
    pub revision: u32,
    /// The project ID.
    pub project: Option<String>,
    /// The project's name.
    pub title: String,
    /// The scope that applies.
    pub scope: MapScope,
    /// The selected issue's key, if it is saved.
    pub center_key: Option<String>,
    /// The selected issue's ID (or the story it folds into), if it is on the map.
    pub center_id: Option<String>,
    /// The graph.
    pub graph: &'a MapGraph,
    /// Per node.
    pub ids: &'a [String],
    /// Per node.
    pub keys: &'a [String],
    /// Per node.
    pub titles: &'a [String],
    /// Per node.
    pub facts: &'a [CardFacts],
    /// Per node.
    pub nodes: &'a [NodeParts],
    /// The lanes, from top to bottom.
    pub lanes: &'a [LaneParts],
    /// The layout.
    pub placed: &'a Placed,
    /// The edge of each blocker link of the layout.
    pub block_edge: &'a [usize],
    /// The hierarchy.
    pub hierarchy: Hierarchy,
    /// The rank strip.
    pub ranking: &'a Ranking,
    /// The note about the first loop of blockers that the layout broke, if its broken link is drawn.
    pub loop_text: Option<String>,
    /// How many nodes the limit left out.
    pub more: usize,
    /// Nothing to draw.
    pub empty: Option<MapEmpty>,
    /// The filters.
    pub filters: FilterInfo,
}

fn kind_of(state: NodeState) -> NodeKind {
    match state {
        NodeState::Done => NodeKind::Done,
        NodeState::Blocked => NodeKind::Blocked,
        NodeState::Ready => NodeKind::Ready,
        NodeState::Other => NodeKind::Other,
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// The header of a column: `Start now`, `Next`, `Then +2`, … and `Done`.
pub fn column_label(column: usize, done: Option<usize>) -> String {
    match column {
        c if Some(c) == done => "Done".to_owned(),
        0 => "Start now".to_owned(),
        1 => "Next".to_owned(),
        c => format!("Then +{c}"),
    }
}

/// The note about a loop of blockers, from the keys of its units (the first is also the last).
pub fn loop_words(keys: &[&str]) -> String {
    format!("A loop of blockers: {}", keys.join(" → "))
}

/// How strong the pill of a node that blocks `n` open issues is.
pub fn pill_tone(n: usize) -> PillTone {
    match n {
        0..=2 => PillTone::Low,
        3..=5 => PillTone::Mid,
        _ => PillTone::High,
    }
}

/// A lane's counts, its part done in words, and its part done as a number.
fn lane_words(lane: &Lane) -> (String, String, f64) {
    let progress = if lane.issues == 0 {
        0.0
    } else {
        lane.done as f64 / lane.issues as f64
    };
    (
        format!(
            "{} · {} blocked",
            plural(lane.issues, "issue", "issues"),
            lane.blocked
        ),
        format!("{}% done", (progress * 100.0).round()),
        progress,
    )
}

/// The lanes, ready to draw.
fn lanes_of(parts: &Parts<'_>) -> Vec<MapLane> {
    parts
        .lanes
        .iter()
        .enumerate()
        .map(|(at, one)| {
            let (counts, done_text, progress) = lane_words(&one.lane);
            let summary = format!("{counts} · {done_text}");
            let title = format!("{} {}", one.key, one.name).trim().to_owned();
            MapLane {
                id: one.lane.id.clone(),
                head: one.head.clone(),
                key: one.key.clone(),
                name: cut(&one.name, LANE_NAME),
                spoken: format!(
                    "{title}. {}. {}.",
                    summary.replace(" · ", ", "),
                    if one.lane.open { "Open" } else { "Folded" }
                ),
                counts,
                done_text,
                progress,
                summary,
                open: one.lane.open,
                top: parts.placed.lane_top.get(at).copied().unwrap_or(0.0),
                height: parts.placed.lane_height.get(at).copied().unwrap_or(0.0),
            }
        })
        .collect()
}

/// The edges of the map, ready to draw, with their curves.
fn edges_of(parts: &Parts<'_>, nodes: &[MapNodeView]) -> Vec<MapEdgeView> {
    let graph = parts.graph;
    let mut broken = vec![false; graph.edges.len()];
    let mut critical = vec![false; graph.edges.len()];
    for (link, &edge) in parts.block_edge.iter().enumerate() {
        broken[edge] |= parts.placed.broken.get(link).copied().unwrap_or(false);
        critical[edge] |= parts.placed.critical.get(link).copied().unwrap_or(false);
    }
    let path = |from: usize, to: usize| {
        let (a, b) = (&nodes[from], &nodes[to]);
        if a.head || b.head || a.w <= 0.0 || b.w <= 0.0 {
            Vec::new()
        } else {
            curve((a.x, a.y, a.w), (b.x, b.y, b.w)).to_vec()
        }
    };
    graph
        .edges
        .iter()
        .enumerate()
        .map(|(at, edge)| {
            let words = graph.relation(at, |n| parts.keys[n].clone());
            let place = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
            let (from, to, look, arrow_to, arrow_from) = match edge.blocks() {
                Some(first) => {
                    let back = edge
                        .kinds
                        .iter()
                        .any(|k| k.kind == LinkKind::Blocks && k.from == first.to);
                    (first.from, first.to, EdgeLook::Blocks, true, back)
                }
                None => {
                    let parent = edge.kinds.iter().find(|k| k.kind == LinkKind::Parent);
                    let (from, to) = parent.map_or((edge.a, edge.b), |k| (k.from, k.to));
                    let look = if parent.is_some() {
                        EdgeLook::Parent
                    } else {
                        EdgeLook::Other
                    };
                    (from, to, look, false, false)
                }
            };
            MapEdgeView {
                from: place(from),
                to: place(to),
                look,
                arrow_to,
                arrow_from,
                words,
                path: path(from, to),
                broken: broken[at],
                critical: critical[at],
            }
        })
        .collect()
}

/// The spoken name of a node in the node list.
fn spoken_of(view: &MapNodeView, column: &str, links: usize) -> String {
    let place = if view.head {
        "The epic of its lane".to_owned()
    } else {
        column.to_owned()
    };
    let blocks = if view.blocks > 0 {
        format!(
            " Blocks {}.",
            plural(view.blocks as usize, "open issue", "open issues")
        )
    } else {
        String::new()
    };
    let subtasks = view
        .subtasks
        .as_ref()
        .map_or(String::new(), |s| format!(" {s}."));
    format!(
        "{} {}. {}. {place}.{blocks}{subtasks} {}.",
        view.key,
        view.title,
        view.state_word,
        plural(links, "link", "links")
    )
}

/// The read of a built map.
pub fn read_of(parts: Parts<'_>) -> MapRead {
    let graph = parts.graph;
    let keys = parts.keys;
    let placed = parts.placed;
    let blocks_of: HashMap<usize, usize> = parts.ranking.bottlenecks.iter().copied().collect();
    let columns: Vec<MapColumn> = (0..placed.columns)
        .map(|c| MapColumn {
            left: column_left(c),
            right: column_left(c) + CARD_W,
            guide: column_left(c) - (COLUMN_W - CARD_W) / 2.0,
            label: column_label(c, placed.done_column),
        })
        .collect();
    let mut nodes: Vec<MapNodeView> = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(n, node)| {
            let shape = parts.nodes[n];
            let blocks = blocks_of.get(&n).copied().unwrap_or(0);
            let facts = &parts.facts[n];
            MapNodeView {
                id: parts.ids[n].clone(),
                key: keys[n].clone(),
                title: parts.titles[n].clone(),
                state: kind_of(node.state),
                state_word: node.state.word().to_owned(),
                x: placed.x[n],
                y: placed.y[n],
                w: placed.w[n],
                h: placed.h[n],
                lane: parts
                    .lanes
                    .get(shape.lane)
                    .map_or_else(String::new, |l| l.lane.id.clone()),
                column: u32::try_from(placed.column[n]).unwrap_or(0),
                sub: shape.sub,
                head: shape.head,
                initials: facts.initials.clone(),
                avatar: facts.avatar,
                blocks: u32::try_from(blocks).unwrap_or(u32::MAX),
                pill: (blocks > 0).then(|| format!("blocks {blocks}")),
                pill_tone: pill_tone(blocks),
                critical: placed.critical_nodes[n],
                subtasks: (shape.subtasks > 0)
                    .then(|| plural(shape.subtasks, "subtask", "subtasks")),
                spoken: String::new(),
                pulls: facts.pulls.clone(),
            }
        })
        .collect();
    for (n, view) in nodes.iter_mut().enumerate() {
        let column = columns
            .get(view.column as usize)
            .map_or("", |c| c.label.as_str());
        view.spoken = spoken_of(view, column, graph.edges_of(n).len());
    }
    let item = |n: usize, extra: String| StripItem {
        id: parts.ids[n].clone(),
        text: format!("{} {}{extra}", keys[n], parts.titles[n]),
    };
    let ready: Vec<StripItem> = parts
        .ranking
        .ready
        .iter()
        .map(|&n| item(n, String::new()))
        .collect();
    let bottlenecks: Vec<StripItem> = parts
        .ranking
        .bottlenecks
        .iter()
        .map(|&(n, count)| {
            item(
                n,
                format!(" · blocks {}", plural(count, "open issue", "open issues")),
            )
        })
        .collect();
    let chains = parts
        .ranking
        .critical
        .iter()
        .map(|(epic, chain)| StripChain {
            title: epic.clone(),
            text: chain
                .iter()
                .map(|&n| keys[n].as_str())
                .collect::<Vec<_>>()
                .join(" → "),
            ids: chain.iter().map(|&n| parts.ids[n].clone()).collect(),
        })
        .collect();
    let strip = ready
        .iter()
        .chain(&bottlenecks)
        .map(|i| i.id.clone())
        .collect();
    let alone = match (&parts.center_id, parts.scope) {
        (Some(_), MapScope::Group) if graph.nodes.len() == 1 && graph.edges.is_empty() => {
            Some(format!(
                "{} has no parent, child, blocker or other link to show. Switch to the project to see the others.",
                parts.center_key.clone().unwrap_or_default()
            ))
        }
        _ => None,
    };
    let (scope, scope_text) = match (parts.scope, &parts.center_key) {
        (MapScope::Group, Some(key)) => ("group", format!("Connected to {key}")),
        _ => (
            "project",
            if parts.title.is_empty() {
                "All saved issues".to_owned()
            } else {
                format!("Project {}", parts.title)
            },
        ),
    };
    let edges = edges_of(&parts, &nodes);
    MapRead {
        prepared: parts.id,
        revision: parts.revision,
        project: parts.project.clone(),
        title: parts.title.clone(),
        scope: scope.to_owned(),
        scope_text,
        count_text: format!(
            "{}, {}",
            plural(nodes.len(), "issue", "issues"),
            plural(graph.edges.len(), "link", "links")
        ),
        more_text: (parts.more > 0).then(|| {
            format!(
                "{} not shown. The map shows at most {} issues in open lanes, nearest to the centre first.",
                plural(parts.more, "more issue is", "more issues are"),
                super::build::MAX_NODES
            )
        }),
        alone_text: alone,
        loop_text: parts.loop_text.clone(),
        empty: parts.empty.clone(),
        center: parts.center_id.clone(),
        hierarchy: parts.hierarchy.name().to_owned(),
        hierarchy_text: parts.hierarchy.words().to_owned(),
        banded: parts.hierarchy.banded(),
        lanes: if parts.hierarchy.banded() {
            lanes_of(&parts)
        } else {
            Vec::new()
        },
        columns,
        edges,
        nodes,
        ready,
        bottlenecks,
        chains,
        strip,
        ready_none: "Nothing is ready: no open issue in a blocker link can start now.".to_owned(),
        bottlenecks_none: "No issue blocks open work.".to_owned(),
        filters: parts.filters,
    }
}

/// The card of node `n`: key, title, status, state, column, epic, assignee and every edge in words.
pub fn card(prepared: &Prepared, n: usize) -> MapCard {
    let facts = &prepared.facts[n];
    let state = prepared.graph.nodes[n].state.word();
    let mut lines = vec![
        format!("Status: {}", facts.status),
        format!("State: {state}"),
    ];
    if let Some(view) = prepared.read.nodes.get(n).filter(|v| !v.head)
        && let Some(column) = prepared.read.columns.get(view.column as usize)
    {
        lines.push(format!("Column: {}", column.label));
    }
    lines.push(format!("Epic: {}", facts.epic));
    lines.push(format!("Assignee: {}", facts.assignee));
    let links: Vec<String> = prepared
        .graph
        .edges_of(n)
        .into_iter()
        .map(|e| prepared.graph.relation(e, |m| prepared.keys[m].clone()))
        .collect();
    let link_words = if links.is_empty() {
        "No links on the map.".to_owned()
    } else {
        format!("{}.", links.join(". "))
    };
    let pulls = facts
        .pulls
        .as_ref()
        .map_or(String::new(), |mark| format!(" {}.", mark.tip));
    MapCard {
        id: prepared.ids[n].clone(),
        key: prepared.keys[n].clone(),
        title: prepared.titles[n].clone(),
        spoken: format!(
            "{} {}. {}.{pulls} {}",
            prepared.keys[n],
            prepared.titles[n],
            lines.join(". "),
            link_words,
        ),
        lines,
        links,
        pulls: facts.pulls.clone(),
    }
}
