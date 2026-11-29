//! The plain data of the Session's answers (`library.rs`).

use nsh_core::prelude::*;

use crate::report::Problem;
use crate::store::read::{IssueRow, LinkRow};
use crate::sync::status::SyncStatus;

/// A saved change. Read the issues again.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct ChangeEvent {
    /// The revision of the saved data.
    pub revision: u32,
}

/// What a request to start a sync did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum StartOutcome {
    /// A sync runs now.
    Started,
    /// A sync already runs, here or in another process. Nothing started.
    AlreadyRunning,
    /// No sync is due: the last one finished and the start field has not changed.
    NotNeeded,
    /// The sync could not start. See `problem`.
    Failed,
    /// A delta runs, or Jira asked proji to wait: one full sync is queued and starts by itself.
    Queued,
    /// `startSyncing` was called before: the schedule is on, and nothing changed.
    Scheduled,
}

/// The answer to a request to start a sync.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct StartResult {
    /// What happened.
    pub outcome: StartOutcome,
    /// Why it did not start, if it did not.
    pub problem: Option<Problem>,
    /// The status after the request.
    pub status: SyncStatus,
}

/// The saved issues, ready to draw.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct IssuesRead {
    /// The revision these rows belong to.
    pub revision: u32,
    /// Every saved issue, oldest first. Context issues have `isContext` set.
    pub issues: Vec<IssueRow>,
    /// Every saved link, once.
    pub links: Vec<LinkRow>,
    /// Why nothing could be read, if so.
    pub problem: Option<Problem>,
}
