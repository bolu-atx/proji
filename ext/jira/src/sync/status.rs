//! What TSX gets about a sync. Everything is ready to draw: the text is written here.
//!
//! Every time shown as words is local, ready to read (`10:32`, with the date if it is not today). The
//! times in the data (`started_at`, `finished_at`, `at`) stay in UTC. The status keeps the last success and the last failure apart, so a failure never hides saved
//! data and never looks like a success. The failure is kept in memory only: a failed sync writes
//! nothing to the database.

use nsh_core::prelude::*;

use crate::report::Problem;
use crate::store::read::StoredState;
use crate::sync::clock::{Shown, readable, readable_stamp};
use crate::sync::kind::{Kind, Settings, needs_full};
use crate::sync::{Phase, Progress};
use std::time::{Duration, SystemTime};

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
    /// When it started, as words in local time: `10:32`, with the date if it is not today.
    pub started_text: String,
    /// When its network work ended (UTC).
    pub finished_at: String,
    /// When its network work ended, as words in local time.
    pub finished_text: String,
    /// Saved issues (normal, not context) after it: the saved total, not the size of its reply.
    pub issues: u32,
    /// Saved context issues after it.
    pub context_issues: u32,
    /// Projects the last full sync described.
    pub projects: u32,
    /// Warnings, ready to show. Empty if there are none.
    pub warnings: Vec<String>,
    /// What the last full sync removed, in plain words, such as `3 issues are no longer in scope.`
    /// `None` if it removed nothing, or no full sync ran in this run of the app.
    pub removed_text: Option<String>,
}

/// The last failed sync.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct LastFailure {
    /// When it failed (UTC).
    pub at: String,
    /// When it failed, as words in local time.
    pub at_text: String,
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
    /// True if a full sync is needed: none has finished yet, the start date field changed, or the
    /// project keys differ from those of the last full sync.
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
    /// The revision of the saved data. It grows with every committed sync that changed something.
    pub revision: u32,
    /// Why the database could not be opened, if it could not.
    pub problem: Option<Problem>,
    /// The kind of the running sync. `None` when no sync runs, or the kind is not known yet.
    pub kind: Option<Kind>,
    /// True if a person started the running sync (or it is the queued one that they asked for).
    pub manual: bool,
    /// True if the sidebar should show the running sync: a full sync, or a manual one. A quiet delta
    /// every 30 seconds is `state` running but NOT `busy`, so draw nothing for it.
    pub busy: bool,
    /// True if one full sync waits for the running sync, or for a hold, to end.
    pub queued: bool,
    /// True if automatic syncs are paused until a manual sync succeeds.
    pub paused: bool,
    /// Why they are paused, ready to show.
    pub paused_text: Option<String>,
    /// When the next try is, as words in local time, after a failure or a hold. `None` if none is set.
    pub next_try_text: Option<String>,
    /// One ready sentence for the sidebar: progress, a queue, a hold, a pause, a failure, or the time
    /// of the last success.
    pub sidebar_text: String,
}

/// A time that something waits for, on both clocks: the monotonic one decides, the wall one is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wait {
    /// When the wait ends, on the monotonic clock.
    pub mono: Duration,
    /// When it ends, on the wall clock.
    pub wall: SystemTime,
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
    /// The kind of the running sync.
    pub kind: Option<Kind>,
    /// True if a person started the running sync.
    pub manual: bool,
    /// True if one full sync is queued.
    pub queued: bool,
    /// Why automatic syncs are paused, if they are.
    pub paused: Option<Problem>,
    /// Failures in a row that are not a pause or a hold. A success resets it.
    pub failures: u32,
    /// No automatic sync before this time (the wait after a failure).
    pub backoff: Option<Wait>,
    /// No sync at all before this time (a `Retry-After`).
    pub hold: Option<Wait>,
    /// When the last sync of any kind ended, on the monotonic clock.
    pub last_end: Option<Duration>,
    /// How many issues the last full sync of this run took out of the list (see `Saved::removed`).
    pub removed: usize,
}

