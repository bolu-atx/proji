//! Moving and ranking issues (story 8.4), with a local test server. This flow has the same layers
//! as `run_change` (`writes.rs`) and the same order.
//!
//! **On a real site** (story 8.9) only a permitted move of at most 50 issues (one request) to another place
//! can go out, with no order and no rank field. [`route_of`] refuses the rest before any client is made.
//! Step 8 is `Engine::real_permit`: every check again, also of the lists (`real/place.rs`), and a permit
//! for exactly one address and body. `WriteClient` and `Client::send_once` refuse anything else.
//!
//! There, an answer that can mean success is never enough (Jira gave 204 for a sprint, and 200 for
//! the backlog, on 2026-12-01). Step 10 saves those issues as `Unclear` ([`to_confirm`]). Then
//! `Engine::confirm_move` only reads: an issue is `Done` when complete lists show it in its new place
//! and not in its old one. Jira's reads can be late, so it looks a few times. A crash leaves `Unclear`.
//! No check there ever says "not made": Jira may have moved the issue, and someone may have moved it back.
//!
//! One move is up to 1,000 issues, sent in groups of at most 50, one request at a time. Since story
//! 8.10 a move is QUEUED (`move_issues`) and the queue's thread sends it (`queue_move.rs`): steps 2 to
//! 4 run there, step 5 is the claim, and the write lock is held from it until the last result is
//! saved. The confirming reads of a real site run after the lock is released.
//!
//! | # | Step | A crash right after leaves |
//! | --- | --- | --- |
//! | 1 | check the input (no I/O), then queue it: `queue_begin`, `queue_add` | `Queued`: at the next start `NotSent` |
//! | 2 | the queue's thread takes the write lock | same |
//! | 3 | recover orphans, `ready`: local, account, no hold | same |
//! | 4 | FRESH reads: the account, the board, the open sprints, one complete list per place (`moves_read.rs`), then `check_before_send` | same |
//! | 5 | the pass, then the claim: every issue `Saved` | all `Saved`: at the next start `NotSent` |
//! | 6 | for each group, in order: `gate_groups`, then the hold and the stop signal | this group and every later one `Saved`: at the next start `NotSent` |
//! | 7 | save the group's parts (and only those) as `Sending` | `Sending`: at the next start `Unclear`. Later groups `Saved`: `NotSent` |
//! | 8 | on a real site: every check again, and the permit. Then the pass and the gate again | same as 7 |
//! | 9 | send ONE request for the group | same as 7 |
//! | 10 | save each issue's result, before the next group is marked `Sending` | done and final issues stay; later groups `Saved`: `NotSent` |
//!
//! If a save before step 9 fails, nothing is sent for that group and none after it. If the save of
//! step 10 fails, the file still says `Sending`: the answer is "not known", and no later group goes
//! out; the queue then settles the file at once, as a restart would. A closed gate, a hold or a stop turns the group and every group after it into `NotSent`
//! (`mark_not_sent` takes `Saved` and `Sending`). A group after one that was not completely done is
//! never sent (`gate_groups` says `Hold`): its anchor would not be certain. Nothing is ever retried
//! or sent again by itself.
//!
//! **Which request** (`pending::moves::request_kind`, `writes/apply.rs`): to a sprint, when an
//! issue comes from another place, `move_to_sprint` (it takes the rank fields; 204 only); to the
//! backlog, `move_to_backlog_board` (the only backlog endpoint that takes a rank; the board is
//! needed, it also gives 207 for each issue); a new order only, `rank_issues`. `move_to_backlog`
//! (no board) and `move_to_board` (kanban) are not used. Every request uses issue IDs.
//!
//! **Subtasks:** the specs say nothing that stops a subtask from moving by itself (a sprint move
//! says "issues"; Jira's own board moves a subtask with its parent). The code does not special-case
//! them: Jira answers, and a rejection shows as that issue's result.

use std::sync::Arc;
use std::time::Duration;

use super::Engine;
use super::details::on_blocking;
use super::queue::Pass;
use super::real::Route;
use super::writes::{Plan, Ready, Sender, on_outbox, plain};
use crate::api::ApiError;
use crate::moves_view::{IssueMoveRequest, MoveAnswer};
use crate::pending::groups::group_inputs;
use crate::pending::moves::{
    RequestKind, check_unclear, group_ranges, issue_results, places_to_check, plan_steps,
    request_kind,
};
use crate::pending::{
    ChangeKind, FieldCheck, GroupGate, IssueResult, MoveAnchor, MoveChange, Owner, PendingChange,
    PendingState, Place, Words, gate_groups, mark_not_sent, mark_sending, move_words, settle_group,
};
use crate::permission::Action;
use crate::store::name;
use crate::store::outbox::{Extra, Message, Outbox, WriteStep};
use crate::sync::boards::ReadFail;
use crate::writes::batches::{MAX_BATCH, RankStep};
use crate::writes::ids::check_issue_list;
use crate::writes::{RankTo, WriteClient, WriteOutcome, WriteResult};
use crate::writes_view::AnswerKind;
use crate::writes_view::say;

