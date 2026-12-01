//! What a new engine can be given. Tests change it, and `open_with` fills in the saved files.

#[cfg(test)]
use std::sync::Arc;

use super::{SaveHook, boards, details, queue, real};
use crate::api::Retry;
use crate::sync::clock::{Clock, Mono, Zone};

/// Settings of an engine that tests change.
#[derive(Default, Clone)]
pub struct Options {
    /// A fixed clock. The real clock if `None`.
    pub clock: Option<Clock>,
    /// A hook that runs after each step of the save.
    pub save_hook: Option<SaveHook>,
    /// A monotonic clock for timing the reads of a project and the schedule. The real one if `None`.
    pub monotonic: Option<Mono>,
    /// The clock for the wait of a queued change (`clock::steady`). `monotonic` if that is set, else
    /// the real one.
    pub steady: Option<Mono>,
    /// The zone for the words about time. The zone of this Mac if `None`.
    pub zone: Option<Zone>,
    /// The retry policy of the sync's requests. The standard one if `None`. Details use its sleeper
    /// for their 300 ms wait.
    pub retry: Option<Retry>,
    /// A hook that runs after each step of a details save.
    pub details_hook: Option<details::DetailsHook>,
    /// A hook that runs after each step of a board save (the list, or one board's data).
    pub board_hook: Option<boards::BoardHook>,
    /// A hook that runs at each step of a change to Jira. For tests: it can only fail or wait.
    pub write_hook: Option<crate::store::outbox::WriteHook>,
    /// Reads the permission for changes on a real site (story 8.6). `None`: there is none, except
    /// that `open_with` reads the file in the config folder.
    pub permission: Option<real::PermissionSource>,
    /// Gives the stamp of the saved files that a queued change depends on (story 8.10). `None`:
    /// nothing can be queued, except that `open_with` uses the files in the config folder.
    pub stamp: Option<queue::StampSource>,
    /// Answers what is asked of Jira right before a change on a real site. Unit tests only.
    #[cfg(test)]
    pub(crate) real_reads: Option<Arc<dyn real::RealReads>>,
}
