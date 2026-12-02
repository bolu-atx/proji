//! The request that moves or ranks Planning rows (story 8.4, point 1). `PreparedPlanning`
//! answers from memory, so this builds the `IssueMoveRequest` for `moveIssues` here, or the
//! ready words that say why not. It reads nothing and sends nothing. Written, not run.
//!
//! Rules, in one place:
//!
//! - The prepared number and the revision must be this answer's: old data is refused with ready
//!   words, like the other prepared calls.
//! - Every row must be a row of the same group, in any order: the issues move in their synced
//!   order. A row of another group, an unknown row and an empty selection are refused. The same
//!   issue in two groups (two rows) moves only with the group of the selected row.
//! - Every selected row must be VISIBLE in its group now: a row that a filter hides, or whose
//!   group is closed, refuses the whole move, also for `Place`. Nothing is sent for the rest.
//! - Rows that are not saved cannot be moved. At most 1,000 issues.
//! - The full synced order of the group is used, INCLUDING rows that filters or closed groups
//!   hide: only the visible rows show, but the hidden ones are still there.
//! - Several issues move as ONE block in their synced order: the block is taken out and put back
//!   next to the anchor, keeping its order, wherever its members stood before. Hidden issues
//!   do NOT travel with the block: they stay where they are, so a block can land on either
//!   side of a hidden issue.
//! - `Up` and `Down` move the block past the next VISIBLE issue above or below it. At the
//!   visible top (`Up`) or bottom (`Down`) there is no visible anchor, so the answer says that
//!   nothing would change. `First` and `Last` work on the full order instead, so their anchor
//!   can be a hidden issue: the block still goes to the very top or bottom.
//! - While ANY move of an issue is still open (saved, sending, unclear, or done and still
//!   waiting), no new move builds on its order: a rank is refused when any issue of the group's
//!   full order waits, or when any waiting issue on the board moves TO this group, and a place
//!   move is refused when a selected issue waits. The words say to wait for the next sync.
//! - While Planning is grouped by person every rank is refused, and `Place` still works.
//! - `Place` moves the block to another group of this board, with no `before` or `after`: it
//!   lands at the end of the target group. The target must be another group of this board, never
//!   a closed sprint (closed sprints are never groups, so every group here can be a target, and
//!   `pending/moves.rs` allows a place move with no anchor).

use std::collections::HashSet;

use crate::agile_view::planning::{PreparedPlanning, group_place};
use crate::agile_view::wire::{PlanningMove, PlanningMoveKind, PlanningMoveRequest};
use crate::moves_view::IssueMoveRequest;
use crate::pending::Words;
use crate::pending::move_words;

/// Which way a rank moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MoveDirection {
    Up,
    Down,
    First,
    Last,
}

fn refused(stale: bool, request: Option<IssueMoveRequest>, words: Words) -> PlanningMove {
    PlanningMove {
        stale,
        request,
        title: words.title.to_owned(),
        what_to_do: words.what_to_do.to_owned(),
        screen_name: words.screen_name.to_owned(),
    }
}

/// Old prepared data: read again. The words say so, like the other prepared calls.
pub(crate) fn stale() -> PlanningMove {
    refused(true, None, move_words::board_changed())
}

/// A move that was built: no words, only the request. TSX sends `request` or shows nothing.
fn ready(request: IssueMoveRequest) -> PlanningMove {
    PlanningMove {
        stale: false,
        request: Some(request),
        title: String::new(),
        what_to_do: String::new(),
        screen_name: String::new(),
    }
}

