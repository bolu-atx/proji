//! The rank strip of the relation map (story 10.1): the open issues that can start now, the ones that
//! hold up the most open work, and the longest open chain of blockers in each epic. Pure: it reads a
//! built `MapGraph`. The relation map gives it every issue in scope (`shown.rs`). Ported from ghit's
//! `model/rank.rs` (its tests too); ghit's milestones are epics here. A loop of blockers counts each issue once and always ends.

use std::collections::{BTreeMap, HashSet};

use super::graph::{LinkKind, MapGraph, NodeState};

#[cfg(test)]
#[path = "rank_tests.rs"]
mod tests;

/// What the strip lists. Every number is a node index of the graph it was built from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ranking {
    /// Ready issues in a blocking relation: the ones that unblock the most first, then in node order.
    pub ready: Vec<usize>,
    /// Open issues that block at least one open issue, with how many open issues they block directly
    /// or through a chain: the most first, then in node order.
    pub bottlenecks: Vec<(usize, usize)>,
    /// The longest open chain of blockers of each epic, blocker first, by the epic's name. Only chains
    /// of two or more.
    pub critical: Vec<(String, Vec<usize>)>,
}

/// Ranks the open issues of `graph`. `epic_of[node]` names the epic of each node (or `None`). Done and
/// unknown issues never rank.
pub fn rank(graph: &MapGraph, epic_of: &[Option<String>]) -> Ranking {
    let blocks = open_blocks(graph);
    let unblocks: Vec<usize> = (0..graph.nodes.len()).map(|i| reach(&blocks, i)).collect();
    let in_relation: HashSet<usize> = graph
        .edges
        .iter()
        .flat_map(|edge| edge.kinds.iter())
        .filter(|kind| kind.kind == LinkKind::Blocks)
        .flat_map(|kind| [kind.from, kind.to])
        .collect();
    let mut ready: Vec<usize> = (0..graph.nodes.len())
        .filter(|&i| graph.nodes[i].state == NodeState::Ready && in_relation.contains(&i))
        .collect();
    ready.sort_by_key(|&i| (std::cmp::Reverse(unblocks[i]), i));
    let mut bottlenecks: Vec<(usize, usize)> = unblocks
        .iter()
        .copied()
        .enumerate()
        .filter(|&(_, count)| count > 0)
        .collect();
    bottlenecks.sort_by_key(|&(i, count)| (std::cmp::Reverse(count), i));
    let mut epics: BTreeMap<&str, HashSet<usize>> = BTreeMap::new();
    for (node, epic) in epic_of.iter().enumerate().take(graph.nodes.len()) {
        if let Some(epic) = epic
            && graph.nodes[node].state.is_open()
        {
            epics.entry(epic.as_str()).or_default().insert(node);
        }
    }
    let critical = epics
        .into_iter()
        .filter_map(|(epic, members)| {
            let chain = longest_chain(&blocks, &members);
            (chain.len() >= 2).then(|| (epic.to_owned(), chain))
        })
        .collect();
    Ranking {
        ready,
        bottlenecks,
        critical,
    }
}

/// Blocker links between open issues, as the issues each node blocks, sorted.
fn open_blocks(graph: &MapGraph) -> Vec<Vec<usize>> {
    let mut blocks = vec![vec![]; graph.nodes.len()];
    for kind in graph.edges.iter().flat_map(|edge| edge.kinds.iter()) {
        if kind.kind == LinkKind::Blocks
            && graph.nodes[kind.from].state.is_open()
            && graph.nodes[kind.to].state.is_open()
        {
            blocks[kind.from].push(kind.to);
        }
    }
    for list in &mut blocks {
        list.sort_unstable();
        list.dedup();
    }
    blocks
}

/// How many nodes `start` reaches along `blocks`, not counting itself.
fn reach(blocks: &[Vec<usize>], start: usize) -> usize {
    let mut seen = HashSet::from([start]);
    let mut queue = vec![start];
    while let Some(node) = queue.pop() {
        for &next in &blocks[node] {
            if seen.insert(next) {
                queue.push(next);
            }
        }
    }
    seen.len() - 1
}

/// The longest chain along `blocks` inside `members`, blocker first. A depth-first walk drops the
/// links that close a loop, so the rest has no loop and the longest chain is exact there. Ties go to
/// the lowest node index.
fn longest_chain(blocks: &[Vec<usize>], members: &HashSet<usize>) -> Vec<usize> {
    let mut roots: Vec<usize> = members.iter().copied().collect();
    roots.sort_unstable();
    // Walk state per node: 0 unseen, 1 on the walk, 2 done.
    let mut state = vec![0u8; blocks.len()];
    // The chain length from each done node, and its next node on that chain.
    let mut length = vec![0usize; blocks.len()];
    let mut next: Vec<Option<usize>> = vec![None; blocks.len()];
    for &root in &roots {
        if state[root] != 0 {
            continue;
        }
        state[root] = 1;
        let mut stack = vec![(root, 0usize)];
        while let Some(top) = stack.last_mut() {
            let (node, at) = *top;
            let children = &blocks[node];
            if let Some(&child) = children.get(at) {
                top.1 += 1;
                if members.contains(&child) && state[child] == 0 {
                    state[child] = 1;
                    stack.push((child, 0));
                }
                continue;
            }
            // Children done: links to nodes still on the walk close a loop and do not count.
            let best = children
                .iter()
                .copied()
                .filter(|&child| members.contains(&child) && state[child] == 2)
                .max_by_key(|&child| (length[child], std::cmp::Reverse(child)));
            length[node] = 1 + best.map_or(0, |child| length[child]);
            next[node] = best;
            state[node] = 2;
            stack.pop();
        }
    }
    let Some(start) = roots
        .iter()
        .copied()
        .max_by_key(|&i| (length[i], std::cmp::Reverse(i)))
    else {
        return vec![];
    };
    let mut chain = vec![start];
    let mut node = start;
    while let Some(after) = next[node] {
        chain.push(after);
        node = after;
    }
    chain
}
