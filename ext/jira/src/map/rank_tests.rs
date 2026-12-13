//! Tests for `map::rank`, ported from ghit's `rank_tests.rs`. Graphs are built by hand, so the ranks
//! do not depend on how `build_map` scopes the issues. ghit's milestones are epics here; its pull
//! request and hub cases became a done and an unknown issue.

use super::super::graph::{EdgeKind, LinkKind, MapEdge, MapGraph, MapNode, NodeState};
use super::{Ranking, rank};
use NodeState::{Blocked as B, Done as C, Other as O, Ready as R};

/// Nodes in order, and blocker links as node index pairs.
fn graph(states: &[NodeState], blocks: &[(usize, usize)]) -> MapGraph {
    let nodes = states
        .iter()
        .enumerate()
        .map(|(item, &state)| MapNode { item, state })
        .collect();
    let edges = blocks
        .iter()
        .map(|&(from, to)| MapEdge {
            a: from.min(to),
            b: from.max(to),
            kinds: vec![EdgeKind {
                kind: LinkKind::Blocks,
                from,
                to,
                verb: String::new(),
            }],
        })
        .collect();
    MapGraph { nodes, edges }
}

/// Every node in epic `E1` but the ones listed as `None`.
fn epics(of: &[Option<&str>]) -> Vec<Option<String>> {
    of.iter().map(|e| e.map(str::to_owned)).collect()
}

#[test]
fn a_chain_ranks_its_head_ready_and_counts_what_it_unblocks() {
    // 0 blocks 1 blocks 2; 0 also blocks 3. 4 stands alone.
    let map = graph(&[R, B, B, B, R], &[(0, 1), (1, 2), (0, 3)]);
    let ranking = rank(&map, &[]);
    assert_eq!(
        ranking.ready,
        vec![0],
        "a lone open issue is not in a blocking relation"
    );
    assert_eq!(
        ranking.bottlenecks,
        vec![(0, 3), (1, 1)],
        "0 unblocks 1, 2 and 3 through the chain"
    );
}

#[test]
fn closed_blockers_leave_their_issue_ready_and_never_rank() {
    // Done 0 blocks 1; 1 blocks 2.
    let map = graph(&[C, R, B], &[(0, 1), (1, 2)]);
    let ranking = rank(&map, &[]);
    assert_eq!(ranking.ready, vec![1], "its only blocker is done");
    assert_eq!(
        ranking.bottlenecks,
        vec![(1, 1)],
        "a done blocker unblocks nothing"
    );
}

#[test]
fn a_ready_issue_with_only_closed_blockers_still_lists() {
    let map = graph(&[C, R], &[(0, 1)]);
    let ranking = rank(&map, &[]);
    assert_eq!(ranking.ready, vec![1]);
    assert!(ranking.bottlenecks.is_empty());
}

#[test]
fn ready_work_that_unblocks_more_comes_first() {
    // 0 blocks 1; 2 blocks 3 and 4.
    let map = graph(&[R, B, R, B, B], &[(0, 1), (2, 3), (2, 4)]);
    let ranking = rank(&map, &[]);
    assert_eq!(ranking.ready, vec![2, 0]);
    assert_eq!(ranking.bottlenecks, vec![(2, 2), (0, 1)]);
}

#[test]
fn unknown_issues_never_rank() {
    // Unknown 0 blocks 1.
    let map = graph(&[O, B], &[(0, 1)]);
    let ranking = rank(&map, &epics(&[Some("E1"), Some("E1")]));
    assert!(ranking.ready.is_empty());
    assert!(
        ranking.bottlenecks.is_empty(),
        "an unknown issue is not open work"
    );
    assert!(ranking.critical.is_empty());
}

#[test]
fn a_cycle_counts_each_issue_once_and_ends() {
    // 0 -> 1 -> 2 -> 0, and 2 -> 3.
    let map = graph(&[B, B, B, B], &[(0, 1), (1, 2), (2, 0), (2, 3)]);
    let ranking = rank(&map, &[]);
    assert!(
        ranking.ready.is_empty(),
        "every issue in a cycle has an open blocker"
    );
    assert_eq!(
        ranking.bottlenecks,
        vec![(0, 3), (1, 3), (2, 3)],
        "the start never counts itself"
    );
}

#[test]
fn the_critical_path_is_the_longest_open_chain_inside_each_epic() {
    // E1 holds 0..=3: 0 -> 1 -> 2 and 0 -> 3. 4 is outside, so 2 -> 4 does not count. E2 holds 5 alone.
    let map = graph(&[R, B, B, B, B, R], &[(0, 1), (1, 2), (0, 3), (2, 4)]);
    let of = epics(&[
        Some("E1"),
        Some("E1"),
        Some("E1"),
        Some("E1"),
        None,
        Some("E2"),
    ]);
    let ranking = rank(&map, &of);
    assert_eq!(
        ranking.critical,
        vec![("E1".to_owned(), vec![0, 1, 2])],
        "a one-issue epic has no chain"
    );
}

#[test]
fn the_critical_path_skips_closed_members_and_survives_a_cycle() {
    // E1 holds 0..=4: done 0 -> 1, then 1 -> 2 -> 3 -> 1 and 3 -> 4.
    let map = graph(&[C, B, B, B, B], &[(0, 1), (1, 2), (2, 3), (3, 1), (3, 4)]);
    let ranking = rank(&map, &epics(&[Some("E1"); 5]));
    assert_eq!(
        ranking.critical,
        vec![("E1".to_owned(), vec![1, 2, 3, 4])],
        "the link that closes the cycle drops"
    );
}

#[test]
fn an_empty_graph_ranks_nothing() {
    assert_eq!(rank(&MapGraph::default(), &[]), Ranking::default());
}
