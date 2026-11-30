//! The token file: `credentials.json` in the config folder (see `folders.rs`).
//!
//! **Decision (user, 2026-11-29, "for now"): proji does not use the macOS keychain.** The token
//! is stored as plain text in this file. Any program that runs as this user can read it, and
//! backups may include it. The file is for the user's own account only. It is never in the
//! repository, in a fixture or in a test: tests make fake ones in temporary folders.
//!
//! The file is one JSON object with exactly three text fields:
//! `{"site": "https://example.atlassian.net", "email": "you@example.com", "token": "..."}`.
//! `site` and `email` must be the same as in `config.toml`, so that changing `site` there never
//! sends this token to another host.
//!
//! # How the file is opened
//!
//! 1. The config folder is opened once (`O_DIRECTORY` and `O_NOFOLLOW`), so it cannot itself be a
//!    symbolic link. Links earlier in the path are followed: macOS has some of its own, such as
//!    `/var`, and the user controls the rest. If there is a file, the folder's owner
//!    must be this user (the effective user ID) and group and others must not be able to write
//!    to it, because they could then replace or remove the file. Why only these two: a file that
//!    another user puts there is refused anyway (owner), so the folder rule keeps the folder
//!    from being changed under us, and it is cheap and has no false alarm on the normal folder
//!    (`~/Library/Application Support/...`, mode 0755 and owned by the user).
//! 2. The file is opened relative to that folder, once, with `O_NOFOLLOW` (a symbolic link in
//!    the last part of the path fails), `O_NONBLOCK` (a FIFO does not block the open), `O_NOCTTY`
//!    and `O_CLOEXEC` (a command that proji starts does not inherit it).
//! 3. `fstat` on that same open file: it must be a regular file, owned by this user, with one
//!    hard link, and with mode `0600` or `0400`, and no other bits. No other path is
//!    checked and then opened: the checks and the read use the one file descriptor.
//! 4. At most 8 KiB are read, then the bytes are checked strictly (see [`parse`]).
//!
//! Limits, stated plainly: macOS ACLs can give other users access to a file whose mode is `0600`.
//! Reading ACLs needs `acl_get_fd`, which is a C call (unsafe). `rustix` has no ACL support and
//! no safe crate is in the lock file, so this is not checked. The same holds for access through
//! an administrator account or a backup program. The folder check looks at the mode only.
//!
//! This code only reads. It never changes permissions and never fixes a file.
//!
//! # Story 6.3 (saving from the app), not built here
//!
//! Write the new file as a new temporary file with mode `0600` in the same folder (create it
//! with `O_EXCL`), write it, `fsync` it, then `rename` it over the old file, and `fsync` the
//! folder. Never write into the existing file in place.

use std::io::Read;
use std::path::{Path, PathBuf};

use rustix::fs::{Mode, OFlags, fstat, open, openat};
use rustix::io::Errno;
use rustix::process::geteuid;
use serde::Deserialize;
use serde::de::{IgnoredAny, MapAccess, Visitor};

use crate::config::{is_valid_email, normalize_site};
use crate::secret::Secret;

/// The file name.
pub const FILE_NAME: &str = "credentials.json";
/// The text that the missing-file message shows as a token. It is never accepted as one.
pub const PLACEHOLDER: &str = "PASTE-YOUR-TOKEN-HERE";
/// The largest file that is read.
pub const MAX_FILE_BYTES: u64 = 8 * 1024;

/// Why `credentials.json` gave no token. No variant holds a key, a value or any piece of the
/// file, and none holds text from the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredentialsFailure {
    /// The file or the folder cannot be opened or read.
    Unreadable,
    /// The file is a symbolic link.
    Symlink,
    /// The file is not a regular file (a folder, a FIFO, a device).
    NotRegular,
    /// Another user owns the file.
    WrongOwner,
    /// The file has more than one hard link.
    Links,
    /// The file has any permission other than read and write for its owner.
    Permissions,
    /// The file is larger than [`MAX_FILE_BYTES`].
    TooLarge,
    /// The config folder is a symbolic link, or not a folder.
    FolderLink,
    /// Another user owns the config folder.
    FolderOwner,
    /// Group or others can write to the config folder.
    FolderWritable,
    /// Not UTF-8, not JSON, not an object, a repeated, unknown or missing key, a field that is
    /// not text, a site or email that is not valid, or data after the object.
    Format,
    /// The token is the placeholder from the example.
    Placeholder,
    /// `site` is not the site in `config.toml`.
    SiteDiffers,
    /// `email` is not the email in `config.toml`.
    EmailDiffers,
}

