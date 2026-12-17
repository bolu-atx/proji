//! Tests for `map::graph`, ported from ghit's `graph_tests.rs`. Items are named by their place in the
//! item list; ghit's pull request, `Closes` and milestone cases are gone with those concepts.

use super::*;

fn item(n: usize, state: NodeState) -> MapItem {
    MapItem {
        id: format!("{}", 100 + n),
        key: format!("APP-{n}"),
        title: format!("Item {n}"),
        state,
        kept: true,
        in_project: true,
    }
}

fn link(src: usize, dst: usize, kind: LinkKind) -> MapLink {
    MapLink {
        src,
        dst,
        kind,
        verb: if kind == LinkKind::Other {
            "relates to".to_owned()
        } else {
            String::new()
        },
    }
}

fn scoped(scope: MapScope) -> MapFilter {
    MapFilter {
        scope,
        ..MapFilter::default()
    }
}

/// The item of each node.
fn items_of(graph: &MapGraph) -> Vec<usize> {
    graph.nodes.iter().map(|node| node.item).collect()
}

fn node_of(graph: &MapGraph, item: usize) -> usize {
    graph
        .nodes
        .iter()
        .position(|node| node.item == item)
        .unwrap()
}

fn edge_between(graph: &MapGraph, x: usize, y: usize) -> Option<usize> {
    let (a, b) = (node_of(graph, x), node_of(graph, y));
    graph
        .edges
        .iter()
        .position(|e| e.a == a.min(b) && e.b == a.max(b))
}

fn words(graph: &MapGraph, edge: usize) -> String {
    graph.relation(edge, |node| format!("APP-{}", graph.nodes[node].item))
}

/// 0 open, 1 blocked, 2 done, 3 open, 4 done, 5 open (another group).
/// 0 blocks 1, done 2 blocks 0, done 4 is the parent of 2, 5 stands alone.
fn fixture() -> (Vec<MapItem>, Vec<MapLink>) {
    let items = vec![
        item(0, NodeState::Ready),
        item(1, NodeState::Blocked),
        item(2, NodeState::Done),
        item(3, NodeState::Ready),
        item(4, NodeState::Done),
        item(5, NodeState::Ready),
    ];
    let links = vec![
        link(0, 1, LinkKind::Blocks),
        link(2, 0, LinkKind::Blocks),
        link(4, 2, LinkKind::Parent),
        link(3, 0, LinkKind::Other),
    ];
    (items, links)
}

#[test]
fn group_scope_walks_links_from_the_selected_issue() {
    let (items, links) = fixture();
    let graph = build_map(&items, &links, Some(1), &scoped(MapScope::Group));
    assert_eq!(
        items_of(&graph),
        vec![0, 1, 2, 3],
        "4 is done and blocks nothing; 5 is elsewhere"
    );
}

#[test]
fn group_scope_with_no_selection_shows_the_project() {
    let (mut items, links) = fixture();
    items[5].in_project = false;
    let graph = build_map(&items, &links, None, &scoped(MapScope::Group));
    assert_eq!(
        items_of(&graph),
        items_of(&build_map(&items, &links, None, &scoped(MapScope::Project)))
    );
    assert_eq!(
        items_of(&graph),
        vec![0, 1, 2, 3],
        "5 is in another project"
    );
}

#[test]
fn closed_items_hide_unless_they_block_an_open_item() {
    let (items, links) = fixture();
    let graph = build_map(&items, &links, Some(1), &scoped(MapScope::Group));
    let state = |n: usize| {
        graph
            .nodes
            .iter()
            .find(|node| node.item == n)
            .map(|node| node.state)
    };
    assert_eq!(
        state(2),
        Some(NodeState::Done),
        "a done blocker of an open issue shows"
    );
    assert_eq!(state(4), None);
    let done_center = build_map(&items, &links, Some(4), &scoped(MapScope::Group));
    assert!(
        items_of(&done_center).contains(&4),
        "the selected issue always shows"
    );
}

