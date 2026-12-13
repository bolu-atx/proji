//! The relation map's graph (story 10.1): saved issues as nodes, parents, blockers and other links as
//! edges. Pure: plain items and links in, a graph out. Ported from ghit's `model/graph.rs` (its tests
//! too), without its GitHub parts: no pull requests, no `Closes` links and no milestone hubs.
//!
//! - One edge per PAIR of nodes, whatever the direction, holds every kind that joins them, each with its
//!   own direction ("APP-1 blocks APP-2", "APP-2 is the parent of APP-1").
//! - The group scope walks every drawn link, either way, from the selected issue, with no hop limit.
//!   With no selected issue, the project scope applies.
//! - A done issue hides, unless it blocks an open issue in scope, it is the selected issue, or the
//!   `closed` choice shows every done issue.
//! - A filter (labels, epics) decides `MapItem::kept`. The selected issue always shows.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::physics::EdgeStyle;

#[cfg(test)]
#[path = "graph_tests.rs"]
mod tests;

/// What a link means. The order is the order an edge lists its kinds in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LinkKind {
    /// `src` blocks `dst`.
    Blocks,
    /// `src` is the parent of `dst`.
    Parent,
    /// Any other Jira link. It has no direction on the map.
    Other,
}

/// How a node reads on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeState {
    /// Jira's status category is done.
    Done,
    /// Not done, and an open blocker holds it back (the list's blocked marker).
    Blocked,
    /// Known to be open, and no blocker is open or unknown.
    Ready,
    /// Anything else: an unknown status, or a blocker that may be open.
    Other,
}

impl NodeState {
    /// The state in a word, for cards and spoken names.
    pub fn word(self) -> &'static str {
        match self {
            NodeState::Done => "Done",
            NodeState::Blocked => "Blocked",
            NodeState::Ready => "Ready",
            NodeState::Other => "Not known",
        }
    }

    /// Open work: blocked or ready.
    pub fn is_open(self) -> bool {
        matches!(self, NodeState::Blocked | NodeState::Ready)
    }
}

/// One saved issue, as the map needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct MapItem {
    /// Jira's issue ID.
    pub id: String,
    /// The issue key.
    pub key: String,
    /// The title.
    pub title: String,
    /// What the node shows.
    pub state: NodeState,
    /// True if the issue passes the label and epic filters.
    pub kept: bool,
    /// True if the issue is in the project of the map.
    pub in_project: bool,
}

/// One link between two items, by their place in the item list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapLink {
    /// Where it starts: the blocker, the parent, or the issue whose link it is.
    pub src: usize,
    /// Where it ends.
    pub dst: usize,
    /// What it means.
    pub kind: LinkKind,
    /// Its words from `src`'s side, such as `relates to`. Blocks and parents have fixed words.
    pub verb: String,
}

/// Which items the map shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MapScope {
    /// The connected group of the selected issue.
    #[default]
    Group,
    /// Every issue of the project.
    Project,
}

/// What the map draws, apart from the label and epic filters (`MapItem::kept`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapFilter {
    /// The group or the project.
    pub scope: MapScope,
    /// Every done issue in scope shows, not only the ones that block open work.
    pub closed: bool,
    /// Blocker links draw.
    pub blocks: bool,
    /// Parent links draw.
    pub parents: bool,
    /// Other links draw.
    pub others: bool,
}

impl Default for MapFilter {
    fn default() -> Self {
        MapFilter {
            scope: MapScope::default(),
            closed: false,
            blocks: true,
            parents: true,
            others: true,
        }
    }
}

impl MapFilter {
    /// Links of `kind` draw.
    pub fn draws(&self, kind: LinkKind) -> bool {
        match kind {
            LinkKind::Blocks => self.blocks,
            LinkKind::Parent => self.parents,
            LinkKind::Other => self.others,
        }
    }
}

/// One node of the built map.
#[derive(Clone, Debug, PartialEq)]
pub struct MapNode {
    /// The item it shows, by its place in the item list.
    pub item: usize,
    /// What it shows.
    pub state: NodeState,
}

/// One kind of link on an edge, with its direction as node indexes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EdgeKind {
    /// What it means.
    pub kind: LinkKind,
    /// The node it starts at.
    pub from: usize,
    /// The node it ends at.
    pub to: usize,
    /// Its words from `from`'s side.
    pub verb: String,
}

/// One edge: a pair of nodes (`a < b`) and every kind that joins them.
#[derive(Clone, Debug, PartialEq)]
pub struct MapEdge {
    /// The lower node index.
    pub a: usize,
    /// The higher node index.
    pub b: usize,
    /// Every kind, in `LinkKind` order, then by direction.
    pub kinds: Vec<EdgeKind>,
}

impl MapEdge {
    /// The first blocks kind, if any: the edge then pulls its blocked end ahead.
    pub fn blocks(&self) -> Option<&EdgeKind> {
        self.kinds.iter().find(|k| k.kind == LinkKind::Blocks)
    }

