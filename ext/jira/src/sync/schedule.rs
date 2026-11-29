//! When the next sync starts (story 3.1). Rust owns the schedule. This file is the decision only: a
//! pure function of plain data, so a test never waits. `engine.rs` gathers the inputs, runs the
//! decision on the schedule thread, and starts the sync.
//!
//! - **Launch:** one sync at once, a full sync if one is needed, else a delta (`kind.rs` picks).
//! - **After that:** a delta every `interval` (30 s by default) after the END of the last sync of
//!   any kind, and a full sync 30 minutes after the end of the last FULL sync (the saved time, so a
//!   restart does not skip an overdue full sync). If both are due, one sync runs, and it is the full
//!   one. Because the next time counts from the END of a sync, a Mac that wakes from sleep runs one
//!   sync, not a burst.
//! - **After a failure:** the next automatic try waits 1, then 2, then 5 minutes (5 at most). A success
//!   resets this. 401, 403 and any settings or token problem PAUSE automatic syncs (repeated bad
//!   sign-ins could lock the person's Jira account): nothing runs by itself until a manual sync
//!   succeeds or the session restarts.
//! - **A hold** (a `Retry-After` longer than a request waits for) blocks every sync, a manual one
//!   included. A manual sync that comes during the hold is queued and runs when the hold ends.
//! - **A queued full sync** runs as soon as the running sync ends, also if that one failed, unless a
//!   hold is on. It counts as manual, so a pause does not stop it.

use std::time::{Duration, SystemTime};

use crate::sync::kind::FULL_EVERY;

/// The waits after the first, second and later failures.
pub const BACKOFF: [Duration; 3] = [
    Duration::from_secs(60),
    Duration::from_secs(120),
    Duration::from_secs(300),
];

/// The wait before the next automatic try after `failures` failures in a row (at least one).
pub fn backoff(failures: u32) -> Duration {
    let index = usize::try_from(failures.max(1) - 1).unwrap_or(usize::MAX);
    BACKOFF[index.min(BACKOFF.len() - 1)]
}

/// What the decision needs. Times on the monotonic clock are `Duration`s since it started.
#[derive(Debug, Clone)]
pub struct Inputs {
    /// The monotonic clock now.
    pub now: Duration,
    /// The wall clock now.
    pub wall: SystemTime,
    /// True once `startSyncing` was called: only then do syncs start by themselves.
    pub auto: bool,
    /// True once the launch sync was started.
    pub launched: bool,
    /// The time between delta syncs.
    pub interval: Duration,
    /// True while a sync runs.
    pub running: bool,
    /// True if a full sync waits for the running one to end, or for a hold to end.
    pub queued: bool,
    /// True if automatic syncs are paused.
    pub paused: bool,
    /// No sync may start before this time (a `Retry-After`).
    pub hold_until: Option<Duration>,
    /// No automatic sync may start before this time (the wait after a failure).
    pub backoff_until: Option<Duration>,
    /// When the last sync of any kind ended.
    pub last_end: Option<Duration>,
    /// When the last full sync ended (the saved wall time), if one did.
    pub last_full: Option<SystemTime>,
}

/// Why a sync starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The queued full sync. It counts as manual.
    Queued,
    /// The sync at launch.
    Launch,
    /// A timed sync. Its kind is chosen when it starts (`kind::choose`).
    Auto,
}

/// What the schedule does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Start a sync now.
    Run(Origin),
    /// Nothing for this long, then decide again.
    Wait(Duration),
    /// Nothing until something changes (a sync ends, a manual sync is asked for, a stop).
    Idle,
}

/// The time until the next full sync is due, by the wall clock.
fn full_in(last_full: Option<SystemTime>, wall: SystemTime) -> Duration {
    match last_full {
        None => Duration::ZERO,
        Some(at) if at > wall => Duration::ZERO,
        Some(at) => (at + FULL_EVERY)
            .duration_since(wall)
            .unwrap_or(Duration::ZERO),
    }
}

