//! What TSX gets about moving and ranking issues (story 8.4): plain data in Rust's words, one result
//! for each issue, a summary sentence, and whether later groups were not sent. TSX draws it. No
//! sentence here holds Jira's reply, a name, an email or a token. Written, not run.

use nsh_core::prelude::*;

use crate::pending::move_words::issue_words;
use crate::pending::moves::change_text;
use crate::pending::{ChangeKind, PendingChange, PendingState, Words};
use crate::writes_view::AnswerKind;

/// What TSX asks `moveIssues` for: the board the person saw, the issues in the order they should end
/// up in, the place each one came from, the place they go to, and the issue to put them next to.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct IssueMoveRequest {
    /// The board (its ID).
    pub board: u32,
    /// The issue IDs, in the order they should end up in. At most 1,000.
    pub issues: Vec<String>,
    /// The place each issue came from, in the same order: `backlog` or `sprint-<ID>`.
    pub from_places: Vec<String>,
    /// The place they go to: `backlog` or `sprint-<ID>`. Equal to every `fromPlaces` entry for a
    /// change of order only.
    pub to_place: String,
    /// Put the issues before this issue (an issue ID in the target place), or `None`.
    pub before: Option<String>,
    /// Put the issues after this issue (an issue ID in the target place), or `None`. Never with
    /// `before`.
    pub after: Option<String>,
}

/// How a whole move ended, for the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum MoveOutcome {
    /// Saved, and waiting to be sent in the background (story 8.10). Its result shows on the issues
    /// and in the list of open changes.
    Queued,
    /// Every issue moved.
    Done,
    /// Some issues moved and others did not, or are not known.
    Partial,
    /// Jira clearly said no. Nothing changed.
    Rejected,
    /// Nothing was sent (a check, a hold, a stop, or a save that failed first).
    NotSent,
    /// It was sent, and it is not known whether any issue moved.
    Unclear,
}

/// The result of one issue of a move.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct MoveIssueResult {
    /// The issue ID.
    pub issue_id: String,
    /// How it ended: `done`, `rejected`, `notSent`, `unclear`, `notMade` or `closed`.
    pub kind: AnswerKind,
    /// A short title.
    pub title: String,
    /// What to do next.
    pub what_to_do: String,
    /// The name for screen readers.
    pub screen_name: String,
}

/// The answer to a request to move or rank issues.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct MoveAnswer {
    /// How the whole move ended.
    pub outcome: MoveOutcome,
    /// The local ID of the change, if one was saved. Use it to check or close the change.
    pub local_id: Option<String>,
    /// One sentence for the whole move: how many issues are in each state.
    pub summary: String,
    /// A short title.
    pub title: String,
    /// What to do next.
    pub what_to_do: String,
    /// The name for screen readers.
    pub screen_name: String,
    /// One result for each issue, in the order of the request.
    pub issues: Vec<MoveIssueResult>,
    /// True if a group after the first was not sent: an earlier group was not all done, or sending
    /// stopped (a hold, a stop, a result that could not be saved).
    pub later_not_sent: bool,
    /// How many requests were sent to Jira to move or rank (one for each group that was sent).
    pub requests_sent: u32,
    /// True if changes to Jira are not available at all here (a real site, or no usable outbox).
    pub unavailable: bool,
}

/// The kind of an issue result, from the state of its part. A part that is still saved or sending
/// (its result could not be saved) is not known.
pub fn kind_of(state: PendingState) -> AnswerKind {
    match state {
        PendingState::Queued => AnswerKind::Queued,
        PendingState::Done => AnswerKind::Done,
        PendingState::Rejected => AnswerKind::Rejected,
        PendingState::NotSent => AnswerKind::NotSent,
        PendingState::NotMade => AnswerKind::NotMade,
        PendingState::ClosedUnknown => AnswerKind::Closed,
        PendingState::Unclear
        | PendingState::Saved
        | PendingState::Sending
        | PendingState::Partial => AnswerKind::Unclear,
    }
}

