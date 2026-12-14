//! The layout of the relation map (story 10.3): epic lanes from top to bottom, and columns of blocker
//! depth from left to right (the Sugiyama method). Pure and deterministic: the same input always gives
//! the same positions. World units are points at zoom 1.
//!
//! - **Units.** A node and the subtasks that sit in rows under it form one unit. Columns and order
//!   are worked out for units; a blocker link between two members of one unit does not count.
//! - **Columns.** Only open blocker links count (both ends not done). A loop is broken first: a walk
//!   in key order (node order is key order) drops each link that closes a loop. The column of an open
//!   unit is the length of the longest chain of open blocker links that ends at it. Done units go in one
//!   last column.
//! - **Order.** Each cell (one lane, one column) starts in key order. A few barycenter sweeps, left to
//!   right and back, move each unit toward the mean height of its blocker neighbours in the columns
//!   already placed. Ties go to the lower node index, so the order never depends on chance.
//! - **Critical path.** The longest chain of open blocker links of the whole map, without broken links.
//! - **Shown nodes.** The rules above run on every node in scope, so a folded lane or the node limit
//!   never moves a column, breaks a loop or changes the critical path. Only shown nodes get a place,
//!   and the done column comes right after the last open column that has a shown node.

#[cfg(test)]
#[path = "layered_tests.rs"]
mod tests;

/// The width of a card.
pub const CARD_W: f64 = 216.0;
/// The height of a card.
pub const CARD_H: f64 = 56.0;
/// The width of a subtask's card: it sits indented under its story.
pub const SUB_W: f64 = 196.0;
/// The height of a subtask's card.
pub const SUB_H: f64 = 34.0;
/// The space above each subtask row.
const SUB_GAP: f64 = 6.0;
/// The space between two units of one cell: room for the "blocks N" pill above a card.
const UNIT_GAP: f64 = 20.0;
/// The distance from one column to the next: a card and room for the curves.
pub const COLUMN_W: f64 = 304.0;
/// The space above and below the cards of a lane.
const LANE_PAD: f64 = 24.0;
/// The least height of an open lane: room for its header.
const LANE_MIN: f64 = 112.0;
/// The height of a folded lane: one summary row.
pub const FOLDED_H: f64 = 44.0;
/// How many barycenter sweeps run.
const SWEEPS: usize = 4;

/// What the layout needs, by node index (key order).
#[derive(Debug, Clone, Default)]
pub struct Input {
    /// The node is not done: its open blocker links count for the columns.
    pub open: Vec<bool>,
    /// The lane of each node, as a place in `lanes`.
    pub lane: Vec<usize>,
    /// A subtask's story: the subtask sits in a row under it. The story must be in the same lane and
    /// have no anchor itself.
    pub anchor: Vec<Option<usize>>,
    /// The node is its lane's epic: the lane header shows it, so it has no place in the grid.
    pub head: Vec<bool>,
    /// Blocker links, from the blocker to the blocked node.
    pub blocks: Vec<(usize, usize)>,
    /// For each lane: it is open (a folded lane holds no placed node).
    pub lanes: Vec<bool>,
    /// The lanes are bands with a header, so an open lane has a least height.
    pub banded: bool,
    /// The nodes that get a place (a folded lane's nodes and the ones the limit cut do not). Empty: all.
    pub shown: Vec<bool>,
}

