//! The writes. Every method is on [`WriteClient`] and checks
//! `endpoint().local` AGAIN just before it sends. Each request goes through
//! `Client::send_once`: exactly one send, no retry, no followed redirect.
//! A `Retry-After` wait is carried on the result for the caller.
//!
//! Clear statuses per endpoint (spec of 2026-11-29; only these are `Rejected`).
//! Done / Rejected: transitions 204 / 400, 401, 404; assign 204 / 400, 403,
//! 404; one label (spec of 2026-11-30) and one parent (spec of 2026-12-12) 204 / 400, 401, 403, 404; comment 201 / 400, 401, 404, 413; sprint and backlog moves 204 / 400,
//! 401, 403, 404; board-backlog move 204 (207 per issue) / 400, 401, 403, 404;
//! board move 204 (207 per issue) / 400, 401, 403; rank 204 (207 per issue) /
//! 400, 401, 403. Everything else is `Unclear`: 3xx (never followed), 409,
//! other 413s, 422, 429, 5xx, timeouts, breaks after sending, unreadable
//! replies after success, unlisted statuses. A refused connection is `NotSent`
//! ONLY with reqwest `is_connect()` proof. A 207 is NEVER done as a whole.

mod parent;

use reqwest::Method;
use serde_json::{Value, json};

use crate::issue::id_of;
use crate::writes::WriteClient;
use crate::writes::batches::{BatchEntries, EntryOutcome, MAX_BATCH, parse_207};
use crate::writes::ids::{
    check_issue_list, is_account_id, is_change_id, is_issue_id, is_numeric_id,
};
use crate::writes::labels::change_problem;
use crate::writes::outcome::{
    WriteOutcome, WriteResult, not_sent_transport, unclear_redirect, unclear_status,
    unclear_transport,
};
use crate::writes::text::{TextError, comment_adf};

/// Where a move or rank puts the issues, and with which ranking field.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RankTo {
    /// Rank before this issue ID, if set. Never with `after`.
    pub before: Option<String>,
    /// Rank after this issue ID, if set. Never with `before`.
    pub after: Option<String>,
    /// The board's ranking field ID, if known.
    pub field: Option<String>,
}

/// The per-issue result of a 207 move or rank request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchMoveResult {
    /// The whole request: never `Done` on a 207. `Rejected` only if EVERY
    /// asked issue was clearly rejected; else `Unclear`. Carries any
    /// `Retry-After` wait.
    pub result: WriteResult,
    /// Issues with entry status 200.
    pub done: Vec<String>,
    /// Issues with a clear rejection status, and that status.
    pub rejected: Vec<(String, u16)>,
    /// Issues with any other entry, missing, or named twice.
    pub unclear: Vec<String>,
}

/// Checks again, before a change of one issue, that it can go out at all: a local test server, or a
/// permit that is not used yet (`Client::send_once` then checks that it is for this very request).
/// `None` means "send may go on".
fn gate(client: &WriteClient) -> Option<WriteResult> {
    if client.is_local() || client.holds_permit() {
        None
    } else {
        Some(WriteResult::not_sent(
            "Not allowed",
            "This change is not allowed on this Jira site. Nothing was sent.",
        ))
    }
}

/// The same for a move to a sprint or to the backlog of a board: on a real site only with a permit for a
/// move, and with no rank (story 8.9). `Client::send_once` then compares the whole body.
fn move_gate(client: &WriteClient, rank: &RankTo) -> Option<WriteResult> {
    if client.is_local() || !client.holds_move_permit() {
        return local_gate(client);
    }
    (*rank != RankTo::default()).then(|| {
        WriteResult::not_sent(
            "Not allowed",
            "On a real Jira site, issues can move only with no new order. Nothing was sent.",
        )
    })
}

/// The same for the other moves and a rank. These go to a local test server only: there is no permit for them
/// (story 8.6), and one made for another change counts for nothing here.
fn local_gate(client: &WriteClient) -> Option<WriteResult> {
    if client.is_local() {
        None
    } else {
        Some(WriteResult::not_sent(
            "Not a test server",
            "Moves between sprints or the backlog, and reordering, run only against a local test server.",
        ))
    }
}