fn result_of(issue: &str, state: PendingState, words: Words) -> MoveIssueResult {
    MoveIssueResult {
        issue_id: issue.to_owned(),
        kind: kind_of(state),
        title: words.title.to_owned(),
        what_to_do: words.what_to_do.to_owned(),
        screen_name: words.screen_name.to_owned(),
    }
}

fn outcome_words(outcome: MoveOutcome) -> Words {
    match outcome {
        MoveOutcome::Queued => crate::writes_view::say::queued(),
        MoveOutcome::Done => Words {
            title: "Issues moved",
            what_to_do: "Every issue is where you sent it.",
            screen_name: "Issues moved",
        },
        MoveOutcome::Partial => Words {
            title: "Some issues moved",
            what_to_do: "Look at the result of each issue.",
            screen_name: "Some issues moved",
        },
        MoveOutcome::Rejected => Words {
            title: "Jira said no",
            what_to_do: "Jira clearly said no before changing anything. The issues are back in their old places.",
            screen_name: "Move rejected",
        },
        MoveOutcome::NotSent => Words {
            title: "Nothing was sent",
            what_to_do: "The issues are back in their old places.",
            screen_name: "Move not sent",
        },
        MoveOutcome::Unclear => Words {
            title: "Not known whether the issues moved",
            what_to_do: "The request may have reached Jira. Check the board. proji will not send it again.",
            screen_name: "Not known whether the issues moved",
        },
    }
}

impl MoveAnswer {
    /// The answer for a move that was saved as queued. Nothing was sent yet.
    pub fn queued(local_id: &str, issues: &[String]) -> Self {
        let words = crate::writes_view::say::queued();
        Self {
            outcome: MoveOutcome::Queued,
            local_id: Some(local_id.to_owned()),
            summary: format!(
                "{}. {}",
                words.title.trim_end_matches('.'),
                words.what_to_do
            ),
            title: words.title.to_owned(),
            what_to_do: words.what_to_do.to_owned(),
            screen_name: words.screen_name.to_owned(),
            issues: issues
                .iter()
                .map(|issue| result_of(issue, PendingState::Queued, words))
                .collect(),
            later_not_sent: false,
            requests_sent: 0,
            unavailable: false,
        }
    }

    /// An answer for a move that was refused or stopped before anything was saved: every issue is
    /// not sent, with the same words.
    pub fn refused(words: Words, issues: &[String], unavailable: bool) -> Self {
        Self::refused_with(
            words.title,
            words.what_to_do,
            words.screen_name,
            issues,
            unavailable,
        )
    }

    /// The same, from sentences that are not `&'static str` (the words of a problem that the engine
    /// made, which never hold Jira's reply).
    pub fn refused_with(
        title: &str,
        what_to_do: &str,
        screen_name: &str,
        issues: &[String],
        unavailable: bool,
    ) -> Self {
        Self {
            outcome: MoveOutcome::NotSent,
            local_id: None,
            summary: format!("{}. {what_to_do}", title.trim_end_matches('.')),
            title: title.to_owned(),
            what_to_do: what_to_do.to_owned(),
            screen_name: screen_name.to_owned(),
            issues: issues
                .iter()
                .map(|issue| MoveIssueResult {
                    issue_id: issue.clone(),
                    kind: AnswerKind::NotSent,
                    title: title.to_owned(),
                    what_to_do: what_to_do.to_owned(),
                    screen_name: screen_name.to_owned(),
                })
                .collect(),
            later_not_sent: false,
            requests_sent: 0,
            unavailable,
        }
    }

