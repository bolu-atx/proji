//! Every word of the relation map (story 10.1): the read that `prepare` answers, the node list's
//! spoken names, the rank strip, and the card of the selected node.

use crate::views::choices::FilterInfo;

use super::build::Prepared;
use super::graph::{LinkKind, MapGraph, MapScope, NodeState, blocker_loop};
use super::physics::Layout;
use super::rank::Ranking;
use super::wire::{
    EdgeLook, MapCard, MapEdgeView, MapEmpty, MapNodeView, MapRead, NodeKind, StripChain, StripItem,
};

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
    /// The selected issue's ID, if it is on the map.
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
    pub facts: &'a [crate::map::build::CardFacts],
    /// The settled layout, one body per node.
    pub layout: &'a Layout,
    /// The rank strip.
    pub ranking: &'a Ranking,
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

/// The edges of the map, ready to draw.
fn edges_of(graph: &MapGraph, keys: &[String]) -> Vec<MapEdgeView> {
    graph
        .edges
        .iter()
        .enumerate()
        .map(|(at, edge)| {
            let words = graph.relation(at, |n| keys[n].clone());
            let place = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
            match edge.blocks() {
                Some(first) => {
                    let back = edge
                        .kinds
                        .iter()
                        .any(|k| k.kind == LinkKind::Blocks && k.from == first.to);
                    MapEdgeView {
                        from: place(first.from),
                        to: place(first.to),
                        look: EdgeLook::Blocks,
                        arrow_to: true,
                        arrow_from: back,
                        words,
                    }
                }
                None => {
                    let parent = edge.kinds.iter().find(|k| k.kind == LinkKind::Parent);
                    let (from, to) = parent.map_or((edge.a, edge.b), |k| (k.from, k.to));
                    MapEdgeView {
                        from: place(from),
                        to: place(to),
                        look: if parent.is_some() {
                            EdgeLook::Parent
                        } else {
                            EdgeLook::Other
                        },
                        arrow_to: false,
                        arrow_from: false,
                        words,
                    }
                }
            }
        })
        .collect()
}

/// The spoken name of a node in the node list.
fn spoken_of(key: &str, title: &str, state: NodeState, links: usize, pinned: bool) -> String {
    format!(
        "{key} {title}. {}. {}.{}",
        state.word(),
        plural(links, "link", "links"),
        if pinned { " Pinned." } else { "" }
    )
}

/// Puts the layout's positions and pins into the read, after a pin or a new settle.
pub fn refresh_positions(prepared: &mut Prepared) {
    let bodies = prepared.layout.bodies().to_vec();
    for (n, view) in prepared.read.nodes.iter_mut().enumerate() {
        if let Some(body) = bodies.get(n) {
            view.x = body.x;
            view.y = body.y;
            view.pinned = body.pinned;
        }
        let links = prepared.graph.edges_of(n).len();
        view.spoken = spoken_of(
            &view.key,
            &view.title,
            prepared.graph.nodes[n].state,
            links,
            view.pinned,
        );
    }
}

/// The read of a built map.
pub fn read_of(parts: Parts<'_>) -> MapRead {
    let graph = parts.graph;
    let keys = parts.keys;
    let link_count = graph.edges.len();
    let bodies = parts.layout.bodies();
    let nodes: Vec<MapNodeView> = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(n, node)| {
            let (x, y, pinned) = bodies
                .get(n)
                .map_or((0.0, 0.0, false), |b| (b.x, b.y, b.pinned));
            let spoken = spoken_of(
                &keys[n],
                &parts.titles[n],
                node.state,
                graph.edges_of(n).len(),
                pinned,
            );
            MapNodeView {
                id: parts.ids[n].clone(),
                key: keys[n].clone(),
                title: parts.titles[n].clone(),
                state: kind_of(node.state),
                state_word: node.state.word().to_owned(),
                x,
                y,
                pinned,
                spoken,
                pulls: parts.facts[n].pulls.clone(),
            }
        })
        .collect();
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
    let loop_text = blocker_loop(graph).map(|cycle| {
        format!(
            "A loop of blockers: {}",
            cycle
                .iter()
                .map(|&n| keys[n].as_str())
                .collect::<Vec<_>>()
                .join(" → ")
        )
    });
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
    MapRead {
        prepared: parts.id,
        revision: parts.revision,
        project: parts.project,
        title: parts.title,
        scope: scope.to_owned(),
        scope_text,
        count_text: format!(
            "{}, {}",
            plural(nodes.len(), "issue", "issues"),
            plural(link_count, "link", "links")
        ),
        more_text: (parts.more > 0).then(|| {
            format!(
                "{} not shown. The map shows at most {} issues, nearest to the centre first.",
                plural(parts.more, "more issue is", "more issues are"),
                super::build::MAX_NODES
            )
        }),
        alone_text: alone,
        loop_text,
        empty: parts.empty,
        center: parts.center_id,
        nodes,
        edges: edges_of(graph, keys),
        ready,
        bottlenecks,
        chains,
        strip,
        ready_none: "Nothing is ready: no open issue in a blocker link can start now.".to_owned(),
        bottlenecks_none: "No issue blocks open work.".to_owned(),
        filters: parts.filters,
    }
}

/// The card of node `n`: key, title, status, state, epic, assignee and every edge in words.
pub fn card(prepared: &Prepared, n: usize) -> MapCard {
    let facts = &prepared.facts[n];
    let state = prepared.graph.nodes[n].state.word();
    let lines = vec![
        format!("Status: {}", facts.status),
        format!("State: {state}"),
        format!("Epic: {}", facts.epic),
        format!("Assignee: {}", facts.assignee),
    ];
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
    let pinned = prepared.layout.bodies().get(n).is_some_and(|b| b.pinned);
    let pulls = facts
        .pulls
        .as_ref()
        .map_or(String::new(), |mark| format!(" {}.", mark.tip));
    MapCard {
        id: prepared.ids[n].clone(),
        key: prepared.keys[n].clone(),
        title: prepared.titles[n].clone(),
        spoken: format!(
            "{} {}. {}.{pulls} {}{}",
            prepared.keys[n],
            prepared.titles[n],
            lines.join(". "),
            link_words,
            if pinned { " Pinned." } else { "" }
        ),
        lines,
        links,
        pulls: facts.pulls.clone(),
    }
}
