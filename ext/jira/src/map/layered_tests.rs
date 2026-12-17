//! Tests for `map::layered`: columns from blocker depth, the done column, subtasks in rows under their
//! story, a loop broken in key order, the order inside a cell, the critical path and the same
//! positions for the same input.

use super::*;

/// `n` open nodes in one open lane, with these blocker links.
fn input(n: usize, blocks: &[(usize, usize)]) -> Input {
    Input {
        open: vec![true; n],
        lane: vec![0; n],
        anchor: vec![None; n],
        head: vec![false; n],
        blocks: blocks.to_vec(),
        lanes: vec![true],
        banded: true,
        shown: Vec::new(),
    }
}

#[test]
fn columns_follow_the_longest_open_blocker_chain() {
    // 0 blocks 1 blocks 2; 0 also blocks 2 directly; 3 blocks 2; 4 stands alone.
    let placed = layout(&input(5, &[(0, 1), (1, 2), (0, 2), (3, 2)]));
    assert_eq!(placed.column, [0, 1, 2, 0, 0]);
    assert_eq!(placed.columns, 3);
    assert_eq!(placed.done_column, None);
    assert!(
        placed.x[0] < placed.x[1] && placed.x[1] < placed.x[2],
        "left to right"
    );
    assert_eq!(placed.x[0], placed.x[3], "one column, one x");
}

#[test]
fn done_issues_go_in_a_last_column_and_their_links_do_not_count() {
    let mut data = input(3, &[(0, 1), (1, 2)]);
    data.open[1] = false;
    let placed = layout(&data);
    assert_eq!(placed.column, [0, 1, 0], "2's only blocker is done");
    assert_eq!(placed.done_column, Some(1));
    assert_eq!(placed.columns, 2);
}

#[test]
fn a_loop_breaks_at_the_link_that_closes_it_in_key_order() {
    // 0 blocks 1 blocks 2 blocks 0: the walk from 0 reaches 2, whose link back to 0 closes the loop.
    let data = input(3, &[(0, 1), (1, 2), (2, 0)]);
    let placed = layout(&data);
    assert_eq!(placed.broken, [false, false, true]);
    assert_eq!(placed.column, [0, 1, 2]);
    // The same links in another order break the same link.
    let turned = input(3, &[(2, 0), (1, 2), (0, 1)]);
    assert_eq!(layout(&turned).broken, [true, false, false]);
    // Two issues that block each other: the link from the higher key breaks.
    assert_eq!(layout(&input(2, &[(1, 0), (0, 1)])).broken, [true, false]);
    // The loop is kept with its broken link, from the unit it points to round to it again.
    assert_eq!(placed.loops, [(2, vec![0, 1, 2, 0])]);
}

#[test]
fn a_loop_through_a_done_issue_is_no_loop_but_one_through_a_subtask_is() {
    // 0 blocks 1 (done) blocks 0: the link from a done issue does not count.
    let mut done = input(2, &[(0, 1), (1, 0)]);
    done.open[1] = false;
    let placed = layout(&done);
    assert!(placed.loops.is_empty());
    assert_eq!(placed.broken, [false, false]);
    // 1 is a subtask of 0; 1 blocks 2 and 2 blocks 0: no loop of issues, but a loop of units 0 → 2 → 0.
    let mut sub = input(3, &[(1, 2), (2, 0)]);
    sub.anchor = vec![None, Some(0), None];
    let placed = layout(&sub);
    assert_eq!(placed.loops, [(1, vec![0, 2, 0])]);
    assert_eq!(placed.broken, [false, true]);
}

