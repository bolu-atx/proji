//! Removes one file that this connection owns, relative to an open folder. Used only by
//! [`super::disconnect`].
//!
//! The folder was opened once without following a link in its last part, and checked (this user owns
//! it, and group and others cannot write to it). A file is removed only if, looked at without
//! following a link, it is a regular file with one hard link, owned by this user. Anything else (a
//! link, a folder, a device, another owner, a second link) is refused and left alone. Nothing is
//! removed by a wildcard, and no folder is ever removed.
//!
//! The race that is left: the file can be replaced between the look and the removal. The folder is
//! private to this user, so only this user's own programs can do it, and they can delete the file
//! anyway. `unlinkat` removes the name, never what a link points to.

use rustix::fs::{AtFlags, Stat, statat, unlinkat};
use rustix::io::Errno;
use rustix::process::geteuid;

use crate::credentials::Facts;
use crate::onboarding::save::Folder;

/// What happened to one name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Removed {
    /// The file was removed.
    Yes,
    /// There was no such file.
    Absent,
}

/// Why a file was not removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// It is a link, a folder or another kind of file.
    NotRegular,
    /// Another user owns it.
    WrongOwner,
    /// It has more than one hard link.
    Linked,
    /// The system could not look at it or remove it.
    Failed,
}

/// Looks at `name` and removes it if it is ours. See the module text.
pub fn remove_regular(folder: &Folder, name: &str) -> Result<Removed, Refused> {
    if name.is_empty() || name.contains('/') || name == "." || name == ".." {
        return Err(Refused::NotRegular);
    }
    let stat: Stat = match statat(&folder.fd, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => stat,
        Err(Errno::NOENT) => return Ok(Removed::Absent),
        Err(_) => return Err(Refused::Failed),
    };
    let facts = Facts::from_stat(&stat);
    if !facts.is_file {
        return Err(Refused::NotRegular);
    }
    if facts.uid != geteuid().as_raw() {
        return Err(Refused::WrongOwner);
    }
    if facts.links != 1 {
        return Err(Refused::Linked);
    }
    match unlinkat(&folder.fd, name, AtFlags::empty()) {
        Ok(()) => Ok(Removed::Yes),
        Err(Errno::NOENT) => Ok(Removed::Absent),
        Err(_) => Err(Refused::Failed),
    }
}

/// True if `name` exists, looked at without following a link (a link counts as existing).
pub fn exists(folder: &Folder, name: &str) -> bool {
    !matches!(
        statat(&folder.fd, name, AtFlags::SYMLINK_NOFOLLOW),
        Err(Errno::NOENT)
    )
}
