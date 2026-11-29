//! Writing `credentials.json` and `config.toml`, safely.
//!
//! # The folder
//!
//! [`open_folder`] opens the config folder once, without following a link in the last part of the
//! path (`O_NOFOLLOW`), and checks the open folder: this user owns it, and group and others cannot
//! write to it. A folder that does not exist is created as `0700`. The permissions of an existing
//! folder are changed only if it is proji's own normal folder (not chosen by `PROJI_CONFIG_DIR`)
//! and this user owns it, and then only to remove group and other write (to `0700`). Everything
//! after that works relative to the open folder: no path is checked and then opened again.
//!
//! # One file
//!
//! For each file: create a new temporary file in the folder (`O_CREAT | O_EXCL | O_NOFOLLOW |
//! O_CLOEXEC`, mode `0600`, a random name), write all of it, `fsync` it, check that the target is
//! still the file that the person agreed to replace (device, inode, size and change time), `renameat`
//! it over the target, and `fsync` the folder. On any failure the temporary file is removed.
//!
//! # The order, and why every stop is safe
//!
//! `credentials.json` is written FIRST and `config.toml` LAST. Reading the token needs the `site`
//! and `email` of `credentials.json` to equal those of `config.toml`
//! ([`crate::credentials::read`]). So at every point where the save can stop:
//!
//! - before the first rename: nothing changed (the temporary file is removed);
//! - after `credentials.json`, before `config.toml`: the new token sits next to the old
//!   `config.toml`, or none. A different site or email is refused as a mismatch, and no `config.toml`
//!   means no setup at all. If the old file names the same site and email, the token goes to
//!   the site that the person confirmed. A half-finished save cannot send a token to a wrong site;
//! - after both renames, before the folder sync: both files are in place. After a crash, the disk
//!   may still show the older `config.toml` with the new token, which is the case above.
//!
//! # The race that is left
//!
//! Between the last check of the target and the rename, another program could replace the target.
//! `rename` has no "replace only this inode" form that works on macOS, so this window stays. It is
//! a few microseconds long, in a folder that this user owns and nobody else can write to, so only
//! this user's own programs can use it, and they can read the token file anyway.
//!
//! Memory: the token is copied into the bytes to write. Those bytes are freed, not zeroed (no
//! crate for that is a dependency). That limit is documented in `docs/architecture.md`.

use std::fs::DirBuilder;
use std::io::{self, Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use rustix::fs::{
    AtFlags, Mode, OFlags, Stat, fchmod, fstat, fsync, open, openat, renameat, statat, unlinkat,
};
use rustix::io::Errno;
use rustix::process::geteuid;

use crate::config::{self, Config};
use crate::credentials::{self, CredentialsFailure, Facts, check_folder};
use crate::folders::Located;
use crate::secret::Secret;

use super::status::is_example_config;

/// The name of the settings file.
pub const CONFIG_NAME: &str = config::FILE_NAME;
/// The name of the token file.
pub const CREDENTIALS_NAME: &str = credentials::FILE_NAME;
/// The largest settings file that is read.
const MAX_READ: u64 = 64 * 1024;

/// What a file is, for the person: whether replacing it needs a yes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Content {
    /// There is no file.
    Absent,
    /// The file has no content (or only white space).
    Empty,
    /// The file has the example values.
    Example,
    /// The file has something else. Replacing it needs a yes.
    Real,
}

/// Which file a step is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    /// `credentials.json`.
    Credentials,
    /// `config.toml`.
    Config,
}

impl Which {
    /// The file name.
    pub fn name(self) -> &'static str {
        match self {
            Which::Credentials => CREDENTIALS_NAME,
            Which::Config => CONFIG_NAME,
        }
    }
}

/// Enough of a file's state to know that it is the same file: device, inode, size and change time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identity {
    dev: i128,
    ino: i128,
    size: i128,
    ctime: i128,
    ctime_nsec: i128,
}

impl Identity {
    fn of(st: &Stat) -> Self {
        Self {
            dev: i128::from(st.st_dev),
            ino: i128::from(st.st_ino),
            size: i128::from(st.st_size),
            ctime: i128::from(st.st_ctime),
            ctime_nsec: i128::from(st.st_ctime_nsec),
        }
    }
}

/// What one target file is now.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// The kind of content.
    pub content: Content,
    /// Which file it is, if there is one.
    pub identity: Option<Identity>,
    /// For `config.toml`: the settings, if the file is valid.
    pub config: Option<Config>,
}