/// Sends one write request. A transport failure becomes `NotSent` for a held
/// gate or a proved-refused connection, else `Unclear` (the server may change).
async fn once(
    client: &WriteClient,
    method: Method,
    path: &str,
    body: Option<&Value>,
) -> Result<crate::api::RawReply, WriteResult> {
    let permit = client.take_permit();
    match client.inner().send_once(method, path, body, permit).await {
        Ok(reply) => Ok(reply),
        Err(failed) => Err(transport(failed)),
    }
}

/// Maps a transport failure to `NotSent` or `Unclear`. See [`once`].
fn transport(failure: crate::api::OnceFailure) -> WriteResult {
    use crate::api::ApiError::{Held, Network};
    match failure.error {
        Held => not_sent_transport(true),
        Network if failure.is_connect => not_sent_transport(false),
        _ => unclear_transport(failure.after),
    }
}

/// The status tables above as code: clear rejections for one endpoint.
fn rejected(status: u16, clear: &[u16]) -> bool {
    clear.contains(&status)
}

/// Reads the body as JSON, or `Unclear` (it might have been done).
fn json_body(body: &[u8], wait: Option<std::time::Duration>) -> Result<Value, WriteResult> {
    serde_json::from_slice(body).map_err(|_| unclear_status(wait))
}

/// Validates rank placement: at most one anchor, digits only, field digits.
fn check_rank_to(rank: &RankTo) -> Result<(), WriteResult> {
    if rank.before.is_some() && rank.after.is_some() {
        return Err(WriteResult::not_sent(
            "Two rank anchors",
            "Rank before one issue or after one issue, not both.",
        ));
    }
    for anchor in [&rank.before, &rank.after].into_iter().flatten() {
        if !is_issue_id(anchor) {
            return Err(WriteResult::not_sent(
                "Bad rank anchor",
                "The anchor must be an issue ID: digits only, never a key.",
            ));
        }
    }
    if rank.field.as_ref().is_some_and(|f| !is_numeric_id(f)) {
        return Err(WriteResult::not_sent(
            "Bad ranking field",
            "The ranking field must be a field ID: digits only.",
        ));
    }
    Ok(())
}

/// The body of a move or a rank. The rank keys are absent when no ranking is asked for.
fn rank_body(issue_ids: &[String], rank: &RankTo) -> Value {
    let mut body = json!({"issues": issue_ids});
    if let Some(before) = &rank.before {
        body["rankBeforeIssue"] = Value::String(before.clone());
    }
    if let Some(after) = &rank.after {
        body["rankAfterIssue"] = Value::String(after.clone());
    }
    if let Some(field) = &rank.field {
        body["rankCustomFieldId"] = match field.parse::<u64>() {
            Ok(number) => Value::from(number),
            Err(_) => Value::String(field.clone()),
        };
    }
    body
}

/// The answer for a whole batch with no per-issue reply. The lists always agree with the result:
/// every issue is unclear only if the result is `Unclear`. `NotSent` and `Rejected` changed nothing,
/// and they are true for every issue, so all three lists are empty.
fn batch_whole(result: WriteResult, asked: &[String]) -> BatchMoveResult {
    let unclear = if result.outcome == WriteOutcome::Unclear {
        asked.to_vec()
    } else {
        Vec::new()
    };
    BatchMoveResult {
        result,
        done: Vec::new(),
        rejected: Vec::new(),
        unclear,
    }
}

/// Splits a 207 reply into per-issue results. An unreadable body makes every
/// asked issue unclear.
fn batch_result(entries: Option<BatchEntries>, asked: &[String]) -> BatchMoveResult {
    let mut done = Vec::new();
    let mut rejected = Vec::new();
    let mut unclear = Vec::new();
    match entries {
        Some(parsed) => {
            for entry in parsed.entries {
                match entry.entry {
                    EntryOutcome::Done => done.push(entry.issue_id),
                    EntryOutcome::Rejected(status) => rejected.push((entry.issue_id, status)),
                    EntryOutcome::Unclear => unclear.push(entry.issue_id),
                }
            }
        }
        None => unclear.extend(asked.iter().cloned()),
    }
    let result = if rejected.len() == asked.len() && !asked.is_empty() {
        WriteResult::rejected(
            "The issues were rejected",
            "Jira clearly said no before changing anything. Fix the request and try again.",
        )
    } else {
        WriteResult::unclear(
            "Not known whether the changes were made",
            "Only some issues may have moved. Check each issue in Jira before trying again.",
            None,
        )
    };
    BatchMoveResult {
        result,
        done,
        rejected,
        unclear,
    }
}

