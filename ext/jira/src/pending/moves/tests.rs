use super::*;
use crate::pending::FieldCheck;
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
    assert!(check_before_send(&rank, &[2], &[list(Place::Sprint(2), &["1", "8", "9"])]).is_ok());
    assert!(check_before_send(&rank, &[2], &[list(Place::Sprint(2), &["1"])]).is_err());
    // The issues stand in the wanted order next to the anchor already: nothing to send.
    assert_eq!(
        check_before_send(&rank, &[2], &[list(Place::Sprint(2), &["8", "1", "9"])]).unwrap_err(),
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
fn the_line_names_every_state_of_a_mixed_move() {
    // Done, Rejected, NotSent and Unclear from one request, then a check turns one Unclear into
    // NotMade. Nothing is left out.
    let change = change_of(move_of(
        &["1", "2", "3", "4", "5"],
        &["backlog"; 5],
        "sprint-1",
        None,
        None,
    ));
    let sending = mark_sending(&change, 0..5).unwrap();
    let settled = settle_group(
        &sending,
        0..5,
        &[
            IssueResult::Done,
            IssueResult::Rejected,
            IssueResult::NotSent,
            IssueResult::Unclear,
            IssueResult::Unclear,
        ],
        10,
    )
    .unwrap();
    let checked = crate::pending::apply_field_check(&settled, 3, &FieldCheck::NotMade, 20).unwrap();
    assert_eq!(
        change_text(&checked),
        "5 issues: 1 done, 1 not known, 1 rejected, 1 not sent, 1 not made"
    );
    // Done and NotMade together: both are named, in that order.
    let mixed = change_of(move_of(
        &["1", "2"],
        &["backlog"; 2],
        "sprint-1",
        None,
        None,
    ));
    let sending = mark_sending(&mixed, 0..2).unwrap();
    let settled = settle_group(
        &sending,
        0..2,
        &[IssueResult::Done, IssueResult::Unclear],
        10,
    )
    .unwrap();
    let checked = crate::pending::apply_field_check(&settled, 1, &FieldCheck::NotMade, 20).unwrap();
    assert_eq!(change_text(&checked), "2 issues: 1 done, 1 not made");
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
