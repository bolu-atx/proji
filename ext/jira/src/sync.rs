//! The sync: read everything from Jira first, then save it in one transaction.
//!
//! - `fetch.rs` (full sync) and `delta.rs` (only what changed) do all the network work and parsing and
//!   return a finished `Batch`. `removal.rs` decides which saved issues go, in a full sync only.
//! - `store/save.rs` saves it in one short transaction.
//! - `engine.rs` runs one sync at a time on its own thread, keeps the status and sends the events.
//!   `schedule.rs` decides when the next automatic sync starts, `kind.rs` which kind it is.
//!
//! After an issue sync commits, `engine/boards.rs` runs the board step (story 7.1) on the same worker: it
//! never fails or changes the issue sync (`boards.rs` holds the network half and the limits).
//!
//! A sync that fails, is stopped or reads partial data saves nothing, not even the sync time.
//! Only a full sync that read every page removes issues, after a lookup by ID (see `removal.rs`).

pub mod boards;
pub mod cancel;
pub mod clock;
pub mod delta;
pub mod engine;
pub mod fetch;
pub mod jql;
pub mod kind;
pub mod lock;
pub mod older;
pub mod open;
pub mod plan;
pub mod problem;
pub mod pull_field;
pub mod removal;
pub mod schedule;
pub mod status;

use nsh_core::prelude::PropEnum;

use crate::api::ApiError;
use crate::report::Problem;
use crate::store::StoreError;

/// Where an API error happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Where {
    /// The account check.
    Account,
    /// The lookup of a project.
    Project(String),
    /// The search of a project.
    Search(String),
    /// A lookup of issues by ID (parents, or dates after a start field change).
    Lookup,
    /// The read of the site's priority order.
    Priorities,
}

/// Why a sync did not save anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncError {
    /// The settings or the token are not usable. The problem is ready to show.
    Setup(Box<Problem>),
    /// A request failed.
    Api(ApiError, Where),
    /// The token belongs to another account than the saved data.
    AccountChanged,
    /// The site changed since the database was opened.
    SettingsChanged,
    /// A parent is unreadable or has no ID.
    BadParent,
    /// Some IDs could not be looked up. The number is only for the text.
    LookupFailed(usize),
    /// The parent chain is longer than the limit.
    ChainTooDeep,
    /// Reading one project took longer than the margin of the 90-day window.
    TooSlow,
    /// The database failed.
    Store(StoreError),
    /// The sync was stopped.
    Stopped,
}

impl From<StoreError> for SyncError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Cancelled => SyncError::Stopped,
            StoreError::AccountMismatch => SyncError::AccountChanged,
            other => SyncError::Store(other),
        }
    }
}

impl From<cancel::Stopped> for SyncError {
    fn from(_: cancel::Stopped) -> Self {
        SyncError::Stopped
    }
}

/// What a sync is doing now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum Phase {
    /// Getting ready.
    Starting,
    /// Checking the account and the projects.
    Projects,
    /// Reading issues.
    Issues,
    /// Looking up parents.
    Parents,
    /// Looking up dates after a start field change.
    Dates,
    /// Checking the saved issues that the search did not return, before any of them is removed.
    Checking,
    /// Saving.
    Saving,
}

/// How far a sync is. Counts only: Jira does not say how many issues there are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    /// What it does now.
    pub phase: Phase,
    /// Projects whose issues are all read.
    pub projects_done: u32,
    /// Projects to read.
    pub projects_total: u32,
    /// Issues read so far.
    pub issues: u32,
    /// Context issues found so far.
    pub context: u32,
}

impl Progress {
    /// The start of a sync with `projects_total` projects.
    pub fn new(projects_total: u32) -> Self {
        Self {
            phase: Phase::Starting,
            projects_done: 0,
            projects_total,
            issues: 0,
            context: 0,
        }
    }

    /// One ready sentence.
    pub fn text(&self) -> String {
        match self.phase {
            Phase::Starting => "Starting the sync.".to_owned(),
            Phase::Projects => "Checking the account and the projects.".to_owned(),
            Phase::Issues => format!(
                "Reading issues: {} so far, {} of {} projects done.",
                self.issues, self.projects_done, self.projects_total
            ),
            Phase::Parents => format!(
                "Looking up parents: {} found so far, after {} issues.",
                self.context, self.issues
            ),
            Phase::Dates => "Looking up start dates after the start field changed.".to_owned(),
            Phase::Checking => "Checking saved issues that the search did not return.".to_owned(),
            Phase::Saving => format!("Saving {} issues.", self.issues),
        }
    }
}