    /// How the edge pulls, and from which end to which (`Directed` runs from blocker to blocked).
    pub fn spring(&self) -> (usize, usize, EdgeStyle) {
        if let Some(kind) = self.blocks() {
            return (kind.from, kind.to, EdgeStyle::Directed);
        }
        let style = if self.kinds.iter().any(|k| k.kind == LinkKind::Parent) {
            EdgeStyle::Link
        } else {
            EdgeStyle::Relates
        };
        (self.a, self.b, style)
    }
}

/// The built map: nodes in item order, then edges in pair order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapGraph {
    /// The nodes.
    pub nodes: Vec<MapNode>,
    /// The edges.
    pub edges: Vec<MapEdge>,
}

impl MapGraph {
    /// Indexes of the edges that touch node `index`, in edge order.
    pub fn edges_of(&self, index: usize) -> Vec<usize> {
        (0..self.edges.len())
            .filter(|&e| self.edges[e].a == index || self.edges[e].b == index)
            .collect()
    }

    /// Every node that blocks `index`, directly or through a chain of drawn blocker links. A loop ends.
    pub fn blockers_of(&self, index: usize) -> HashSet<usize> {
        let mut found = HashSet::new();
        let mut queue = vec![index];
        while let Some(node) = queue.pop() {
            for edge in &self.edges {
                for kind in &edge.kinds {
                    if kind.kind == LinkKind::Blocks
                        && kind.to == node
                        && kind.from != index
                        && found.insert(kind.from)
                    {
                        queue.push(kind.from);
                    }
                }
            }
        }
        found
    }

    /// Edge `edge` in words, with the keys that `key` gives: "APP-16 blocks APP-17", "APP-3 blocks and is
    /// the parent of APP-8", "APP-1 relates to APP-2; APP-2 blocks APP-1".
    pub fn relation(&self, edge: usize, key: impl Fn(usize) -> String) -> String {
        let Some(edge) = self.edges.get(edge) else {
            return String::new();
        };
        let mut parts: Vec<String> = Vec::new();
        for (from, to) in [(edge.a, edge.b), (edge.b, edge.a)] {
            let verbs: Vec<&str> = edge
                .kinds
                .iter()
                .filter(|k| k.from == from && k.to == to)
                .map(|k| match k.kind {
                    LinkKind::Blocks => "blocks",
                    LinkKind::Parent => "is the parent of",
                    LinkKind::Other => k.verb.as_str(),
                })
                .collect();
            if !verbs.is_empty() {
                parts.push(format!("{} {} {}", key(from), verbs.join(" and "), key(to)));
            }
        }
        parts.join("; ")
    }
}

/// Builds the map. `center` is the selected issue: the group scope walks drawn links out from it, and
/// it always shows. With no center the group scope shows the project. Links to an item that is not in
/// `items` were dropped by the caller; a link from an item to itself drops here.
pub fn build_map(
    items: &[MapItem],
    links: &[MapLink],
    center: Option<usize>,
    filter: &MapFilter,
) -> MapGraph {
    let valid =
        |link: &&MapLink| link.src != link.dst && link.src < items.len() && link.dst < items.len();
    let kept = |n: usize| Some(n) == center || items[n].kept;
    let drawn: Vec<&MapLink> = links
        .iter()
        .filter(valid)
        .filter(|link| filter.draws(link.kind) && kept(link.src) && kept(link.dst))
        .collect();
    let in_scope: HashSet<usize> = match (filter.scope, center) {
        (MapScope::Group, Some(center)) if center < items.len() => component(&drawn, center),
        (MapScope::Group, Some(_)) => HashSet::new(),
        _ => (0..items.len())
            .filter(|&n| (items[n].in_project && kept(n)) || Some(n) == center)
            .collect(),
    };
    let open = |n: usize| items[n].state != NodeState::Done;
    let blocks_open: HashSet<usize> = drawn
        .iter()
        .filter(|link| {
            link.kind == LinkKind::Blocks && in_scope.contains(&link.dst) && open(link.dst)
        })
        .map(|link| link.src)
        .collect();
    let visible =
        |n: usize| open(n) || filter.closed || Some(n) == center || blocks_open.contains(&n);
    let mut chosen: Vec<usize> = in_scope.into_iter().filter(|&n| visible(n)).collect();
    chosen.sort_unstable();
    graph_of(items, &drawn, &chosen)
}

