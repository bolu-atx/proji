//! What a failed sync does to the shared state: the failure text, a pause, a hold or a backoff.

use std::sync::atomic::Ordering;
use std::time::Duration;

use super::{Engine, lock_live, pauses};
use crate::api::ApiError;
use crate::report::ProblemCode;
use crate::sync::SyncError;
use crate::sync::clock::{readable, stamp};
use crate::sync::status::Wait;
use crate::sync::{problem, schedule};

impl Engine {
    /// Jira asked to wait this long, and no try was left to wait for it. No request of any kind goes
    /// out before it ends: the later end of two holds wins. The failure itself is handled as usual.
    pub(super) fn hold_for(&self, wait: Duration) {
        let (now, mono) = ((self.clock)(), (self.mono)());
        {
            let mut live = lock_live(&self.live);
            let new = Wait {
                mono: mono + wait,
                wall: now + wait,
            };
            let hold = live.hold.filter(|old| old.mono > new.mono).unwrap_or(new);
            live.hold = Some(hold);
        }
        self.wake_status();
        self.poke_queue();
    }

    /// What a retrying client is given, so that a short wait holds this engine. It holds the engine
    /// weakly: a kept client never keeps a closed session alive.
    pub(super) fn wait_report(self: &std::sync::Arc<Self>) -> crate::api::WaitReport {
        let engine = std::sync::Arc::downgrade(self);
        std::sync::Arc::new(move |wait| {
            if let Some(engine) = engine.upgrade() {
                engine.hold_for(wait);
            }
        })
    }

    /// Records a failed sync: the failure, and what the schedule does next.
    pub(super) fn fail(&self, error: &SyncError) {
        self.fail_at(error, self.saved_generation.load(Ordering::SeqCst));
    }

    /// [`Engine::fail`] for a request that began under the settings generation `generation`
    /// (`reset.rs`). A failure that pauses (401, 403, a settings or account problem) is IGNORED if the
    /// settings or the token were saved since: it may be the old token's. The check runs under the
    /// lock of the state, and `settings_saved` counts first and clears the pause after, so a late
    /// pause is either cleared by it or not made. A wait from Jira (`Retry-After`) always counts.
    pub(super) fn fail_at(&self, error: &SyncError, generation: u64) {
        let stale = || self.saved_generation.load(Ordering::SeqCst) != generation;
        let (now, mono) = ((self.clock)(), (self.mono)());
        let mut found = problem::sync(error);
        if pauses(error) {
            if stale() {
                return;
            }
            // The person is about to fix the sign-in: never use the old token again.
            self.drop_client();
        }
        let mut live = lock_live(&self.live);
        if pauses(error) && stale() {
            return;
        }
        live.last_end = Some(mono);
        let until = |wait: Duration| Wait {
            mono: mono + wait,
            wall: now + wait,
        };
        let mut again = None;
        match error {
            SyncError::Api(ApiError::RateLimited { wait }, _) => {
                // No request, not even a manual one, before the wait ends.
                // Details and a sync can both be told to wait: the later end counts.
                let new = until(*wait);
                let hold = live.hold.filter(|old| old.mono > new.mono).unwrap_or(new);
                live.hold = Some(hold);
                again = Some(hold.wall);
            }
            // Details were told to wait while this sync ran. The hold that they set stays.
            SyncError::Api(ApiError::Held, _) => again = live.hold.map(|hold| hold.wall),
            _ if pauses(error) => {
                self.count_pause();
                live.paused = Some(found.clone());
            }
            _ => {
                live.failures += 1;
                let wait = until(schedule::backoff(live.failures));
                live.backoff = Some(wait);
                again = Some(wait.wall);
            }
        }
        if found.code == ProblemCode::RateLimited {
            let time = again.map(|at| readable(at, now, &self.zone));
            found = problem::rate_limited(time.as_deref());
        }
        live.failure = Some((stamp(now), found));
    }
}
