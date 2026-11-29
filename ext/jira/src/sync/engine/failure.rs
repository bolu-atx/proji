//! What a failed sync does to the shared state: the failure text, a pause, a hold or a backoff.

use std::time::Duration;

use super::{Engine, lock_live, pauses};
use crate::api::ApiError;
use crate::report::ProblemCode;
use crate::sync::SyncError;
use crate::sync::clock::{readable, stamp};
use crate::sync::status::Wait;
use crate::sync::{problem, schedule};

impl Engine {
    /// Records a failed sync: the failure, and what the schedule does next.
    pub(super) fn fail(&self, error: &SyncError) {
        let (now, mono) = ((self.clock)(), (self.mono)());
        let mut found = problem::sync(error);
        if pauses(error) {
            // The person is about to fix the sign-in: never use the old token again.
            self.drop_client();
        }
        let mut live = lock_live(&self.live);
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
            _ if pauses(error) => live.paused = Some(found.clone()),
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