impl WriteClient {
    /// Does a status change by ID, with no fields (`POST
    /// /rest/api/3/issue/{id}/transitions`, `{"transition":{"id":..}}`). Only
    /// for changes that need no fields: if the change needs fields, open the
    /// issue in Jira instead. Done on 204; rejected on 400, 401 or 404.
    pub async fn transition_issue(&self, issue_id: &str, change_id: &str) -> WriteResult {
        if let Some(no) = gate(self) {
            return no;
        }
        if !is_issue_id(issue_id) || !is_change_id(change_id) {
            return WriteResult::not_sent(
                "Bad issue or change ID",
                "Both must be IDs: digits only, never a key.",
            );
        }
        let body = json!({"transition": {"id": change_id}});
        let reply = match once(
            self,
            Method::POST,
            &format!("/rest/api/3/issue/{issue_id}/transitions"),
            Some(&body),
        )
        .await
        {
            Ok(reply) => reply,
            Err(result) => return result,
        };
        match reply.status {
            204 => WriteResult::done("Status changed", "The issue is in its new status."),
            status if rejected(status, &[400, 401, 404]) => WriteResult::rejected_by(
                status,
                "The change was rejected",
                "Jira clearly said no before changing anything. The issue may not take this change.",
            ),
            status if (300..400).contains(&status) => unclear_redirect(),
            _ => unclear_status(reply.retry_after),
        }
    }

    /// Adds or removes ONE label (`PUT /rest/api/3/issue/{id}` with `update.labels`). The request
    /// never holds the issue's list of labels, so it cannot replace another person's labels. A
    /// label that Jira does not allow is refused before anything is sent. Done on 204; rejected on
    /// 400, 401, 403 or 404. A 409 or 422 is `Unclear`, so a read decides.
    pub async fn change_label(&self, issue_id: &str, label: &str, add: bool) -> WriteResult {
        if let Some(no) = gate(self) {
            return no;
        }
        if !is_issue_id(issue_id) {
            return WriteResult::not_sent(
                "Bad issue ID",
                "The issue must be an ID: digits only, never a key.",
            );
        }
        if change_problem(label, add).is_some() {
            return WriteResult::not_sent("Bad label", "Jira does not allow this label.");
        }
        let op = if add { "add" } else { "remove" };
        let body = json!({"update": {"labels": [{op: label}]}});
        let reply = match once(
            self,
            Method::PUT,
            &format!("/rest/api/3/issue/{issue_id}"),
            Some(&body),
        )
        .await
        {
            Ok(reply) => reply,
            Err(result) => return result,
        };
        match reply.status {
            204 => WriteResult::done("Labels changed", "The issue shows its new labels."),
            status if rejected(status, &[400, 401, 403, 404]) => WriteResult::rejected_by(
                status,
                "The label change was rejected",
                "Jira clearly said no before changing anything. This issue may not take this label.",
            ),
            status if (300..400).contains(&status) => unclear_redirect(),
            _ => unclear_status(reply.retry_after),
        }
    }

