//! The rules of moves and ranks (story 8.4), as pure functions: plain data in, plain data out. No
//! network, no SQL, no clock. The engine (`sync/engine/moves*.rs`) reads the lists and sends; these
//! functions decide.
//!
//! - **Which request** ([`request_kind`]): a move to a sprint, a move to the backlog, or only a new
//!   order (every issue is in the place where it goes).
//! - **Before sending** ([`places_before_send`], [`check_before_send`]): from complete lists that
//!   were read just now, every issue must still be in the place where the person saw it, the target
//!   sprint must be open on this board, and the issue to rank next to must be in the target list.
//! - **After an unclear move** ([`places_to_check`], [`check_unclear`]): a read that started after
//!   the request ended. A place move is decided by the place of each issue in complete lists of the
//!   target and of the old place. An order-only move is proved only by a complete list that shows
//!   exactly the wanted order next to the anchor: the place proves nothing, and the answer is never
//!   "not made", because other people can change an order.

use std::collections::HashSet;
use std::ops::Range;

use super::change::{ChangeKind, MoveAnchor, MoveChange, PendingChange};
use super::check::{FieldCheck, Order, check_move_issue};
use super::groups::IssueResult;
use super::move_words;
use super::place::Place;
use super::words::Words;
use super::{PendingState, is_open};
use crate::writes::apply::BatchMoveResult;
use crate::writes::batches::{MAX_BATCH, RankStep, rank_plan};
use crate::writes::outcome::{WriteOutcome, WriteResult};

/// Which request a move sends for each group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestKind {
    /// `POST /rest/agile/1.0/sprint/{id}/issue`, with the rank fields. Used when the issues go to
    /// a sprint and at least one of them comes from another place.
    ToSprint(u64),
    /// `POST /rest/agile/1.0/backlog/{board}/issue`, with the rank fields. Used when the issues go
    /// to the backlog and at least one of them comes from another place. The board endpoint is the
    /// only backlog endpoint that takes a rank, and a later group needs one (it goes after the
    /// last issue of the group before it), so it is used for every group, also the first.
    ToBacklog,
    /// `PUT /rest/agile/1.0/issue/rank`. Used when every issue is in the place where it goes.
    RankOnly,
}

/// The request kind of a move. `None` only for a move whose places do not parse (a saved move is
/// never restored with such places, so this is a guard).
pub fn request_kind(moved: &MoveChange) -> Option<RequestKind> {
    let to = Place::parse(&moved.to_place)?;
    if moved.from_place.iter().all(|from| *from == moved.to_place) {
        return Some(RequestKind::RankOnly);
    }
    Some(match to {
        Place::Sprint(id) => RequestKind::ToSprint(id),
        Place::Backlog => RequestKind::ToBacklog,
    })
}

/// The rank requests of a move, one for each group, in order. The first group goes next to the
/// anchor. Every later group goes AFTER the last issue of the group before it (`rank_plan`), which
/// is never one of its own issues. A later group is sent only when every issue before it is done
/// (`gate_groups`), so that anchor is always an issue that moved.
pub fn plan_steps(moved: &MoveChange) -> Vec<RankStep> {
    rank_plan(
        &moved.issues,
        moved.anchor.before.as_deref(),
        moved.anchor.after.as_deref(),
    )
}

/// The parts of each group: `0..50`, `50..100`, and so on.
pub fn group_ranges(count: usize) -> Vec<Range<usize>> {
    (0..count)
        .step_by(MAX_BATCH)
        .map(|start| start..(start + MAX_BATCH).min(count))
        .collect()
}

/// The places to read before sending: each place that an issue comes from (in order, once), and the
/// target when an anchor must be found in it and no issue comes from it.
pub fn places_before_send(moved: &MoveChange) -> Vec<Place> {
    let mut places: Vec<Place> = Vec::new();
    for from in &moved.from_place {
        if let Some(place) = Place::parse(from)
            && !places.contains(&place)
        {
            places.push(place);
        }
    }
    if let Some(to) = Place::parse(&moved.to_place)
        && (moved.anchor.before.is_some() || moved.anchor.after.is_some())
        && !places.contains(&to)
    {
        places.push(to);
    }
    places
}

