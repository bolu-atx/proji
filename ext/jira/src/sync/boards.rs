//! The network half of the board sync (story 7.1). It reads and returns plain data. It never
//! writes SQLite. Anything that fails returns an error and the caller saves nothing for that board.
//!
//! **Limits** (all constants, all tested):
//!
//! | What | Limit |
//! | --- | --- |
//! | Boards that are wanted at once | [`MAX_WANTED`] (5). Only wanted boards are read, never all. |
//! | Boards saved from one project's list | [`MAX_LISTED`] (500). More: the rest is not saved, and the list is not complete. |
//! | Open (active and future) sprints of one board | [`MAX_OPEN_SPRINTS`] (30). More: the board is not read. |
//! | Closed sprints of one board | the newest [`CLOSED_SPRINTS`] (5), by completion time. The state says that more exist. |
//! | Issues on all lists of one board | [`MAX_BOARD_ISSUES`] (5000), counted after each list, so a later list is not asked for. |
//! | Re-reads of a list that moved while it was read | [`REREADS`] (2), then the board keeps its old data. |
//! | Re-reads of all issue lists that contradict each other | 1, then the board keeps its old data. |
//! | How often a wanted board is read again | at most every [`REFRESH_EVERY`] (5 minutes), after a good read and after a bad one. A user's ask skips this wait. |
//!
//! **Requests for one board** (one page for each list): the configuration (1), the open sprints
//! (1), the closed sprints (1), the issues of each open sprint and each closed sprint kept (A + F +
//! C, C at most 5) and the backlog (1): `4 + A + F + C`. The list of boards costs one request for
//! each configured project, after every successful full sync. The account check costs one request
//! for a step that follows no sync. The board-wide issue list (`/board/{id}/issue`) is not read: a
//! scrum board's issues are in its sprints and its backlog.
//!
//! **Not detected** (the age of the data is shown, nothing more is done): an issue that leaves one
//! list and joins one that was already read (it is then on no list, or on a stale one), a rank
//! change inside one list that was already read, a sprint that is deleted between the sprint list
//! and its issue list (its 404 makes the board "not available" until the next good read), and any
//! lag of Jira's index. `reconcileIssues` is not used: it makes a search include named issues'
//! latest copies, but it does not decide which issues a board list holds or in which order, and a
//! board list would need the IDs of the issues that are NOT yet in it. Without those IDs it can
//! not be used correctly.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::time::Duration;

use crate::api::{ApiError, Client};
use crate::boards::issues::BoardIssue;
use crate::boards::{Availability, BoardConfig, EstimationType, Sprint};
use crate::store::boards::data::MemberList;
use crate::sync::cancel::Cancel;

/// The most boards that can be wanted at once.
pub const MAX_WANTED: usize = 5;
/// The most boards that one project's list saves.
pub const MAX_LISTED: usize = 500;
/// The most open sprints of one board that proji reads.
pub const MAX_OPEN_SPRINTS: usize = 30;
/// The closed sprints kept for each board: the newest by completion time.
pub const CLOSED_SPRINTS: usize = 5;
/// The most issues on all lists of one board.
pub const MAX_BOARD_ISSUES: usize = 5_000;
/// How many more times a list is read if it moved while it was read.
pub const REREADS: usize = 2;
/// A wanted board is read again at most this often.
pub const REFRESH_EVERY: Duration = Duration::from_secs(5 * 60);
/// A board that Jira stopped listing is deleted after this long, if nobody wants it.
pub const KEEP_UNLISTED: Duration = Duration::from_secs(7 * 24 * 3600);
/// A board read gives way to a sync that has been due for this long.
pub const YIELD_AFTER: Duration = Duration::from_secs(30);

/// Why a board could not be read. Nothing is saved for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadFail {
    /// A request failed (or was not sent: `Held`).
    Api(ApiError),
    /// Jira answered 403.
    NotPermitted,
    /// Jira answered 404.
    NotAvailable,
    /// A list kept moving while it was read, also after the re-reads.
    Moved,
    /// The lists contradict each other, also after one more read.
    Contradiction,
    /// More issues than [`MAX_BOARD_ISSUES`].
    TooBig,
    /// More open sprints than [`MAX_OPEN_SPRINTS`].
    TooManySprints,
    /// Jira refused the sprint request with a 400: this board has no sprints (a `simple` board can
    /// be like this).
    NoSprints,
    /// The engine was stopped.
    Stopped,
}

/// Everything one board gave.
#[derive(Debug, Clone)]
pub struct BoardRead {
    /// The configuration.
    pub config: BoardConfig,
    /// Active and future sprints in Jira's order.
    pub open: Vec<Sprint>,
    /// The newest closed sprints.
    pub closed: Vec<Sprint>,
    /// True if more closed sprints exist.
    pub closed_more: bool,
    /// The list of each sprint, then the backlog.
    pub lists: Vec<MemberList>,
}

fn available<T>(answer: Availability<T>) -> Result<T, ReadFail> {
    match answer {
        Availability::Available(value) => Ok(value),
        Availability::NotPermitted => Err(ReadFail::NotPermitted),
        Availability::NotAvailable => Err(ReadFail::NotAvailable),
        Availability::Failed(error) => Err(ReadFail::Api(error)),
    }
}