    /// Sets the assignee by account ID, or unassigns with `None` (`PUT
    /// /rest/api/3/issue/{id}/assignee`). Never `-1`, an empty ID or one
    /// with control characters: those are refused before anything is sent. A name can look like
    /// an ID, so callers pass only account IDs that Jira gave. Done on 204; rejected on 400, 403 or
    /// 404.
    pub async fn assign_issue(&self, issue_id: &str, account: Option<&str>) -> WriteResult {
        if let Some(no) = gate(self) {
            return no;
        }
        if !is_issue_id(issue_id) {
            return WriteResult::not_sent(
                "Bad issue ID",
                "The issue must be an ID: digits only, never a key.",
            );
        }
        let body = match account {
            None => json!({"accountId": Value::Null}),
            Some(id) => {
                if id == "-1" || !is_account_id(id) {
                    return WriteResult::not_sent(
                        "Bad account",
                        "Assign only by an account ID that Jira gave.",
                    );
                }
                json!({"accountId": id})
            }
        };
        let reply = match once(
            self,
            Method::PUT,
            &format!("/rest/api/3/issue/{issue_id}/assignee"),
            Some(&body),
        )
        .await
        {
            Ok(reply) => reply,
            Err(result) => return result,
        };
        match reply.status {
            204 => WriteResult::done("Assignee changed", "The issue shows its new assignee."),
            status if rejected(status, &[400, 403, 404]) => WriteResult::rejected_by(
                status,
                "The assignment was rejected",
                "Jira clearly said no before changing anything. The person may not take this issue.",
            ),
            // The spec does not list it for this request, so it proves nothing about the change.
            // But the sign-in does not work, and that pauses everything else.
            401 => WriteResult {
                status: Some(401),
                ..unclear_status(reply.retry_after)
            },
            status if (300..400).contains(&status) => unclear_redirect(),
            _ => unclear_status(reply.retry_after),
        }
    }

    /// Posts a comment as ADF (`POST /rest/api/3/issue/{id}/comment`). Plain
    /// text only: paragraphs and line breaks, never a mention, link, macro or
    /// markup. Empty text and text over [`crate::writes::text::MAX_COMMENT_CHARS`]
    /// are refused before anything is sent. Done on 201 (carries the new
    /// comment's ID); rejected on 400, 401, 404 or 413.
    pub async fn add_comment(&self, issue_id: &str, text: &str) -> WriteResult {
        if let Some(no) = gate(self) {
            return no;
        }
        if !is_issue_id(issue_id) {
            return WriteResult::not_sent(
                "Bad issue ID",
                "The issue must be an ID: digits only, never a key.",
            );
        }
        let adf = match comment_adf(text) {
            Ok(adf) => adf,
            Err(TextError::Empty) => {
                return WriteResult::not_sent(
                    "Empty comment",
                    "Write some text before posting the comment.",
                );
            }
            Err(TextError::TooLong) => {
                return WriteResult::not_sent(
                    "Comment too long",
                    "Shorten the comment and try again.",
                );
            }
        };
        self.add_comment_adf(issue_id, &adf).await
    }

    /// Posts a comment whose ADF body is already made (the body of a saved comment change, which
    /// `comment_adf` made). Same rules, same clear statuses as [`WriteClient::add_comment`]. A
    /// body that is not a plain document of paragraphs is refused before anything is sent.
    pub async fn add_comment_adf(&self, issue_id: &str, adf: &Value) -> WriteResult {
        if let Some(no) = gate(self) {
            return no;
        }
        if !is_issue_id(issue_id) || !crate::pending::bodies_equal(adf, adf) {
            return WriteResult::not_sent(
                "Bad comment",
                "The issue must be an ID, and the comment a plain document.",
            );
        }
        let body = json!({"body": adf});
        let reply = match once(
            self,
            Method::POST,
            &format!("/rest/api/3/issue/{issue_id}/comment"),
            Some(&body),
        )
        .await
        {
            Ok(reply) => reply,
            Err(result) => return result,
        };
        match reply.status {
            201 => match json_body(&reply.body, reply.retry_after) {
                Ok(value) => match id_of(value.get("id")) {
                    Some(id) => WriteResult::done_comment(id),
                    None => unclear_status(reply.retry_after),
                },
                Err(unclear) => unclear,
            },
            status if rejected(status, &[400, 401, 404, 413]) => WriteResult::rejected_by(
                status,
                "The comment was rejected",
                "Jira clearly said no before adding anything. The issue may not take comments.",
            ),
            status if (300..400).contains(&status) => unclear_redirect(),
            _ => unclear_status(reply.retry_after),
        }
    }