/// Where everything goes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Placed {
    /// The centre of each node's card. A lane head is at the left of its lane, with no size.
    pub x: Vec<f64>,
    /// The centre of each node's card.
    pub y: Vec<f64>,
    /// The size of each node's card.
    pub w: Vec<f64>,
    /// The size of each node's card.
    pub h: Vec<f64>,
    /// The column of each node (0 for a lane head).
    pub column: Vec<usize>,
    /// How many columns there are, the done column included.
    pub columns: usize,
    /// The done column, if any node is done.
    pub done_column: Option<usize>,
    /// The top of each lane.
    pub lane_top: Vec<f64>,
    /// The height of each lane.
    pub lane_height: Vec<f64>,
    /// For each blocker link: it closed a loop, so it does not count.
    pub broken: Vec<bool>,
    /// For each blocker link: it is on the critical path.
    pub critical: Vec<bool>,
    /// For each node: it is on the critical path.
    pub critical_nodes: Vec<bool>,
    /// The loops that were broken, in walk order: the broken link, and the units of the loop from the
    /// unit it points to round to it again (the first unit is also the last).
    pub loops: Vec<(usize, Vec<usize>)>,
}

/// The left edge of a column.
pub fn column_left(column: usize) -> f64 {
    column as f64 * COLUMN_W
}