/// One complete list, in Jira's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceList {
    /// The place that the list is for.
    pub place: Place,
    /// The issue IDs, in Jira's order. Only a COMPLETE list may be given: every page was read.
    pub issues: Vec<String>,
}

fn list_of(lists: &[PlaceList], place: Place) -> Option<&PlaceList> {
    lists.iter().find(|list| list.place == place)
}

fn anchor_of(anchor: &MoveAnchor) -> Option<&str> {
    anchor.before.as_deref().or(anchor.after.as_deref())
}

/// Checks a move against lists that were read just now. `open_sprints` are the IDs of the open
/// (active and future) sprints that the board shows. Nothing is sent unless this is `Ok`.
///
/// - The target sprint, and every sprint that an issue comes from, must be open on this board.
/// - Every issue must be in the list of the place it came from. An issue that moves must not be in
///   the target list already (a contradiction: the board is not as it looked).
/// - An anchor must be in the target list.
pub fn check_before_send(
    moved: &MoveChange,
    open_sprints: &[u64],
    lists: &[PlaceList],
) -> Result<(), Words> {
    let (Some(to), true) = (
        Place::parse(&moved.to_place),
        moved.from_place.len() == moved.issues.len(),
    ) else {
        return Err(move_words::bad_move());
    };
    let open = |place: Place| match place {
        Place::Sprint(id) => open_sprints.contains(&id),
        Place::Backlog => true,
    };
    if !open(to) {
        return Err(move_words::sprint_not_open());
    }
    let sets: Vec<(Place, HashSet<&str>)> = lists
        .iter()
        .map(|list| (list.place, list.issues.iter().map(String::as_str).collect()))
        .collect();
    let set_of = |place: Place| sets.iter().find(|(p, _)| *p == place).map(|(_, s)| s);
    for (issue, from) in moved.issues.iter().zip(&moved.from_place) {
        let from = Place::parse(from).ok_or_else(move_words::bad_move)?;
        if !open(from) {
            return Err(move_words::board_changed());
        }
        let here = set_of(from).ok_or_else(move_words::not_read)?;
        if !here.contains(issue.as_str()) {
            return Err(move_words::board_changed());
        }
        if from != to && set_of(to).is_some_and(|target| target.contains(issue.as_str())) {
            return Err(move_words::board_changed());
        }
    }
    if let Some(anchor) = anchor_of(&moved.anchor) {
        let target = set_of(to).ok_or_else(move_words::not_read)?;
        if !target.contains(anchor) {
            return Err(move_words::anchor_missing());
        }
    }
    // Only a new order, and the list shows it already: a second press changes nothing.
    if moved.from_place.iter().all(|from| *from == moved.to_place)
        && let Some(target) = list_of(lists, to)
    {
        let wanted: Vec<&str> = moved.issues.iter().map(String::as_str).collect();
        if order_proved(&wanted, &moved.anchor, &target.issues) {
            return Err(move_words::nothing_to_move());
        }
    }
    Ok(())
}

/// True if a COMPLETE `list` shows `expected` in this order, with no other issue between them, next
/// to the anchor: ending right before the `before` issue, or starting right after the `after` one.
/// With no anchor it is false: no order was asked for, so none can be proved.
pub fn order_proved(expected: &[&str], anchor: &MoveAnchor, list: &[String]) -> bool {
    let Some(first) = expected.first() else {
        return false;
    };
    let Some(start) = list.iter().position(|id| id == first) else {
        return false;
    };
    let end = start + expected.len();
    let Some(block) = list.get(start..end) else {
        return false;
    };
    if !block
        .iter()
        .map(String::as_str)
        .eq(expected.iter().copied())
    {
        return false;
    }
    match (&anchor.before, &anchor.after) {
        (Some(before), None) => list.get(end).is_some_and(|next| next == before),
        (None, Some(after)) => start > 0 && list.get(start - 1).is_some_and(|prev| prev == after),
        _ => false,
    }
}