    /// Moves issues to a sprint (`POST /rest/agile/1.0/sprint/{id}/issue`).
    /// At most 50 issues, none repeated, all digits-only; splitting is the
    /// caller's job ([`split_groups`](crate::writes::split_groups)). Done on
    /// 204; rejected on 400, 401, 403 or 404.
    pub async fn move_to_sprint(
        &self,
        issue_ids: &[String],
        sprint_id: &str,
        rank: &RankTo,
    ) -> WriteResult {
        if let Some(no) = move_gate(self, rank) {
            return no;
        }
        if !is_numeric_id(sprint_id) {
            return WriteResult::not_sent(
                "Bad sprint ID",
                "The sprint must be an ID: digits only.",
            );
        }
        if let Err(reason) = check_issue_list(issue_ids, MAX_BATCH) {
            return Self::bad_list(reason);
        }
        if let Err(result) = check_rank_to(rank) {
            return result;
        }
        let body = rank_body(issue_ids, rank);
        let reply = match once(
            self,
            Method::POST,
            &format!("/rest/agile/1.0/sprint/{sprint_id}/issue"),
            Some(&body),
        )
        .await
        {
            Ok(reply) => reply,
            Err(result) => return result,
        };
        match reply.status {
            204 => WriteResult::done("Issues moved", "The issues are in the sprint."),
            status if rejected(status, &[400, 401, 403, 404]) => WriteResult::rejected_by(
                status,
                "The move was rejected",
                "Jira clearly said no before moving anything. The sprint or issues may not allow it.",
            ),
            status if (300..400).contains(&status) => unclear_redirect(),
            _ => unclear_status(reply.retry_after),
        }
    }

    /// Moves issues to the backlog (`POST /rest/agile/1.0/backlog/issue`).
    /// Same batch rules as [`WriteClient::move_to_sprint`]. Done on 204;
    /// rejected on 400, 401, 403 or 404.
    pub async fn move_to_backlog(&self, issue_ids: &[String]) -> WriteResult {
        if let Some(no) = local_gate(self) {
            return no;
        }
        if let Err(reason) = check_issue_list(issue_ids, MAX_BATCH) {
            return Self::bad_list(reason);
        }
        let body = json!({"issues": issue_ids});
        let reply = match once(
            self,
            Method::POST,
            "/rest/agile/1.0/backlog/issue",
            Some(&body),
        )
        .await
        {
            Ok(reply) => reply,
            Err(result) => return result,
        };
        match reply.status {
            204 => WriteResult::done("Issues moved", "The issues are in the backlog."),
            status if rejected(status, &[400, 401, 403, 404]) => WriteResult::rejected_by(
                status,
                "The move was rejected",
                "Jira clearly said no before moving anything.",
            ),
            status if (300..400).contains(&status) => unclear_redirect(),
            _ => unclear_status(reply.retry_after),
        }
    }

    /// Moves issues to the backlog of one board (`POST
    /// /rest/agile/1.0/backlog/{boardId}/issue`). Same batch rules as
    /// [`WriteClient::move_to_sprint`]. Done on 204; on 207 each issue's entry
    /// is read (never done as a whole); rejected on 400, 401, 403 or 404.
    pub async fn move_to_backlog_board(
        &self,
        issue_ids: &[String],
        board_id: &str,
        rank: &RankTo,
    ) -> BatchMoveResult {
        if let Some(no) = move_gate(self, rank) {
            return batch_whole(no, &[]);
        }
        self.move_board_like(
            issue_ids,
            &format!("/rest/agile/1.0/backlog/{board_id}/issue"),
            board_id,
            rank,
            &[400, 401, 403, 404],
        )
        .await
    }

    /// Moves issues onto a board (`POST /rest/agile/1.0/board/{boardId}/issue`).
    /// Same batch rules as [`WriteClient::move_to_sprint`]. Done on 204; on
    /// 207 each issue's entry is read (never done as a whole); rejected on
    /// 400, 401 or 403.
    pub async fn move_to_board(
        &self,
        issue_ids: &[String],
        board_id: &str,
        rank: &RankTo,
    ) -> BatchMoveResult {
        if let Some(no) = local_gate(self) {
            return batch_whole(no, &[]);
        }
        self.move_board_like(
            issue_ids,
            &format!("/rest/agile/1.0/board/{board_id}/issue"),
            board_id,
            rank,
            &[400, 401, 403],
        )
        .await
    }