/// What `fstat` says about a file or a folder. Kept apart from the system call so that the
/// rules can be tested without changing an owner (that needs root).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Facts {
    /// A regular file.
    pub is_file: bool,
    /// The owner's user ID.
    pub uid: u32,
    /// The number of hard links.
    pub links: u64,
    /// The permission bits, such as `0o600`.
    pub mode: u32,
    /// The size in bytes.
    pub size: u64,
}

impl Facts {
    fn of(fd: &rustix::fd::OwnedFd) -> Result<Self, CredentialsFailure> {
        let st = fstat(fd).map_err(|_| CredentialsFailure::Unreadable)?;
        Ok(Self::from_stat(&st))
    }

    /// The facts of an `fstat` or `statat` result.
    pub fn from_stat(st: &rustix::fs::Stat) -> Self {
        let mode = u32::from(st.st_mode);
        Self {
            is_file: mode & 0o170_000 == 0o100_000,
            uid: st.st_uid,
            links: u64::from(st.st_nlink),
            mode: mode & 0o7777,
            size: u64::try_from(st.st_size).unwrap_or(u64::MAX),
        }
    }
}

/// The rules for the file. `euid` is the effective user ID of this process.
pub fn check_file(facts: &Facts, euid: u32) -> Result<(), CredentialsFailure> {
    if !facts.is_file {
        return Err(CredentialsFailure::NotRegular);
    }
    if facts.uid != euid {
        return Err(CredentialsFailure::WrongOwner);
    }
    if facts.links != 1 {
        return Err(CredentialsFailure::Links);
    }
    if facts.mode & !0o600 != 0 {
        return Err(CredentialsFailure::Permissions);
    }
    if facts.size > MAX_FILE_BYTES {
        return Err(CredentialsFailure::TooLarge);
    }
    Ok(())
}

/// The rules for the config folder: this user owns it, and group and others cannot write to it.
pub fn check_folder(facts: &Facts, euid: u32) -> Result<(), CredentialsFailure> {
    if facts.uid != euid {
        return Err(CredentialsFailure::FolderOwner);
    }
    if facts.mode & 0o022 != 0 {
        return Err(CredentialsFailure::FolderWritable);
    }
    Ok(())
}

/// Reads the token from `credentials.json` in `dir`. `site` and `email` are the checked values
/// from `config.toml`. `Ok(None)` means there is no file, which means "no token". Any other
/// problem is an error: the caller must not fall through to another source.
///
/// Blocking: run it in `blocking(...)`. Never call it while `JIRA_API_BASE` is set.
pub fn read(dir: &Path, site: &str, email: &str) -> Result<Option<Secret>, CredentialsFailure> {
    read_as(dir, site, email, geteuid().as_raw())
}

/// [`read`] for the user `euid`. Separate so that a test can use another user ID.
fn read_as(
    dir: &Path,
    site: &str,
    email: &str,
    euid: u32,
) -> Result<Option<Secret>, CredentialsFailure> {
    match read_raw_as(dir, euid)? {
        None => Ok(None),
        Some(bytes) => parse(&bytes, site, email).map(|token| Some(Secret::new(token))),
    }
}

/// Opens and checks the file as [`read`] does (every rule above) and returns its bytes without
/// looking at them. `Ok(None)` means there is no file. Onboarding uses it to tell an example file
/// from a real one. Blocking.
pub fn read_raw(dir: &Path) -> Result<Option<Vec<u8>>, CredentialsFailure> {
    read_raw_as(dir, geteuid().as_raw())
}

fn read_raw_as(dir: &Path, euid: u32) -> Result<Option<Vec<u8>>, CredentialsFailure> {
    read_file_as(dir, FILE_NAME, euid)
}

/// Opens and checks the private file `name` in `dir` with every rule of the module text, and returns
/// its bytes. `Ok(None)` means there is no file. The permission for real changes is such a file too
/// (`permission/file.rs`). Blocking.
pub(crate) fn read_private(dir: &Path, name: &str) -> Result<Option<Vec<u8>>, CredentialsFailure> {
    read_file_as(dir, name, geteuid().as_raw())
}

fn read_file_as(dir: &Path, name: &str, euid: u32) -> Result<Option<Vec<u8>>, CredentialsFailure> {
    // A `/` at the end makes the system follow a link even with `O_NOFOLLOW`. This removes it.
    let dir: PathBuf = dir.components().collect();
    let folder = match open(
        &dir,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        // No folder means no file. (The config file is read first, so this is rare.)
        Err(Errno::NOENT) => return Ok(None),
        Err(Errno::LOOP | Errno::NOTDIR) => return Err(CredentialsFailure::FolderLink),
        Err(_) => return Err(CredentialsFailure::Unreadable),
    };
    let fd = match openat(
        &folder,
        name,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(Errno::NOENT) => return Ok(None),
        Err(Errno::LOOP) => return Err(CredentialsFailure::Symlink),
        Err(_) => return Err(CredentialsFailure::Unreadable),
    };
    // The folder is checked only when there is a file, so a folder that no token depends on
    // is never a problem. The folder and the file were both opened once and are checked by
    // their descriptors.
    check_folder(&Facts::of(&folder)?, euid)?;
    check_file(&Facts::of(&fd)?, euid)?;
    let mut bytes = Vec::new();
    std::fs::File::from(fd)
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| CredentialsFailure::Unreadable)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(CredentialsFailure::TooLarge);
    }
    Ok(Some(bytes))
}