/// The issues that must stand in order, next to the anchor, for the issue at `index` to be proved:
/// every issue of the groups up to and including its own, except those that are known not to have
/// moved (`Rejected`, `NotSent`, `NotMade`). A later group goes after an earlier one, so an earlier
/// group's order is part of this one's.
fn expected_order(change: &PendingChange, moved: &MoveChange, index: usize) -> Vec<String> {
    let end = ((index / MAX_BATCH) + 1) * MAX_BATCH;
    moved
        .issues
        .iter()
        .zip(change.parts())
        .take(end)
        .filter(|(_, part)| {
            !matches!(
                part.state,
                PendingState::Rejected | PendingState::NotSent | PendingState::NotMade
            )
        })
        .map(|(issue, _)| issue.clone())
        .collect()
}

/// The indexes of the parts that are `Unclear`.
pub fn unclear_indexes(change: &PendingChange) -> Vec<usize> {
    change
        .parts()
        .iter()
        .enumerate()
        .filter(|(_, part)| part.state == PendingState::Unclear)
        .map(|(index, _)| index)
        .collect()
}

/// The places to read to check the unclear parts of a move: the target (always), and the old place
/// of each unclear issue that came from another place.
pub fn places_to_check(change: &PendingChange) -> Vec<Place> {
    let ChangeKind::Move(moved) = change.kind() else {
        return Vec::new();
    };
    let mut places: Vec<Place> = Vec::new();
    if let Some(to) = Place::parse(&moved.to_place) {
        places.push(to);
    }
    for index in unclear_indexes(change) {
        let from = moved.from_place.get(index).map(String::as_str);
        if let Some(from) = from.and_then(Place::parse)
            && !places.contains(&from)
        {
            places.push(from);
        }
    }
    places
}

/// What a check found for one unclear issue of a move.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveVerdict {
    /// The position of the issue (and of its part).
    pub index: usize,
    /// What the read proves.
    pub check: FieldCheck,
    /// True for a place move with an anchor that is now `Done` by its place while the list does not
    /// prove the order. The words say that the order was not checked.
    pub order_unproved: bool,
}

/// Checks every unclear part of a move against complete lists (`lists`, read by a read that started
/// at `read_started`). A list that was not read is simply not in `lists`: what needs it stays
/// unclear. For each unclear issue:
///
/// - **a place move** (it came from another place): in the target and not in the old place is
///   `Done`. In the old place and not in the target is "not made", but only after the same 60
///   second wait as the other checks (`check_move_issue`). In both, in neither, or a list that is
///   missing: unclear. The order is not needed for `Done`; `order_unproved` says whether the list
///   proves it.
/// - **an order-only issue** (it came from the place it goes to): `Done` only if the target list
///   proves the order. Every other result is unclear, never "not made".
pub fn check_unclear(
    change: &PendingChange,
    lists: &[PlaceList],
    read_started: i64,
) -> Vec<MoveVerdict> {
    let ChangeKind::Move(moved) = change.kind() else {
        return Vec::new();
    };
    let target = Place::parse(&moved.to_place).and_then(|to| list_of(lists, to));
    unclear_indexes(change)
        .into_iter()
        .filter_map(|index| {
            let issue = moved.issues.get(index)?;
            let from_text = moved.from_place.get(index)?;
            let ended = change.parts().get(index)?.request_ended;
            let in_target = target.map(|list| list.issues.contains(issue));
            let proved = || {
                let expected = expected_order(change, moved, index);
                let refs: Vec<&str> = expected.iter().map(String::as_str).collect();
                target.is_some_and(|list| order_proved(&refs, &moved.anchor, &list.issues))
            };
            if *from_text == moved.to_place {
                let order = if proved() {
                    Order::Proved
                } else {
                    Order::NotProved
                };
                let observed = (in_target == Some(true)).then_some(moved.to_place.as_str());
                let check = check_move_issue(
                    from_text,
                    &moved.to_place,
                    observed,
                    order,
                    read_started,
                    ended,
                );
                return Some(MoveVerdict {
                    index,
                    check,
                    order_unproved: false,
                });
            }
            let in_old = Place::parse(from_text)
                .and_then(|from| list_of(lists, from))
                .map(|list| list.issues.contains(issue));
            let observed = match (in_target, in_old) {
                (Some(true), Some(false)) => Some(moved.to_place.as_str()),
                (Some(false), Some(true)) => Some(from_text.as_str()),
                _ => None,
            };
            let check = check_move_issue(
                from_text,
                &moved.to_place,
                observed,
                Order::NotAsked,
                read_started,
                ended,
            );
            let asked_order = anchor_of(&moved.anchor).is_some();
            let order_unproved = check == FieldCheck::Done && asked_order && !proved();
            Some(MoveVerdict {
                index,
                check,
                order_unproved,
            })
        })
        .collect()
}

