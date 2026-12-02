//! The check of an unclear move (story 8.4). It is a READ only: the complete lists of the target
//! place and of the old places that the check needs, started AFTER the request ended
//! (`moves_read.rs`). `pending::moves::check_unclear` decides for each unclear issue; this file
//! applies the verdicts under the write lock, on the freshest row.
//!
//! The same rules as the other changes: a person can check at any time (also during a pause, never
//! during a hold), and by itself ONCE for each run of the app, after a sync that worked, at least
//! 60 seconds after the request ended (`check_due`). A check that proves nothing leaves the issue
//! unclear. A check never sends a request that changes anything, and never goes through
//! `apply_verdict` (which settles part 0 only).
//!
//! - A place move: in the target and not in the old place is done. In the old place and not in the
//!   target is "not made", only after the 60 seconds and never on a real site (story 8.9). Anything
//!   else stays unclear.
//! - A change of order only: done only if a complete list shows exactly the wanted order next to the
//!   anchor. Every other result stays unclear, never "not made".
//! - A place move with an anchor is done by its place. If the list does not prove the order, the
//!   change keeps a message that says so.

use std::sync::Arc;

use super::Engine;
use super::moves::part_words;
use super::writes::{Ready, Scope, on_outbox, take_lock};
use crate::pending::moves::check_unclear;
use crate::pending::words::{self, Words};
use crate::pending::{
    ChangeKind, FieldCheck, PendingChange, PendingState, apply_field_check, move_words,
};
use crate::store::name;
use crate::store::outbox::{Message, Row};
use crate::writes_view::{AnswerKind, WriteAnswer, say};

/// The outcomes in the row saved under the write lock.
#[derive(Default)]
pub(super) struct Counts {
    done: usize,
    not_made: usize,
    unclear: usize,
}

fn answer_of(local_id: &str, issue_id: &str, counts: &Counts) -> WriteAnswer {
    let known = counts.done + counts.not_made;
    // A mix of `Done` and `NotMade` is not `Done`: the check settled every issue, and some did not
    // move. `AnswerKind` has no `Partial`, and `NotMade` is the closest: the check is not all done
    // and every result is known (`Unclear` would say that the result is not known). The title and
    // the text give both counts.
    let kind = if counts.unclear > 0 || known == 0 {
        AnswerKind::Unclear
    } else if counts.done > 0 {
        if counts.not_made > 0 {
            AnswerKind::NotMade
        } else {
            AnswerKind::Done
        }
    } else {
        AnswerKind::NotMade
    };
    let title = format!(
        "{} moved, {} not made, {} still not known",
        counts.done, counts.not_made, counts.unclear
    );
    let what_to_do = if counts.unclear > 0 {
        "The check could not tell for some issues. Look at the board in Jira, and start a new move for any issue that was not made, or close them."
    } else if counts.done > 0 && counts.not_made > 0 {
        "Some issues moved and some were not made. Check the board, then start a new move for the issues that still need it."
    } else if counts.done > 0 {
        "The check found the issues where you sent them."
    } else if counts.not_made > 0 {
        "Start a new move if the issues still need it."
    } else {
        "The check could not tell. Look at the board in Jira, or close the issues."
    };
    WriteAnswer {
        question: None,
        kind,
        local_id: Some(local_id.to_owned()),
        issue_id: issue_id.to_owned(),
        screen_name: title.clone(),
        title,
        what_to_do: what_to_do.to_owned(),
        unavailable: false,
    }
}