/// Lays out the map.
pub fn layout(input: &Input) -> Placed {
    let n = input.open.len();
    let unit_of: Vec<Option<usize>> = (0..n)
        .map(|v| (!input.head[v]).then(|| input.anchor[v].unwrap_or(v)))
        .collect();
    let units: Vec<usize> = (0..n).filter(|&v| unit_of[v] == Some(v)).collect();
    let mut subs: Vec<Vec<usize>> = vec![Vec::new(); n];
    for v in 0..n {
        if let (Some(a), false) = (input.anchor[v], input.head[v]) {
            subs[a].push(v);
        }
    }
    // Open blocker links between units, as (target unit, link) of each unit, in order.
    let mut out: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    for (link, &(a, b)) in input.blocks.iter().enumerate() {
        let (Some(ua), Some(ub)) = (unit_of[a], unit_of[b]) else {
            continue;
        };
        let open = input.open[a] && input.open[b] && input.open[ua] && input.open[ub];
        if ua != ub && open {
            out[ua].push((ub, link));
        }
    }
    for list in &mut out {
        list.sort_unstable();
    }
    let (broken, loops) = break_loops(&units, &out, input.blocks.len());
    let (depth, pred) = longest_paths(&units, &out, &broken);
    let shown = |v: usize| input.shown.is_empty() || input.shown[v];

    // Columns: the depth of the whole map; the done column after the last shown open one.
    let open_units: Vec<usize> = units.iter().copied().filter(|&u| input.open[u]).collect();
    let last_open = open_units
        .iter()
        .filter(|&&u| shown(u))
        .map(|&u| depth[u])
        .max();
    let any_done = units.iter().any(|&u| !input.open[u] && shown(u));
    let done_column = any_done.then(|| last_open.map_or(0, |d| d + 1));
    let columns = done_column.map_or(last_open.map_or(0, |d| d + 1), |d| d + 1);
    let mut column = vec![0usize; n];
    for &u in &units {
        let c = if input.open[u] {
            depth[u]
        } else {
            done_column.unwrap_or(0)
        };
        column[u] = c;
        for &s in &subs[u] {
            column[s] = c;
        }
    }

    // Cells, in key order, and the height of each unit.
    let lanes = input.lanes.len();
    let mut cells: Vec<Vec<Vec<usize>>> = vec![vec![Vec::new(); columns]; lanes];
    for &u in &units {
        if shown(u) && input.lanes.get(input.lane[u]).copied().unwrap_or(false) {
            cells[input.lane[u]][column[u]].push(u);
        }
    }
    let unit_h = |u: usize| {
        CARD_H + subs[u].iter().filter(|&&v| shown(v)).count() as f64 * (SUB_H + SUB_GAP)
    };
    let cell_h = |cell: &[usize]| {
        cell.iter().map(|&u| unit_h(u)).sum::<f64>()
            + cell.len().saturating_sub(1) as f64 * UNIT_GAP
    };
    let mut lane_top = vec![0.0; lanes];
    let mut lane_height = vec![0.0; lanes];
    let mut top = 0.0;
    for lane in 0..lanes {
        lane_top[lane] = top;
        lane_height[lane] = if input.lanes[lane] {
            let content = cells[lane].iter().map(|c| cell_h(c)).fold(0.0, f64::max);
            let least = if input.banded { LANE_MIN } else { 0.0 };
            (content + 2.0 * LANE_PAD).max(least)
        } else {
            FOLDED_H
        };
        top += lane_height[lane];
    }

    // The order inside each cell: barycenter sweeps.
    let mut mid = vec![0.0f64; n];
    let place_cell = |cell: &[usize], lane: usize, mid: &mut Vec<f64>| {
        let mut y = lane_top[lane] + (lane_height[lane] - cell_h(cell)) / 2.0;
        for &u in cell {
            mid[u] = y + CARD_H / 2.0;
            y += unit_h(u) + UNIT_GAP;
        }
    };
    for (lane, row) in cells.iter().enumerate() {
        for cell in row {
            place_cell(cell, lane, &mut mid);
        }
    }
    let mut inn: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &u in &units {
        for &(t, link) in &out[u] {
            if !broken[link] {
                inn[t].push(u);
            }
        }
    }
    for sweep in 0..SWEEPS {
        let forward = sweep % 2 == 0;
        let order: Vec<usize> = if forward {
            (0..columns).collect()
        } else {
            (0..columns).rev().collect()
        };
        for c in order {
            for (lane, row) in cells.iter_mut().enumerate() {
                let cell = &mut row[c];
                if cell.len() < 2 {
                    continue;
                }
                let placed = |other: usize| {
                    if !shown(other) {
                        return false;
                    }
                    if forward {
                        column[other] < c
                    } else {
                        column[other] > c
                    }
                };
                let bary: Vec<(f64, usize)> = cell
                    .iter()
                    .map(|&u| {
                        let near: Vec<f64> = out[u]
                            .iter()
                            .filter(|&&(_, link)| !broken[link])
                            .map(|&(t, _)| t)
                            .chain(inn[u].iter().copied())
                            .filter(|&o| placed(o))
                            .map(|o| mid[o])
                            .collect();
                        let at = if near.is_empty() {
                            mid[u]
                        } else {
                            near.iter().sum::<f64>() / near.len() as f64
                        };
                        (at, u)
                    })
                    .collect();
                let mut sorted = bary;
                sorted.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                *cell = sorted.into_iter().map(|(_, u)| u).collect();
                place_cell(cell, lane, &mut mid);
            }
        }
    }

    // Positions.
    let mut placed = Placed {
        x: vec![0.0; n],
        y: vec![0.0; n],
        w: vec![0.0; n],
        h: vec![0.0; n],
        column,
        columns,
        done_column,
        lane_top,
        lane_height,
        broken,
        critical: vec![false; input.blocks.len()],
        critical_nodes: vec![false; n],
        loops,
    };
    for v in 0..n {
        let lane = input.lane[v].min(lanes.saturating_sub(1));
        if input.head[v] || unit_of[v].is_none() {
            if lanes > 0 {
                placed.y[v] = placed.lane_top[lane] + placed.lane_height[lane] / 2.0;
            }
            continue;
        }
        if unit_of[v] != Some(v) || !shown(v) {
            continue;
        }
        let x = column_left(placed.column[v]) + CARD_W / 2.0;
        placed.x[v] = x;
        placed.y[v] = mid[v];
        placed.w[v] = CARD_W;
        placed.h[v] = CARD_H;
        let mut y = mid[v] + CARD_H / 2.0;
        for &s in subs[v].iter().filter(|&&s| shown(s)) {
            y += SUB_GAP;
            placed.x[s] = x + (CARD_W - SUB_W) / 2.0;
            placed.y[s] = y + SUB_H / 2.0;
            placed.w[s] = SUB_W;
            placed.h[s] = SUB_H;
            y += SUB_H;
        }
    }
    mark_critical(&open_units, &depth, &pred, &out, input, &mut placed);
    placed
}