/// What one request gave.
struct GroupReply {
    result: WriteResult,
    /// One result for each issue of the group, in order.
    results: Vec<IssueResult>,
    /// True if a 207 entry said 401: the sign-in is not accepted.
    unauthorized: bool,
}

fn change_of(request: IssueMoveRequest) -> MoveChange {
    MoveChange {
        board: request.board.to_string(),
        issues: request.issues,
        from_place: request.from_places,
        to_place: request.to_place,
        anchor: MoveAnchor {
            before: request.before,
            after: request.after,
        },
    }
}

/// The route of a move that a real site can get: at most one request, every issue to another
/// place, next to no issue.
fn route_of(moved: &MoveChange) -> Option<Route> {
    let to = Place::parse(&moved.to_place)?;
    let from: Vec<Place> = moved
        .from_place
        .iter()
        .map(|place| Place::parse(place))
        .collect::<Option<_>>()?;
    let anchored = moved.anchor.before.is_some() || moved.anchor.after.is_some();
    if anchored || from.contains(&to) || check_issue_list(&moved.issues, MAX_BATCH).is_err() {
        return None;
    }
    Some(Route {
        board: moved.board.parse().ok()?,
        from,
        to,
    })
}

/// The words of a move when only some of its issues are done: the rest is not known, or it is known
/// that it did not move.
pub(super) fn part_words(change: &PendingChange) -> Option<Message> {
    let some = |state| change.parts().iter().any(|part| part.state == state);
    let all = |state| change.parts().iter().all(|part| part.state == state);
    if !some(PendingState::Done) || all(PendingState::Done) {
        return None;
    }
    // "Did not move" only when that is known: a closed part is not known either.
    Some(Message::of(
        if some(PendingState::Unclear) || some(PendingState::ClosedUnknown) {
            say::moves_partly_confirmed()
        } else {
            say::moves_mixed()
        },
    ))
}

/// How often a real site is asked where the issues are after a move, and the wait before each time.
/// A read counts only if it started in a later second than the request ended.
const CONFIRM_READS: u32 = 5;
const CONFIRM_WAIT: Duration = Duration::from_millis(if cfg!(test) { 1 } else { 2000 });

/// A reply of a real site, before its issues are confirmed: each one that can have moved is unclear.
fn to_confirm(mut reply: GroupReply) -> GroupReply {
    for result in &mut reply.results {
        if *result == IssueResult::Done {
            *result = IssueResult::Unclear;
        }
    }
    if reply.result.outcome == WriteOutcome::Done {
        reply.result = WriteResult::unclear(
            "Jira accepted the move, but it is not confirmed",
            "proji could not yet see the issues in their new place. Check the change before trying again.",
            None,
        );
    }
    reply
}

fn batch_reply(batch: crate::writes::BatchMoveResult, asked: &[String]) -> GroupReply {
    let results = issue_results(&batch.result, Some(&batch), asked);
    GroupReply {
        unauthorized: batch.rejected.iter().any(|(_, status)| *status == 401),
        results,
        result: batch.result,
    }
}

/// Sends ONE request for one group, with the write client.
async fn send_group(
    writer: &WriteClient,
    kind: RequestKind,
    board: &str,
    field: Option<&str>,
    step: &RankStep,
) -> GroupReply {
    let rank = RankTo {
        before: step.before.clone(),
        after: step.after.clone(),
        field: field.map(str::to_owned),
    };
    match kind {
        RequestKind::ToSprint(sprint) => {
            let result = writer
                .move_to_sprint(&step.issues, &sprint.to_string(), &rank)
                .await;
            GroupReply {
                results: issue_results(&result, None, &step.issues),
                result,
                unauthorized: false,
            }
        }
        RequestKind::ToBacklog => batch_reply(
            writer
                .move_to_backlog_board(&step.issues, board, &rank)
                .await,
            &step.issues,
        ),
        RequestKind::RankOnly => {
            batch_reply(writer.rank_issues(&step.issues, &rank).await, &step.issues)
        }
    }
}

