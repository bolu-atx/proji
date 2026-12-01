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
//!
//! One move is up to 1,000 issues, sent in groups of at most 50, one request at a time. The write
//! lock is held from before the first save until the last result is saved.
//!
//! | # | Step | A crash right after leaves |
//! | --- | --- | --- |
//! | 1 | check the input (no I/O), then `ready`: local, account, no hold | nothing |
//! | 2 | take the write lock | nothing |
//! | 3 | recover orphans, no other open move for these issues, no hold | rows made final |
//! | 4 | FRESH reads: the account, the board, the open sprints, one complete list per place (`moves_read.rs`), then `check_before_send` | nothing |
//! | 5 | save every issue as `Saved` | all `Saved`: at the next start `NotSent` |
//! | 6 | for each group, in order: `gate_groups`, then the hold and the stop signal | this group and every later one `Saved`: at the next start `NotSent` |
//! | 7 | save the group's parts (and only those) as `Sending` | `Sending`: at the next start `Unclear`. Later groups `Saved`: `NotSent` |
//! | 8 | on a real site: every check again, and the permit. Then gate again | same as 7 |
//! | 9 | send ONE request for the group | same as 7 |
//! | 10 | save each issue's result, before the next group is marked `Sending` | done and final issues stay; later groups `Saved`: `NotSent` |
//!
//! If a save before step 9 fails, nothing is sent for that group and none after it. If the save of
//! step 10 fails, the file still says `Sending`: the answer is "not known", and no later group goes
//! out. A closed gate, a hold or a stop turns the group and every group after it into `NotSent`
//! (`mark_not_sent` takes `Saved` and `Sending`). A group after one that was not completely done is
//! never sent (`gate_groups` says `Hold`): its anchor would not be certain. Nothing is ever retried
//! or sent again by itself. Dropping the future (the window closes) leaves the file as it was after
//! the last save: `Sending` becomes `Unclear` at the next start and `Saved` becomes `NotSent`.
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
use super::details::{Mode, on_blocking};
use super::real::Route;
use super::writes::{Need, Ready, Sender, on_outbox, plain, take_lock};
use crate::api::ApiError;
use crate::moves_view::{IssueMoveRequest, MoveAnswer};
use crate::pending::groups::group_inputs;
use crate::pending::moves::{
    self, RequestKind, check_unclear, group_ranges, issue_results, places_to_check, plan_steps,
    request_kind,
};
use crate::pending::{
    ChangeKind, FieldCheck, GroupGate, IssueResult, MoveAnchor, MoveChange, Owner, PendingChange,
    PendingError, PendingState, Place, Words, apply_field_check, gate_groups, mark_not_sent,
    mark_sending, move_words, refuse_if_open, settle_group,
};
use crate::store::name;
use crate::store::outbox::{Extra, Message, Outbox, WriteStep};
use crate::sync::boards::ReadFail;
use crate::writes::batches::{MAX_BATCH, RankStep};
use crate::writes::ids::check_issue_list;
use crate::writes::{RankTo, WriteClient, WriteOutcome, WriteResult};
use crate::writes_view::say;

/// How one move ended, for the caller.
struct Run {
    answer: MoveAnswer,
    /// True if at least one issue is done: the board is asked to read again.
    any_done: bool,
}

impl Run {
    fn stopped(answer: MoveAnswer) -> Self {
        Self {
            answer,
            any_done: false,
        }
    }
}

