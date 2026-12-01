//! The saved permission: `real-changes.toml` in the config folder.
//!
//! It is read as strictly as the token file, with the same rules for the folder and the file
//! (`credentials.rs`): a regular file, owned by this user, one hard link, mode `0600` or `0400`, not
//! a link, small. It holds exactly these keys, each once:
//!
//! ```toml
//! site = "https://example.atlassian.net"
//! account = "<account ID>"
//! project_id = "10000"
//! project_key = "APP"
//! actions = ["status", "assignee", "comment", "labels"]
//! ```
//!
//! No file means no permission. A file that breaks any rule is an error, and an error means no
//! permission too. No error repeats anything from the file.
//!
//! It is written as a new file with mode `0600` that takes the old one's place in one step, and
//! removed as the other files of a connection are.

use std::io::{Read, Write};
use std::path::Path;

use rustix::fs::{AtFlags, Mode, OFlags, fchmod, fsync, openat, renameat, unlinkat};

use super::{Action, Permission, Project};
use crate::credentials::{self, CredentialsFailure};
use crate::folders::Located;
use crate::onboarding::save;
use crate::settings::remove;

/// The file name.
pub const FILE_NAME: &str = "real-changes.toml";

/// Why the file gave no permission, or why it was not written or removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The file or its folder breaks a rule of private files.
    File(CredentialsFailure),
    /// It is not exactly the five keys with values of the right form.
    Format,
    /// It could not be written.
    Write,
    /// It could not be removed.
    Remove,
}

/// Reads the permission in the folder `dir`. `Ok(None)`: there is no file. Blocking.
pub fn read(dir: &Path) -> Result<Option<Permission>, Failure> {
    match credentials::read_private(dir, FILE_NAME).map_err(Failure::File)? {
        None => Ok(None),
        Some(bytes) => parse(&bytes).map(Some),
    }
}

/// The permission that these bytes say.
pub fn parse(bytes: &[u8]) -> Result<Permission, Failure> {
    let text = std::str::from_utf8(bytes).map_err(|_| Failure::Format)?;
    // The parser refuses a repeated key.
    let mut table: toml::Table = text.parse().map_err(|_| Failure::Format)?;
    let mut word = |key: &str| match table.remove(key) {
        Some(toml::Value::String(value)) => Ok(value),
        _ => Err(Failure::Format),
    };
    let site = word("site")?;
    let account_id = word("account")?;
    let project = Project {
        id: word("project_id")?,
        key: word("project_key")?,
    };
    let Some(toml::Value::Array(list)) = table.remove("actions") else {
        return Err(Failure::Format);
    };
    let actions = list
        .iter()
        .map(|item| item.as_str().and_then(Action::from_word))
        .collect::<Option<Vec<_>>>()
        .ok_or(Failure::Format)?;
    let permission = Permission {
        site,
        account_id,
        project,
        actions,
    };
    if !table.is_empty() || !permission.is_well_formed() {
        return Err(Failure::Format);
    }
    Ok(permission)
}

/// The bytes of the file that says `permission`.
pub fn bytes(permission: &Permission) -> Vec<u8> {
    let text = |value: &str| toml::Value::String(value.to_owned());
    let mut table = toml::Table::new();
    table.insert("site".to_owned(), text(&permission.site));
    table.insert("account".to_owned(), text(&permission.account_id));
    table.insert("project_id".to_owned(), text(&permission.project.id));
    table.insert("project_key".to_owned(), text(&permission.project.key));
    let actions = permission.actions.iter().map(|a| text(a.word())).collect();
    table.insert("actions".to_owned(), toml::Value::Array(actions));
    table.to_string().into_bytes()
}

/// Saves the permission in the config folder, in place of an older one. A permission that is not
/// well formed is not written. Blocking.
pub fn write(folder: &Located, permission: &Permission) -> Result<(), Failure> {
    if !permission.is_well_formed() {
        return Err(Failure::Format);
    }
    let folder = save::open_folder(folder, false)
        .map_err(|_| Failure::Write)?
        .ok_or(Failure::Write)?;
    let mut random = [0u8; 12];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut source| source.read_exact(&mut random))
        .map_err(|_| Failure::Write)?;
    let hex: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let name = format!(".{FILE_NAME}.{hex}.tmp");
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let fd =
        openat(&folder.fd, &name, flags, Mode::from_raw_mode(0o600)).map_err(|_| Failure::Write)?;
    let result = (|| {
        // The umask can only remove bits, but a strict one would remove the owner's too.
        fchmod(&fd, Mode::from_raw_mode(0o600)).map_err(|_| Failure::Write)?;
        let mut file = std::fs::File::from(fd.try_clone().map_err(|_| Failure::Write)?);
        file.write_all(&bytes(permission))
            .and_then(|()| file.sync_all())
            .map_err(|_| Failure::Write)?;
        renameat(&folder.fd, &name, &folder.fd, FILE_NAME).map_err(|_| Failure::Write)
    })();
    if result.is_err() {
        let _ = unlinkat(&folder.fd, &name, AtFlags::empty());
        return result;
    }
    fsync(&folder.fd).map_err(|_| Failure::Write)
}

/// Removes the permission. Nothing to remove is success. A link or another kind of file is left
/// alone and is an error (it gives no permission either way). Blocking.
pub fn clear(folder: &Located) -> Result<(), Failure> {
    let Some(folder) = save::open_folder(folder, false).map_err(|_| Failure::Remove)? else {
        return Ok(());
    };
    remove::remove_regular(&folder, FILE_NAME).map_err(|_| Failure::Remove)?;
    fsync(&folder.fd).map_err(|_| Failure::Remove)
}
