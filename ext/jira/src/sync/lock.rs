//! One sync for each database across processes: an OS file lock (`flock`).
//!
//! The lock belongs to the open file. Dropping the [`SyncLock`] unlocks it, and the system frees it
//! when the process dies. It stays correct if proji crashes in the middle of a sync. The drop must
//! unlock: closing the file is not enough, because a process that another thread is starting holds
//! a copy of the file until it runs its program, and the lock would stay held for that moment.

use std::fs::{File, OpenOptions};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use rustix::fs::{FlockOperation, flock};
use rustix::io::Errno;

use crate::store::StoreError;

/// A held lock. Dropping it releases the lock.
#[derive(Debug)]
pub struct SyncLock {
    file: File,
}

impl Drop for SyncLock {
    fn drop(&mut self) {
        // If this fails, closing the file still frees the lock.
        let _ = flock(&self.file, FlockOperation::Unlock);
    }
}

/// The lock file of the database at `db`.
pub(crate) fn lock_path(db: &Path) -> std::path::PathBuf {
    let mut name = db.as_os_str().to_owned();
    name.push(".lock");
    name.into()
}

/// What [`try_existing`] found.
#[derive(Debug)]
pub enum Existing {
    /// There is no lock file. None was made.
    Missing,
    /// Someone holds the lock.
    Held,
    /// The lock was free, and is held by this value now.
    Free(SyncLock),
}

/// Takes the lock without waiting. `Ok(None)` means that another sync (in this process or
/// another) holds it. The lock file has mode 0600 and holds nothing.
pub fn try_lock(db: &Path) -> Result<Option<SyncLock>, StoreError> {
    match open_file(db, true)? {
        Some(file) => take(file),
        None => Err(StoreError::Io {
            what: "the lock file could not be made".to_owned(),
        }),
    }
}

/// The same for a lock file that is there already. It never makes one.
pub fn try_existing(db: &Path) -> Result<Existing, StoreError> {
    let Some(file) = open_file(db, false)? else {
        return Ok(Existing::Missing);
    };
    Ok(take(file)?.map_or(Existing::Held, Existing::Free))
}

/// Opens the lock file and checks it. `Ok(None)`: it is not there, and `create` is false.
fn open_file(db: &Path, create: bool) -> Result<Option<File>, StoreError> {
    // `O_NOFOLLOW`: a link in place of the lock file is refused, not followed (the open of a
    // link fails with ELOOP). The open file is then checked: a regular file that we own.
    let opened = OpenOptions::new()
        .create(create)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(lock_path(db));
    let file = match opened {
        Ok(file) => file,
        Err(error) if rustix::io::Errno::from_io_error(&error) == Some(Errno::LOOP) => {
            return Err(StoreError::Unsafe {
                what: "the lock file is a link".to_owned(),
            });
        }
        Err(error) if !create && error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    crate::store::check_meta(&file.metadata()?, rustix::process::geteuid().as_raw())?;
    Ok(Some(file))
}

/// Takes the lock of an open lock file. `Ok(None)`: someone else holds it.
fn take(file: File) -> Result<Option<SyncLock>, StoreError> {
    match flock(&file, FlockOperation::NonBlockingLockExclusive) {
        Ok(()) => Ok(Some(SyncLock { file })),
        Err(error) if error == Errno::WOULDBLOCK => Ok(None),
        Err(error) => Err(StoreError::Io {
            what: format!("lock failed ({})", error.raw_os_error()),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_lock_on_the_same_file_waits_for_the_first_to_be_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("x.sqlite");
        let first = try_lock(&db).unwrap().expect("the first lock is free");
        assert!(try_lock(&db).unwrap().is_none(), "held: no second lock");
        drop(first);
        assert!(try_lock(&db).unwrap().is_some(), "released when dropped");
    }

    #[test]
    fn a_dropped_lock_is_free_while_other_threads_start_processes() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("x.sqlite");
        let stop = AtomicBool::new(false);
        let refused = std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    while !stop.load(Ordering::SeqCst) {
                        let _ = std::process::Command::new("/usr/bin/true").status();
                    }
                });
            }
            let refused = (0..3000)
                .filter(|_| {
                    drop(try_lock(&db).unwrap());
                    try_lock(&db).unwrap().is_none()
                })
                .count();
            stop.store(true, Ordering::SeqCst);
            refused
        });
        assert_eq!(refused, 0);
    }

    #[test]
    fn the_lock_file_is_0600() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("x.sqlite");
        let _held = try_lock(&db).unwrap();
        let mode = std::fs::metadata(lock_path(&db))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }
}
