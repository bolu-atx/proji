//! Who owns a queued change (story 8.10): one open session of one run of the app.
//!
//! A queued change waits with no write lock, so the write lock cannot say if the process that queued
//! it is still there. Each owner has its own lock file instead, next to the outbox. It holds that
//! lock for as long as it lives, and the system frees it when its process dies.
//!
//! - The ID is random and never used again. A process ID alone would prove nothing.
//! - The owner takes its lock BEFORE it saves a change with its ID.
//! - Whoever asks about another owner opens the file that is there and never makes one. If the file
//!   of a running owner was removed, a new file could be locked at once, and that would look like
//!   proof that the owner is gone. So a missing file proves nothing ([`Life::NotKnown`]).
//! - An ID is read from the outbox, so its form is checked before it becomes a part of a path.
//!
//! Blocking: call it inside `blocking(...)`.

use std::io::Read;
use std::path::{Path, PathBuf};

use crate::store::StoreError;
use crate::sync::lock::{self, Existing, SyncLock};

/// The letters of an ID: 16 random bytes in hex.
const ID_LEN: usize = 32;

/// An owner that is running. Dropping it frees the lock, as the end of its process does. The file
/// stays, so that others can prove that this owner is gone.
#[derive(Debug)]
pub struct QueueOwner {
    id: String,
    base: PathBuf,
    held: SyncLock,
}

/// What is known about the owner of a queued change.
#[derive(Debug)]
pub enum Life {
    /// It holds its lock.
    Running,
    /// Its lock was free. The lock is held here until this value is dropped.
    Gone(Gone),
    /// There is no proof: leave its changes alone.
    NotKnown,
}

/// The proof that an owner is gone.
#[derive(Debug)]
pub struct Gone {
    base: PathBuf,
    held: SyncLock,
}

impl Gone {
    /// Removes the lock file. Call it only after every queued change of this owner was settled:
    /// without the file, nothing can prove again that the owner is gone.
    pub fn forget(self) {
        remove(&self.base, self.held);
    }
}

fn valid(id: &str) -> bool {
    id.len() == ID_LEN
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The path that the lock file is named after, or `None` if the ID does not have the right form.
fn base(outbox: &Path, id: &str) -> Option<PathBuf> {
    valid(id).then(|| {
        let mut name = outbox.as_os_str().to_owned();
        name.push(".owner-");
        name.push(id);
        PathBuf::from(name)
    })
}

/// Removes the file while its lock is still held. If that fails, a small empty file stays.
fn remove(base: &Path, held: SyncLock) {
    let _ = std::fs::remove_file(lock::lock_path(base));
    drop(held);
}

impl QueueOwner {
    /// Makes a new owner for the outbox at `outbox`, and takes its lock.
    pub fn start(outbox: &Path) -> Result<Self, StoreError> {
        let mut random = [0u8; ID_LEN / 2];
        std::fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
        let id: String = random.iter().map(|b| format!("{b:02x}")).collect();
        let failed = || StoreError::Io {
            what: "the owner of the queue could not be made".to_owned(),
        };
        let base = base(outbox, &id).ok_or_else(failed)?;
        let held = lock::try_lock(&base)?.ok_or_else(failed)?;
        Ok(Self { id, base, held })
    }

    /// The ID that its queued changes name.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Ends the owner and removes its file. Call it only after every queued change of this owner
    /// was settled. If one could not be, drop the owner instead: the file stays as the proof.
    pub fn retire(self) {
        remove(&self.base, self.held);
    }
}

/// What is known about the owner `id` of a change in the outbox at `outbox`.
pub fn life(outbox: &Path, id: &str) -> Life {
    let Some(base) = base(outbox, id) else {
        return Life::NotKnown;
    };
    match lock::try_existing(&base) {
        Ok(Existing::Held) => Life::Running,
        Ok(Existing::Free(held)) => Life::Gone(Gone { base, held }),
        Ok(Existing::Missing) | Err(_) => Life::NotKnown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let outbox = dir.path().join("changes-x.sqlite");
        (dir, outbox)
    }

    #[test]
    fn a_running_owner_is_running_and_a_dropped_one_is_gone() {
        let (_dir, outbox) = place();
        let owner = QueueOwner::start(&outbox).unwrap();
        let id = owner.id().to_owned();
        assert!(matches!(life(&outbox, &id), Life::Running));
        drop(owner);
        assert!(matches!(life(&outbox, &id), Life::Gone(_)));
        // Asking did not use up the proof.
        assert!(matches!(life(&outbox, &id), Life::Gone(_)));
    }

    #[test]
    fn a_missing_file_of_a_running_owner_is_never_proof_and_is_not_made_again() {
        let (_dir, outbox) = place();
        let owner = QueueOwner::start(&outbox).unwrap();
        let file = lock::lock_path(&base(&outbox, owner.id()).unwrap());
        std::fs::remove_file(&file).unwrap();
        for _ in 0..2 {
            assert!(matches!(life(&outbox, owner.id()), Life::NotKnown));
            assert!(!file.exists(), "asking must never make the file");
        }
    }

    #[test]
    fn a_link_in_place_of_the_file_is_never_proof() {
        let (dir, outbox) = place();
        let id = "a".repeat(ID_LEN);
        let file = lock::lock_path(&base(&outbox, &id).unwrap());
        let target = dir.path().join("target");
        std::fs::write(&target, "").unwrap();
        std::os::unix::fs::symlink(&target, &file).unwrap();
        assert!(matches!(life(&outbox, &id), Life::NotKnown));
    }

    #[test]
    fn an_id_of_another_form_never_becomes_a_path() {
        let (_dir, outbox) = place();
        for id in [
            String::new(),
            "../x".to_owned(),
            "A".repeat(ID_LEN),
            "a".repeat(ID_LEN + 1),
            format!("{}/", "a".repeat(ID_LEN - 1)),
        ] {
            assert!(base(&outbox, &id).is_none(), "{id}");
            assert!(matches!(life(&outbox, &id), Life::NotKnown), "{id}");
        }
    }

    #[test]
    fn owners_are_separate_and_a_retired_or_forgotten_one_leaves_no_file() {
        let (dir, outbox) = place();
        let files = || std::fs::read_dir(dir.path()).unwrap().count();
        let (one, two) = (
            QueueOwner::start(&outbox).unwrap(),
            QueueOwner::start(&outbox).unwrap(),
        );
        assert_ne!(one.id(), two.id());
        let gone = one.id().to_owned();
        drop(one);
        assert!(matches!(life(&outbox, two.id()), Life::Running));
        let Life::Gone(proof) = life(&outbox, &gone) else {
            panic!("the first owner is gone");
        };
        assert_eq!(files(), 2);
        proof.forget();
        assert_eq!(files(), 1);
        two.retire();
        assert_eq!(files(), 0);
    }
}