/// Marks the links that close a loop: a depth-first walk from each unit in key order, along links in
/// key order of their target. A link to a unit that is still on the walk closes a loop. Also gives each
/// loop, as `Placed::loops` says.
fn break_loops(
    units: &[usize],
    out: &[Vec<(usize, usize)>],
    links: usize,
) -> (Vec<bool>, Vec<(usize, Vec<usize>)>) {
    let mut broken = vec![false; links];
    let mut loops = Vec::new();
    // 0 unseen, 1 on the walk, 2 done.
    let mut state = vec![0u8; out.len()];
    for &root in units {
        if state[root] != 0 {
            continue;
        }
        state[root] = 1;
        let mut stack = vec![(root, 0usize)];
        while let Some(top) = stack.last_mut() {
            let (node, at) = *top;
            if let Some(&(next, link)) = out[node].get(at) {
                top.1 += 1;
                match state[next] {
                    0 => {
                        state[next] = 1;
                        stack.push((next, 0));
                    }
                    1 => {
                        broken[link] = true;
                        let from = stack.iter().position(|&(s, _)| s == next).unwrap_or(0);
                        let mut cycle: Vec<usize> = stack[from..].iter().map(|&(s, _)| s).collect();
                        cycle.push(next);
                        loops.push((link, cycle));
                    }
                    _ => {}
                }
                continue;
            }
            state[node] = 2;
            stack.pop();
        }
    }
    (broken, loops)
}

/// The longest chain of links (not broken) that ends at each unit, and the unit before it on that
/// chain (the lowest index among equals).
fn longest_paths(
    units: &[usize],
    out: &[Vec<(usize, usize)>],
    broken: &[bool],
) -> (Vec<usize>, Vec<Option<usize>>) {
    let n = out.len();
    let mut indegree = vec![0usize; n];
    for &u in units {
        for &(t, link) in &out[u] {
            if !broken[link] {
                indegree[t] += 1;
            }
        }
    }
    let mut depth = vec![0usize; n];
    let mut ready: Vec<usize> = units
        .iter()
        .copied()
        .filter(|&u| indegree[u] == 0)
        .collect();
    ready.reverse();
    while let Some(u) = ready.pop() {
        for &(t, link) in &out[u] {
            if broken[link] {
                continue;
            }
            depth[t] = depth[t].max(depth[u] + 1);
            indegree[t] -= 1;
            if indegree[t] == 0 {
                ready.push(t);
            }
        }
    }
    let mut pred: Vec<Option<usize>> = vec![None; n];
    for &u in units {
        for &(t, link) in &out[u] {
            if !broken[link] && depth[u] + 1 == depth[t] && pred[t].is_none_or(|p| u < p) {
                pred[t] = Some(u);
            }
        }
    }
    (depth, pred)
}

/// Marks the longest open chain: it ends at the deepest open unit (the lowest index among equals).
fn mark_critical(
    open_units: &[usize],
    depth: &[usize],
    pred: &[Option<usize>],
    out: &[Vec<(usize, usize)>],
    input: &Input,
    placed: &mut Placed,
) {
    let Some(&end) = open_units
        .iter()
        .max_by(|&&a, &&b| depth[a].cmp(&depth[b]).then(b.cmp(&a)))
    else {
        return;
    };
    if depth[end] == 0 {
        return;
    }
    let mut chain = vec![end];
    let mut at = end;
    while let Some(before) = pred[at] {
        chain.push(before);
        at = before;
    }
    chain.reverse();
    for pair in chain.windows(2) {
        let (p, q) = (pair[0], pair[1]);
        placed.critical_nodes[p] = true;
        placed.critical_nodes[q] = true;
        for &(t, link) in &out[p] {
            if t == q && !placed.broken[link] {
                placed.critical[link] = true;
                let (a, b) = input.blocks[link];
                placed.critical_nodes[a] = true;
                placed.critical_nodes[b] = true;
            }
        }
    }
}
