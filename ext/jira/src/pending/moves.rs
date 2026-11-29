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
mod tests {
    use super::*;
    use crate::pending::change::MoveAnchor;
    use crate::pending::change::fixtures::*;
    use crate::pending::groups::{GroupGate, gate_groups, group_inputs};
    use crate::pending::transitions::{mark_sending, settle_group};

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| (*id).to_owned()).collect()
    }

    fn move_of(
        issues: &[&str],
        from: &[&str],
        to: &str,
        before: Option<&str>,
        after: Option<&str>,
    ) -> MoveChange {
        MoveChange {
            board: "1".to_owned(),
            issues: ids(issues),
            from_place: ids(from),
            to_place: to.to_owned(),
            anchor: MoveAnchor {
                before: before.map(str::to_owned),
                after: after.map(str::to_owned),
            },
        }
    }

    fn change_of(moved: MoveChange) -> PendingChange {
        PendingChange::new(owner("m"), ChangeKind::Move(moved)).unwrap()
    }

    /// A move whose every part is `Unclear`, ended at 100.
    fn unclear(moved: MoveChange) -> PendingChange {
        let change = change_of(moved);
        let all = change.all_parts();
        let sending = mark_sending(&change, all.clone()).unwrap();
        crate::pending::transitions::mark_unclear(&sending, all, 100).unwrap()
    }

    fn list(place: Place, issues: &[&str]) -> PlaceList {
        PlaceList {
            place,
            issues: ids(issues),
        }
    }

    // ---- which request -------------------------------------------------------------------

    #[test]
    fn the_request_kind_follows_the_places() {
        let kind = |m: &MoveChange| request_kind(m).unwrap();
        assert_eq!(
            kind(&move_of(&["1"], &["backlog"], "sprint-3", None, None)),
            RequestKind::ToSprint(3)
        );
        assert_eq!(
            kind(&move_of(&["1"], &["sprint-3"], "backlog", None, None)),
            RequestKind::ToBacklog
        );
        assert_eq!(
            kind(&move_of(
                &["1", "2"],
                &["sprint-3", "sprint-3"],
                "sprint-3",
                Some("9"),
                None
            )),
            RequestKind::RankOnly
        );
        // One issue that comes from another place: a move, not only a rank.
        assert_eq!(
            kind(&move_of(
                &["1", "2"],
                &["sprint-3", "backlog"],
                "sprint-3",
                Some("9"),
                None
            )),
            RequestKind::ToSprint(3)
        );
    }

    #[test]
    fn the_steps_chain_after_the_last_issue_of_the_group_before() {
        let issues = many_issues(120);
        let refs: Vec<&str> = issues.iter().map(String::as_str).collect();
        let moved = move_of(&refs, &vec!["backlog"; 120], "sprint-3", None, Some("5"));
        let steps = plan_steps(&moved);
        assert_eq!(steps.len(), 3);
        assert_eq!(steps[0].after.as_deref(), Some("5"));
        assert_eq!(steps[0].before, None);
        assert_eq!(steps[1].after.as_deref(), Some(issues[49].as_str()));
        assert_eq!(steps[2].after.as_deref(), Some(issues[99].as_str()));
        for (step, range) in steps.iter().zip(group_ranges(120)) {
            assert_eq!(step.issues, issues[range]);
            // An anchor is never an issue of its own group.
            for anchor in step.before.iter().chain(step.after.iter()) {
                assert!(!step.issues.contains(anchor));
            }
        }
        let before = move_of(&refs, &vec!["backlog"; 120], "sprint-3", Some("5"), None);
        let steps = plan_steps(&before);
        assert_eq!(steps[0].before.as_deref(), Some("5"));
        assert_eq!(steps[1].before, None);
        assert_eq!(steps[1].after.as_deref(), Some(issues[49].as_str()));
    }

    #[test]
    fn group_ranges_cover_every_part_once() {
        assert!(group_ranges(0).is_empty());
        assert_eq!(group_ranges(1), vec![0..1]);
        assert_eq!(group_ranges(50), vec![0..50]);
        assert_eq!(group_ranges(51), vec![0..50, 50..51]);
        assert_eq!(group_ranges(120), vec![0..50, 50..100, 100..120]);
    }

    // ---- before sending ------------------------------------------------------------------

    #[test]
    fn the_places_to_read_before_sending_are_each_old_place_and_an_anchored_target() {
        let one = move_of(
            &["1", "2"],
            &["sprint-1", "backlog"],
            "sprint-2",
            None,
            None,
        );
        assert_eq!(
            places_before_send(&one),
            vec![Place::Sprint(1), Place::Backlog]
        );
        let anchored = move_of(&["1"], &["sprint-1"], "sprint-2", Some("9"), None);
        assert_eq!(
            places_before_send(&anchored),
            vec![Place::Sprint(1), Place::Sprint(2)]
        );
        let rank = move_of(&["1"], &["sprint-1"], "sprint-1", None, Some("9"));
        assert_eq!(places_before_send(&rank), vec![Place::Sprint(1)]);
    }

    #[test]
    fn a_move_goes_only_if_every_issue_is_where_it_was_seen() {
        let moved = move_of(&["1", "2"], &["backlog", "backlog"], "sprint-2", None, None);
        let good = [list(Place::Backlog, &["1", "2", "3"])];
        assert!(check_before_send(&moved, &[2], &good).is_ok());
        // The target sprint is closed, gone or not on this board.
        assert_eq!(
            check_before_send(&moved, &[3], &good).unwrap_err(),
            move_words::sprint_not_open()
        );
        // An issue left the place where it was seen.
        let gone = [list(Place::Backlog, &["1", "3"])];
        assert_eq!(
            check_before_send(&moved, &[2], &gone).unwrap_err(),
            move_words::board_changed()
        );
        // A list that was not read proves nothing.
        assert_eq!(
            check_before_send(&moved, &[2], &[]).unwrap_err(),
            move_words::not_read()
        );
        // An issue that is in the target list already contradicts the board.
        let both = [
            list(Place::Backlog, &["1", "2"]),
            list(Place::Sprint(2), &["2"]),
        ];
        assert!(check_before_send(&moved, &[2], &both).is_err());
        // The place an issue came from is a sprint that is no longer open.
        let from_closed = move_of(&["1"], &["sprint-1"], "sprint-2", None, None);
        let lists = [list(Place::Sprint(1), &["1"])];
        assert!(check_before_send(&from_closed, &[2], &lists).is_err());
        assert!(check_before_send(&from_closed, &[1, 2], &lists).is_ok());
    }

    #[test]
    fn an_anchor_must_be_in_the_target_list() {
        let moved = move_of(&["1"], &["backlog"], "sprint-2", None, Some("9"));
        let with = |target: &[&str]| [list(Place::Backlog, &["1"]), list(Place::Sprint(2), target)];
        assert!(check_before_send(&moved, &[2], &with(&["8", "9"])).is_ok());
        assert_eq!(
            check_before_send(&moved, &[2], &with(&["8"])).unwrap_err(),
            move_words::anchor_missing()
        );
        assert_eq!(
            check_before_send(&moved, &[2], &[list(Place::Backlog, &["1"])]).unwrap_err(),
            move_words::not_read()
        );
        // A rank inside one place: the one list holds the issues and the anchor.
        let rank = move_of(&["1"], &["sprint-2"], "sprint-2", Some("9"), None);
        assert!(
            check_before_send(&rank, &[2], &[list(Place::Sprint(2), &["1", "8", "9"])]).is_ok()
        );
        assert!(check_before_send(&rank, &[2], &[list(Place::Sprint(2), &["1"])]).is_err());
        // The issues stand in the wanted order next to the anchor already: nothing to send.
        assert_eq!(
            check_before_send(&rank, &[2], &[list(Place::Sprint(2), &["8", "1", "9"])])
                .unwrap_err(),
            move_words::nothing_to_move()
        );
    }

    // ---- order ---------------------------------------------------------------------------

    #[test]
    fn an_order_is_proved_only_by_an_exact_block_next_to_the_anchor() {
        let list = ids(&["7", "1", "2", "3", "9"]);
        let before = MoveAnchor {
            before: Some("9".to_owned()),
            after: None,
        };
        let after = MoveAnchor {
            before: None,
            after: Some("7".to_owned()),
        };
        assert!(order_proved(&["1", "2", "3"], &before, &list));
        assert!(order_proved(&["1", "2", "3"], &after, &list));
        // Wrong order, a gap, a missing issue, the wrong side: not proved.
        assert!(!order_proved(&["2", "1", "3"], &before, &list));
        assert!(!order_proved(&["1", "3"], &before, &list));
        assert!(!order_proved(&["1", "2", "4"], &before, &list));
        assert!(!order_proved(&["1", "2"], &before, &list));
        let wrong_side = MoveAnchor {
            before: None,
            after: Some("9".to_owned()),
        };
        assert!(!order_proved(&["1", "2", "3"], &wrong_side, &list));
        // The list ends before the block does.
        assert!(!order_proved(&["3", "9", "10"], &before, &list));
        // No anchor: no order was asked for, so none is proved.
        let none = MoveAnchor {
            before: None,
            after: None,
        };
        assert!(!order_proved(&["1", "2", "3"], &none, &list));
        assert!(!order_proved(&[], &before, &list));
    }

    // ---- an unclear move -----------------------------------------------------------------

    #[test]
    fn a_place_move_is_done_by_its_place_and_not_made_after_the_wait() {
        let change = unclear(move_of(
            &["1", "2", "3", "4"],
            &["sprint-1"; 4],
            "sprint-2",
            None,
            None,
        ));
        // 1: in the target only. 2: in the old place only. 3: in both. 4: in neither.
        let lists = [
            list(Place::Sprint(2), &["1", "3"]),
            list(Place::Sprint(1), &["2", "3"]),
        ];
        let early = check_unclear(&change, &lists, 120);
        let checks: Vec<&FieldCheck> = early.iter().map(|v| &v.check).collect();
        assert_eq!(checks[0], &FieldCheck::Done);
        // Before 60 seconds after the end, "not made" is not said.
        assert_eq!(checks[1], &FieldCheck::StillUnclear);
        assert_eq!(checks[2], &FieldCheck::StillUnclear);
        assert_eq!(checks[3], &FieldCheck::StillUnclear);
        let late = check_unclear(&change, &lists, 160);
        assert_eq!(late[0].check, FieldCheck::Done);
        assert_eq!(late[1].check, FieldCheck::NotMade);
        assert_eq!(late[2].check, FieldCheck::StillUnclear);
        assert_eq!(late[3].check, FieldCheck::StillUnclear);
    }

    #[test]
    fn a_read_that_started_before_the_end_proves_nothing() {
        let change = unclear(move_of(&["1"], &["sprint-1"], "sprint-2", None, None));
        let lists = [list(Place::Sprint(2), &["1"]), list(Place::Sprint(1), &[])];
        for started in [50, 99, 100] {
            let found = check_unclear(&change, &lists, started);
            assert_eq!(found[0].check, FieldCheck::StillUnclear, "{started}");
        }
        assert_eq!(
            check_unclear(&change, &lists, 101)[0].check,
            FieldCheck::Done
        );
    }

    #[test]
    fn a_missing_list_leaves_what_needs_it_unclear() {
        let change = unclear(move_of(&["1"], &["sprint-1"], "sprint-2", None, None));
        // The old place was not read: the target alone cannot prove a place move.
        let only_target = [list(Place::Sprint(2), &["1"])];
        assert_eq!(
            check_unclear(&change, &only_target, 500)[0].check,
            FieldCheck::StillUnclear
        );
        let only_old = [list(Place::Sprint(1), &["1"])];
        assert_eq!(
            check_unclear(&change, &only_old, 500)[0].check,
            FieldCheck::StillUnclear
        );
        assert_eq!(
            check_unclear(&change, &[], 500)[0].check,
            FieldCheck::StillUnclear
        );
    }

    #[test]
    fn a_place_move_with_an_anchor_is_done_by_its_place_and_says_if_the_order_is_not_proved() {
        let change = unclear(move_of(
            &["1", "2"],
            &["backlog", "backlog"],
            "sprint-2",
            Some("9"),
            None,
        ));
        let old = list(Place::Backlog, &[]);
        let ordered = [list(Place::Sprint(2), &["1", "2", "9"]), old.clone()];
        let found = check_unclear(&change, &ordered, 500);
        assert!(
            found
                .iter()
                .all(|v| v.check == FieldCheck::Done && !v.order_unproved)
        );
        let mixed = [list(Place::Sprint(2), &["2", "1", "9"]), old];
        let found = check_unclear(&change, &mixed, 500);
        assert!(
            found
                .iter()
                .all(|v| v.check == FieldCheck::Done && v.order_unproved)
        );
    }

    #[test]
    fn an_order_only_move_is_done_by_a_proved_order_and_never_not_made() {
        let change = unclear(move_of(
            &["1", "2"],
            &["sprint-1", "sprint-1"],
            "sprint-1",
            Some("9"),
            None,
        ));
        let proved = [list(Place::Sprint(1), &["5", "1", "2", "9"])];
        let found = check_unclear(&change, &proved, 100_000);
        assert!(found.iter().all(|v| v.check == FieldCheck::Done));
        // The right place, a wrong order: unclear, however late.
        for wrong in [
            ["5", "2", "1", "9"].as_slice(),
            ["1", "5", "2", "9"].as_slice(),
            ["1", "2", "5", "9"].as_slice(),
            ["9", "1", "2"].as_slice(),
        ] {
            let lists = [list(Place::Sprint(1), wrong)];
            let found = check_unclear(&change, &lists, 100_000);
            assert!(
                found.iter().all(|v| v.check == FieldCheck::StillUnclear),
                "{wrong:?}"
            );
        }
        // An issue that is not in the list at all: unclear too (never "not made").
        let lists = [list(Place::Sprint(1), &["5", "9"])];
        let found = check_unclear(&change, &lists, 100_000);
        assert!(found.iter().all(|v| v.check == FieldCheck::StillUnclear));
        // A read that started too early proves nothing, also with a proved order.
        assert_eq!(
            check_unclear(&change, &proved, 100)[0].check,
            FieldCheck::StillUnclear
        );
    }

    #[test]
    fn a_later_group_is_proved_with_the_groups_before_it() {
        let issues = many_issues(60);
        let refs: Vec<&str> = issues.iter().map(String::as_str).collect();
        let moved = move_of(&refs, &vec!["sprint-1"; 60], "sprint-1", None, Some("5"));
        let change = change_of(moved);
        // Group 1 done, group 2 unclear (the request ended at 100).
        let sending = mark_sending(&change, 0..50).unwrap();
        let settled = settle_group(&sending, 0..50, &[IssueResult::Done; 50], 50).unwrap();
        let sending = mark_sending(&settled, 50..60).unwrap();
        let settled = settle_group(&sending, 50..60, &[IssueResult::Unclear; 10], 100).unwrap();
        assert_eq!(unclear_indexes(&settled), (50..60).collect::<Vec<_>>());
        let mut shown = vec!["5".to_owned()];
        shown.extend(issues.iter().cloned());
        let proved = [PlaceList {
            place: Place::Sprint(1),
            issues: shown.clone(),
        }];
        let found = check_unclear(&settled, &proved, 500);
        assert_eq!(found.len(), 10);
        assert!(found.iter().all(|v| v.check == FieldCheck::Done));
        // The second group is not after the first: not proved.
        let mut swapped = vec!["5".to_owned()];
        swapped.extend(issues[50..].iter().cloned());
        swapped.extend(issues[..50].iter().cloned());
        let lists = [PlaceList {
            place: Place::Sprint(1),
            issues: swapped,
        }];
        let found = check_unclear(&settled, &lists, 500);
        assert!(found.iter().all(|v| v.check == FieldCheck::StillUnclear));
    }

    #[test]
    fn issues_that_did_not_move_are_left_out_of_the_expected_order() {
        let change = change_of(move_of(
            &["1", "2", "3"],
            &["sprint-1"; 3],
            "sprint-1",
            Some("9"),
            None,
        ));
        let sending = mark_sending(&change, 0..3).unwrap();
        let settled = settle_group(
            &sending,
            0..3,
            &[
                IssueResult::Rejected,
                IssueResult::Unclear,
                IssueResult::Unclear,
            ],
            100,
        )
        .unwrap();
        let lists = [list(Place::Sprint(1), &["2", "3", "9", "1"])];
        let found = check_unclear(&settled, &lists, 500);
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|v| v.check == FieldCheck::Done));
    }

    #[test]
    fn the_automatic_check_waits_for_the_latest_unclear_end() {
        let change = change_of(move_of(
            &["1", "2"],
            &["backlog"; 2],
            "sprint-1",
            None,
            None,
        ));
        let sending = mark_sending(&change, 0..2).unwrap();
        let settled = settle_group(
            &sending,
            0..2,
            &[IssueResult::Done, IssueResult::Unclear],
            300,
        )
        .unwrap();
        // Only the unclear parts count.
        assert_eq!(unclear_end(&settled), Some(300));
        assert_eq!(unclear_end(&change), None);
        let single = status("s", "10", "1", "2");
        assert_eq!(unclear_end(&single), None);
    }

    // ---- the results of a request --------------------------------------------------------

    fn batch(done: &[&str], rejected: &[(&str, u16)], unclear: &[&str]) -> BatchMoveResult {
        BatchMoveResult {
            result: WriteResult::unclear("t", "w", None),
            done: ids(done),
            rejected: rejected
                .iter()
                .map(|(id, status)| ((*id).to_owned(), *status))
                .collect(),
            unclear: ids(unclear),
        }
    }

    #[test]
    fn a_207_gives_a_result_for_each_issue_and_is_never_done_as_a_whole() {
        let asked = ids(&["1", "2", "3", "4"]);
        let b = batch(&["1"], &[("2", 400)], &["3"]);
        let results = issue_results(&b.result, Some(&b), &asked);
        // "4" is not in the reply at all: unclear.
        assert_eq!(
            results,
            [
                IssueResult::Done,
                IssueResult::Rejected,
                IssueResult::Unclear,
                IssueResult::Unclear
            ]
        );
        // Every issue 200 in a 207: each is done, the whole request is still unclear.
        let all = batch(&["1", "2", "3", "4"], &[], &[]);
        assert_eq!(all.result.outcome, WriteOutcome::Unclear);
        assert!(
            issue_results(&all.result, Some(&all), &asked)
                .iter()
                .all(|r| *r == IssueResult::Done)
        );
    }

    #[test]
    fn a_whole_answer_is_the_same_for_every_issue() {
        let asked = ids(&["1", "2"]);
        let empty = batch(&[], &[], &[]);
        for (outcome, expected) in [
            (WriteOutcome::Rejected, IssueResult::Rejected),
            (WriteOutcome::NotSent, IssueResult::NotSent),
            (WriteOutcome::Unclear, IssueResult::Unclear),
        ] {
            let result = WriteResult {
                outcome,
                ..WriteResult::unclear("t", "w", None)
            };
            assert_eq!(
                issue_results(&result, Some(&empty), &asked),
                vec![expected; 2]
            );
            assert_eq!(issue_results(&result, None, &asked), vec![expected; 2]);
        }
        let done = WriteResult::done("t", "w");
        let all = batch(&["1", "2"], &[], &[]);
        assert_eq!(
            issue_results(&done, Some(&all), &asked),
            vec![IssueResult::Done; 2]
        );
        assert_eq!(
            issue_results(&done, None, &asked),
            vec![IssueResult::Done; 2]
        );
    }

    // ---- the line for the list of changes -------------------------------------------------

    #[test]
    fn the_line_counts_the_issues_by_state() {
        let change = change_of(move_of(
            &["1", "2", "3"],
            &["backlog"; 3],
            "sprint-1",
            None,
            None,
        ));
        assert_eq!(change_text(&change), "3 issues: 3 waiting");
        let sending = mark_sending(&change, 0..3).unwrap();
        let settled = settle_group(
            &sending,
            0..3,
            &[
                IssueResult::Done,
                IssueResult::Rejected,
                IssueResult::Unclear,
            ],
            5,
        )
        .unwrap();
        assert_eq!(
            change_text(&settled),
            "3 issues: 1 done, 1 not known, 1 rejected"
        );
        let one = change_of(move_of(&["1"], &["backlog"], "sprint-1", None, None));
        assert_eq!(change_text(&one), "1 issue: 1 waiting");
        assert!(any_open(&one));
    }

    #[test]
    fn a_group_after_a_group_that_is_not_all_done_is_held() {
        // The gate is the existing one: this checks that the inputs of a move work with it.
        let change = moved_many("m", 120);
        let sending = mark_sending(&change, 0..50).unwrap();
        let mut results = vec![IssueResult::Done; 50];
        results[49] = IssueResult::Unclear;
        let settled = settle_group(&sending, 0..50, &results, 10).unwrap();
        assert_eq!(
            gate_groups(&group_inputs(&settled)),
            [GroupGate::Sent, GroupGate::Hold, GroupGate::Hold]
        );
    }
}