/// The three fields, as read. A problem sets `bad` and goes on: the code never builds an error
/// from the file, because serde's error text can repeat part of it.
#[derive(Default)]
struct Fields {
    site: Option<String>,
    email: Option<String>,
    token: Option<String>,
    bad: bool,
}

impl<'de> Deserialize<'de> for Fields {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(Collect)
    }
}

struct Collect;

impl<'de> Visitor<'de> for Collect {
    type Value = Fields;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("an object")
    }

    // serde_json keeps the last of two equal keys when it builds a map. A visitor sees every
    // key, so a repeated key is found here.
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Fields, A::Error> {
        let mut out = Fields::default();
        while let Some(key) = map.next_key::<String>()? {
            let slot = match key.as_str() {
                "site" => &mut out.site,
                "email" => &mut out.email,
                "token" => &mut out.token,
                _ => {
                    map.next_value::<IgnoredAny>()?;
                    out.bad = true;
                    continue;
                }
            };
            match map.next_value::<serde_json::Value>()? {
                serde_json::Value::String(text) if slot.is_none() => *slot = Some(text),
                _ => out.bad = true,
            }
        }
        Ok(out)
    }
}

/// Checks the bytes of the file and returns the token. `site` and `email` are the values from
/// `config.toml`: the file must hold exactly the same.
///
/// The file must be one JSON object with exactly the text fields `site`, `email` and `token`:
/// no other, repeated or missing key, no other type, and nothing but white space after the
/// object. The site is normalized as in `config.toml`. The email is compared exactly, without
/// changing letter case: a different spelling is a different email for proji, so a typo cannot
/// pass, and no Unicode case rule is needed. No error repeats anything from the bytes.
pub fn parse(bytes: &[u8], site: &str, email: &str) -> Result<String, CredentialsFailure> {
    let (file_site, file_email, token) = fields(bytes)?;
    if token.trim().eq_ignore_ascii_case(PLACEHOLDER) {
        return Err(CredentialsFailure::Placeholder);
    }
    if file_site != site {
        return Err(CredentialsFailure::SiteDiffers);
    }
    if file_email != email {
        return Err(CredentialsFailure::EmailDiffers);
    }
    Ok(token)
}

/// The format checks of [`parse`] alone: `(site, email, token)`, with the site normalized. It does
/// not compare them with `config.toml` and does not refuse the placeholder. Onboarding uses it to
/// see what a file holds.
pub fn fields(bytes: &[u8]) -> Result<(String, String, String), CredentialsFailure> {
    let text = std::str::from_utf8(bytes).map_err(|_| CredentialsFailure::Format)?;
    let mut reader = serde_json::Deserializer::from_str(text);
    let fields = Fields::deserialize(&mut reader).map_err(|_| CredentialsFailure::Format)?;
    reader.end().map_err(|_| CredentialsFailure::Format)?;
    let (Some(file_site), Some(file_email), Some(token)) =
        (fields.site, fields.email, fields.token)
    else {
        return Err(CredentialsFailure::Format);
    };
    if fields.bad {
        return Err(CredentialsFailure::Format);
    }
    let file_site = normalize_site(&file_site, false).map_err(|_| CredentialsFailure::Format)?;
    if !is_valid_email(&file_email) {
        return Err(CredentialsFailure::Format);
    }
    Ok((file_site, file_email, token))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    // A test cannot change a file's owner without root. So it reads its own folder as another
    // user, which shows that the opened folder is compared with the user ID.
    #[test]
    fn reading_as_another_user_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(FILE_NAME);
        std::fs::write(
            &file,
            r#"{"site":"https://example.atlassian.net","email":"you@example.com","token":"FAKE"}"#,
        )
        .unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        let me = geteuid().as_raw();
        let read = |euid| {
            read_as(
                dir.path(),
                "https://example.atlassian.net",
                "you@example.com",
                euid,
            )
            .map(|found| found.is_some())
        };
        assert_eq!(read(me), Ok(true));
        assert_eq!(
            read(me.wrapping_add(1)),
            Err(CredentialsFailure::FolderOwner)
        );
    }
}