impl Live {
    /// The state of an engine that has run nothing yet.
    pub fn new(stored: StoredState) -> Self {
        Self {
            running: false,
            progress: None,
            stored,
            failure: None,
            kind: None,
            manual: false,
            queued: false,
            paused: None,
            failures: 0,
            backoff: None,
            hold: None,
            last_end: None,
            removed: 0,
        }
    }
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

/// `3 issues are no longer in scope.` Never says that an issue was deleted: proji only knows that
/// Jira no longer shows it, or that it is outside the sync.
fn removed_text(removed: usize) -> Option<String> {
    match removed {
        0 => None,
        1 => Some("1 issue is no longer in scope.".to_owned()),
        n => Some(format!("{n} issues are no longer in scope.")),
    }
}

fn last_success(state: &StoredState, removed: usize, shown: &Shown) -> Option<LastSuccess> {
    let to_u32 = |n: Option<i64>| u32::try_from(n.unwrap_or(0)).unwrap_or(0);
    let started_at = state.last_started_at.clone()?;
    let finished_at = state.last_finished_at.clone().unwrap_or_default();
    Some(LastSuccess {
        started_text: readable_stamp(&started_at, shown),
        started_at,
        finished_text: readable_stamp(&finished_at, shown),
        finished_at,
        issues: to_u32(state.issue_count),
        context_issues: to_u32(state.context_count),
        projects: to_u32(state.project_count),
        warnings: warnings(state),
        removed_text: removed_text(removed),
    })
}

/// True if a full sync is due whatever the time is: see `kind::needs_full`.
pub fn needs_full_sync(state: &StoredState, settings: &Settings) -> bool {
    needs_full(state, settings)
}

/// The sentence of a progress. A delta says less: it is quiet, and it reads only what changed.
fn progress_text(progress: &Progress, kind: Option<Kind>) -> String {
    if kind != Some(Kind::Delta) {
        return progress.text();
    }
    match progress.phase {
        Phase::Starting | Phase::Projects => "Checking for changes.".to_owned(),
        Phase::Issues => format!("Reading changed issues: {} so far.", progress.issues),
        Phase::Parents => "Looking up new parents.".to_owned(),
        Phase::Dates | Phase::Checking | Phase::Saving => "Saving changes.".to_owned(),
    }
}

/// The time that the next try is, if a wait is still on.
fn next_try(live: &Live, shown: &Shown) -> Option<SystemTime> {
    [live.hold, live.backoff]
        .into_iter()
        .flatten()
        .filter(|wait| wait.mono > shown.mono)
        .map(|wait| wait.wall)
        .max()
}

/// Builds the status from what the engine knows.
pub fn build(live: &Live, settings: &Settings, shown: &Shown) -> SyncStatus {
    let success = last_success(&live.stored, live.removed, shown);
    let needs = needs_full_sync(&live.stored, settings);
    let state = if live.running {
        SyncState::Running
    } else {
        SyncState::Idle
    };
    let busy = live.running && (live.manual || live.kind == Some(Kind::Full));
    let progress = live.progress.as_ref().filter(|_| live.running).map(|p| {
        let mut view = ProgressView::from(p);
        view.text = progress_text(p, live.kind);
        view
    });
    let failure = live.failure.as_ref().map(|(at, problem)| LastFailure {
        at: at.clone(),
        at_text: readable_stamp(at, shown),
        problem: problem.clone(),
    });
    let retry_text = next_try(live, shown).map(|at| readable(at, shown.now, &shown.zone));
    let paused_text = live.paused.as_ref().map(|problem| {
        format!(
            "Automatic sync is paused: {}. Sync now to try again.",
            problem.title
        )
    });
    // A quiet delta shows nothing new: the summary stays what it was.
    let mut summary = match (&progress, &success, busy) {
        (Some(progress), _, true) => progress.text.clone(),
        (_, Some(success), _) => {
            format!(
                "Synced {} and {} at {}.",
                plural(i64::from(success.issues), "issue"),
                plural(i64::from(success.context_issues), "context issue"),
                success.started_text
            ) + &success
                .removed_text
                .as_ref()
                .map_or(String::new(), |text| format!(" {text}"))
        }
        _ => "No sync has finished yet.".to_owned(),
    };
    if let (false, Some(failure)) = (busy, &failure) {
        summary.push_str(&format!(
            " The last sync failed at {}: {}.",
            failure.at_text, failure.problem.title
        ));
    }
    let sidebar_text = match (&progress, &failure, &success) {
        (Some(progress), _, _) if busy => progress.text.clone(),
        _ if live.queued => match retry_text.as_deref().filter(|_| live.hold.is_some()) {
            Some(time) => format!("A full sync is queued. It starts at {time}."),
            None => "A full sync is queued. It starts when the running sync ends.".to_owned(),
        },
        _ if live.hold.is_some_and(|wait| wait.mono > shown.mono) => format!(
            "Jira asked proji to slow down. proji tries again at {}.",
            retry_text.clone().unwrap_or_default()
        ),
        _ if paused_text.is_some() => paused_text.clone().unwrap_or_default(),
        (_, Some(failure), _) => match &retry_text {
            Some(time) => format!(
                "The last sync failed: {}. proji tries again at {time}.",
                failure.problem.title
            ),
            None => format!("The last sync failed: {}.", failure.problem.title),
        },
        (_, None, Some(success)) => format!("Synced at {}.", success.started_text),
        (_, None, None) => "No sync has finished yet.".to_owned(),
    };
    SyncStatus {
        state,
        summary,
        needs_full_sync: needs,
        progress,
        last_success: success,
        last_failure: failure,
        account_id: live.stored.account_id.clone(),
        account_name: live.stored.account_name.clone(),
        revision: u32::try_from(live.stored.revision).unwrap_or(u32::MAX),
        problem: None,
        kind: live.kind.filter(|_| live.running),
        manual: live.manual && live.running,
        busy,
        queued: live.queued,
        paused: live.paused.is_some(),
        paused_text,
        next_try_text: retry_text,
        sidebar_text,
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
        sidebar_text: format!("The saved issues cannot be used. {}", problem.title),
        problem: Some(problem),
        kind: None,
        manual: false,
        busy: false,
        queued: false,
        paused: false,
        paused_text: None,
        next_try_text: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::ProblemCode;
    use crate::sync::clock::{fixed_zone, stamp};

    const NOW: u64 = 1_800_000_000;

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
    }

    fn shown() -> Shown {
        Shown {
            now: at(NOW),
            mono: Duration::from_secs(100),
            zone: fixed_zone(0),
        }
    }

    fn stored() -> StoredState {
        StoredState {
            revision: 2,
            account_id: Some("a".to_owned()),
            account_name: None,
            start_field: None,
            last_started_at: Some(stamp(at(NOW - 120))),
            last_finished_at: Some(stamp(at(NOW - 110))),
            issue_count: Some(4),
            context_count: Some(1),
            project_count: Some(1),
            unreadable_links: 0,
            incomplete_link_lists: 0,
            last_full_finished_at: Some(stamp(at(NOW - 110))),
            full_projects: Some(vec!["APP".to_owned()]),
        }
    }

    fn settings() -> Settings {
        Settings {
            projects: vec!["APP".to_owned()],
            ..Settings::default()
        }
    }

    fn problem(title: &str) -> Problem {
        Problem {
            code: ProblemCode::Timeout,
            title: title.to_owned(),
            fix: String::new(),
            setting: None,
            project: None,
        }
    }

    fn running(kind: Kind, manual: bool) -> Live {
        let mut live = Live::new(stored());
        live.running = true;
        live.kind = Some(kind);
        live.manual = manual;
        live.progress = Some(Progress::new(1));
        live
    }

    #[test]
    fn a_quiet_delta_is_running_but_not_busy_and_changes_no_text() {
        let idle = build(&Live::new(stored()), &settings(), &shown());
        let quiet = build(&running(Kind::Delta, false), &settings(), &shown());
        assert_eq!(quiet.state, SyncState::Running);
        assert!(!quiet.busy);
        assert_eq!(quiet.kind, Some(Kind::Delta));
        assert_eq!(quiet.summary, idle.summary);
        assert_eq!(quiet.sidebar_text, idle.sidebar_text);
        assert_eq!(idle.sidebar_text, "Synced at 07:58.");
    }

    #[test]
    fn a_full_or_a_manual_sync_is_busy_and_says_its_progress() {
        for (kind, manual) in [(Kind::Full, false), (Kind::Delta, true), (Kind::Full, true)] {
            let status = build(&running(kind, manual), &settings(), &shown());
            assert!(status.busy, "{kind:?} {manual}");
            assert_eq!(status.manual, manual);
            assert_eq!(
                Some(status.sidebar_text.clone()),
                status.progress.map(|p| p.text)
            );
        }
    }

    #[test]
    fn times_are_local_words_and_the_data_stays_utc() {
        let mut live = Live::new(stored());
        live.failure = Some((
            stamp(at(NOW - 86_400)),
            problem("Jira did not answer in time"),
        ));
        let zone = Shown {
            zone: fixed_zone(2 * 3600),
            ..shown()
        };
        let status = build(&live, &settings(), &zone);
        let success = status.last_success.unwrap();
        assert_eq!(success.started_at, stamp(at(NOW - 120)));
        assert_eq!(success.started_text, "09:58");
        let failure = status.last_failure.unwrap();
        assert_eq!(failure.at, stamp(at(NOW - 86_400)));
        assert_eq!(failure.at_text, "Jan 14, 10:00");
        assert!(status.summary.contains("at 09:58."), "{}", status.summary);
        assert!(
            !status.summary.contains(success.started_at.as_str()),
            "no raw UTC in the words"
        );
        assert!(
            !status.summary.contains(failure.at.as_str()),
            "no raw UTC in the words"
        );
    }

    #[test]
    fn a_pause_a_queue_a_hold_and_a_backoff_each_say_so() {
        let mut live = Live::new(stored());
        live.paused = Some(problem("Jira does not accept the token"));
        let status = build(&live, &settings(), &shown());
        assert!(status.paused);
        assert!(
            status
                .sidebar_text
                .contains("paused: Jira does not accept the token")
        );
        live.paused = None;
        live.queued = true;
        let status = build(&live, &settings(), &shown());
        assert!(status.queued && status.sidebar_text.contains("queued"));
        live.queued = false;
        live.hold = Some(Wait {
            mono: Duration::from_secs(700),
            wall: at(NOW + 600),
        });
        let status = build(&live, &settings(), &shown());
        assert_eq!(status.next_try_text.as_deref(), Some("08:10"));
        assert!(status.sidebar_text.contains("tries again at 08:10"));
        // The wait is over: no time is shown.
        let later = Shown {
            mono: Duration::from_secs(701),
            ..shown()
        };
        assert_eq!(build(&live, &settings(), &later).next_try_text, None);
    }

    #[test]
    fn a_failure_with_a_backoff_says_when_proji_tries_again() {
        let mut live = Live::new(stored());
        live.failure = Some((stamp(at(NOW - 5)), problem("Jira cannot be reached")));
        live.backoff = Some(Wait {
            mono: Duration::from_secs(160),
            wall: at(NOW + 60),
        });
        let status = build(&live, &settings(), &shown());
        assert_eq!(
            status.sidebar_text,
            "The last sync failed: Jira cannot be reached. proji tries again at 08:01."
        );
    }
}
