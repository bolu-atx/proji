//! The state of the change flows (stories 8.1 to 8.3) that lives in the engine: the open outbox,
//! the lists that were read for each issue, the people that a search showed, and the counters.
//! Plain data only. It never holds a token, an email, or comment text.

use std::collections::HashMap;
use std::sync::{Arc, MutexGuard};
use std::time::Duration;

use crate::store::outbox::Outbox;
use crate::writes::{AllowedChange, CurrentValues};

/// The longest a list of allowed changes may be old when a change is chosen from it.
pub const LIST_FOR: Duration = Duration::from_secs(120);

/// A list of allowed changes that was read for one issue.
pub struct KeptList {
    /// Its number. TSX sends it back with the choice.
    pub serial: u32,
    /// When it was read (monotonic).
    pub at: Duration,
    /// What Jira showed for the issue in the same read. `None` if it could not be read.
    pub current: Option<CurrentValues>,
    /// The allowed changes.
    pub changes: Vec<AllowedChange>,
}

/// A person that a search showed for one issue.
#[derive(Debug, Clone)]
pub struct SeenPerson {
    /// The display name.
    pub name: Option<String>,
    /// Whether the person is active.
    pub active: bool,
}

/// The engine's change state.
pub struct State {
    /// The open outbox, once it opened.
    pub outbox: Option<Arc<Outbox>>,
    /// This run of the app. A change that this run checked by itself is not checked again by itself.
    pub boot: String,
    /// The last list read for each issue.
    pub lists: HashMap<String, KeptList>,
    /// The number of the last list.
    pub list_serial: u32,
    /// The number of the last people search. A search with a lower number is dropped.
    pub people_serial: u64,
    /// The people that searches showed, by issue and account ID.
    pub people: HashMap<(String, String), SeenPerson>,
    /// The number of the last "changes updated" event.
    pub revision: u32,
    /// A counter for local IDs.
    pub counter: u64,
}

impl Default for State {
    fn default() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        Self {
            outbox: None,
            boot: format!("{}-{nanos}", std::process::id()),
            lists: HashMap::new(),
            list_serial: 0,
            people_serial: 0,
            people: HashMap::new(),
            revision: 0,
            counter: 0,
        }
    }
}

impl super::Engine {
    /// The change state.
    pub(super) fn writes(&self) -> MutexGuard<'_, State> {
        self.writes.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// A new local ID for a change. Different in every process and every call.
    pub(super) fn new_local_id(&self) -> String {
        let nanos = (self.clock)()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let mut state = self.writes();
        state.counter += 1;
        format!("c{}-{nanos}-{}", std::process::id(), state.counter)
    }

    /// Tells the engine thread that the changes were updated.
    pub(super) fn changes_updated(&self) {
        let revision = {
            let mut state = self.writes();
            state.revision = state.revision.wrapping_add(1);
            state.revision
        };
        let _ = self.wake.send(super::Wake::Changes(revision));
    }

    /// Now, in whole seconds since 1970, from the wall clock. A jump of the clock moves it; see
    /// `docs/architecture.md` ("Changes to Jira") for what each rule does then.
    pub(super) fn now_secs(&self) -> i64 {
        (self.clock)()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
    }
}