impl Engine {
    /// Checks the unclear issues of one move. `started` is when the check began, before any read:
    /// every read starts at or after it, and `check_move_issue` needs it to be after the end.
    pub(super) async fn check_move(
        self: &Arc<Self>,
        scope: &Scope,
        ready: &Ready,
        row: Row,
        started: i64,
    ) -> WriteAnswer {
        let issue_id = row.change.issue_id().to_owned();
        let ChangeKind::Move(moved) = row.change.kind() else {
            return crate::sync::engine::writes::answer(
                AnswerKind::Unclear,
                None,
                &issue_id,
                words::wrong_state(),
                false,
            );
        };
        // A board that cannot be named is not refreshed (there is no board to ask about).
        let board: Option<u32> = moved.board.parse().ok();
        let lists = self
            .read_to_check_move(&ready.client, &row.change, ready.mine.generation())
            .await;
        let mut verdicts = check_unclear(&row.change, &lists, started);
        // On a real site the old place proves nothing: Jira may have moved the issue, and someone may
        // have moved it back. "Not made" would ask the person to undo that. They can close the change.
        if !name::is_test_name(&self.db_name) {
            verdicts.retain(|verdict| verdict.check == FieldCheck::Done);
        }
        // At least one issue was proved where it was sent: the board should read again (rule 8).
        // The kind of the answer is not `Done` when other issues were not made.
        let any_done = verdicts
            .iter()
            .any(|verdict| verdict.check == FieldCheck::Done);
        let answer = self
            .apply_move_verdicts(scope, row, &verdicts, started)
            .await;
        self.changes_updated();
        if let (true, Some(board)) = (any_done, board) {
            self.ask_board(board).await;
        }
        answer
    }

    /// Applies the verdicts under the write lock, on the freshest row. A part that is no longer
    /// unclear (another window checked it) keeps its state.
    async fn apply_move_verdicts(
        self: &Arc<Self>,
        scope: &Scope,
        row: Row,
        verdicts: &[crate::pending::moves::MoveVerdict],
        started: i64,
    ) -> WriteAnswer {
        let issue_id = row.change.issue_id().to_owned();
        let local = row.change.local_id().to_owned();
        match self.settle_fresh(scope, &local, verdicts, started).await {
            Ok((_, counts)) => answer_of(&local, &issue_id, &counts),
            Err(words) => crate::sync::engine::writes::answer(
                AnswerKind::NotSent,
                None,
                &issue_id,
                words,
                false,
            ),
        }
    }

    /// Takes the write lock, reads the freshest row of the change, applies the verdicts to its parts
    /// that are STILL unclear and saves it. Nothing is saved from a copy in memory, so a check, a
    /// close or a confirmation of the same change at the same time is never undone. Returns the
    /// saved change and its counts. `Err`: busy, gone, or the save failed; nothing changed.
    pub(super) async fn settle_fresh(
        self: &Arc<Self>,
        scope: &Scope,
        local_id: &str,
        verdicts: &[crate::pending::moves::MoveVerdict],
        started: i64,
    ) -> Result<(PendingChange, Counts), Words> {
        let outbox = &scope.outbox;
        let Ok(Some(held)) = take_lock(outbox).await else {
            return Err(say::busy());
        };
        let (site, account, id) = (
            scope.site.clone(),
            scope.account.clone(),
            local_id.to_owned(),
        );
        let fresh = on_outbox(outbox, move |outbox| outbox.load(&site, &account))
            .await
            .ok()
            .and_then(|loaded| loaded.rows.into_iter().find(|r| r.change.local_id() == id));
        let Some(fresh) = fresh else {
            return Err(say::no_such_change());
        };
        let (next, counts, message) = settle(&fresh.change, verdicts, started);
        if next != fresh.change {
            let (snapshot, now) = (next.clone(), self.now_secs());
            let saved = on_outbox(outbox, move |outbox| {
                let message = message.or_else(|| part_words(&snapshot));
                outbox.save_checked(&snapshot, message.as_ref(), now)
            })
            .await;
            if saved.is_err() {
                return Err(say::save_failed());
            }
        }
        drop(held);
        Ok((next, counts))
    }
}