impl Found {
    pub fn absent() -> Self {
        Self {
            content: Content::Absent,
            identity: None,
            config: None,
        }
    }
}

/// What both target files are now. It is also the list of files that the person agreed to
/// replace.
#[derive(Debug, Clone, PartialEq)]
pub struct Inspection {
    /// `credentials.json`.
    pub credentials: Found,
    /// `config.toml`.
    pub config: Found,
}

/// The steps of writing one file. Tests make one of them fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Creating the temporary file.
    Create,
    /// Writing it.
    Write,
    /// `fsync` of the file.
    Sync,
    /// The last check of the target.
    Verify,
    /// `renameat`.
    Rename,
    /// `fsync` of the folder.
    SyncFolder,
}

/// A step of a file, for a hook.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stage {
    /// The file.
    pub which: Which,
    /// The step.
    pub step: Step,
}

/// Why a save or an inspection failed. None holds a file's content or a typed value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveError {
    /// The config folder cannot be used. The failure is one of the folder ones of
    /// [`CredentialsFailure`].
    Folder(CredentialsFailure),
    /// The config folder cannot be created.
    CreateFolder,
    /// A target file cannot be replaced: a link, not a regular file, owned by another user, or
    /// not readable.
    Refused(Which, CredentialsFailure),
    /// A target file is not the one that the person agreed to replace.
    Changed(Which),
    /// A step failed. Whether the file was already replaced depends on the step.
    Failed(Which, Step),
    /// After saving, the files did not read back as written.
    ReadBack,
}

/// The config folder, open.
pub struct Folder {
    pub(crate) fd: rustix::fd::OwnedFd,
    /// The path, for messages.
    pub path: PathBuf,
}

/// Opens the config folder, creating it (mode 0700) if `create` is true. `Ok(None)` means it does
/// not exist and `create` is false.
pub fn open_folder(located: &Located, create: bool) -> Result<Option<Folder>, SaveError> {
    // A `/` at the end makes the system follow a link even with `O_NOFOLLOW`. This removes it.
    let path: PathBuf = located.path.components().collect();
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let fd = match open(&path, flags, Mode::empty()) {
        Ok(fd) => fd,
        Err(Errno::NOENT) if create => {
            DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&path)
                .map_err(|_| SaveError::CreateFolder)?;
            open(&path, flags, Mode::empty())
                .map_err(|_| SaveError::Folder(CredentialsFailure::Unreadable))?
        }
        Err(Errno::NOENT) => return Ok(None),
        Err(Errno::LOOP | Errno::NOTDIR) => {
            return Err(SaveError::Folder(CredentialsFailure::FolderLink));
        }
        Err(_) => return Err(SaveError::Folder(CredentialsFailure::Unreadable)),
    };
    let euid = geteuid().as_raw();
    let facts = |fd: &rustix::fd::OwnedFd| {
        fstat(fd)
            .map(|st| Facts::from_stat(&st))
            .map_err(|_| SaveError::Folder(CredentialsFailure::Unreadable))
    };
    match check_folder(&facts(&fd)?, euid) {
        Ok(()) => {}
        // proji's own normal folder, owned by this user, with group or other write: tighten it.
        Err(CredentialsFailure::FolderWritable) if !located.overridden => {
            fchmod(&fd, Mode::from_raw_mode(0o700))
                .map_err(|_| SaveError::Folder(CredentialsFailure::FolderWritable))?;
            check_folder(&facts(&fd)?, euid).map_err(SaveError::Folder)?;
        }
        Err(failure) => return Err(SaveError::Folder(failure)),
    }
    Ok(Some(Folder { fd, path }))
}

fn classify_credentials(bytes: &[u8]) -> Content {
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Content::Empty;
    }
    match credentials::fields(bytes) {
        Ok((_, _, token)) if token.trim().eq_ignore_ascii_case(credentials::PLACEHOLDER) => {
            Content::Example
        }
        _ => Content::Real,
    }
}

fn classify_config(bytes: &[u8]) -> (Content, Option<Config>) {
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return (Content::Empty, None);
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return (Content::Real, None);
    };
    match config::parse(text, Path::new(CONFIG_NAME), false) {
        Ok(config) if is_example_config(&config) => (Content::Example, None),
        Ok(config) => (Content::Real, Some(config)),
        Err(_) => (Content::Real, None),
    }
}