#[test]
fn a_blocker_edge_runs_from_the_blocker_to_the_blocked_issue() {
    let (items, links) = fixture();
    let graph = build_map(&items, &links, Some(1), &scoped(MapScope::Group));
    let blocks = |x, y| {
        graph.edges[edge_between(&graph, x, y).unwrap()]
            .blocks()
            .map(|k| (k.from, k.to))
    };
    let (a, b) = (node_of(&graph, 0), node_of(&graph, 1));
    assert_eq!(
        blocks(0, 1),
        Some((a, b)),
        "from the blocker to the blocked issue"
    );
    assert!(blocks(2, 0).is_some());
    assert_eq!(blocks(3, 0), None, "an other link has no blocker");
}

#[test]
fn dangling_and_self_links_drop() {
    let items = vec![item(0, NodeState::Ready)];
    let links = vec![link(0, 0, LinkKind::Blocks), link(0, 7, LinkKind::Blocks)];
    let graph = build_map(&items, &links, Some(0), &scoped(MapScope::Group));
    assert_eq!(items_of(&graph), vec![0], "0 stands alone");
    assert!(graph.edges.is_empty());
    assert!(
        build_map(&items, &links, Some(9), &scoped(MapScope::Group))
            .nodes
            .is_empty(),
        "unknown center"
    );
}

#[test]
fn blocker_chain_is_transitive() {
    let items: Vec<MapItem> = (0..4).map(|n| item(n, NodeState::Ready)).collect();
    let links = vec![
        link(0, 1, LinkKind::Blocks),
        link(1, 2, LinkKind::Blocks),
        link(3, 2, LinkKind::Parent),
    ];
    let graph = build_map(&items, &links, Some(2), &scoped(MapScope::Group));
    let mut chain: Vec<usize> = graph
        .blockers_of(node_of(&graph, 2))
        .into_iter()
        .map(|i| graph.nodes[i].item)
        .collect();
    chain.sort_unstable();
    assert_eq!(chain, vec![0, 1], "parent links are not blockers");
    let mut after: Vec<usize> = graph
        .blocked_of(node_of(&graph, 0))
        .into_iter()
        .map(|i| graph.nodes[i].item)
        .collect();
    after.sort_unstable();
    assert_eq!(after, vec![1, 2], "the walk goes downstream too");
}

#[test]
fn an_other_link_stored_on_both_ends_draws_one_edge() {
    let items: Vec<MapItem> = (0..2).map(|n| item(n, NodeState::Ready)).collect();
    let links = vec![link(0, 1, LinkKind::Other), link(1, 0, LinkKind::Other)];
    let graph = build_map(&items, &links, Some(0), &scoped(MapScope::Project));
    assert_eq!(graph.edges.len(), 1);
    assert_eq!(graph.edges[0].kinds.len(), 1);
    assert_eq!(graph.edges[0].kinds[0].kind, LinkKind::Other);
}

#[test]
fn relations_read_as_words() {
    let (items, mut links) = fixture();
    links.push(link(0, 5, LinkKind::Parent));
    let graph = build_map(&items, &links, Some(1), &scoped(MapScope::Project));
    let edge = |x, y| edge_between(&graph, x, y).unwrap();
    assert_eq!(words(&graph, edge(0, 1)), "APP-0 blocks APP-1");
    assert_eq!(words(&graph, edge(0, 5)), "APP-0 is the parent of APP-5");
    assert_eq!(words(&graph, edge(3, 0)), "APP-3 relates to APP-0");
    let zero = node_of(&graph, 0);
    let touching: Vec<String> = graph
        .edges_of(zero)
        .into_iter()
        .map(|e| words(&graph, e))
        .collect();
    assert_eq!(
        touching,
        vec![
            "APP-0 blocks APP-1",
            "APP-2 blocks APP-0",
            "APP-3 relates to APP-0",
            "APP-0 is the parent of APP-5"
        ]
    );
}

