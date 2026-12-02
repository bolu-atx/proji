//! The safety rule of a move on an unknown order (story 8.4): the words when an unclear part
//! blocks a move (check or close, never a sync), every way that refusal ends, and the members that
//! are not saved. The states come from the real transitions, not from hand-written values.
//! NONE OF THESE TESTS HAS BEEN RUN.

use super::*;

use crate::overlay::Overlay;
use crate::pending::{
    ChangeKind, FieldCheck, PendingChange, apply_field_check, close_all_unclear, mark_sending,
    mark_unclear,
};

/// One `MoveOver` for part `index` of a move change on board 7, built the way `overlay.rs` builds
/// it, so a test can use the real transitions instead of hand-written states.
fn over_of(change: &PendingChange, index: usize) -> MoveOver {
    let ChangeKind::Move(moved) = change.kind() else {
        panic!("not a move");
    };
    let part = change.parts()[index];
    MoveOver {
        board: "7".to_owned(),
        to_place: moved.to_place.clone(),
        from_place: moved
            .from_place
            .get(index)
            .cloned()
            .unwrap_or_else(|| moved.to_place.clone()),
        state: part.state,
        request_ended: part.request_ended,
        fresh_from: part.fresh_from,
        message: None,
        dismissed: false,
        seq: 0,
    }
}

/// A move of one issue that ended `Unclear` at `ended`: the real transitions, not a hand-written
/// state. `from` is the place it was in.
fn unclear_move(issue: &str, from: &str, to: &str, ended: i64) -> PendingChange {
    let kind = ChangeKind::Move(crate::pending::MoveChange {
        board: "7".to_owned(),
        issues: vec![issue.to_owned()],
        from_place: vec![from.to_owned()],
        to_place: to.to_owned(),
        anchor: crate::pending::MoveAnchor {
            before: None,
            after: None,
        },
    });
    let change = PendingChange::new(crate::pending::change::fixtures::owner("m"), kind)
        .expect("a move restores");
    let sending = mark_sending(&change, 0..1).expect("saved becomes sending");
    mark_unclear(&sending, 0..1, ended).expect("sending becomes unclear")
}

/// Like `plan_moves`, but a member can be not available (`unavailable`), which `assembled.issues`
/// leaves out.
fn plan_moves_unavailable(
    sprint: &[&str],
    future: &[&str],
    backlog: &[&str],
    unavailable: &[&str],
    moves: &[(&str, MoveOver)],
) -> PreparedPlanning {
    let (mut data, query) = data(
        sprint,
        future,
        backlog,
        &[],
        unavailable,
        Filters::default(),
    );
    let mut table = Overlay::default();
    for (id, entry) in moves {
        table.moves.insert((*id).to_owned(), vec![entry.clone()]);
    }
    data.overlay = Some(table);
    planning::build(&data, &query, &times(), &shown(), 1)
}

/// Like `plan_moves`, but this board's saved data was read at `synced_at` (a UTC stamp): only a read
/// that started after a `Done` part's check ends its words.
fn plan_moves_read_at(
    synced_at: &str,
    sprint: &[&str],
    future: &[&str],
    backlog: &[&str],
    moves: &[(&str, MoveOver)],
) -> PreparedPlanning {
    let (mut data, query) = data(sprint, future, backlog, &[], &[], Filters::default());
    data.raw.board.as_mut().expect("a board").synced_at = Some(synced_at.to_owned());
    let mut table = Overlay::default();
    for (id, entry) in moves {
        table.moves.insert((*id).to_owned(), vec![entry.clone()]);
    }
    data.overlay = Some(table);
    planning::build(&data, &query, &times(), &shown(), 1)
}

#[test]
fn a_rank_is_refused_while_a_waiting_move_targets_the_group() {
    // Issue 9 waits in the backlog with an unclear move TO sprint 1: that group's order is unknown.
    // The words say that an unclear result is in the way, not that a sync will end it (a sync
    // never ends an unclear part: only a check or a close does).
    let change = unclear_move("9", "backlog", "sprint-1", 1_795_950_100);
    let prepared = plan_moves(&["1", "2"], &[], &["9"], &[("9", over_of(&change, 0))]);
    let got = ask(&prepared, &["sprint:1/1"], PlanningMoveKind::Down, None);
    assert!(got.request.is_none(), "nothing is sent");
    assert_eq!(got.title, crate::pending::move_words::move_unclear().title);
}

#[test]
fn a_saved_move_to_the_group_blocks_a_rank_of_its_other_issues() {
    // A `Saved` move of issue 9 targets sprint 1. None of sprint 1's own order (issues 1 and 2)
    // is waiting, but the group's order is still unknown until the board syncs, so a rank of
    // issues 1 and 2 is refused with the wait words, not the unclear ones.
    let prepared = plan_moves(
        &["1", "2"],
        &[],
        &["9"],
        &[(
            "9",
            move_entry("7", "backlog", "sprint-1", PendingState::Saved, None),
        )],
    );
    let got = ask(&prepared, &["sprint:1/1"], PlanningMoveKind::Down, None);
    assert!(got.request.is_none(), "nothing is sent");
    assert_eq!(got.title, crate::pending::move_words::wait_for_sync().title);
}

