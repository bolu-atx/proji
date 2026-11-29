//! One sync for each database across processes: an OS file lock (`flock`).
//!
//! The lock belongs to the open file, so it is released when the [`SyncLock`] is dropped, and by
//! the system when the process dies. It stays correct if proji crashes in the middle of a sync.

use std::fs::{File, OpenOptions};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use rustix::fs::{FlockOperation, flock};
use rustix::io::Errno;

use crate::store::StoreError;

/// A held lock. Dropping it releases the lock.
#[derive(Debug)]
pub struct SyncLock {
    _file: File,
}

/// The lock file of the database at `db`.
fn lock_path(db: &Path) -> std::path::PathBuf {
    let mut name = db.as_os_str().to_owned();
    name.push(".lock");
    name.into()
}

/// Takes the lock without waiting. `Ok(None)` means that another sync (in this process or
/// another) holds it. The lock file has mode 0600 and holds nothing.
pub fn try_lock(db: &Path) -> Result<Option<SyncLock>, StoreError> {
    // `O_NOFOLLOW`: a link in place of the lock file is refused, not followed (the open of a
    // link fails with ELOOP). The open file is then checked: a regular file that we own.
    let opened = OpenOptions::new()
        .create(true)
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
        Err(error) => return Err(error.into()),
    };
    crate::store::check_meta(&file.metadata()?, rustix::process::geteuid().as_raw())?;
    match flock(&file, FlockOperation::NonBlockingLockExclusive) {
        Ok(()) => Ok(Some(SyncLock { _file: file })),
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