#[test]
fn one_edge_per_pair_keeps_every_kind_and_direction() {
    let items: Vec<MapItem> = (0..2).map(|n| item(n, NodeState::Ready)).collect();
    // The parent link comes first, so a first-wins dedup would lose the blocker.
    let links = vec![
        link(0, 1, LinkKind::Parent),
        link(0, 1, LinkKind::Blocks),
        link(0, 1, LinkKind::Parent),
        link(1, 0, LinkKind::Blocks),
    ];
    let mut filter = scoped(MapScope::Group);
    let graph = build_map(&items, &links, Some(1), &filter);
    assert_eq!(graph.edges.len(), 1, "one edge per pair");
    let kinds: Vec<(LinkKind, usize)> = graph.edges[0]
        .kinds
        .iter()
        .map(|k| (k.kind, k.from))
        .collect();
    assert_eq!(
        kinds,
        vec![
            (LinkKind::Blocks, 0),
            (LinkKind::Blocks, 1),
            (LinkKind::Parent, 0)
        ]
    );
    assert_eq!(
        words(&graph, 0),
        "APP-0 blocks and is the parent of APP-1; APP-1 blocks APP-0"
    );

    filter.blocks = false;
    let graph = build_map(&items, &links, Some(1), &filter);
    assert!(graph.edges[0].blocks().is_none());
    assert_eq!(words(&graph, 0), "APP-0 is the parent of APP-1");

    filter.parents = false;
    let graph = build_map(&items, &links, Some(1), &filter);
    assert_eq!(
        items_of(&graph),
        vec![1],
        "with no kind drawn, 0 leaves the group"
    );
}

#[test]
fn switches_hide_link_kinds() {
    let (items, links) = fixture();
    let build = |filter: &MapFilter| items_of(&build_map(&items, &links, Some(1), filter));
    let base = scoped(MapScope::Group);
    assert_eq!(build(&base), vec![0, 1, 2, 3]);
    assert_eq!(
        build(&MapFilter {
            others: false,
            ..base.clone()
        }),
        vec![0, 1, 2],
        "3 links only by another link"
    );
    assert_eq!(
        build(&MapFilter {
            blocks: false,
            ..base.clone()
        }),
        vec![1],
        "1 links only by blocks"
    );
}

#[test]
fn the_closed_switch_shows_every_closed_item_in_scope() {
    let (items, links) = fixture();
    let filter = MapFilter {
        closed: true,
        ..scoped(MapScope::Group)
    };
    assert_eq!(
        items_of(&build_map(&items, &links, Some(1), &filter)),
        vec![0, 1, 2, 3, 4],
        "4 is done and blocks nothing, yet shows"
    );
    let project = MapFilter {
        closed: true,
        ..scoped(MapScope::Project)
    };
    assert_eq!(
        items_of(&build_map(&items, &links, None, &project)),
        vec![0, 1, 2, 3, 4, 5]
    );
}

#[test]
fn the_filter_keeps_matching_items_and_the_selected_one() {
    let (mut items, links) = fixture();
    for at in [0, 1, 2, 3, 4] {
        items[at].kept = false;
    }
    assert_eq!(
        items_of(&build_map(&items, &links, None, &scoped(MapScope::Project))),
        vec![5]
    );
    assert_eq!(
        items_of(&build_map(
            &items,
            &links,
            Some(1),
            &scoped(MapScope::Group)
        )),
        vec![1],
        "the selected issue always shows; links to filtered issues do not draw"
    );
}

#[test]
fn hops_count_from_the_center_even_around_a_loop_of_blockers() {
    let items: Vec<MapItem> = (0..4).map(|n| item(n, NodeState::Blocked)).collect();
    let links = vec![
        link(0, 1, LinkKind::Blocks),
        link(1, 2, LinkKind::Blocks),
        link(2, 0, LinkKind::Blocks),
    ];
    let graph = build_map(&items, &links, None, &scoped(MapScope::Project));
    assert_eq!(hops_from(&graph, 0), vec![Some(0), Some(1), Some(1), None]);
}