#[test]
fn an_unclear_move_of_the_group_says_to_check_or_close_it() {
    // Issue 2's move ended unclear: its group's order is unknown, and nothing but a check or a
    // close ends that. The words must not send the person to a sync that can never help.
    let change = unclear_move("2", "sprint-1", "sprint-2", 1_795_950_100);
    let prepared = plan_moves(&["1", "2"], &[], &[], &[("2", over_of(&change, 0))]);
    let words = crate::pending::move_words::move_unclear();
    let rank = ask(&prepared, &["sprint:1/1"], PlanningMoveKind::Down, None);
    assert!(rank.request.is_none(), "nothing is sent");
    assert_eq!(rank.title, words.title);
    assert_eq!(rank.what_to_do, words.what_to_do);
    assert!(rank.what_to_do.contains("Check or close"));
    // The unclear issue itself cannot move either, to a place as well. Its open move shows it in
    // sprint 2 already (story 8.10): that is its row now.
    let place = ask(
        &prepared,
        &["sprint:2/2"],
        PlanningMoveKind::Place,
        Some("backlog"),
    );
    assert!(place.request.is_none(), "nothing is sent");
    assert_eq!(place.title, words.title);
    // Another row of the same group, which has no open move, still goes to a place: only a rank
    // builds on the group's order.
    let free = ask(
        &prepared,
        &["sprint:1/1"],
        PlanningMoveKind::Place,
        Some("backlog"),
    );
    free.request.expect("a request is built");
}

#[test]
fn the_unclear_words_win_over_a_move_that_only_waits_for_a_sync() {
    // The group holds a `Saved` move (a sync ends that) and another issue's UNCLEAR move targets
    // it: the person has to act on the unclear change either way, so its words are the ones shown.
    let unclear = unclear_move("9", "backlog", "sprint-1", 1_795_950_100);
    let prepared = plan_moves(
        &["1", "2"],
        &[],
        &["9"],
        &[
            (
                "2",
                move_entry("7", "sprint-1", "sprint-2", PendingState::Saved, None),
            ),
            ("9", over_of(&unclear, 0)),
        ],
    );
    let got = ask(&prepared, &["sprint:1/1"], PlanningMoveKind::Down, None);
    assert!(got.request.is_none(), "nothing is sent");
    assert_eq!(got.title, crate::pending::move_words::move_unclear().title);
}

#[test]
fn every_way_an_unclear_move_can_end_lets_the_order_be_used_again() {
    // The refusal ends only when the part stops waiting: a check that proves nothing keeps it, a
    // check that says "not made" ends it, closing it ends it, and a check that says "done" waits
    // for a board read that STARTED after the check (`fresh_from`), never for an older one.
    let change = unclear_move("2", "sprint-1", "sprint-2", 1_795_950_100);
    let words = crate::pending::move_words::move_unclear();
    let rank =
        |prepared: &PreparedPlanning| ask(prepared, &["sprint:1/1"], PlanningMoveKind::Down, None);

    let blocked = plan_moves(&["1", "2"], &[], &[], &[("2", over_of(&change, 0))]);
    let got = rank(&blocked);
    assert!(got.request.is_none(), "an unclear part blocks");
    assert_eq!(got.title, words.title);

    // A check that proves nothing (a read too early, or a list that proves nothing).
    let still = apply_field_check(&change, 0, &FieldCheck::StillUnclear, 1_795_950_200)
        .expect("still unclear is applied");
    let prepared = plan_moves(&["1", "2"], &[], &[], &[("2", over_of(&still, 0))]);
    let got = rank(&prepared);
    assert!(got.request.is_none());
    assert_eq!(got.title, words.title);

    // A check that says the move was not made: the part is ended.
    let not_made = apply_field_check(&change, 0, &FieldCheck::NotMade, 1_795_950_200)
        .expect("not made is applied");
    let prepared = plan_moves(&["1", "2"], &[], &[], &[("2", over_of(&not_made, 0))]);
    rank(&prepared)
        .request
        .expect("the order can be used again");

    // Closing it without a check (after the warning): ended as `ClosedUnknown`.
    let closed = close_all_unclear(&change, true).expect("the warning closes every unclear part");
    let prepared = plan_moves(&["1", "2"], &[], &[], &[("2", over_of(&closed, 0))]);
    rank(&prepared)
        .request
        .expect("the order can be used again");

    // A check that proves "done": the order is still unknown until this board reads again.
    let done =
        apply_field_check(&change, 0, &FieldCheck::Done, 1_795_950_200).expect("done is applied");
    let old_read = plan_moves(&["1", "2"], &[], &[], &[("2", over_of(&done, 0))]);
    let got = rank(&old_read);
    assert!(got.request.is_none(), "the board has not read since");
    assert_eq!(
        got.title,
        crate::pending::move_words::wait_for_sync().title,
        "a done part waits for a sync, not for a check"
    );
    // A board read that started after the check ends the words; this one is at 12:00:00Z.
    let newer = plan_moves_read_at(
        "2026-11-29T12:00:00Z",
        &["1", "2"],
        &[],
        &[],
        &[("2", over_of(&done, 0))],
    );
    rank(&newer).request.expect("a newer read ends the wait");
}

#[test]
fn a_waiting_move_of_a_member_that_is_not_available_still_blocks_the_group() {
    // Issue 2 is in sprint 1's order, but Jira says it is not available, so it is not in
    // `assembled.issues`. Its move still makes the group's order unknown, so a rank is refused.
    let prepared = plan_moves_unavailable(
        &["1", "2"],
        &[],
        &[],
        &["2"],
        &[(
            "2",
            move_entry("7", "sprint-1", "sprint-2", PendingState::Saved, None),
        )],
    );
    let got = ask(&prepared, &["sprint:1/1"], PlanningMoveKind::Down, None);
    assert!(got.request.is_none(), "nothing is sent");
    assert_eq!(got.title, crate::pending::move_words::wait_for_sync().title);
}