/// Builds the request that `moveIssues` sends for the selected rows of one group of `prepared`,
/// or the ready words that say why not.
pub(crate) fn request(prepared: &PreparedPlanning, request: &PlanningMoveRequest) -> PlanningMove {
    if request.prepared != prepared.id || request.revision != prepared.read.revision {
        return stale();
    }
    let bad = || refused(false, None, move_words::bad_move());
    if request.rows.is_empty() || request.rows.len() > 1000 {
        return bad();
    }
    // Every row names its group (`<group>/<issue>`): all rows must share one.
    let mut group: Option<&str> = None;
    let mut issues: Vec<String> = Vec::new();
    for row in &request.rows {
        let Some((row_group, issue)) = row.split_once('/') else {
            return bad();
        };
        if group
            .replace(row_group)
            .is_some_and(|first| first != row_group)
        {
            return bad();
        }
        if issue.is_empty() {
            return bad();
        }
        issues.push(issue.to_owned());
    }
    let Some(group) = group else {
        return bad();
    };
    let Some(full) = full_order(prepared, group) else {
        return bad();
    };
    // The visible rows of the group, in order: hidden rows are not in them. A closed group shows
    // no rows, so nothing of it can be selected. Every selected row must be visible now, also for
    // a place move: a hidden one refuses the whole move, and nothing is sent for the rest.
    let Some(visible) = visible_order(prepared, group) else {
        return bad();
    };
    if !issues.iter().all(|issue| visible.contains(issue)) {
        return bad();
    }
    // A still-open move keeps the saved order and places old until this board syncs: no new move
    // builds on them. `pending/moves.rs` already refuses the contradictions it can see (an issue
    // that left its place, a missing anchor, an order that already holds); this refuses the ones
    // whose order is still unknown. An UNCLEAR or PARTIAL part is never ended by a sync, only by a
    // check or a close, so those two cases say so (`move_words::move_unclear`). Unclear wins when
    // both kinds block: the person must act on the unclear change either way.
    let wait = |unclear: bool| {
        let words = if unclear {
            move_words::move_unclear()
        } else {
            move_words::wait_for_sync()
        };
        refused(false, None, words)
    };
    let open = open_moves(prepared);
    if request.kind == PlanningMoveKind::Place {
        let Some(to_place) = request.to_place.as_deref() else {
            return bad();
        };
        let from_place = group_place(group);
        if to_place == from_place || !places_ok(prepared, to_place) {
            return bad();
        }
        if issues.iter().any(|issue| open.ids.contains(issue.as_str())) {
            let unclear = issues
                .iter()
                .any(|issue| open.unclear.contains(issue.as_str()));
            return wait(unclear);
        }
        return place_request(prepared, group, &full, &issues, to_place);
    }
    if request.to_place.is_some() {
        return bad();
    }
    // Grouped by person, the rows are not in Jira's order: "above" and "below" would mislead.
    if prepared.read.rank_off.is_some() {
        return refused(false, None, move_words::grouped());
    }
    let place = group_place(group);
    if full.iter().any(|issue| open.ids.contains(issue.as_str()))
        || open.targets.contains(place.as_str())
    {
        // An unclear issue is always an open one (the set is a subset): no extra test is needed.
        let unclear = full
            .iter()
            .any(|issue| open.unclear.contains(issue.as_str()))
            || open.unclear_targets.contains(place.as_str());
        return wait(unclear);
    }
    let direction = match request.kind {
        PlanningMoveKind::Up => MoveDirection::Up,
        PlanningMoveKind::Down => MoveDirection::Down,
        PlanningMoveKind::First => MoveDirection::First,
        PlanningMoveKind::Last => MoveDirection::Last,
        PlanningMoveKind::Place => return bad(),
    };
    rank_request(prepared, group, &full, &visible, &issues, direction)
}

/// The issues with a still-open move on this board, and the places those moves go to: from
/// `Assembled::move_waiting`, which `agile/pending.rs` fills from the same overlay entries as the
/// words. It covers members that are not saved too (see `MoveWaiting`).
fn open_moves(prepared: &PreparedPlanning) -> &crate::agile::MoveWaiting {
    &prepared.assembled.move_waiting
}

/// The full synced order of a group, INCLUDING hidden rows: what Jira last said, not where open
/// moves show issues (story 8.10). `None` for an unknown group.
/// `members[i]` holds the issues of `sprints[i]`: `assemble.rs` fills the two in the same order,
/// so the index of a sprint is the index of its members.
fn full_order(prepared: &PreparedPlanning, group: &str) -> Option<Vec<String>> {
    if group == "backlog" {
        return Some(prepared.assembled.synced_backlog.clone());
    }
    let id: u64 = group.strip_prefix("sprint:")?.parse().ok()?;
    let at = prepared
        .assembled
        .sprints
        .iter()
        .position(|sprint| sprint.id == id)?;
    prepared.assembled.synced_members.get(at).cloned()
}

/// The visible rows of a group, in order. `None` for an unknown group or a closed one (a closed
/// group shows no rows, so nothing of it can be selected).
fn visible_order(prepared: &PreparedPlanning, group: &str) -> Option<Vec<String>> {
    prepared
        .planning
        .groups
        .iter()
        .find(|one| one.id == group)
        .filter(|one| !one.collapsed)
        .map(|one| one.rows.iter().map(|row| row.issue_id.clone()).collect())
}

/// True if `place` is a group of this board.
fn places_ok(prepared: &PreparedPlanning, place: &str) -> bool {
    prepared
        .planning
        .groups
        .iter()
        .any(|one| group_place(&one.id) == place)
}