/// What one request gave.
struct GroupReply {
    result: WriteResult,
    /// One result for each issue of the group, in order.
    results: Vec<IssueResult>,
    /// True if the reply had a result for each issue (a 207): the words of the whole request do not
    /// fit one issue then.
    per_issue: bool,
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

fn words_of(error: &PendingError) -> Words {
    Words {
        title: error.title,
        what_to_do: error.what_to_do,
        screen_name: error.screen_name,
    }
}

/// The ready words of a whole request, for the issues it settled.
fn words_of_result(result: &WriteResult) -> Words {
    Words {
        title: result.title,
        what_to_do: result.what_to_do,
        screen_name: result.title,
    }
}

fn batch_reply(batch: crate::writes::BatchMoveResult, asked: &[String]) -> GroupReply {
    let results = issue_results(&batch.result, Some(&batch), asked);
    let per_issue = batch.result.outcome != WriteOutcome::Done
        && !(batch.done.is_empty() && batch.rejected.is_empty() && batch.unclear.is_empty());
    GroupReply {
        unauthorized: batch.rejected.iter().any(|(_, status)| *status == 401),
        per_issue,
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
                per_issue: false,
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
        let board = request.board;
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
        let ready = match self.ready(&first, Mode::Explicit, Need::Move).await {
            Ok(ready) => ready,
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
        let local = self.new_local_id();
        let owner = Owner {
            local_id: &local,
            site: &ready.scope.site,
            account: &ready.scope.account,
        };
        let Ok(candidate) = PendingChange::new(owner, ChangeKind::Move(moved.clone())) else {
            return refuse(move_words::bad_move(), false);
        };
        // 2. The write lock: one write at a time, for all windows and processes.
        let outbox = ready.scope.outbox.clone();
        let held = match take_lock(&outbox).await {
            Ok(Some(held)) => held,
            Ok(None) => return refuse(say::busy(), false),
            Err(_) => return refuse(say::outbox_unavailable(), true),
        };
        let run = self.locked_move(&ready, candidate, &moved).await;
        drop(held);
        self.changes_updated();
        if run.any_done {
            self.ask_board(board).await;
        }
        run.answer
    }

    /// Asks for a refresh of the board with the existing `refresh_board`. It does not wait for the
    /// board to be read, and a failure changes nothing: the move is already saved.
    pub(super) async fn ask_board(self: &Arc<Self>, board: u32) {
        let engine = self.clone();
        let _ = on_blocking(move || engine.refresh_board(board)).await;
    }

    /// Steps 3 to 10, with the write lock held.
    async fn locked_move(
        self: &Arc<Self>,
        ready: &Ready,
        candidate: PendingChange,
        moved: &MoveChange,
    ) -> Run {
        let scope = &ready.scope;
        let outbox = &scope.outbox;
        let issues = moved.issues.clone();
        let stop = |words: Words, unavailable: bool| {
            Run::stopped(MoveAnswer::refused(words, &issues, unavailable))
        };
        // 3. Rows of dead processes become final. Then the checks, with nothing else changing them.
        let (site, account, now) = (scope.site.clone(), scope.account.clone(), self.now_secs());
        let loaded = on_outbox(outbox, move |outbox| {
            outbox.recover(now)?;
            outbox.load(&site, &account)
        })
        .await;
        let Ok(loaded) = loaded else {
            return stop(say::outbox_unavailable(), true);
        };
        // A saved move that cannot be read may be for ANY issue: its issues are not known. So it
        // stops every new move, not only one of the issues that its row names (the first issue).
        // A status, assignee or comment row keeps its own rule (`writes.rs`).
        if loaded.unreadable.iter().any(|row| row.field == "move") {
            return stop(move_words::unreadable_move(), false);
        }
        if let Err(error) = refuse_if_open(&loaded.open_changes(), &candidate, false) {
            return stop(words_of(&error), false);
        }
        if self.hold().is_some() || self.cancel.is_set() {
            return stop(say::gate_closed(), false);
        }
        // 4. Fresh reads, never the cache. Nothing is sent unless every list is complete and the
        // board is as the person saw it.
        let fresh = match self.read_before_move(ready, moved).await {
            Ok(fresh) => fresh,
            Err(words) => return stop(words, false),
        };
        if let Err(words) = moves::check_before_send(moved, &fresh.open_sprints, &fresh.lists) {
            return stop(words, false);
        }
        if self.hold().is_some() || self.cancel.is_set() {
            return stop(say::gate_closed(), false);
        }
        if outbox.at(WriteStep::Checked).is_err() {
            return stop(say::save_failed(), false);
        }
        // A real site gets no rank field.
        let local = matches!(ready.sender, Sender::Test(_));
        let rank_field = fresh.rank_field.filter(|_| local);
        self.save_and_send(ready, candidate, moved, rank_field)
            .await
    }

    /// Steps 5 to 10.
    async fn save_and_send(
        self: &Arc<Self>,
        ready: &Ready,
        candidate: PendingChange,
        moved: &MoveChange,
        rank_field: Option<String>,
    ) -> Run {
        let (outbox, now) = (&ready.scope.outbox, self.now_secs());
        // 5. Every issue saved as `Saved`.
        let (change, extra) = (candidate.clone(), Extra::default());
        let saved = on_outbox(outbox, move |outbox| {
            outbox.insert(&change, &extra, None, now)
        })
        .await;
        if saved.is_err() {
            let words = say::save_failed();
            return Run::stopped(MoveAnswer::refused(words, &moved.issues, false));
        }
        self.changes_updated();
        self.send_groups(ready, candidate, moved, rank_field).await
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

    /// A saved move whose request ended a while ago with no clear result, for the same tests.
    #[cfg(test)]
    pub(super) async fn unclear_move(
        self: &Arc<Self>,
        ready: &Ready,
        request: IssueMoveRequest,
    ) -> PendingChange {
        let owner = Owner {
            local_id: "unclear",
            site: &ready.scope.site,
            account: &ready.scope.account,
        };
        let kind = ChangeKind::Move(change_of(request));
        let saved = PendingChange::new(owner, kind).unwrap();
        let (outbox, ended) = (&ready.scope.outbox, self.now_secs() - 5);
        outbox
            .insert(&saved, &Extra::default(), None, ended)
            .unwrap();
        let sending = mark_sending(&saved, saved.all_parts()).unwrap();
        outbox
            .save(WriteStep::Sending, &sending, None, ended, None)
            .unwrap();
        let unclear = crate::pending::mark_unclear(&sending, saved.all_parts(), ended).unwrap();
        outbox
            .save(WriteStep::Result, &unclear, None, ended, None)
            .unwrap();
        unclear
    }

    /// Steps 5 to 10 of a move, for the tests of a real site: the reads of step 4 need a network.
    #[cfg(test)]
    pub(super) async fn send_saved_move(
        self: &Arc<Self>,
        ready: &Ready,
        request: IssueMoveRequest,
    ) -> MoveAnswer {
        let moved = change_of(request);
        let local = self.new_local_id();
        let owner = Owner {
            local_id: &local,
            site: &ready.scope.site,
            account: &ready.scope.account,
        };
        let candidate = PendingChange::new(owner, ChangeKind::Move(moved.clone())).unwrap();
        self.save_and_send(ready, candidate, &moved, None)
            .await
            .answer
    }

    /// Steps 6 to 10 for each group, in order.
    async fn send_groups(
        self: &Arc<Self>,
        ready: &Ready,
        candidate: PendingChange,
        moved: &MoveChange,
        rank_field: Option<String>,
    ) -> Run {
        let outbox = &ready.scope.outbox;
        let count = moved.issues.len();
        let steps = plan_steps(moved);
        let ranges = group_ranges(count);
        let mut change = candidate;
        let mut notes: Vec<Option<Words>> = vec![None; count];
        let mut stopped_from: Option<usize> = None;
        let mut sent = 0u32;
        let Some(kind) = request_kind(moved) else {
            let words = move_words::bad_move();
            change = self.stop_rest(outbox, change, 0, words).await;
            return Self::finish(change, notes, Some(0), sent);
        };
        for (index, range) in ranges.iter().enumerate() {
            // 6. The gate of the groups, then the hold and the stop signal.
            let stop_words = match gate_groups(&group_inputs(&change)).get(index) {
                Some(GroupGate::Send) => {
                    (self.cancel.is_set() || self.hold().is_some()).then(say::gate_closed)
                }
                Some(GroupGate::Hold) => Some(crate::pending::words::group_held()),
                // `Wait` and `Sent` cannot happen for a group that is `Saved`: never send.
                _ => Some(say::gate_closed()),
            };
            if let Some(words) = stop_words {
                notes[range.start..].fill(Some(words));
                stopped_from = Some(range.start);
                change = self.stop_rest(outbox, change, range.start, words).await;
                break;
            }
            // 7. Only this group's parts are saved as `Sending`, durably, BEFORE the request.
            let Ok(sending) = mark_sending(&change, range.clone()) else {
                let words = say::save_failed();
                notes[range.start..].fill(Some(words));
                stopped_from = Some(range.start);
                change = self.stop_rest(outbox, change, range.start, words).await;
                break;
            };
            let (snapshot, now) = (sending.clone(), self.now_secs());
            let saved = on_outbox(outbox, move |outbox| {
                outbox.save(WriteStep::Sending, &snapshot, None, now, None)
            })
            .await;
            if saved.is_err() {
                // The file still says `Saved` for this group: nothing went out.
                let words = say::save_failed();
                notes[range.start..].fill(Some(words));
                stopped_from = Some(range.start);
                change = self.stop_rest(outbox, change, range.start, words).await;
                break;
            }
            change = sending;
            // 8. On a real site every check again, and the permit for this one request. Then the
            // gate once more, just before the request.
            let writer = match self.move_writer(ready, moved).await {
                Ok(writer) => writer,
                Err(words) => {
                    notes[range.start..].fill(Some(words));
                    stopped_from = Some(range.start);
                    change = self.stop_rest(outbox, change, range.start, words).await;
                    break;
                }
            };
            if self.cancel.is_set() || self.hold().is_some() || outbox.at(WriteStep::Gate).is_err()
            {
                let words = say::gate_closed();
                notes[range.start..].fill(Some(words));
                stopped_from = Some(range.start);
                change = self.stop_rest(outbox, change, range.start, words).await;
                break;
            }
            // 9. Send ONCE. From here on, never "not sent" for a request that may be out.
            let step = &steps[index];
            let reply = send_group(&writer, kind, &moved.board, rank_field.as_deref(), step).await;
            let at = self.now_secs();
            let _ = outbox.at(WriteStep::Sent);
            sent += 1;
            self.write_result_effects(&reply.result);
            if reply.unauthorized {
                self.read_failed_effects(ApiError::Unauthorized);
            }
            let reply = match ready.sender {
                Sender::Test(_) => reply,
                _ => to_confirm(reply),
            };
            // 10. Save each issue's result, before the next group is even marked `Sending`.
            let Ok(next) = settle_group(&change, range.clone(), &reply.results, at) else {
                return self.result_not_saved(change, notes, range.clone(), at, sent);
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
                return self.result_not_saved(change, notes, range.clone(), at, sent);
            }
            change = next;
            if !reply.per_issue {
                for (note, result) in notes[range.clone()].iter_mut().zip(&reply.results) {
                    if *result != IssueResult::Done {
                        *note = Some(words_of_result(&reply.result));
                    }
                }
            }
            self.changes_updated();
        }
        if sent > 0 && !matches!(ready.sender, Sender::Test(_)) {
            change = self.confirm_move(ready, change).await;
        }
        Self::finish(change, notes, stopped_from, sent)
    }

    /// Reads where the unclear issues of a move on a real site are, a few times. An issue becomes
    /// `Done` only if complete lists prove it, and nothing else changes: "not made" is for a later
    /// check, when a late request cannot still arrive. It never sends a change. Any doubt, a failed
    /// read or a failed save leaves the issue unclear.
    pub(super) async fn confirm_move(
        self: &Arc<Self>,
        ready: &Ready,
        mut change: PendingChange,
    ) -> PendingChange {
        let ChangeKind::Move(moved) = change.kind().clone() else {
            return change;
        };
        let Ok(board) = moved.board.parse::<u64>() else {
            return change;
        };
        for _ in 0..CONFIRM_READS {
            let unclear = |part: &crate::pending::Part| part.state == PendingState::Unclear;
            if !change.parts().iter().any(unclear) {
                break;
            }
            let waited = self.cancel.guard(tokio::time::sleep(CONFIRM_WAIT)).await;
            if waited.is_err() || self.hold().is_some() || ready.mine.is_set() {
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
                        self.read_failed_effects(error);
                        return change;
                    }
                    Err(_) => return change,
                }
            }
            let proved: Vec<_> = check_unclear(&change, &lists, started)
                .into_iter()
                .filter(|verdict| verdict.check == FieldCheck::Done)
                .collect();
            let next = proved.iter().fold(change.clone(), |next, verdict| {
                apply_field_check(&next, verdict.index, &verdict.check, started).unwrap_or(next)
            });
            if next == change {
                continue;
            }
            let all = next
                .parts()
                .iter()
                .all(|part| part.state == PendingState::Done);
            let message = (!all).then(|| Message::of(say::moves_partly_confirmed()));
            let (snapshot, now) = (next.clone(), self.now_secs());
            let saved = on_outbox(&ready.scope.outbox, move |outbox| {
                outbox.save(WriteStep::Result, &snapshot, message.as_ref(), now, None)
            })
            .await;
            if saved.is_err() {
                break;
            }
            change = next;
            self.changes_updated();
        }
        change
    }

    /// The answer when a result could not be saved. The file still says `Sending` for the group
    /// (and `Saved` for the groups after it): the group is not known, no later group goes out, and
    /// the next start turns `Sending` into `Unclear` and `Saved` into `NotSent`. The answer shows the
    /// same states, in memory only.
    fn result_not_saved(
        &self,
        change: PendingChange,
        mut notes: Vec<Option<Words>>,
        range: std::ops::Range<usize>,
        at: i64,
        sent: u32,
    ) -> Run {
        let count = change.parts().len();
        let mut shown = crate::pending::mark_unclear(&change, range.clone(), at).unwrap_or(change);
        for note in &mut notes[range.clone()] {
            *note = Some(say::result_not_saved());
        }
        if range.end < count
            && let Ok(rest) = mark_not_sent(&shown, range.end..count)
        {
            shown = rest;
            for note in &mut notes[range.end..] {
                *note = Some(say::gate_closed());
            }
        }
        let from = (range.end < count).then_some(range.end);
        Self::finish(shown, notes, from, sent)
    }

    /// Nothing went out for the parts from `from` on: save them as `NotSent`, with the words. A
    /// failed save leaves `Saved` or `Sending` in the file, and the next start makes them `NotSent`
    /// or `Unclear`. Returns the change as it stands in memory.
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

    fn finish(
        change: PendingChange,
        notes: Vec<Option<Words>>,
        stopped_from: Option<usize>,
        sent: u32,
    ) -> Run {
        let any_done = change
            .parts()
            .iter()
            .any(|part| part.state == PendingState::Done);
        Run {
            answer: MoveAnswer::of_change(&change, &notes, stopped_from, sent),
            any_done,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_a_real_site_no_answer_says_that_an_issue_moved() {
        let reply = |result: WriteResult, results: &[IssueResult]| {
            to_confirm(GroupReply {
                result,
                results: results.to_vec(),
                per_issue: false,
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
}