/// Decides what the schedule does next. See the module text.
pub fn decide(input: &Inputs) -> Decision {
    if input.running {
        return Decision::Idle;
    }
    if let Some(hold) = input.hold_until
        && hold > input.now
    {
        return Decision::Wait(hold - input.now);
    }
    if input.queued {
        return Decision::Run(Origin::Queued);
    }
    if !input.auto || input.paused {
        return Decision::Idle;
    }
    if !input.launched {
        return Decision::Run(Origin::Launch);
    }
    let gate = input
        .backoff_until
        .or_else(|| input.last_end.map(|end| end + input.interval));
    let delta_in = gate.map_or(Duration::ZERO, |at| at.saturating_sub(input.now));
    // After a failure nothing, not even a full sync, comes before the end of the wait.
    let full = if input.backoff_until.is_some() {
        delta_in
    } else {
        full_in(input.last_full, input.wall)
    };
    let wait = delta_in.min(full);
    if wait.is_zero() {
        Decision::Run(Origin::Auto)
    } else {
        Decision::Wait(wait)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WALL: u64 = 1_800_000_000;

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    fn base() -> Inputs {
        Inputs {
            now: secs(1000),
            wall: SystemTime::UNIX_EPOCH + secs(WALL),
            auto: true,
            launched: true,
            interval: secs(30),
            running: false,
            queued: false,
            paused: false,
            hold_until: None,
            backoff_until: None,
            last_end: Some(secs(990)),
            last_full: Some(SystemTime::UNIX_EPOCH + secs(WALL - 100)),
        }
    }

    #[test]
    fn nothing_starts_by_itself_before_startsyncing() {
        let mut input = base();
        input.auto = false;
        input.launched = false;
        assert_eq!(decide(&input), Decision::Idle);
    }

    #[test]
    fn the_launch_sync_starts_at_once_and_only_once() {
        let mut input = base();
        input.launched = false;
        assert_eq!(decide(&input), Decision::Run(Origin::Launch));
        input.launched = true;
        assert_ne!(decide(&input), Decision::Run(Origin::Launch));
    }

    #[test]
    fn a_delta_is_due_one_interval_after_the_end_of_the_last_sync() {
        let mut input = base();
        assert_eq!(decide(&input), Decision::Wait(secs(20)));
        input.now = secs(1019);
        assert_eq!(decide(&input), Decision::Wait(secs(1)));
        input.now = secs(1020);
        assert_eq!(decide(&input), Decision::Run(Origin::Auto));
    }

    #[test]
    fn the_full_sync_comes_at_its_own_time_even_if_the_delta_is_later() {
        let mut input = base();
        input.interval = secs(3600);
        input.last_end = Some(secs(1000));
        // The last full sync was 29 minutes ago: the full sync is due in 60 seconds.
        input.last_full = Some(SystemTime::UNIX_EPOCH + secs(WALL - 29 * 60));
        assert_eq!(decide(&input), Decision::Wait(secs(60)));
        input.last_full = Some(SystemTime::UNIX_EPOCH + secs(WALL - 30 * 60));
        assert_eq!(decide(&input), Decision::Run(Origin::Auto));
    }

    #[test]
    fn a_saved_full_time_in_the_future_or_missing_is_overdue() {
        let mut input = base();
        input.last_full = Some(SystemTime::UNIX_EPOCH + secs(WALL + 10));
        assert_eq!(decide(&input), Decision::Run(Origin::Auto));
        input.last_full = None;
        assert_eq!(decide(&input), Decision::Run(Origin::Auto));
    }

    #[test]
    fn a_running_sync_leaves_the_schedule_idle_until_it_ends() {
        let mut input = base();
        input.running = true;
        input.queued = true;
        assert_eq!(decide(&input), Decision::Idle);
    }

    #[test]
    fn failures_wait_one_two_then_five_minutes_and_stay_at_five() {
        let waits: Vec<u64> = (0..6).map(|n| backoff(n).as_secs()).collect();
        assert_eq!(waits, [60, 60, 120, 300, 300, 300]);
    }

    #[test]
    fn after_a_failure_nothing_runs_before_the_wait_ends_not_even_a_due_full_sync() {
        let mut input = base();
        input.last_full = None;
        input.backoff_until = Some(secs(1100));
        assert_eq!(decide(&input), Decision::Wait(secs(100)));
        input.now = secs(1100);
        assert_eq!(decide(&input), Decision::Run(Origin::Auto));
    }

    #[test]
    fn a_pause_stops_automatic_syncs_but_not_a_queued_full_sync() {
        let mut input = base();
        input.paused = true;
        input.now = secs(5000);
        assert_eq!(decide(&input), Decision::Idle);
        input.queued = true;
        assert_eq!(decide(&input), Decision::Run(Origin::Queued));
    }

    #[test]
    fn a_hold_blocks_everything_and_a_queued_sync_runs_when_it_ends() {
        let mut input = base();
        input.queued = true;
        input.hold_until = Some(secs(1500));
        assert_eq!(decide(&input), Decision::Wait(secs(500)));
        input.auto = false;
        assert_eq!(decide(&input), Decision::Wait(secs(500)));
        input.now = secs(1500);
        assert_eq!(decide(&input), Decision::Run(Origin::Queued));
    }

    #[test]
    fn a_hold_also_blocks_the_timed_syncs() {
        let mut input = base();
        input.now = secs(5000);
        input.hold_until = Some(secs(5600));
        assert_eq!(decide(&input), Decision::Wait(secs(600)));
    }
}
