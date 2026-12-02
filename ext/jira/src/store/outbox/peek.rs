//! A look at the outbox file that changes nothing: how much unsent work it holds (Disconnect shows it
//! as a warning). The file is never created, migrated, recovered, pruned, switched to WAL mode or
//! written. It is opened read-only, and only after the checks that [`crate::store::Store`] makes
//! before any open: no link, a regular file owned by this user (the `-wal` and `-shm` files too),
//! the application ID, and a version that this proji knows.
//!
//! The counts cover ALL accounts and sites in the file. No draft or comment text leaves this
//! module: a draft is only checked for being empty, and a change is only restored to see its state.

use std::fs;
use std::path::Path;

use rusqlite::Connection;

use super::rows::restore;
use super::schema::LATEST;
use crate::pending::PendingState;
use crate::store::{
    Found, READ_FLAGS, StoreError, check_meta, check_regular, files_of, inspect, me, name,
};

/// The first version of the file with queued changes (`outbox/schema.rs`).
const QUEUE_VERSION: i64 = 3;

/// What the file holds that is not on Jira yet.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Unsent {
    /// Drafts of comments with some text.
    pub drafts: u64,
    /// Changes that wait for their turn (story 8.10). They do not count as `open`: only the session that
    /// queued them could send them.
    pub queued: u64,
    /// WHICH changes were queued once and are not queued and not `NotSent` now: they left the queue to
    /// be sent, whatever came of it. It is a hash of their IDs, or 0 for none. So one that goes out is
    /// another value, also if another row is removed at the same time. It is not unsent work.
    pub went_out: u64,
    /// Changes that are still open (saved, being sent, or unclear). Unclear ones count here too.
    pub open: u64,
    /// Changes with a part where proji does not know if Jira got it.
    pub unclear: u64,
    /// Rows that this proji cannot read. They may hold work.
    pub unreadable: u64,
}

impl Unsent {
    /// True if the file holds nothing that is unsent.
    pub fn is_empty(&self) -> bool {
        let went_out = self.went_out;
        *self
            == Self {
                went_out,
                ..Self::default()
            }
    }
}

/// The answer of [`peek`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Peek {
    /// There is no file.
    Missing,
    /// The file was read.
    Counts(Unsent),
    /// The file is unsafe, damaged, not ours, newer, or cannot be read now. Nobody can tell.
    CannotTell,
}

/// Looks at the outbox file at `path`. Reads only. Blocking.
pub fn peek(path: &Path) -> Peek {
    match read(path) {
        Ok(None) => Peek::Missing,
        Ok(Some(counts)) => Peek::Counts(counts),
        Err(_) => Peek::CannotTell,
    }
}

fn read(path: &Path) -> Result<Option<Unsent>, StoreError> {
    let owner = me();
    // `symlink_metadata` does not follow a link. A file that is not there is not an error.
    match fs::symlink_metadata(path) {
        Ok(meta) => check_meta(&meta, owner)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    }
    for each in files_of(path) {
        check_regular(&each, owner)?;
    }
    // This look never migrates the file. An older one has no such column, and no queued change.
    let has_queue = match inspect(path)? {
        Found::New => return Ok(Some(Unsent::default())),
        Found::Ours { version } if version > LATEST => {
            return Err(StoreError::Newer {
                found: version,
                supported: LATEST,
            });
        }
        Found::Ours { version } => version >= QUEUE_VERSION,
    };
    let conn = Connection::open_with_flags(path, READ_FLAGS)?;
    conn.busy_timeout(std::time::Duration::from_secs(2))?;
    conn.pragma_update(None, "query_only", true)?;
    let mut counts = Unsent::default();
    let mut went_out: Vec<String> = Vec::new();
    // One read transaction: the drafts and the changes are counted from the same moment.
    let tx = conn.unchecked_transaction()?;
    {
        let mut statement = tx.prepare("SELECT body FROM drafts")?;
        let mut found = statement.query([])?;
        while let Some(row) = found.next()? {
            let body: String = row.get(0)?;
            if !body.trim().is_empty() {
                counts.drafts += 1;
            }
        }
    }
    {
        let owner = if has_queue { "queue_owner" } else { "NULL" };
        let mut statement = tx.prepare(&format!(
            "SELECT local_id, site, account, kind, parts, {owner} IS NOT NULL FROM changes"
        ))?;
        let mut found = statement.query([])?;
        while let Some(row) = found.next()? {
            let local_id: String = row.get(0)?;
            let site: String = row.get(1)?;
            let account: String = row.get(2)?;
            let kind: String = row.get(3)?;
            let parts: String = row.get(4)?;
            let was_queued: bool = row.get(5)?;
            match restore(&local_id, &site, &account, &kind, &parts) {
                None => counts.unreadable += 1,
                Some(change) => {
                    if change.state() == PendingState::Queued {
                        counts.queued += 1;
                    } else if change.is_open() {
                        counts.open += 1;
                    }
                    let waits_or_cancelled =
                        matches!(change.state(), PendingState::Queued | PendingState::NotSent);
                    if was_queued && !waits_or_cancelled {
                        went_out.push(local_id.clone());
                    }
                    if change
                        .parts()
                        .iter()
                        .any(|part| part.state == PendingState::Unclear)
                    {
                        counts.unclear += 1;
                    }
                }
            }
        }
    }
    if !went_out.is_empty() {
        went_out.sort();
        // Never 0, which is "none".
        counts.went_out = name::fnv1a(went_out.join("\n").as_bytes()).max(1);
    }
    Ok(Some(counts))
}
