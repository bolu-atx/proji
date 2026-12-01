//! What the engine does when the person saved new settings or a new token (story 6.3).
//!
//! There is one engine and one schedule. After a save, the engine reads the settings file again and
//! forgets everything that was made with the old ones:
//!
//! - the running details request and the running search end, and the kept client goes (so the next
//!   request is made with the new token);
//! - a pause because of a 401 or a settings problem ends, with its backoff and its failure text,
//!   because the cause may be fixed: the next sync tells;
//! - a sync that is running keeps the token and settings it started with (it read them once, at the
//!   start, so it never mixes old and new). When it ends, its result is saved as it is if it worked
//!   (the saved scope then differs from the new settings, so the next sync is a full one), a failure
//!   of it never pauses the schedule (the failure may be the old token's), and one full sync is
//!   queued at once;
//! - a board step that runs (and one that a finished sync is about to start) is not cancelled, but it
//!   is tied to the settings generation that it began under (`boards.rs`): from the save on, its gate
//!   closes, so it sends no request with the old client, its answers are dropped (a late 401 pauses
//!   and drops nothing), nothing it read is saved, and the boards are read again soon with the new
//!   token. A `Retry-After` from the server still counts.
//! - details, search and the check of a change are tied the same way: a request that began before
//!   the save may end with the old token's 401, and that 401 pauses nothing (`failure.rs`,
//!   `details.rs`); a client that was being made during the save is not kept.

use std::sync::atomic::Ordering;

use super::{Engine, boards, lock_live};
use crate::report::Problem;
use crate::sync::SyncError;
use crate::sync::kind::Kind;

impl Engine {
    /// Call after `config.toml` or `credentials.json` were replaced. It reads the settings file, so
    /// it blocks: call it inside `blocking(...)`. Returns the problem if the new file is not usable.
    pub fn settings_saved(&self) -> Result<(), Problem> {
        self.saved_generation.fetch_add(1, Ordering::SeqCst);
        // The requests made with the old sign-in end, and the kept client goes.
        self.cancel_details();
        self.drop_client();
        self.cancel_queue(crate::writes_view::say::queue_changed());
        let read = (self.settings_source)();
        if let Ok(settings) = &read {
            self.set_configured(settings.clone());
        }
        {
            let mut live = lock_live(&self.live);
            if live.paused.take().is_some() {
                live.failure = None;
            }
            live.backoff = None;
            live.failures = 0;
        }
        self.wake_status();
        let _ = self.poke.send(());
        read.map(|_| ())
    }

    /// The number of saves so far. A request that begins under one number is "old" when the number
    /// has moved on.
    pub(super) fn generation(&self) -> u64 {
        self.saved_generation.load(Ordering::SeqCst)
    }

    /// A stop signal for one request, tied to the generation of its start.
    pub(super) fn new_cancel(&self) -> std::sync::Arc<crate::sync::cancel::Cancel> {
        std::sync::Arc::new(crate::sync::cancel::Cancel::at(self.generation()))
    }

    /// True while this engine's own sync or board step runs, and so holds the sync lock of the
    /// database (`sync/lock.rs`). Disconnect uses it to tell its own sync from another copy.
    pub fn holds_sync_lock(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    /// The days that a closed issue stays in scope, by the settings as last read.
    pub fn closed_days(&self) -> u32 {
        self.configured().closed_days
    }

    /// The end of a sync that began before the settings were saved. See the module text.
    pub(super) fn run_stale(
        &self,
        outcome: Result<(crate::store::save::Saved, Kind, boards::Context), SyncError>,
    ) -> Option<(Kind, boards::Context)> {
        let kept = match outcome {
            Ok((saved, ran, context)) => {
                let mut live = lock_live(&self.live);
                live.stored = saved.state.clone();
                live.failure = None;
                live.last_end = Some((self.mono)());
                if let Some(removed) = saved.removed {
                    live.removed = removed;
                }
                drop(live);
                if saved.changed {
                    let _ = self.wake.send(super::Wake::Committed(saved.revision));
                }
                Some((ran, context))
            }
            // A failure of the old sign-in says nothing about the new one: no pause, no backoff.
            Err(_) => None,
        };
        // One full sync, now, with the new token and settings.
        lock_live(&self.live).queued = true;
        kept
    }
}