impl Engine {
    /// Moves or ranks issues. Never panics. Sends at most one request for each group, and never
    /// sends any request twice. See the module text for the order.
    pub async fn move_issues(self: &Arc<Self>, request: IssueMoveRequest) -> MoveAnswer {
        let moved = change_of(request);
        let issues = moved.issues.clone();
        let refuse =
            |words: Words, unavailable: bool| MoveAnswer::refused(words, &issues, unavailable);
        // 1. The input, with no request and no file.
        let probe = Owner {
            local_id: "check",
            site: "check",
            account: "check",
        };
        if PendingChange::new(probe, ChangeKind::Move(moved.clone())).is_err() {
            return refuse(move_words::bad_move(), false);
        }
        // On a real site, before any file or client: only one issue, to another place, with no order.
        if !name::is_test_name(&self.db_name) && route_of(&moved).is_none() {
            return refuse(say::moves_real(), false);
        }
        let first = moved.issues.first().cloned().unwrap_or_default();
        // 2. Queued, durably, with no request (story 8.10). The queue's thread sends it
        // (`moves_queue.rs`). The rules for a second open move are checked when it is saved.
        let begun = match self.queue_begin(&first, Action::Move).await {
            Ok(begun) => begun,
            Err(no) => {
                return MoveAnswer::refused_with(
                    &no.title,
                    &no.what_to_do,
                    &no.screen_name,
                    &issues,
                    no.unavailable,
                );
            }
        };
        let plan = Plan {
            kind: ChangeKind::Move(moved),
            extra: Extra::default(),
            draft_edit: None,
            warning: false,
        };
        let added = self.queue_add(begun, plan).await;
        match (added.kind, added.local_id) {
            (AnswerKind::Queued, Some(local)) => MoveAnswer::queued(&local, &issues),
            _ => MoveAnswer::refused_with(
                &added.title,
                &added.what_to_do,
                &added.screen_name,
                &issues,
                added.unavailable,
            ),
        }
    }

    /// Asks for a refresh of the board with the existing `refresh_board`. It does not wait for the
    /// board to be read, and a failure changes nothing: the move is already saved.
    pub(super) async fn ask_board(self: &Arc<Self>, board: u32) {
        let engine = self.clone();
        let _ = on_blocking(move || engine.refresh_board(board)).await;
    }

    /// The client that may send one group: the test server's, or on a real site one for exactly
    /// this one move, after every check again.
    async fn move_writer(
        self: &Arc<Self>,
        ready: &Ready,
        moved: &MoveChange,
    ) -> Result<WriteClient, Words> {
        match &ready.sender {
            Sender::Test(writer) => Ok(writer.clone()),
            Sender::Real(real) => {
                let route = route_of(moved).ok_or_else(say::moves_real)?;
                let (account, issues) = (&ready.scope.account, &moved.issues);
                let permit = self
                    .real_permit(
                        &ready.client,
                        account,
                        issues,
                        real,
                        Some(&route),
                        &ready.mine,
                    )
                    .await?;
                WriteClient::with_permit(&ready.client, permit).ok_or_else(say::live_unavailable)
            }
            Sender::ReadOnly => Err(say::live_unavailable()),
        }
    }

