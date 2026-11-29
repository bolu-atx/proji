//! The tree layout (docs/relationships.md): parents and children at any depth.
//!
//! - An issue in the view keeps all its parents, also the ones that are not in the view (dimmed).
//! - A parent that Jira says is not available, and a parent that is not saved, make the child a
//!   top-level row with a warning. The `parent_unavailable` marker wins over a saved copy.
//! - A loop of parents is cut at the issue that is oldest in the sort order (the same one every
//!   time). It becomes a top-level row with a warning. No issue is hidden.
//! - Counts are the saved children that are in the view.
//! - A closed parent says how many issues below it are blocked or unknown (`blockers::below_counts`
//!   over the tree as drawn, after loops are cut). It counts only issues in the view that match the
//!   filters and are not done: a dimmed parent, a done issue and an issue that is not shown add
//!   nothing. An open parent says nothing.
//! - Siblings and top-level rows follow the list's sort (oldest first by default). The sort never
//!   moves an issue to another parent.
//!
//! Every step is linear in the number of issues. The walk down is iterative, so a deep tree
//! cannot overflow the stack.

use std::collections::{HashMap, HashSet};

use crate::blockers::{BlockedState, below_counts};
use crate::views::blocks::below_marker;
use crate::views::load::{self, Loaded};
use crate::views::text::{self, Ctx, Parts};
use crate::views::{INDENT, Layouted, MAX_LEVELS, ViewRow};

const NOT_AVAILABLE: &str = "Parent not available";
const LOOP: &str = "Parent loop: this issue is shown at the top level to break it";

