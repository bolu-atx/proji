//! The outbox: changes that proji wants to make in Jira, and the drafts of comments. A SEPARATE
//! SQLite file next to the issue cache, one for each site (`changes-<site>.sqlite`).
//!
//! - Own schema version and migrations (`outbox/schema.rs`). The issue cache is rebuilt, replaced or
//!   migrated without ever touching this file. The file name differs from the cache's, and the
//!   cache is never opened as an outbox.
//! - Same safety as the cache, because it is the same [`Store`]: private folder, mode 0600, no
//!   links, owner checks before each write, a newer or foreign file is an error and is **never
//!   deleted, replaced or changed**. An unusable outbox never blocks reading issues: the engine
//!   then says that changes are not available, in words.
//! - Every row has its site and account. Reads take a site and an account, so a row of another
//!   account is never shown, checked or sent.
//! - Durability: `synchronous=FULL` with `fullfsync` (see [`Store::make_durable`]). A commit returns
//!   after the data is on disk. Guarantees:
//!   - **After an app crash** (the process dies, the Mac keeps running): every committed row is
//!     there. A row that was `Sending` when the app died is `Sending` in the file, and the next
//!     start makes it `Unclear` (`rows::recover`). A request that was in flight may or may not have
//!     reached Jira. Nothing is sent again.
//!   - **After a power failure**: the same, because the commit of "Sending" was flushed to disk
//!     before the request went out. A commit that did not return may be lost, and then nothing
//!     went out either: the request is only sent after the commit of "Sending" returned.
//! - The file never holds a token or an email. Draft and comment text is in it (the file is private
//!   to this user) and nowhere else: never in logs, errors, events or `Debug` output.
//! - Blocking: call it inside `blocking(...)`.

pub mod codec;
pub mod drafts;
pub mod owner;
pub mod peek;
pub mod queue;
pub mod rows;
pub mod schema;

use std::path::Path;
use std::sync::Arc;

use crate::pending::{PendingChange, Words};
use crate::store::{Store, StoreError};

pub use drafts::{Draft, DraftSave};
pub use rows::{Loaded, Row, Unreadable};

/// The steps of a change that tests can make fail or watch. `Saved`, `Sending`, `NotSent` and
/// `Result` run inside the transaction of that save, before the commit: an error rolls it back.
/// `Checked`, `Gate`, `Sent` run in the engine: an error at `Gate` closes the gate, and `Sent` runs
/// after the request ended and before the result is saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteStep {
    /// Everything was checked and the write lock is held.
    Checked,
    /// The change is saved as `Queued`.
    Queued,
    /// The change was taken out of the queue: it is `Saved` now.
    Claimed,
    /// The change is saved as `Saved`.
    Saved,
    /// The change is saved as `Sending`.
    Sending,
    /// The gate is checked once more, just before the request.
    Gate,
    /// The request ended.
    Sent,
    /// The result is saved.
    Result,
    /// A change that was not sent is saved as `NotSent`.
    NotSent,
}

/// Runs at a [`WriteStep`]. For tests: it may fail or wait. It cannot make a request.
pub type WriteHook = Arc<dyn Fn(WriteStep) -> Result<(), StoreError> + Send + Sync>;

/// Names, never an email: what a screen shows for a change.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Extra {
    /// The name of the status or person that the change asks for.
    pub to_name: Option<String>,
    /// The status category key of the new status.
    pub to_category: Option<String>,
}

/// A message that stays until a person dismisses it: ready words, never Jira's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// A short title.
    pub title: String,
    /// What to do next.
    pub what_to_do: String,
    /// The name for screen readers.
    pub screen_name: String,
}

impl Message {
    /// A message from ready words.
    pub fn of(words: Words) -> Self {
        Self {
            title: words.title.to_owned(),
            what_to_do: words.what_to_do.to_owned(),
            screen_name: words.screen_name.to_owned(),
        }
    }

    /// A message from a title and a sentence with no screen name of its own.
    pub fn plain(title: &str, what_to_do: &str) -> Self {
        Self {
            title: title.to_owned(),
            what_to_do: what_to_do.to_owned(),
            screen_name: title.to_owned(),
        }
    }
}

/// What a comment change did when it was done: its draft edit number and the new comment's ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentDone {
    /// The issue the comment is on.
    pub issue_id: String,
    /// The edit number of the draft that was posted.
    pub draft_edit: i64,
    /// The new comment's ID, if the reply had one.
    pub comment_id: Option<String>,
}

/// An open outbox.
pub struct Outbox {
    store: Store,
    hook: Option<WriteHook>,
}

impl std::fmt::Debug for Outbox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Outbox").finish_non_exhaustive()
    }
}

/// The outbox file name for the issue cache `db_name`: `jira-x.sqlite` gives `changes-x.sqlite`.
pub fn file_name(db_name: &str) -> String {
    format!(
        "changes-{}",
        db_name.strip_prefix("jira-").unwrap_or(db_name)
    )
}

impl Outbox {
    /// Opens (or creates and migrates) the outbox for `db_name` in `dir`. A foreign, damaged or newer
    /// file is an error and is left as it is.
    pub fn open(dir: &Path, db_name: &str, hook: Option<WriteHook>) -> Result<Self, StoreError> {
        let store = Store::open_with(dir, &file_name(db_name), schema::MIGRATIONS, &mut |_| {})?;
        store.make_durable()?;
        Ok(Self { store, hook })
    }

    /// The path of the file. The write lock file sits next to it.
    pub fn path(&self) -> &Path {
        self.store.path()
    }

    /// The underlying store, for tests of the file itself.
    pub fn store(&self) -> &Store {
        &self.store
    }

    /// Runs the test hook for `step`.
    pub fn at(&self, step: WriteStep) -> Result<(), StoreError> {
        match &self.hook {
            Some(hook) => hook(step),
            None => Ok(()),
        }
    }

    /// Writes one change as a new row, in state `Saved`, durably. `step` is `Saved` for a new
    /// change.
    pub fn insert(
        &self,
        change: &PendingChange,
        extra: &Extra,
        draft_edit: Option<i64>,
        now: i64,
    ) -> Result<(), StoreError> {
        rows::insert(self, change, extra, draft_edit, now)
    }
}