/// The graph of the chosen items (sorted), with the drawn links between them.
pub fn graph_of(items: &[MapItem], drawn: &[&MapLink], chosen: &[usize]) -> MapGraph {
    let index: HashMap<usize, usize> = chosen.iter().enumerate().map(|(i, &n)| (n, i)).collect();
    let nodes = chosen
        .iter()
        .map(|&n| MapNode {
            item: n,
            state: items[n].state,
        })
        .collect();
    let mut pairs: BTreeMap<(usize, usize), Vec<EdgeKind>> = BTreeMap::new();
    for link in drawn {
        if let (Some(&from), Some(&to)) = (index.get(&link.src), index.get(&link.dst)) {
            pairs
                .entry((from.min(to), from.max(to)))
                .or_default()
                .push(EdgeKind {
                    kind: link.kind,
                    from,
                    to,
                    verb: link.verb.clone(),
                });
        }
    }
    let edges = pairs
        .into_iter()
        .map(|((a, b), mut kinds)| {
            kinds.sort_by(|x, y| (x.kind, &x.verb, x.from).cmp(&(y.kind, &y.verb, y.from)));
            // An undirected kind stored on both ends (or twice) counts once.
            kinds.dedup_by(|x, y| {
                x.kind == y.kind
                    && x.verb == y.verb
                    && (x.from == y.from || x.kind == LinkKind::Other)
            });
            MapEdge { a, b, kinds }
        })
        .collect();
    MapGraph { nodes, edges }
}

/// The graph with only the nodes in `keep` (node indexes, any order), re-indexed in node order, with
/// the edges between them.
pub fn keep_nodes(graph: &MapGraph, keep: &[usize]) -> MapGraph {
    let mut kept: Vec<usize> = keep
        .iter()
        .copied()
        .filter(|&n| n < graph.nodes.len())
        .collect();
    kept.sort_unstable();
    kept.dedup();
    let index: HashMap<usize, usize> = kept.iter().enumerate().map(|(i, &n)| (n, i)).collect();
    let nodes = kept.iter().map(|&n| graph.nodes[n].clone()).collect();
    let edges = graph
        .edges
        .iter()
        .filter_map(|edge| {
            let (a, b) = (*index.get(&edge.a)?, *index.get(&edge.b)?);
            let kinds = edge
                .kinds
                .iter()
                .map(|k| EdgeKind {
                    kind: k.kind,
                    from: index[&k.from],
                    to: index[&k.to],
                    verb: k.verb.clone(),
                })
                .collect();
            Some(MapEdge { a, b, kinds })
        })
        .collect();
    MapGraph { nodes, edges }
}

/// Items linked to `seed` through any chain of links, either way. The seed is in it.
fn component(links: &[&MapLink], seed: usize) -> HashSet<usize> {
    let mut neighbors: HashMap<usize, Vec<usize>> = HashMap::new();
    for link in links {
        neighbors.entry(link.src).or_default().push(link.dst);
        neighbors.entry(link.dst).or_default().push(link.src);
    }
    let mut seen = HashSet::from([seed]);
    let mut queue = vec![seed];
    while let Some(node) = queue.pop() {
        for &next in neighbors.get(&node).into_iter().flatten() {
            if seen.insert(next) {
                queue.push(next);
            }
        }
    }
    seen
}

/// Hops from `start` to every node along any edge, either way. `None` for a node it cannot reach.
pub fn hops_from(graph: &MapGraph, start: usize) -> Vec<Option<usize>> {
    let mut neighbors = vec![Vec::new(); graph.nodes.len()];
    for edge in &graph.edges {
        neighbors[edge.a].push(edge.b);
        neighbors[edge.b].push(edge.a);
    }
    let mut hops = vec![None; graph.nodes.len()];
    if start >= hops.len() {
        return hops;
    }
    hops[start] = Some(0);
    let mut queue = std::collections::VecDeque::from([start]);
    while let Some(node) = queue.pop_front() {
        let next_hops = hops[node].map(|h| h + 1);
        for &next in &neighbors[node] {
            if hops[next].is_none() {
                hops[next] = next_hops;
                queue.push_back(next);
            }
        }
    }
    hops
}

/// One loop of drawn blocker links, as node indexes with its first node again at the end, or `None`.
pub fn blocker_loop(graph: &MapGraph) -> Option<Vec<usize>> {
    let n = graph.nodes.len();
    let mut out = vec![Vec::new(); n];
    for edge in &graph.edges {
        for kind in edge.kinds.iter().filter(|k| k.kind == LinkKind::Blocks) {
            out[kind.from].push(kind.to);
        }
    }
    // 0 unseen, 1 on the walk, 2 done. An iterative walk: a long chain never overflows the stack.
    let mut state = vec![0u8; n];
    for root in 0..n {
        if state[root] != 0 {
            continue;
        }
        let mut stack: Vec<(usize, usize)> = vec![(root, 0)];
        state[root] = 1;
        while let Some(&mut (node, ref mut at)) = stack.last_mut() {
            if let Some(&next) = out[node].get(*at) {
                *at += 1;
                match state[next] {
                    0 => {
                        state[next] = 1;
                        stack.push((next, 0));
                    }
                    1 => {
                        let from = stack.iter().position(|&(s, _)| s == next).unwrap_or(0);
                        let mut cycle: Vec<usize> = stack[from..].iter().map(|&(s, _)| s).collect();
                        cycle.push(next);
                        return Some(cycle);
                    }
                    _ => {}
                }
                continue;
            }
            state[node] = 2;
            stack.pop();
        }
    }
    None
}