    /// Steps 6 to 10 for each group, in order, for a claimed move (`Saved`), with the write lock
    /// held. A queued move has its `pass`, checked once more right before each request. Returns the
    /// change as it stands in memory and how many requests went out. A save that failed leaves the
    /// file saying `Saved` or `Sending`: the caller recovers it under the same lock.
    pub(super) async fn send_groups(
        self: &Arc<Self>,
        ready: &Ready,
        candidate: PendingChange,
        moved: &MoveChange,
        rank_field: Option<String>,
        pass: Option<&Pass>,
    ) -> (PendingChange, u32) {
        let outbox = &ready.scope.outbox;
        let steps = plan_steps(moved);
        let ranges = group_ranges(moved.issues.len());
        let mut change = candidate;
        let mut sent = 0u32;
        let Some(kind) = request_kind(moved) else {
            let words = move_words::bad_move();
            return (self.stop_rest(outbox, change, 0, words).await, sent);
        };
        for (index, range) in ranges.iter().enumerate() {
            // 6. The gate of the groups, then the hold and the stop signal.
            let stop_words = match gate_groups(&group_inputs(&change)).get(index) {
                Some(GroupGate::Send) => {
                    (self.stopping() || self.hold().is_some()).then(|| self.gate_words())
                }
                Some(GroupGate::Hold) => Some(crate::pending::words::group_held()),
                // `Wait` and `Sent` cannot happen for a group that is `Saved`: never send.
                _ => Some(self.gate_words()),
            };
            if let Some(words) = stop_words {
                return (
                    self.stop_rest(outbox, change, range.start, words).await,
                    sent,
                );
            }
            // 7. Only this group's parts are saved as `Sending`, durably, BEFORE the request.
            let Ok(sending) = mark_sending(&change, range.clone()) else {
                let words = say::save_failed();
                return (
                    self.stop_rest(outbox, change, range.start, words).await,
                    sent,
                );
            };
            let (snapshot, now) = (sending.clone(), self.now_secs());
            let saved = on_outbox(outbox, move |outbox| {
                outbox.save(WriteStep::Sending, &snapshot, None, now, None)
            })
            .await;
            if saved.is_err() {
                // The file still says `Saved` for this group: nothing went out.
                let words = say::save_failed();
                return (
                    self.stop_rest(outbox, change, range.start, words).await,
                    sent,
                );
            }
            change = sending;
            // 8. On a real site every check again, and the permit for this one request. Then the
            // pass of a queued move, and the gate once more, just before the request.
            let writer = match self.move_writer(ready, moved).await {
                Ok(writer) => writer,
                Err(words) => {
                    return (
                        self.stop_rest(outbox, change, range.start, words).await,
                        sent,
                    );
                }
            };
            if let Some(pass) = pass
                && let Err(words) = self.pass_ok(pass).await
            {
                return (
                    self.stop_rest(outbox, change, range.start, words).await,
                    sent,
                );
            }
            if self.stopping() || self.hold().is_some() || outbox.at(WriteStep::Gate).is_err() {
                let words = self.gate_words();
                return (
                    self.stop_rest(outbox, change, range.start, words).await,
                    sent,
                );
            }
            // 9. Send ONCE. From here on, never "not sent" for a request that may be out.
            let step = &steps[index];
            let reply = send_group(&writer, kind, &moved.board, rank_field.as_deref(), step).await;
            let at = self.now_secs();
            let _ = outbox.at(WriteStep::Sent);
            sent += 1;
            self.write_result_effects(&reply.result, ready.mine.generation());
            if reply.unauthorized {
                self.read_failed_at(ApiError::Unauthorized, ready.mine.generation());
            }
            let reply = match ready.sender {
                Sender::Test(_) => reply,
                _ => to_confirm(reply),
            };
            // 10. Save each issue's result, before the next group is even marked `Sending`. If that
            // fails, the file says `Sending`, and no later group goes out.
            let Ok(next) = settle_group(&change, range.clone(), &reply.results, at) else {
                return (change, sent);
            };
            let message = reply
                .results
                .iter()
                .any(|result| *result != IssueResult::Done)
                .then(|| plain(&reply.result));
            let snapshot = next.clone();
            let saved = on_outbox(outbox, move |outbox| {
                outbox.save(WriteStep::Result, &snapshot, message.as_ref(), at, None)
            })
            .await;
            if saved.is_err() {
                return (change, sent);
            }
            change = next;
            self.changes_updated();
        }
        (change, sent)
    }

    /// Reads where the unclear issues of a move on a real site are, a few times, WITHOUT the write
    /// lock: other changes go on. An issue becomes `Done` only if complete lists prove it. Each
    /// proof is saved on the freshest row, only for parts that are still unclear
    /// (`Engine::settle_fresh`), so a check or a close in the meantime is never undone, and each
    /// new `Done` asks the board to read again. "Not made" is for a later check, when a late request
    /// cannot still arrive. It never sends a change. Any doubt, a failed read or a failed save
    /// leaves the issue unclear.
    pub(super) async fn confirm_move(self: &Arc<Self>, ready: &Ready, mut change: PendingChange) {
        let ChangeKind::Move(moved) = change.kind().clone() else {
            return;
        };
        let Ok(board) = moved.board.parse::<u64>() else {
            return;
        };
        for _ in 0..CONFIRM_READS {
            let unclear = |part: &crate::pending::Part| part.state == PendingState::Unclear;
            if !change.parts().iter().any(unclear) {
                break;
            }
            let waited = self.cancel.guard(tokio::time::sleep(CONFIRM_WAIT)).await;
            let newer = self.generation() != ready.mine.generation();
            let paused = self.stopping() || self.pause_why().is_some();
            if waited.is_err() || self.hold().is_some() || ready.mine.is_set() || newer || paused {
                break;
            }
            let started = self.now_secs();
            let mut lists = Vec::new();
            for place in places_to_check(&change) {
                let read = self
                    .real_reads
                    .list(&ready.client, &self.cancel, board, place)
                    .await;
                match read {
                    Ok(list) => lists.push(list),
                    Err(ReadFail::Api(error)) => {
                        // A 401 of an old token never pauses the new sign-in.
                        self.read_failed_at(error, ready.mine.generation());
                        return;
                    }
                    Err(_) => return,
                }
            }
            let proved: Vec<_> = check_unclear(&change, &lists, started)
                .into_iter()
                .filter(|verdict| verdict.check == FieldCheck::Done)
                .collect();
            if proved.is_empty() {
                continue;
            }
            let local = change.local_id().to_owned();
            match self
                .settle_fresh(&ready.scope, &local, &proved, started)
                .await
            {
                Ok((saved, _)) => {
                    let before = done_count(&change);
                    change = saved;
                    self.changes_updated();
                    if done_count(&change) > before
                        && let Ok(board) = u32::try_from(board)
                    {
                        self.ask_board(board).await;
                    }
                }
                // Busy: the next look tries again. Gone or not saved: stop.
                Err(words) if words.title == say::busy().title => {}
                Err(_) => break,
            }
        }
    }