    /// Ranks issues before or after another one (`PUT
    /// /rest/agile/1.0/issue/rank`), with the board's ranking field ID if it
    /// is known. At most 50 issues, and exactly one anchor in `rank`
    /// (`before` or `after`): with none, nothing is sent. Splitting is the caller's job
    /// ([`rank_plan`](crate::writes::rank_plan)). Done on 204; on 207 each
    /// issue's entry is read (never done as a whole); rejected on 400, 401 or
    /// 403.
    pub async fn rank_issues(&self, issue_ids: &[String], rank: &RankTo) -> BatchMoveResult {
        if let Some(no) = local_gate(self) {
            return batch_whole(no, &[]);
        }
        if let Err(reason) = check_issue_list(issue_ids, MAX_BATCH) {
            return batch_whole(Self::bad_list(reason), &[]);
        }
        if let Err(result) = check_rank_to(rank) {
            return batch_whole(result, &[]);
        }
        if rank.before.is_none() && rank.after.is_none() {
            return batch_whole(
                WriteResult::not_sent(
                    "No rank anchor",
                    "Choose the issue to rank before or after.",
                ),
                &[],
            );
        }
        let body = rank_body(issue_ids, rank);
        let reply = match once(self, Method::PUT, "/rest/agile/1.0/issue/rank", Some(&body)).await {
            Ok(reply) => reply,
            Err(result) => return batch_whole(result, issue_ids),
        };
        self.finish_batch(
            reply.status,
            &reply.body,
            reply.retry_after,
            issue_ids,
            &[400, 401, 403],
        )
    }

    /// Shared send for the two board-shaped move endpoints. `clear` holds the
    /// endpoint's clear rejection statuses (the board endpoint lists no 404). The caller has asked its gate.
    async fn move_board_like(
        &self,
        issue_ids: &[String],
        path: &str,
        board_id: &str,
        rank: &RankTo,
        clear: &[u16],
    ) -> BatchMoveResult {
        if !is_numeric_id(board_id) {
            return batch_whole(
                WriteResult::not_sent("Bad board ID", "The board must be an ID: digits only."),
                &[],
            );
        }
        if let Err(reason) = check_issue_list(issue_ids, MAX_BATCH) {
            return batch_whole(Self::bad_list(reason), &[]);
        }
        if let Err(result) = check_rank_to(rank) {
            return batch_whole(result, &[]);
        }
        let body = rank_body(issue_ids, rank);
        let reply = match once(self, Method::POST, path, Some(&body)).await {
            Ok(reply) => reply,
            Err(result) => return batch_whole(result, issue_ids),
        };
        self.finish_batch(
            reply.status,
            &reply.body,
            reply.retry_after,
            issue_ids,
            clear,
        )
    }

    /// Maps a move/rank answer: 204 done, 207 per issue, clear 4xx rejected,
    /// 3xx never followed, anything else unclear. `clear` holds the
    /// endpoint's clear rejection statuses.
    fn finish_batch(
        &self,
        status: u16,
        body: &[u8],
        wait: Option<std::time::Duration>,
        asked: &[String],
        clear: &[u16],
    ) -> BatchMoveResult {
        let single = |result: WriteResult| batch_whole(result, asked);
        match status {
            204 => BatchMoveResult {
                result: WriteResult::done("Issues moved", "Every issue is where it was sent."),
                done: asked.to_vec(),
                rejected: Vec::new(),
                unclear: Vec::new(),
            },
            207 => {
                let mut parsed = batch_result(parse_207(body, asked), asked);
                parsed.result.wait = wait;
                parsed
            }
            status if rejected(status, clear) => single(WriteResult::rejected_by(
                status,
                "The move was rejected",
                "Jira clearly said no before moving anything.",
            )),
            status if (300..400).contains(&status) => single(unclear_redirect()),
            _ => single(unclear_status(wait)),
        }
    }

    /// The ready text for a bad issue list: none, too many, repeated, or bad.
    fn bad_list(reason: &str) -> WriteResult {
        let (title, what) = match reason {
            "empty" => ("No issues", "Choose at least one issue to move."),
            "too_many" => (
                "Too many issues",
                "Send at most 50 issues and split the rest.",
            ),
            "repeated" => ("Repeated issue", "Name each issue only once in a request."),
            _ => (
                "Bad issue ID",
                "Every issue must be an ID: digits only, never a key.",
            ),
        };
        WriteResult::not_sent(title, what)
    }
}