/// When the request of the unclear parts ended, for the automatic check: the LATEST end of an
/// unclear part of a move, so the 60 seconds have passed for all of them (`None` if one end is not
/// known). For any other change, the end of its one part.
pub fn unclear_end(change: &PendingChange) -> Option<i64> {
    match change.kind() {
        ChangeKind::Move(_) => {
            let ends: Vec<Option<i64>> = change
                .parts()
                .iter()
                .filter(|part| part.state == PendingState::Unclear)
                .map(|part| part.request_ended)
                .collect();
            if ends.is_empty() || ends.iter().any(Option::is_none) {
                return None;
            }
            ends.into_iter().flatten().max()
        }
        _ => change.parts().first().and_then(|part| part.request_ended),
    }
}

/// The result of each asked issue of one group, from what the write client gave. A 204 is done for
/// every issue. A 207 gives a result for each issue (an issue that the reply leaves out is
/// unclear). A request with no per-issue answer (a rejection, nothing sent, an unclear status) is
/// the same for every issue. `batch` is `None` for a move to a sprint, which has no per-issue
/// answer: any other status than 204 is the same for every issue.
pub fn issue_results(
    result: &WriteResult,
    batch: Option<&BatchMoveResult>,
    asked: &[String],
) -> Vec<IssueResult> {
    let whole = |outcome: WriteOutcome| match outcome {
        WriteOutcome::Done => IssueResult::Done,
        WriteOutcome::Rejected => IssueResult::Rejected,
        WriteOutcome::NotSent => IssueResult::NotSent,
        WriteOutcome::Unclear => IssueResult::Unclear,
    };
    let Some(batch) = batch else {
        return vec![whole(result.outcome); asked.len()];
    };
    let per_issue =
        !(batch.done.is_empty() && batch.rejected.is_empty() && batch.unclear.is_empty());
    // A whole request is `Done` only on a 204. A 207 is never `Done` as a whole.
    if result.outcome == WriteOutcome::Done || !per_issue {
        return vec![whole(result.outcome); asked.len()];
    }
    asked
        .iter()
        .map(|id| {
            if batch.done.contains(id) {
                IssueResult::Done
            } else if batch.rejected.iter().any(|(rejected, _)| rejected == id) {
                IssueResult::Rejected
            } else {
                IssueResult::Unclear
            }
        })
        .collect()
}

/// The words of a move in one line, for the list of changes: how many issues, and how many are in
/// each state.
pub fn change_text(change: &PendingChange) -> String {
    let count = |wanted: &[PendingState]| {
        change
            .parts()
            .iter()
            .filter(|part| wanted.contains(&part.state))
            .count()
    };
    let total = change.parts().len();
    let mut parts: Vec<String> = Vec::new();
    for (wanted, words) in [
        (&[PendingState::Done][..], "done"),
        (&[PendingState::Saved, PendingState::Sending][..], "waiting"),
        (&[PendingState::Unclear][..], "not known"),
        (&[PendingState::Rejected][..], "rejected"),
        (&[PendingState::NotSent][..], "not sent"),
        (&[PendingState::NotMade][..], "not made"),
        (
            &[PendingState::ClosedUnknown][..],
            "closed, result not known",
        ),
    ] {
        let n = count(wanted);
        if n > 0 {
            parts.push(format!("{n} {words}"));
        }
    }
    let noun = if total == 1 { "issue" } else { "issues" };
    format!("{total} {noun}: {}", parts.join(", "))
}

/// True if any part of the change is open (saved, sending or unclear).
pub fn any_open(change: &PendingChange) -> bool {
    change.parts().iter().any(|part| is_open(part.state))
}

#[cfg(test)]
mod tests;