/// Builds the rows. `in_view` says which issues match the view and the filters. `closed` holds the IDs of the
/// closed parents. `selected` is used to find the parent that hides it.
pub fn layout(
    loaded: &Loaded,
    in_view: &[bool],
    closed: &HashSet<&str>,
    selected: Option<&str>,
    ctx: &Ctx,
    order: &[usize],
) -> Layouted {
    let nodes = &loaded.nodes;
    // Loops are cut by the default order (created, oldest first), so the cut never depends on the
    // sort that a person chose. `order` sorts the siblings.
    let rank = load::ranks(nodes);
    let index: HashMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.as_str(), i))
        .collect();
    // The parent that is saved and available.
    let link: Vec<Option<usize>> = nodes
        .iter()
        .map(|n| {
            if n.parent_unavailable {
                None
            } else {
                n.parent_id.as_deref().and_then(|p| index.get(p).copied())
            }
        })
        .collect();

    // The issues that show: the ones in the view and all their parents.
    let mut shown = in_view.to_vec();
    for start in 0..nodes.len() {
        if !in_view[start] {
            continue;
        }
        let mut at = link[start];
        while let Some(parent) = at {
            if shown[parent] {
                break;
            }
            shown[parent] = true;
            at = link[parent];
        }
    }

    // Loops. Each issue has one parent, so a loop is a ring, and the other issues hang off it.
    let mut state = vec![0u8; nodes.len()]; // 0 new, 1 on this walk, 2 done
    let mut cut = vec![false; nodes.len()];
    for start in 0..nodes.len() {
        if !shown[start] || state[start] != 0 {
            continue;
        }
        let mut path = Vec::new();
        let mut at = Some(start);
        while let Some(current) = at {
            match state[current] {
                0 => {
                    state[current] = 1;
                    path.push(current);
                    at = link[current];
                }
                1 => {
                    let from = path.iter().position(|&p| p == current).unwrap_or(0);
                    if let Some(&oldest) = path[from..].iter().min_by_key(|&&p| rank[p]) {
                        cut[oldest] = true;
                    }
                    break;
                }
                _ => break,
            }
        }
        for p in path {
            state[p] = 2;
        }
    }
    let parent_of = |i: usize| if cut[i] { None } else { link[i] };

    let mut children: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    let mut roots = Vec::new();
    for (i, &is_shown) in shown.iter().enumerate() {
        if !is_shown {
            continue;
        }
        match parent_of(i) {
            Some(parent) => children[parent].push(i),
            None => roots.push(i),
        }
    }
    roots.sort_by_key(|&i| order[i]);
    for list in &mut children {
        list.sort_by_key(|&i| order[i]);
    }

    let counts = |p: usize| -> (usize, usize) {
        let mut total = 0;
        let mut done = 0;
        for &c in &children[p] {
            if in_view[c] {
                total += 1;
                if nodes[c].status_category.as_deref() == Some("done") {
                    done += 1;
                }
            }
        }
        (done, total)
    };

    // The issues that count below a closed parent: in the view, with a blocked or unknown marker
    // (a done issue has none). Everything else is clear.
    let below = if loaded.blocks.is_empty() {
        Vec::new()
    } else {
        let states: Vec<BlockedState> = (0..nodes.len())
            .map(|i| {
                if in_view[i] {
                    loaded.block(i).state()
                } else {
                    BlockedState::Clear
                }
            })
            .collect();
        below_counts(&states, &children)
    };

    let mut rows = Vec::new();
    // Where the selected issue went if its row is hidden: its nearest parent that shows.
    let mut hidden_by: Vec<Option<usize>> = vec![None; nodes.len()];
    let mut stack: Vec<(usize, u32, Option<usize>)> =
        roots.iter().rev().map(|&i| (i, 1, None)).collect();
    while let Some((i, level, parent_row)) = stack.pop() {
        let node = &nodes[i];
        let kids = &children[i];
        let open = !closed.contains(node.id.as_str());
        let (done, total) = counts(i);
        let parent_key = link[i].map(|p| nodes[p].key.as_str()).unwrap_or_default();
        let warning = if cut[i] {
            Some(LOOP)
        } else if node.parent_id.is_some() && link[i].is_none() {
            Some(NOT_AVAILABLE)
        } else {
            None
        };
        let count_text = (total > 0).then(|| format!("{done}/{total}"));
        let parts = Parts {
            dimmed: !in_view[i],
            warning,
            count_tip: count_text.as_ref().map(|_| text::COUNT_TIP),
            parent_key,
            block: loaded.block(i),
        };
        let mut row: ViewRow = text::issue_row(node, ctx, &parts, count_text);
        row.level = level;
        row.indent = (level - 1).min(MAX_LEVELS - 1) * INDENT;
        row.level_text = (level > MAX_LEVELS).then(|| format!("L{level}"));
        row.can_open = !kids.is_empty();
        row.open = row.can_open && open;
        row.parent_row = parent_row.map(|p| nodes[p].id.clone());
        row.first_child = if row.open {
            kids.first().map(|&c| nodes[c].id.clone())
        } else {
            None
        };
        if row.can_open && !row.open {
            row.below_blocked = below.get(i).copied().and_then(below_marker);
            if let Some(marker) = &row.below_blocked {
                row.name.push_str(&format!(" {}.", marker.tip));
            }
        }
        if row.can_open {
            let name = &mut row.name;
            name.push_str(if row.open {
                " Expanded."
            } else {
                " Collapsed."
            });
        }
        rows.push(row);
        if open {
            for &c in kids.iter().rev() {
                stack.push((c, level + 1, Some(i)));
            }
        } else {
            // The children are hidden: remember who hides them, for the selection.
            let mut hidden = kids.clone();
            while let Some(c) = hidden.pop() {
                hidden_by[c] = Some(i);
                hidden.extend(children[c].iter().copied());
            }
        }
    }
    let anchor = selected.and_then(|id| index.get(id)).and_then(|&i| {
        // The outermost closed parent is the row that shows.
        let mut found = hidden_by[i]?;
        while let Some(outer) = hidden_by[found] {
            found = outer;
        }
        Some(nodes[found].id.clone())
    });
    // Every parent can open or close, also the hidden ones, so that "close all" works.
    let mut parents: Vec<usize> = (0..nodes.len())
        .filter(|&i| shown[i] && !children[i].is_empty())
        .collect();
    parents.sort_by_key(|&i| rank[i]);
    let closeable = parents.into_iter().map(|i| nodes[i].id.clone()).collect();
    Layouted {
        rows,
        closeable,
        anchor,
    }
}