    /// The answer for a move that ran, from the change as it stands. `notes` holds, for each part,
    /// the ready words that say why it ended as it did (if any): the words of the whole request, or
    /// the reason a group was not sent. `stopped_from` is the first part that was not sent because
    /// the run stopped. `requests_sent` counts the requests.
    pub fn of_change(
        change: &PendingChange,
        notes: &[Option<Words>],
        stopped_from: Option<usize>,
        requests_sent: u32,
    ) -> Self {
        let ids: &[String] = match change.kind() {
            ChangeKind::Move(moved) => &moved.issues,
            _ => &[],
        };
        let issues: Vec<MoveIssueResult> = ids
            .iter()
            .zip(change.parts())
            .enumerate()
            .map(|(index, (issue, part))| {
                let words = match (part.state, notes.get(index).copied().flatten()) {
                    (PendingState::Done, _) => issue_words(PendingState::Done),
                    (_, Some(note)) => note,
                    (state, None) => issue_words(state),
                };
                result_of(issue, part.state, words)
            })
            .collect();
        let count = |wanted: &[PendingState]| {
            change
                .parts()
                .iter()
                .filter(|part| wanted.contains(&part.state))
                .count()
        };
        let total = issues.len();
        let done = count(&[PendingState::Done]);
        let unknown = count(&[
            PendingState::Unclear,
            PendingState::Saved,
            PendingState::Sending,
        ]);
        let rejected = count(&[PendingState::Rejected]);
        let outcome = if done == total {
            MoveOutcome::Done
        } else if done > 0 {
            MoveOutcome::Partial
        } else if unknown > 0 {
            MoveOutcome::Unclear
        } else if rejected > 0 {
            MoveOutcome::Rejected
        } else {
            MoveOutcome::NotSent
        };
        // A group after the first one that was not sent: the first group is not "later".
        let later_not_sent = stopped_from.is_some_and(|from| from > 0);
        let mut summary = format!("{}.", change_text(change));
        if later_not_sent {
            summary.push_str(" The later groups were not sent.");
        }
        if unknown > 0 {
            summary
                .push_str(" Check the board for the issues that are not known. proji will not send them again.");
        }
        let words = outcome_words(outcome);
        Self {
            outcome,
            local_id: Some(change.local_id().to_owned()),
            summary,
            title: words.title.to_owned(),
            what_to_do: words.what_to_do.to_owned(),
            screen_name: words.screen_name.to_owned(),
            issues,
            later_not_sent,
            requests_sent,
            unavailable: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pending::change::fixtures::*;
    use crate::pending::groups::IssueResult;
    use crate::pending::transitions::{mark_sending, mark_unclear, settle_group};
    use crate::pending::{FieldCheck, apply_field_check};

    #[test]
    fn a_refusal_says_nothing_was_sent_for_every_issue() {
        let issues = vec!["1".to_owned(), "2".to_owned()];
        let answer =
            MoveAnswer::refused(crate::pending::move_words::board_changed(), &issues, false);
        assert_eq!(answer.outcome, MoveOutcome::NotSent);
        assert_eq!(answer.issues.len(), 2);
        assert!(answer.issues.iter().all(|r| r.kind == AnswerKind::NotSent));
        assert!(answer.summary.contains("Nothing was sent"));
        assert_eq!(answer.requests_sent, 0);
        assert!(answer.local_id.is_none());
    }

    #[test]
    fn each_issue_has_its_own_result_and_the_summary_counts_them() {
        let change = moved("m", &["10001", "10002", "10003", "10004"], "sprint-1");
        let sending = mark_sending(&change, 0..4).unwrap();
        let settled = settle_group(
            &sending,
            0..4,
            &[
                IssueResult::Done,
                IssueResult::Rejected,
                IssueResult::Unclear,
                IssueResult::NotSent,
            ],
            5,
        )
        .unwrap();
        let held = Some(crate::pending::words::group_held());
        let answer = MoveAnswer::of_change(&settled, &[None, None, None, held], Some(3), 1);
        assert_eq!(answer.outcome, MoveOutcome::Partial);
        let kinds: Vec<AnswerKind> = answer.issues.iter().map(|r| r.kind).collect();
        assert_eq!(
            kinds,
            [
                AnswerKind::Done,
                AnswerKind::Rejected,
                AnswerKind::Unclear,
                AnswerKind::NotSent
            ]
        );
        assert!(answer.later_not_sent);
        assert_eq!(answer.requests_sent, 1);
        assert!(
            answer
                .summary
                .starts_with("4 issues: 1 done, 1 not known, 1 rejected, 1 not sent.")
        );
        assert!(answer.summary.contains("proji will not send them again"));
        // The held issue says why it was held; an unclear issue never says that nothing was sent.
        assert_eq!(
            answer.issues[3].title,
            crate::pending::words::group_held().title
        );
        assert!(!answer.issues[2].what_to_do.contains("Nothing was sent"));
    }

    #[test]
    fn every_mix_of_done_rejected_not_sent_and_unclear_has_the_right_outcome() {
        let answer_of = |results: &[IssueResult]| {
            let ids: Vec<String> = (0..results.len())
                .map(|n| (10_001 + n).to_string())
                .collect();
            let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
            let change = moved("m", &refs, "sprint-1");
            let sending = mark_sending(&change, 0..results.len()).unwrap();
            let settled = settle_group(&sending, 0..results.len(), results, 5).unwrap();
            MoveAnswer::of_change(&settled, &vec![None; results.len()], None, 1)
        };
        for (results, outcome, summary) in [
            (
                &[IssueResult::Done, IssueResult::NotSent],
                MoveOutcome::Partial,
                "2 issues: 1 done, 1 not sent",
            ),
            (
                &[IssueResult::Done, IssueResult::Rejected],
                MoveOutcome::Partial,
                "2 issues: 1 done, 1 rejected",
            ),
            (
                &[IssueResult::Rejected, IssueResult::NotSent],
                MoveOutcome::Rejected,
                "2 issues: 1 rejected, 1 not sent",
            ),
            (
                &[IssueResult::Unclear, IssueResult::NotSent],
                MoveOutcome::Unclear,
                "2 issues: 1 not known, 1 not sent",
            ),
            (
                &[IssueResult::Done, IssueResult::Unclear],
                MoveOutcome::Partial,
                "2 issues: 1 done, 1 not known",
            ),
        ] {
            let answer = answer_of(results);
            assert_eq!(answer.outcome, outcome, "{results:?}");
            assert!(
                answer.summary.starts_with(summary),
                "{results:?}: {}",
                answer.summary
            );
        }
    }

    #[test]
    fn a_checked_move_that_partly_moved_is_partial_and_names_both_results() {
        let change = moved("m", &["10001", "10002", "10003"], "sprint-1");
        let sending = mark_sending(&change, 0..3).unwrap();
        let unclear = mark_unclear(&sending, 0..3, 100).unwrap();
        let first = apply_field_check(&unclear, 0, &FieldCheck::Done, 200).unwrap();
        let next = apply_field_check(&first, 1, &FieldCheck::NotMade, 200).unwrap();
        // Issue 3 stays unclear.
        let answer = MoveAnswer::of_change(&next, &[None; 3], None, 1);
        assert_eq!(answer.outcome, MoveOutcome::Partial);
        assert!(
            answer
                .summary
                .starts_with("3 issues: 1 done, 1 not known, 1 not made"),
            "{}",
            answer.summary
        );
        let kinds: Vec<AnswerKind> = answer.issues.iter().map(|r| r.kind).collect();
        assert_eq!(
            kinds,
            [AnswerKind::Done, AnswerKind::NotMade, AnswerKind::Unclear]
        );
        // Done and NotMade only: both are known, and not all of them moved.
        let change = moved("m", &["10001", "10002"], "sprint-1");
        let sending = mark_sending(&change, 0..2).unwrap();
        let unclear = mark_unclear(&sending, 0..2, 100).unwrap();
        let first = apply_field_check(&unclear, 0, &FieldCheck::Done, 200).unwrap();
        let mixed = apply_field_check(&first, 1, &FieldCheck::NotMade, 200).unwrap();
        let answer = MoveAnswer::of_change(&mixed, &[None, None], None, 1);
        assert_eq!(answer.outcome, MoveOutcome::Partial);
        assert!(
            answer.summary.starts_with("2 issues: 1 done, 1 not made"),
            "{}",
            answer.summary
        );
        // NotMade with an issue that is still unclear: not everything is known.
        let one = apply_field_check(&unclear, 0, &FieldCheck::NotMade, 200).unwrap();
        let answer = MoveAnswer::of_change(&one, &[None, None], None, 1);
        assert_eq!(answer.outcome, MoveOutcome::Unclear);
        assert!(
            answer
                .summary
                .starts_with("2 issues: 1 not known, 1 not made"),
            "{}",
            answer.summary
        );
    }
}
