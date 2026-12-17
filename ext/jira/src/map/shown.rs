//! The part of the relation map that shows (story 10.3). The layout's rules (columns, broken loops, the
//! critical path) and the rank strip (pills, ready work, bottlenecks, chains) run on every node in
//! scope, so a folded lane or the node limit never changes them. This file takes those answers, made for
//! the whole graph, to the graph that shows: a node keeps its column, a link keeps its broken or critical
//! mark, and a strip row stays only if its issues show.

use std::collections::HashMap;

use super::graph::{LinkKind, MapGraph};
use super::layered::Placed;
use super::rank::Ranking;
use super::text::NodeParts;

/// The blocker links of a graph, from the blocker to the blocked node, and the edge of each.
pub fn blocker_links(graph: &MapGraph) -> (Vec<(usize, usize)>, Vec<usize>) {
    let mut blocks = Vec::new();
    let mut block_edge = Vec::new();
    for (e, edge) in graph.edges.iter().enumerate() {
        for kind in edge.kinds.iter().filter(|k| k.kind == LinkKind::Blocks) {
            blocks.push((kind.from, kind.to));
            block_edge.push(e);
        }
    }
    (blocks, block_edge)
}

/// What the shown graph gets.
pub struct Shown {
    pub nodes: Vec<NodeParts>,
    pub placed: Placed,
    /// The edge of each blocker link of `placed`.
    pub block_edge: Vec<usize>,
    pub ranking: Ranking,
}

/// Takes the answers for `full` (its node parts, layout, blocker links and ranking) to `shown`, whose
/// nodes are some of `full`'s, in the same order.
pub fn project(
    full: &MapGraph,
    shown: &MapGraph,
    parts: &[NodeParts],
    placed: &Placed,
    full_blocks: &[(usize, usize)],
    ranking: &Ranking,
) -> Shown {
    let at_full: HashMap<usize, usize> = full
        .nodes
        .iter()
        .enumerate()
        .map(|(f, node)| (node.item, f))
        .collect();
    let to_full: Vec<usize> = shown.nodes.iter().map(|n| at_full[&n.item]).collect();
    let to_shown: HashMap<usize, usize> =
        to_full.iter().enumerate().map(|(n, &f)| (f, n)).collect();
    let link_at: HashMap<(usize, usize), usize> = full_blocks
        .iter()
        .enumerate()
        .map(|(link, &pair)| (pair, link))
        .collect();
    let (blocks, block_edge) = blocker_links(shown);
    let full_link = |&(a, b): &(usize, usize)| link_at.get(&(to_full[a], to_full[b])).copied();
    let per_node = |values: &[f64]| to_full.iter().map(|&f| values[f]).collect::<Vec<_>>();
    let mark = |marks: &[bool]| {
        blocks
            .iter()
            .map(|pair| full_link(pair).is_some_and(|link| marks[link]))
            .collect::<Vec<_>>()
    };
    let moved = Placed {
        x: per_node(&placed.x),
        y: per_node(&placed.y),
        w: per_node(&placed.w),
        h: per_node(&placed.h),
        column: to_full.iter().map(|&f| placed.column[f]).collect(),
        columns: placed.columns,
        done_column: placed.done_column,
        lane_top: placed.lane_top.clone(),
        lane_height: placed.lane_height.clone(),
        broken: mark(&placed.broken),
        critical: mark(&placed.critical),
        critical_nodes: to_full.iter().map(|&f| placed.critical_nodes[f]).collect(),
        loops: Vec::new(),
    };
    let one = |f: &usize| to_shown.get(f).copied();
    let ranking = Ranking {
        ready: ranking.ready.iter().filter_map(one).collect(),
        bottlenecks: ranking
            .bottlenecks
            .iter()
            .filter_map(|(f, count)| Some((one(f)?, *count)))
            .collect(),
        critical: ranking
            .critical
            .iter()
            .filter_map(|(epic, chain)| {
                let chain: Option<Vec<usize>> = chain.iter().map(one).collect();
                Some((epic.clone(), chain?))
            })
            .collect(),
    };
    Shown {
        nodes: to_full.iter().map(|&f| parts[f]).collect(),
        placed: moved,
        block_edge,
        ranking,
    }
}
