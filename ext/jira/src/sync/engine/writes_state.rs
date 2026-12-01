//! The state of the change flows (stories 8.1 to 8.3) that lives in the engine: the open outbox,
//! the lists that were read for each issue, the people that a search showed, and the counters.
//! Plain data only. It never holds a token, an email, or comment text.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, MutexGuard};
use std::time::Duration;

use crate::store::outbox::{Loaded, Outbox};
use crate::store::read;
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
    /// Who each assignee menu showed as the assignee when it opened, by issue, with the number of
    /// that opening. `None` until it was read.
    pub assignee_menu: HashMap<String, (u64, Option<crate::store::seen::Seen>)>,
    /// The number of the last opening of an assignee menu.
    pub menu_serial: u64,
    /// The number of the last "changes updated" event.
    pub revision: u32,
    /// The local IDs of the `Done` changes that still wait for a newer read (`overlay::needed_for_display`), as the
    /// screens were last told. A sync sends the event only when this set changes: a screen shows nothing else that a
    /// sync can change without a new value.
    pub shown: BTreeSet<String>,
    /// A counter for local IDs.
    pub counter: u64,
    /// The permission for a real site as it was last read or saved, for the screens only.
    pub real: Option<crate::permission::Permission>,
}

impl Default for State {
    fn default() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        Self {
            real: None,
            outbox: None,
            boot: format!("{}-{nanos}", std::process::id()),
            lists: HashMap::new(),
            list_serial: 0,
            people_serial: 0,
            people: HashMap::new(),
            assignee_menu: HashMap::new(),
            menu_serial: 0,
            revision: 0,
            shown: BTreeSet::new(),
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

    /// The local IDs of the `Done` changes that still wait for a newer read: the one thing a screen shows that a sync
    /// can change without a new value (see `overlay::needed_for_display`).
    fn shown_done(&self, loaded: &Loaded) -> BTreeSet<String> {
        loaded
            .rows
            .iter()
            .filter(|row| crate::overlay::needed_for_display(&self.store, row))
            .map(|row| row.change.local_id().to_owned())
            .collect()
    }

    /// Records what the screens show, without telling them: they are reading everything as it is (a change was just
    /// made, or they open). A failure changes nothing: the next check still tells them when the set differs.
    pub(super) fn remember_shown(&self, loaded: &Loaded) {
        let now = self.shown_done(loaded);
        self.writes().shown = now;
    }

    /// Seeds the record when the outbox opens, so that the first check after a start can tell that a change that
    /// waited before this sync does not wait any more. Blocking (it reads the database).
    pub(super) fn seed_shown(&self, outbox: &Outbox) {
        let Ok(saved) = read::state(&self.store) else {
            return;
        };
        let Some(account) = saved.account_id else {
            return;
        };
        if let Ok(loaded) = outbox.load(&self.db_name, &account) {
            self.remember_shown(&loaded);
        }
    }

    /// After a sync that worked: tells the engine thread only when the `Done` changes that still wait for a newer read
    /// differ from what the screens were last told. Nothing else a screen shows can change in a sync without a new
    /// value, so a check where nothing changed sends nothing. Gives true if it sent.
    pub(super) fn shown_after_sync(&self, loaded: &Loaded) -> bool {
        let now = self.shown_done(loaded);
        let changed = {
            let mut state = self.writes();
            if state.shown == now {
                false
            } else {
                state.shown = now;
                true
            }
        };
        if changed {
            self.changes_updated();
        }
        changed
    }
}