/// The issues the rules may read, by ID: a member that is not in here is not saved.
fn saved_ids(prepared: &PreparedPlanning) -> HashSet<&str> {
    prepared
        .assembled
        .issues
        .iter()
        .map(|issue| issue.id.as_str())
        .collect()
}

/// The block in synced order, each issue once. `None` when an issue is unknown to the group or
/// not saved: nothing to send.
fn block_of(
    prepared: &PreparedPlanning,
    full: &[String],
    issues: &[String],
) -> Option<Vec<String>> {
    let saved = saved_ids(prepared);
    for issue in issues {
        if !full.iter().any(|one| one == issue) || !saved.contains(issue.as_str()) {
            return None;
        }
    }
    let mut at: Vec<usize> = issues
        .iter()
        .filter_map(|issue| full.iter().position(|one| one == issue))
        .collect();
    at.sort_unstable();
    at.dedup();
    let block: Vec<String> = at.iter().map(|&i| full[i].clone()).collect();
    (!block.is_empty()).then_some(block)
}

/// Ranks the block within its group.
fn rank_request(
    prepared: &PreparedPlanning,
    group: &str,
    full: &[String],
    visible: &[String],
    issues: &[String],
    direction: MoveDirection,
) -> PlanningMove {
    let bad = || refused(false, None, move_words::bad_move());
    let nothing = || refused(false, None, move_words::nothing_to_move());
    let Some(block) = block_of(prepared, full, issues) else {
        return bad();
    };
    let moved: HashSet<&str> = block.iter().map(String::as_str).collect();
    let rest: Vec<String> = full
        .iter()
        .filter(|one| !moved.contains(one.as_str()))
        .cloned()
        .collect();
    // The anchor is always a VISIBLE issue outside the block, so it is never moved.
    let (new_full, before, after) = match direction {
        MoveDirection::Up => {
            let Some(first) = visible.iter().position(|id| moved.contains(id.as_str())) else {
                return bad();
            };
            let Some(anchor) = visible[..first]
                .iter()
                .rev()
                .find(|id| !moved.contains(id.as_str()))
                .cloned()
            else {
                return nothing();
            };
            let mut new_full: Vec<String> = rest.clone();
            let at = new_full.iter().position(|one| one == &anchor).unwrap_or(0);
            new_full.splice(at..at, block.clone());
            (new_full, Some(anchor), None)
        }
        MoveDirection::Down => {
            let Some(last) = visible.iter().rposition(|id| moved.contains(id.as_str())) else {
                return bad();
            };
            let Some(anchor) = visible[last + 1..]
                .iter()
                .find(|id| !moved.contains(id.as_str()))
                .cloned()
            else {
                return nothing();
            };
            let mut new_full: Vec<String> = rest.clone();
            let at = new_full
                .iter()
                .position(|one| one == &anchor)
                .map_or(new_full.len(), |at| at + 1);
            new_full.splice(at..at, block.clone());
            (new_full, None, Some(anchor))
        }
        MoveDirection::First => {
            if rest.is_empty() {
                return nothing();
            }
            // `First` and `Last` use the full order: the anchor can be a hidden issue, which
            // `check_before_send` still finds in the complete list. The block still goes to the
            // very top or bottom, past every hidden issue too.
            let mut new_full = block.clone();
            new_full.extend(rest.clone());
            let anchor = rest.first().cloned();
            (new_full, anchor, None)
        }
        MoveDirection::Last => {
            if rest.is_empty() {
                return nothing();
            }
            let mut new_full = rest.clone();
            new_full.extend(block.clone());
            let anchor = rest.last().cloned();
            (new_full, None, anchor)
        }
    };
    if new_full == full {
        return nothing();
    }
    let place = group_place(group);
    ready(IssueMoveRequest {
        board: prepared.board,
        issues: block.clone(),
        from_places: block.iter().map(|_| place.clone()).collect(),
        to_place: place,
        before,
        after,
    })
}

/// Moves the block to another group, with no anchor: it lands at the end of that group.
/// `to_place` was checked by the caller: another group of this board.
fn place_request(
    prepared: &PreparedPlanning,
    group: &str,
    full: &[String],
    issues: &[String],
    to_place: &str,
) -> PlanningMove {
    let bad = || refused(false, None, move_words::bad_move());
    let Some(block) = block_of(prepared, full, issues) else {
        return bad();
    };
    let from_place = group_place(group);
    ready(IssueMoveRequest {
        board: prepared.board,
        issues: block.clone(),
        from_places: block.iter().map(|_| from_place.clone()).collect(),
        to_place: to_place.to_owned(),
        before: None,
        after: None,
    })
}

#[cfg(test)]
#[path = "planning_move/tests.rs"]
mod tests;