/// What a target must be to be replaced: a regular file that this user owns. (A link never gets
/// here: it was refused when it was opened.)
pub fn check_target(facts: &Facts, euid: u32) -> Result<(), CredentialsFailure> {
    if !facts.is_file {
        return Err(CredentialsFailure::NotRegular);
    }
    if facts.uid != euid {
        return Err(CredentialsFailure::WrongOwner);
    }
    Ok(())
}

/// Looks at one target, relative to the open folder. It never follows a link and never blocks.
pub fn inspect_file(folder: &Folder, which: Which) -> Result<Found, SaveError> {
    let refused = |failure| SaveError::Refused(which, failure);
    let fd = match openat(
        &folder.fd,
        which.name(),
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(fd) => fd,
        Err(Errno::NOENT) => return Ok(Found::absent()),
        Err(Errno::LOOP) => return Err(refused(CredentialsFailure::Symlink)),
        Err(_) => return Err(refused(CredentialsFailure::Unreadable)),
    };
    let st = fstat(&fd).map_err(|_| refused(CredentialsFailure::Unreadable))?;
    check_target(&Facts::from_stat(&st), geteuid().as_raw()).map_err(refused)?;
    let identity = Some(Identity::of(&st));
    let mut bytes = Vec::new();
    io::Read::take(std::fs::File::from(fd), MAX_READ + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| refused(CredentialsFailure::Unreadable))?;
    if bytes.len() as u64 > MAX_READ {
        return Ok(Found {
            content: Content::Real,
            identity,
            config: None,
        });
    }
    let (content, config) = match which {
        Which::Credentials => (classify_credentials(&bytes), None),
        Which::Config => classify_config(&bytes),
    };
    Ok(Found {
        content,
        identity,
        config,
    })
}

/// Looks at both targets.
pub fn inspect(folder: &Folder) -> Result<Inspection, SaveError> {
    Ok(Inspection {
        credentials: inspect_file(folder, Which::Credentials)?,
        config: inspect_file(folder, Which::Config)?,
    })
}

/// The identity of a target now, or `None` if there is none. A link is not followed.
fn current_identity(folder: &Folder, which: Which) -> Result<Option<Identity>, SaveError> {
    match statat(&folder.fd, which.name(), AtFlags::SYMLINK_NOFOLLOW) {
        Ok(st) => Ok(Some(Identity::of(&st))),
        Err(Errno::NOENT) => Ok(None),
        Err(_) => Err(SaveError::Failed(which, Step::Verify)),
    }
}

/// A random name for a temporary file, from the system's random numbers.
fn temporary_name(which: Which) -> io::Result<String> {
    let mut bytes = [0u8; 12];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!(".{}.{hex}.tmp", which.name()))
}

/// Something to call before each step. The real one does nothing. A test returns an error for one
/// step to see what is left.
pub type Hook<'a> = &'a dyn Fn(Stage) -> io::Result<()>;

/// Writes one file as the module docs say. `expected` is the identity that the person agreed to
/// replace, or `None` if there was no file.
fn write_one(
    folder: &Folder,
    which: Which,
    bytes: &[u8],
    expected: Option<Identity>,
    hook: Hook<'_>,
) -> Result<(), SaveError> {
    let step = |step: Step| hook(Stage { which, step }).map_err(|_| SaveError::Failed(which, step));
    step(Step::Create)?;
    let name = temporary_name(which).map_err(|_| SaveError::Failed(which, Step::Create))?;
    let fd = openat(
        &folder.fd,
        &name,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::from_raw_mode(0o600),
    )
    .map_err(|_| SaveError::Failed(which, Step::Create))?;
    let remove = || {
        let _ = unlinkat(&folder.fd, &name, AtFlags::empty());
    };
    let work = || -> Result<(), SaveError> {
        step(Step::Write)?;
        // The umask can only remove bits, but a strict one would remove the owner's too.
        fchmod(&fd, Mode::from_raw_mode(0o600))
            .map_err(|_| SaveError::Failed(which, Step::Write))?;
        let mut file = std::fs::File::from(
            fd.try_clone()
                .map_err(|_| SaveError::Failed(which, Step::Write))?,
        );
        file.write_all(bytes)
            .map_err(|_| SaveError::Failed(which, Step::Write))?;
        step(Step::Sync)?;
        file.sync_all()
            .map_err(|_| SaveError::Failed(which, Step::Sync))?;
        step(Step::Verify)?;
        if current_identity(folder, which)? != expected {
            return Err(SaveError::Changed(which));
        }
        step(Step::Rename)?;
        renameat(&folder.fd, &name, &folder.fd, which.name())
            .map_err(|_| SaveError::Failed(which, Step::Rename))
    };
    if let Err(error) = work() {
        remove();
        return Err(error);
    }
    // The file is in place from here. A failure of the folder sync is reported, and nothing is
    // removed: the file is complete.
    step(Step::SyncFolder)?;
    fsync(&folder.fd).map_err(|_| SaveError::Failed(which, Step::SyncFolder))
}