/// Runs a request that the stop signal can end.
async fn guarded<T>(cancel: &Cancel, future: impl Future<Output = T>) -> Result<T, ReadFail> {
    cancel.guard(future).await.map_err(|_| ReadFail::Stopped)
}

/// Calls `call` until the answer did not move, at most `1 + REREADS` times.
pub async fn reread<T, Fut>(
    cancel: &Cancel,
    mut call: impl FnMut() -> Fut,
    moved: impl Fn(&T) -> bool,
) -> Result<T, ReadFail>
where
    Fut: Future<Output = Availability<T>>,
{
    for _ in 0..=REREADS {
        let answer = available(guarded(cancel, call()).await?)?;
        if !moved(&answer) {
            return Ok(answer);
        }
    }
    Err(ReadFail::Moved)
}

/// True if two lists of one board claim the same issue where Jira allows one place only: an issue
/// in two open sprints, or in an open sprint and in the backlog. A closed sprint may share an issue
/// with anything (an unfinished issue moves on).
fn contradicts(open: &[Sprint], lists: &[MemberList]) -> bool {
    let open_ids: HashSet<u64> = open.iter().map(|sprint| sprint.id).collect();
    let mut place: HashMap<&str, u64> = HashMap::new();
    for list in lists {
        let Some(sprint) = list.sprint.filter(|id| open_ids.contains(id)) else {
            continue;
        };
        for entry in &list.issues {
            if place
                .insert(entry.issue.id.as_str(), sprint)
                .is_some_and(|other| other != sprint)
            {
                return true;
            }
        }
    }
    lists
        .iter()
        .filter(|list| list.sprint.is_none())
        .flat_map(|list| list.issues.iter())
        .any(|entry| place.contains_key(entry.issue.id.as_str()))
}

/// The issue lists of a board once: each sprint, then the backlog.
async fn read_lists(
    client: &Client,
    cancel: &Cancel,
    board: u64,
    sprints: &[&Sprint],
    estimate: Option<&str>,
) -> Result<Vec<MemberList>, ReadFail> {
    let mut lists: Vec<MemberList> = Vec::new();
    let mut total = 0usize;
    for sprint in sprints {
        let found = reread(
            cancel,
            || client.sprint_issues(board, sprint.id, estimate),
            |list| list.moved,
        )
        .await?;
        total += found.issues.len();
        if total > MAX_BOARD_ISSUES {
            return Err(ReadFail::TooBig);
        }
        lists.push(MemberList {
            sprint: Some(sprint.id),
            issues: found.issues,
        });
    }
    let backlog: Vec<BoardIssue> = reread(
        cancel,
        || client.backlog_issues(board, estimate),
        |list| list.moved,
    )
    .await?
    .issues;
    if total + backlog.len() > MAX_BOARD_ISSUES {
        return Err(ReadFail::TooBig);
    }
    lists.push(MemberList {
        sprint: None,
        issues: backlog,
    });
    Ok(lists)
}

/// Reads one board: the configuration, the sprints and every issue list. Nothing is returned
/// unless EVERY page of EVERY list was read, no list moved and the lists agree.
pub async fn read_board(
    client: &Client,
    cancel: &Cancel,
    board: u64,
) -> Result<BoardRead, ReadFail> {
    let config = available(guarded(cancel, client.board_configuration(board)).await?)?;
    let estimate = (config.estimation.kind == EstimationType::Field)
        .then(|| config.estimation.field_id.clone())
        .flatten();
    let open = reread(cancel, || client.open_sprints(board), |list| list.moved)
        .await
        .map_err(|fail| match fail {
            ReadFail::Api(ApiError::Status(400)) => ReadFail::NoSprints,
            other => other,
        })?;
    if open.sprints.len() > MAX_OPEN_SPRINTS {
        return Err(ReadFail::TooManySprints);
    }
    let closed = reread(
        cancel,
        || client.closed_sprints(board, CLOSED_SPRINTS),
        |list| list.moved,
    )
    .await?;
    // A sprint has one place: if Jira names it in both queries, it counts as open.
    let open_ids: HashSet<u64> = open.sprints.iter().map(|sprint| sprint.id).collect();
    let closed_sprints: Vec<Sprint> = closed
        .sprints
        .into_iter()
        .filter(|sprint| !open_ids.contains(&sprint.id))
        .collect();
    let sprints: Vec<&Sprint> = open.sprints.iter().chain(closed_sprints.iter()).collect();
    let mut lists = read_lists(client, cancel, board, &sprints, estimate.as_deref()).await?;
    if contradicts(&open.sprints, &lists) {
        // One more read: an issue may have moved between two lists while they were read.
        lists = read_lists(client, cancel, board, &sprints, estimate.as_deref()).await?;
        if contradicts(&open.sprints, &lists) {
            return Err(ReadFail::Contradiction);
        }
    }
    Ok(BoardRead {
        config,
        open: open.sprints,
        closed: closed_sprints,
        closed_more: closed.has_more,
        lists,
    })
}