    /// Nothing went out for the parts from `from` on: save them as `NotSent`, with the words. A
    /// failed save leaves `Saved` or `Sending` in the file, and the caller or the next start makes
    /// them `NotSent` or `Unclear`. Returns the change as it stands in memory.
    async fn stop_rest(
        &self,
        outbox: &Arc<Outbox>,
        change: PendingChange,
        from: usize,
        words: Words,
    ) -> PendingChange {
        let count = change.parts().len();
        let Ok(next) = mark_not_sent(&change, from..count) else {
            return change;
        };
        let (message, now, snapshot) = (Message::of(words), self.now_secs(), next.clone());
        let _ = on_outbox(outbox, move |outbox| {
            outbox.save(WriteStep::NotSent, &snapshot, Some(&message), now, None)
        })
        .await;
        next
    }
}

/// How many issues of a move are done.
pub(super) fn done_count(change: &PendingChange) -> usize {
    change
        .parts()
        .iter()
        .filter(|part| part.state == PendingState::Done)
        .count()
}

#[cfg(test)]
mod testing;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_a_real_site_no_answer_says_that_an_issue_moved() {
        let reply = |result: WriteResult, results: &[IssueResult]| {
            to_confirm(GroupReply {
                result,
                results: results.to_vec(),
                unauthorized: false,
            })
        };
        use IssueResult::{Done, NotSent, Rejected, Unclear};
        let yes = reply(WriteResult::done("Issues moved", "Moved."), &[Done, Done]);
        assert_eq!(yes.results, [Unclear, Unclear]);
        assert_eq!(yes.result.outcome, WriteOutcome::Unclear);
        assert_ne!(yes.result.title, "Issues moved");
        // What Jira clearly refused, and what never went out, stay as they are.
        let mixed = reply(
            WriteResult::not_sent("Not sent", "Nothing was sent."),
            &[Done, Rejected, NotSent, Unclear],
        );
        assert_eq!(mixed.results, [Unclear, Rejected, NotSent, Unclear]);
        assert_eq!(mixed.result.outcome, WriteOutcome::NotSent);
    }

    #[test]
    fn the_words_say_did_not_move_only_when_that_is_known() {
        use crate::pending::Part;
        let with = |second: PendingState| {
            let done = Part {
                state: PendingState::Done,
                request_ended: Some(10),
                fresh_from: Some(11),
            };
            let other = Part {
                state: second,
                request_ended: (second == PendingState::ClosedUnknown).then_some(10),
                fresh_from: None,
            };
            let moved = MoveChange {
                board: "1".to_owned(),
                issues: vec!["10".to_owned(), "11".to_owned()],
                from_place: vec!["backlog".to_owned(); 2],
                to_place: "sprint-5".to_owned(),
                anchor: MoveAnchor {
                    before: None,
                    after: None,
                },
            };
            let owner = Owner {
                local_id: "c",
                site: "s",
                account: "a",
            };
            let change = PendingChange::restore(owner, ChangeKind::Move(moved), vec![done, other]);
            part_words(&change.unwrap()).unwrap().title
        };
        let not_known = say::moves_partly_confirmed().title;
        assert_eq!(with(PendingState::Unclear), not_known);
        // A closed part is not known either: it never says that the issue did not move.
        assert_eq!(with(PendingState::ClosedUnknown), not_known);
        assert_eq!(with(PendingState::Rejected), say::moves_mixed().title);
    }
}