/// What to write.
pub struct Files<'a> {
    /// The text of `credentials.json`.
    pub credentials: &'a [u8],
    /// The text of `config.toml`, or `None` to leave it alone (it already says the same).
    pub config: Option<&'a [u8]>,
    /// The site that the two files name, for the read-back.
    pub site: &'a str,
    /// The email that the two files name.
    pub email: &'a str,
    /// The token that `credentials.json` must give back.
    pub token: &'a Secret,
    /// The settings that `config.toml` must give back.
    pub expect: &'a Config,
}

/// Writes `credentials.json`, then `config.toml`, then reads both back with the normal code.
/// `agreed` is what the person saw and agreed to replace.
pub fn write_files(
    folder: &Folder,
    files: &Files<'_>,
    agreed: &Inspection,
    hook: Hook<'_>,
) -> Result<(), SaveError> {
    write_one(
        folder,
        Which::Credentials,
        files.credentials,
        agreed.credentials.identity,
        hook,
    )?;
    if let Some(config) = files.config {
        write_one(folder, Which::Config, config, agreed.config.identity, hook)?;
    }
    let loaded = config::load(&folder.path, false).map_err(|_| SaveError::ReadBack)?;
    if &loaded != files.expect {
        return Err(SaveError::ReadBack);
    }
    match credentials::read(&folder.path, files.site, files.email) {
        Ok(Some(found)) if found.expose() == files.token.expose() => Ok(()),
        _ => Err(SaveError::ReadBack),
    }
}

/// Writes only `config.toml` (Settings, story 6.3): one temporary file, one rename. `credentials.json`
/// is not touched. `agreed` is the identity of the `config.toml` that the person saw, or `None` if
/// there was none. Reads the file back with the normal code and compares it with `expect`. A stop
/// before the rename leaves the old file as it was; after it, the new one is complete.
pub fn write_config_only(
    folder: &Folder,
    bytes: &[u8],
    agreed: Option<Identity>,
    expect: &Config,
    hook: Hook<'_>,
) -> Result<(), SaveError> {
    write_one(folder, Which::Config, bytes, agreed, hook)?;
    match config::load(&folder.path, false) {
        Ok(loaded) if &loaded == expect => Ok(()),
        _ => Err(SaveError::ReadBack),
    }
}

/// The text of `credentials.json`, made with `serde_json`.
pub fn credentials_bytes(site: &str, email: &str, token: &Secret) -> Vec<u8> {
    let value = serde_json::json!({ "site": site, "email": email, "token": token.expose() });
    let mut bytes = serde_json::to_vec_pretty(&value).unwrap_or_default();
    bytes.push(b'\n');
    bytes
}

/// The text of `config.toml`, made with the `toml` crate.
pub fn config_bytes(config: &Config) -> Vec<u8> {
    let text = |value: &str| toml::Value::String(value.to_owned());
    let list = |items: &[String]| toml::Value::Array(items.iter().map(|item| text(item)).collect());
    let mut table = toml::Table::new();
    table.insert("site".to_owned(), text(&config.site));
    table.insert("email".to_owned(), text(&config.email));
    table.insert("projects".to_owned(), list(&config.projects));
    if let Some(command) = &config.token_command {
        table.insert("token_command".to_owned(), list(command));
    }
    if let Some(field) = &config.start_date_field {
        table.insert("start_date_field".to_owned(), text(field));
    }
    if let Some(seconds) = config.sync_interval_seconds {
        table.insert(
            "sync_interval_seconds".to_owned(),
            toml::Value::Integer(i64::from(seconds)),
        );
    }
    if let Some(days) = config.closed_issue_days {
        table.insert(
            "closed_issue_days".to_owned(),
            toml::Value::Integer(i64::from(days)),
        );
    }
    toml::to_string(&table).unwrap_or_default().into_bytes()
}