#[test]
fn a_hidden_blocker_still_counts_for_the_columns_and_the_critical_path() {
    // 0 blocks 1 blocks 2; 0 is not shown (a folded lane, or cut by the limit).
    let mut data = input(3, &[(0, 1), (1, 2)]);
    let all = layout(&data);
    data.shown = vec![false, true, true];
    let placed = layout(&data);
    assert_eq!(placed.column, all.column, "1 stays in Next, 2 in Then +2");
    assert_eq!(placed.columns, 3);
    assert_eq!(placed.critical, all.critical);
    assert_eq!(
        (placed.w[0], placed.h[0]),
        (0.0, 0.0),
        "no card for a hidden node"
    );
    // The done column follows the last shown open column, not a hidden deeper one.
    let mut deep = input(4, &[(0, 1), (1, 2)]);
    deep.open[3] = false;
    deep.shown = vec![true, false, false, true];
    let placed = layout(&deep);
    assert_eq!(placed.done_column, Some(1));
    assert_eq!(placed.column[3], 1);
}

#[test]
fn subtasks_sit_in_rows_under_their_story_and_move_with_it() {
    // 1 and 2 are subtasks of 0; 3 blocks the subtask 2, so the whole unit moves right of 3.
    let mut data = input(4, &[(3, 2)]);
    data.anchor = vec![None, Some(0), Some(0), None];
    let placed = layout(&data);
    assert_eq!(placed.column, [1, 1, 1, 0]);
    assert!(
        placed.y[0] < placed.y[1] && placed.y[1] < placed.y[2],
        "rows under the story"
    );
    assert_eq!((placed.w[1], placed.h[1]), (SUB_W, SUB_H));
    assert!(
        placed.x[1] > placed.x[0] - CARD_W / 2.0,
        "indented, in the same column"
    );
    // A link inside the unit does not count.
    let mut inside = input(2, &[(0, 1)]);
    inside.anchor = vec![None, Some(0)];
    assert_eq!(layout(&inside).column, [0, 0]);
}

#[test]
fn lanes_stack_and_a_folded_lane_is_one_row() {
    let mut data = input(4, &[(0, 1)]);
    data.lane = vec![0, 0, 1, 2];
    data.head = vec![false, false, false, true];
    data.lanes = vec![true, true, false];
    let placed = layout(&data);
    assert_eq!(placed.lane_top[0], 0.0);
    assert_eq!(placed.lane_top[1], placed.lane_height[0]);
    assert_eq!(placed.lane_height[2], FOLDED_H);
    assert!(placed.y[2] > placed.lane_top[1] && placed.y[2] < placed.lane_top[2]);
    assert_eq!(
        (placed.w[3], placed.h[3]),
        (0.0, 0.0),
        "a lane head has no card"
    );
}

#[test]
fn barycenter_sweeps_put_a_node_near_its_neighbours() {
    // Column 0: 0, 1, 2 in key order. Column 1: 3 (blocked by 2) and 4 (blocked by 0). Without the
    // sweeps 3 would sit above 4; with them 4 sits near 0, at the top.
    let placed = layout(&input(5, &[(2, 3), (0, 4)]));
    assert!(placed.y[4] < placed.y[3]);
    // Ties keep key order.
    let tie = layout(&input(3, &[]));
    assert!(tie.y[0] < tie.y[1] && tie.y[1] < tie.y[2]);
}

#[test]
fn the_critical_path_is_the_longest_open_chain() {
    let placed = layout(&input(5, &[(0, 1), (1, 2), (3, 4)]));
    assert_eq!(placed.critical, [true, true, false]);
    assert_eq!(placed.critical_nodes, [true, true, true, false, false]);
    assert!(
        layout(&input(2, &[])).critical_nodes.iter().all(|c| !c),
        "no chain, no path"
    );
}

#[test]
fn the_same_input_gives_the_same_positions() {
    let links: Vec<(usize, usize)> = (0..40).map(|i| (i % 13, (i * 7 + 3) % 29)).collect();
    let mut data = input(30, &links);
    data.lane = (0..30).map(|i| i % 3).collect();
    data.lanes = vec![true; 3];
    data.open[5] = false;
    let one = layout(&data);
    let two = layout(&data);
    assert_eq!(one, two);
    assert!(one.x.iter().chain(&one.y).all(|v| v.is_finite()));
}