/// Applies each verdict to the part that it is for, if that part is still unclear. Returns the new
/// change, the counts of the row that is really saved, and the message to keep (if any). The
/// counts come from the saved row's parts, not from the verdicts this check settled: two checks
/// of one change at the same time answer the same counts, and a check that settles nothing
/// (another check settled every part first) answers what the row says instead of `0 moved,
/// 0 not made, 0 still not known`.
fn settle(
    change: &PendingChange,
    verdicts: &[crate::pending::moves::MoveVerdict],
    started: i64,
) -> (PendingChange, Counts, Option<Message>) {
    let mut next = change.clone();
    let mut message: Option<Words> = None;
    for verdict in verdicts {
        // `StillUnclear` returns the change as it is. A part that is not unclear is refused: skip.
        let Ok(applied) = apply_field_check(&next, verdict.index, &verdict.check, started) else {
            continue;
        };
        next = applied;
        match &verdict.check {
            FieldCheck::Done => {
                if verdict.order_unproved && message.is_none() {
                    message = Some(move_words::order_not_proved());
                }
            }
            FieldCheck::NotMade => {
                message = Some(words::not_made());
            }
            FieldCheck::ChangedElsewhere { .. } => {
                message = Some(words::changed_elsewhere());
            }
            FieldCheck::StillUnclear => {}
        }
    }
    let mut counts = Counts::default();
    for part in next.parts() {
        match part.state {
            PendingState::Done => counts.done += 1,
            // Jira clearly said no, or the request never went out: it is known that it did not move.
            PendingState::NotMade | PendingState::Rejected | PendingState::NotSent => {
                counts.not_made += 1;
            }
            PendingState::Unclear
            | PendingState::ClosedUnknown
            | PendingState::Queued
            | PendingState::Saved
            | PendingState::Sending
            | PendingState::Partial => counts.unclear += 1,
        }
    }
    (next, counts, message.map(Message::of))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pending::PendingState;
    use crate::pending::change::fixtures::*;
    use crate::pending::moves::MoveVerdict;
    use crate::pending::transitions::{mark_sending, mark_unclear};

    fn unclear(issues: &[&str]) -> PendingChange {
        let change = moved("m", issues, "sprint-1");
        let sending = mark_sending(&change, change.all_parts()).unwrap();
        mark_unclear(&sending, sending.all_parts(), 100).unwrap()
    }

    fn verdict(index: usize, check: FieldCheck) -> MoveVerdict {
        MoveVerdict {
            index,
            check,
            order_unproved: false,
        }
    }

    #[test]
    fn each_verdict_settles_its_own_part_and_the_rest_stay_unclear() {
        let change = unclear(&["10001", "10002", "10003"]);
        let verdicts = [
            verdict(0, FieldCheck::Done),
            verdict(1, FieldCheck::NotMade),
            verdict(2, FieldCheck::StillUnclear),
        ];
        let (next, counts, message) = settle(&change, &verdicts, 500);
        let states: Vec<_> = next.parts().iter().map(|p| p.state).collect();
        assert_eq!(
            states,
            [
                PendingState::Done,
                PendingState::NotMade,
                PendingState::Unclear
            ]
        );
        assert_eq!((counts.done, counts.not_made, counts.unclear), (1, 1, 1));
        assert_eq!(message.unwrap().title, words::not_made().title);
        assert_eq!(next.parts()[0].fresh_from, Some(500));
    }

    #[test]
    fn a_part_that_is_not_unclear_any_more_is_skipped() {
        let change = unclear(&["10001", "10002"]);
        let (first, _, _) = settle(&change, &[verdict(0, FieldCheck::Done)], 500);
        // Another window settled part 0 already: a second Done for it changes nothing.
        let (next, counts, _) = settle(
            &first,
            &[verdict(0, FieldCheck::Done), verdict(1, FieldCheck::Done)],
            600,
        );
        assert_eq!(next.parts()[0], first.parts()[0]);
        assert_eq!(next.parts()[1].state, PendingState::Done);
        // The counts say what the saved row holds (both parts done), not what this check settled.
        assert_eq!((counts.done, counts.not_made, counts.unclear), (2, 0, 0));
    }

    #[test]
    fn an_issue_that_was_not_sent_is_known_and_never_counts_as_unclear() {
        // The first issue is unclear, and the second was never sent because of that.
        let change = moved("m", &["10001", "10002"], "sprint-1");
        let sending = mark_sending(&change, 0..1).unwrap();
        let unclear = mark_unclear(&sending, 0..1, 100).unwrap();
        let mixed = crate::pending::transitions::mark_not_sent(&unclear, 1..2).unwrap();
        let (_, counts, _) = settle(&mixed, &[verdict(0, FieldCheck::Done)], 500);
        assert_eq!((counts.done, counts.not_made, counts.unclear), (1, 1, 0));
        // Not all of them moved, and every result is known.
        assert_eq!(answer_of("l", "1", &counts).kind, AnswerKind::NotMade);
    }

    #[test]
    fn two_checks_of_one_change_answer_the_counts_of_the_saved_row() {
        // Two checks read the same unclear move; the first settles every part. The second settles
        // nothing, but its answer still says what the saved row says, never `0 moved, 0 not made,
        // 0 still not known`.
        let change = unclear(&["10001", "10002"]);
        let verdicts = [verdict(0, FieldCheck::Done), verdict(1, FieldCheck::Done)];
        let (first, first_counts, _) = settle(&change, &verdicts, 500);
        let (second, second_counts, _) = settle(&first, &verdicts, 600);
        assert_eq!(second, first);
        assert_eq!(
            (
                first_counts.done,
                first_counts.not_made,
                first_counts.unclear
            ),
            (2, 0, 0)
        );
        assert_eq!(
            (
                second_counts.done,
                second_counts.not_made,
                second_counts.unclear
            ),
            (2, 0, 0)
        );
        assert_eq!(answer_of("l", "1", &second_counts).kind, AnswerKind::Done);
    }

    #[test]
    fn a_place_move_done_without_a_proved_order_keeps_a_message_that_says_so() {
        let change = unclear(&["10001"]);
        let verdict = MoveVerdict {
            index: 0,
            check: FieldCheck::Done,
            order_unproved: true,
        };
        let (next, counts, message) = settle(&change, &[verdict], 500);
        assert_eq!(next.state(), PendingState::Done);
        assert_eq!(counts.done, 1);
        assert_eq!(message.unwrap().title, move_words::order_not_proved().title);
    }

    #[test]
    fn the_answer_says_done_only_when_nothing_is_left_unclear() {
        let counts = |done, not_made, unclear| Counts {
            done,
            not_made,
            unclear,
        };
        let kind = |c: Counts| answer_of("l", "1", &c).kind;
        assert_eq!(kind(counts(2, 0, 0)), AnswerKind::Done);
        assert_eq!(kind(counts(0, 2, 0)), AnswerKind::NotMade);
        assert_eq!(kind(counts(1, 0, 1)), AnswerKind::Unclear);
        assert_eq!(kind(counts(0, 0, 3)), AnswerKind::Unclear);
        assert_eq!(kind(counts(0, 0, 0)), AnswerKind::Unclear);
    }

    /// Every mix of the three results a check can give. `Done` is never said when an issue was not
    /// made; a mix is `NotMade` (the no-`Partial` choice); the title gives every count and the text
    /// gives the results that the person has to act on.
    #[test]
    fn every_mix_of_done_not_made_and_unclear_says_what_happened() {
        for (done, not_made, unclear) in [
            (1, 0, 0),
            (0, 1, 0),
            (0, 0, 1),
            (2, 1, 0),
            (1, 2, 0),
            (1, 0, 1),
            (0, 1, 1),
            (1, 1, 1),
            (0, 0, 0),
        ] {
            let counts = Counts {
                done,
                not_made,
                unclear,
            };
            let answer = answer_of("l", "1", &counts);
            let case = format!("{done}/{not_made}/{unclear}");
            assert!(
                answer.title.contains(&format!("{done} moved")),
                "{case}: {}",
                answer.title
            );
            assert!(
                answer.title.contains(&format!("{not_made} not made")),
                "{case}: {}",
                answer.title
            );
            assert!(
                answer.title.contains(&format!("{unclear} still not known")),
                "{case}: {}",
                answer.title
            );
            let expect = if unclear > 0 || done + not_made == 0 {
                AnswerKind::Unclear
            } else if done == 0 {
                AnswerKind::NotMade
            } else if not_made == 0 {
                AnswerKind::Done
            } else {
                // Done and NotMade together: known, and not all done. No `Partial` kind exists.
                AnswerKind::NotMade
            };
            assert_eq!(answer.kind, expect, "{case}");
            if not_made > 0 {
                assert_ne!(answer.kind, AnswerKind::Done, "{case}");
                assert!(
                    !answer
                        .what_to_do
                        .contains("found the issues where you sent them"),
                    "{case}: {}",
                    answer.what_to_do
                );
            }
            if done > 0 && not_made > 0 && unclear == 0 {
                assert!(
                    answer
                        .what_to_do
                        .contains("Some issues moved and some were not made"),
                    "{case}: {}",
                    answer.what_to_do
                );
            }
            if unclear > 0 {
                assert!(
                    answer.what_to_do.contains("could not tell for some issues"),
                    "{case}: {}",
                    answer.what_to_do
                );
            }
        }
    }
}
