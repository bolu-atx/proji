//! What TSX gets about a sync. Everything is ready to draw: the text is written here.
//!
//! The status keeps the last success and the last failure apart, so a failure never hides saved
//! data and never looks like a success. The failure is kept in memory only: a failed sync writes
//! nothing to the database.

use nsh_core::prelude::*;

use crate::report::Problem;
use crate::store::read::StoredState;
use crate::sync::{Phase, Progress};

/// Where the sync is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum SyncState {
    /// The database could not be opened. See `problem`.
    Closed,
    /// No sync is running.
    Idle,
    /// A sync is running.
    Running,
}

/// How far a running sync is. Counts, never a percentage: Jira does not say how many issues
/// there are.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct ProgressView {
    /// What it does now.
    pub phase: Phase,
    /// Projects whose issues are all read.
    pub projects_done: u32,
    /// Projects to read.
    pub projects_total: u32,
    /// Issues read so far.
    pub issues: u32,
    /// Context issues found so far.
    pub context_issues: u32,
    /// One ready sentence.
    pub text: String,
}

impl From<&Progress> for ProgressView {
    fn from(progress: &Progress) -> Self {
        Self {
            phase: progress.phase,
            projects_done: progress.projects_done,
            projects_total: progress.projects_total,
            issues: progress.issues,
            context_issues: progress.context,
            text: progress.text(),
        }
    }
}

/// The last successful sync.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct LastSuccess {
    /// When it started (UTC). This is the time saved with the issues.
    pub started_at: String,
    /// When its network work ended (UTC).
    pub finished_at: String,
    /// Issues it returned.
    pub issues: u32,
    /// Context issues saved after it.
    pub context_issues: u32,
    /// Projects it synced.
    pub projects: u32,
    /// Warnings, ready to show. Empty if there are none.
    pub warnings: Vec<String>,
}

/// The last failed sync.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct LastFailure {
    /// When it failed (UTC).
    pub at: String,
    /// What went wrong.
    pub problem: Problem,
}

/// The state of the store and of the sync, ready to draw.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct SyncStatus {
    /// Where the sync is.
    pub state: SyncState,
    /// One ready sentence for the top of the screen.
    pub summary: String,
    /// True if no sync has finished yet, or the start date field changed since.
    pub needs_full_sync: bool,
    /// How far the running sync is.
    pub progress: Option<ProgressView>,
    /// The last successful sync.
    pub last_success: Option<LastSuccess>,
    /// The last failed sync, in this run of the app.
    pub last_failure: Option<LastFailure>,
    /// The account whose data the database holds.
    pub account_id: Option<String>,
    /// That account's display name.
    pub account_name: Option<String>,
    /// The revision of the saved data. It grows with every committed sync.
    pub revision: u32,
    /// Why the database could not be opened, if it could not.
    pub problem: Option<Problem>,
}

/// What the engine knows right now.
#[derive(Debug, Clone)]
pub struct Live {
    /// True while a sync runs.
    pub running: bool,
    /// The running sync's progress.
    pub progress: Option<Progress>,
    /// The saved sync state.
    pub stored: StoredState,
    /// The last failure and its time.
    pub failure: Option<(String, Problem)>,
}

fn plural(count: i64, word: &str) -> String {
    if count == 1 {
        format!("1 {word}")
    } else {
        format!("{count} {word}s")
    }
}

fn warnings(state: &StoredState) -> Vec<String> {
    let mut out = Vec::new();
    if state.unreadable_links > 0 {
        out.push(format!(
            "{} could not be read. Saved links were kept as they were.",
            plural(state.unreadable_links, "link")
        ));
    }
    if state.incomplete_link_lists > 0 {
        out.push(format!(
            "{} had a link list that was not complete. No link was removed because of it.",
            plural(state.incomplete_link_lists, "issue")
        ));
    }
    out
}

fn last_success(state: &StoredState) -> Option<LastSuccess> {
    let to_u32 = |n: Option<i64>| u32::try_from(n.unwrap_or(0)).unwrap_or(0);
    Some(LastSuccess {
        started_at: state.last_started_at.clone()?,
        finished_at: state.last_finished_at.clone().unwrap_or_default(),
        issues: to_u32(state.issue_count),
        context_issues: to_u32(state.context_count),
        projects: to_u32(state.project_count),
        warnings: warnings(state),
    })
}

/// True if a full sync is due: none finished yet, or the saved start dates come from another
/// field than the one in the settings.
pub fn needs_full_sync(state: &StoredState, configured_start_field: Option<&str>) -> bool {
    state.last_started_at.is_none() || state.start_field.as_deref() != configured_start_field
}

/// Builds the status from what the engine knows.
pub fn build(live: &Live, configured_start_field: Option<&str>) -> SyncStatus {
    let success = last_success(&live.stored);
    let needs = needs_full_sync(&live.stored, configured_start_field);
    let state = if live.running {
        SyncState::Running
    } else {
        SyncState::Idle
    };
    let progress = live
        .progress
        .as_ref()
        .filter(|_| live.running)
        .map(ProgressView::from);
    let mut summary = match (&progress, &success) {
        (Some(progress), _) => progress.text.clone(),
        (None, Some(success)) => format!(
            "Synced {} and {} at {}.",
            plural(i64::from(success.issues), "issue"),
            plural(i64::from(success.context_issues), "context issue"),
            success.started_at
        ),
        (None, None) => "No sync has finished yet.".to_owned(),
    };
    if let (false, Some((at, problem))) = (live.running, &live.failure) {
        summary.push_str(&format!(
            " The last sync failed at {at}: {}.",
            problem.title
        ));
    }
    SyncStatus {
        state,
        summary,
        needs_full_sync: needs,
        progress,
        last_success: success,
        last_failure: live.failure.as_ref().map(|(at, problem)| LastFailure {
            at: at.clone(),
            problem: problem.clone(),
        }),
        account_id: live.stored.account_id.clone(),
        account_name: live.stored.account_name.clone(),
        revision: u32::try_from(live.stored.revision).unwrap_or(u32::MAX),
        problem: None,
    }
}

/// The status of a store that could not be opened.
pub fn closed(problem: Problem) -> SyncStatus {
    SyncStatus {
        state: SyncState::Closed,
        summary: format!("The saved issues cannot be used. {}", problem.title),
        needs_full_sync: false,
        progress: None,
        last_success: None,
        last_failure: None,
        account_id: None,
        account_name: None,
        revision: 0,
        problem: Some(problem),
    }
}
