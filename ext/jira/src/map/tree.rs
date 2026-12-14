//! How deep the relation map's tree goes (story 10.3, `Shift+P`): epic → story → subtask (subtasks in
//! rows under their story), epic → story (subtasks fold into their story, which counts them), or blocker
//! order only (no lanes and no rows). Pure: it reads a built `MapGraph` and the parent of each node.

use super::graph::{MapGraph, MapItem, MapLink, graph_of};

/// The three hierarchies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hierarchy {
    /// Epic lanes; a story's subtasks sit in rows under it. The default.
    Full,
    /// Epic lanes; subtasks fold into their story.
    Stories,
    /// No lanes: only the blocker depth places the nodes.
    Blockers,
}

impl Hierarchy {
    /// The saved name: `full`, `stories` or `blockers`. Anything else is `full`.
    pub fn parse(name: &str) -> Hierarchy {
        match name {
            "stories" => Hierarchy::Stories,
            "blockers" => Hierarchy::Blockers,
            _ => Hierarchy::Full,
        }
    }

    /// The saved name.
    pub fn name(self) -> &'static str {
        match self {
            Hierarchy::Full => "full",
            Hierarchy::Stories => "stories",
            Hierarchy::Blockers => "blockers",
        }
    }

    /// The hierarchy in words, for the header and the screen reader.
    pub fn words(self) -> &'static str {
        match self {
            Hierarchy::Full => "Full tree",
            Hierarchy::Stories => "No subtasks",
            Hierarchy::Blockers => "Blockers only",
        }
    }

    /// Epic lanes show.
    pub fn banded(self) -> bool {
        self != Hierarchy::Blockers
    }
}

/// The story each subtask sits under, by node index. `parent[n]` is the node of `n`'s parent, if it is
/// on the map, and `epic[n]` says whether `n` is an epic. A node whose parent is on the map and is not
/// an epic sits under the highest such ancestor, so a deep tree keeps one row per issue. A parent loop
/// ends the climb.
pub fn anchors(parent: &[Option<usize>], epic: &[bool]) -> Vec<Option<usize>> {
    (0..parent.len())
        .map(|n| {
            if epic[n] {
                return None;
            }
            let mut at = n;
            let mut steps = 0;
            while let Some(up) = parent[at].filter(|&p| !epic[p] && p != n) {
                at = up;
                steps += 1;
                if steps > parent.len() {
                    return None;
                }
            }
            (at != n).then_some(at)
        })
        .collect()
}

/// The graph with every anchored node folded into its anchor: links to it go to the anchor (a link
/// that then joins a node to itself drops), and each anchor counts its folded nodes.
pub fn fold(
    graph: &MapGraph,
    items: &[MapItem],
    anchor: &[Option<usize>],
) -> (MapGraph, Vec<usize>) {
    let to = |n: usize| anchor[n].unwrap_or(n);
    let links: Vec<MapLink> = graph
        .edges
        .iter()
        .flat_map(|edge| edge.kinds.iter())
        .map(|kind| MapLink {
            src: graph.nodes[to(kind.from)].item,
            dst: graph.nodes[to(kind.to)].item,
            kind: kind.kind,
            verb: kind.verb.clone(),
        })
        .filter(|link| link.src != link.dst)
        .collect();
    let drawn: Vec<&MapLink> = links.iter().collect();
    let chosen: Vec<usize> = (0..graph.nodes.len())
        .filter(|&n| anchor[n].is_none())
        .map(|n| graph.nodes[n].item)
        .collect();
    let folded = graph_of(items, &drawn, &chosen);
    let place: std::collections::HashMap<usize, usize> = folded
        .nodes
        .iter()
        .enumerate()
        .map(|(at, node)| (node.item, at))
        .collect();
    let mut counts = vec![0usize; folded.nodes.len()];
    for a in anchor.iter().flatten() {
        if let Some(&at) = place.get(&graph.nodes[*a].item) {
            counts[at] += 1;
        }
    }
    (folded, counts)
}
