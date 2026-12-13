//! The SQLite store: one file for each site.
//!
//! - One writer connection, behind a mutex, and read connections that can only read (`query_only`
//!   and `SQLITE_OPEN_READ_ONLY`). WAL mode lets a read go on while a write is open.
//! - A database that is not ours, is damaged or is newer than this code is a clear error. The file
//!   is **never deleted, overwritten or changed**: it is inspected through a read-only connection
//!   first. (A rebuild is a later story and only when the user asks.)
//! - The folder has mode 0700 and the database, WAL and shared-memory files 0600.
//! - This module makes no network requests. Blocking: call it inside `blocking(...)`.

pub mod boards;
pub mod change;
pub mod details;
pub mod labels;
pub mod name;
pub mod outbox;
pub mod parents;
pub mod pulls;
pub mod read;
pub mod remove;
pub mod save;
pub mod schema;
pub mod seen;

use std::fs::{self, OpenOptions};
use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};

/// How long a connection waits for a lock before it gives up.
const BUSY: Duration = Duration::from_secs(5);
/// Read connections kept for reuse.
const KEEP_READERS: usize = 4;
const WRITE_FLAGS: OpenFlags = OpenFlags::SQLITE_OPEN_READ_WRITE
    .union(OpenFlags::SQLITE_OPEN_NO_MUTEX)
    .union(OpenFlags::SQLITE_OPEN_NOFOLLOW);
const READ_FLAGS: OpenFlags = OpenFlags::SQLITE_OPEN_READ_ONLY
    .union(OpenFlags::SQLITE_OPEN_NO_MUTEX)
    .union(OpenFlags::SQLITE_OPEN_NOFOLLOW);
const SQLITE_MAGIC: &[u8; 16] = b"SQLite format 3\0";

/// Why the store cannot be used. No variant holds data from the database or a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    /// The file is not a proji database. It is left as it is.
    NotOurs,
    /// The file is a proji or SQLite database, but it cannot be read. It is left as it is.
    Damaged,
    /// The file was made by a newer proji. It is left as it is.
    Newer {
        /// The version in the file.
        found: i64,
        /// The newest version this proji knows.
        supported: i64,
    },
    /// A file that proji must not use: a link, not a regular file, or owned by someone else. It
    /// is not followed and not changed.
    Unsafe {
        /// What is wrong, in words that name no path.
        what: String,
    },
    /// A file or folder problem. `what` is the kind, never a path.
    Io {
        /// The kind of problem.
        what: String,
    },
    /// SQLite failed.
    Sqlite {
        /// SQLite's result code name, such as `DatabaseBusy`.
        code: String,
        /// SQLite's message. It names things, never values.
        message: String,
    },
    /// The file holds the data of another Jira account.
    AccountMismatch,
    /// A batch holds data that must not be saved, such as a parent with no ID. Nothing is saved.
    BadData {
        /// What is wrong, in words that name no value.
        what: String,
    },
    /// The save was stopped on purpose, before the commit: the app is quitting.
    Cancelled,
    /// A test made the save fail at a step.
    Injected(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::NotOurs => f.write_str("the file is not a proji database"),
            StoreError::Damaged => f.write_str("the database cannot be read"),
            StoreError::Newer { found, supported } => write!(
                f,
                "the database has version {found}, and this proji knows up to {supported}"
            ),
            StoreError::Unsafe { what } => write!(f, "unsafe file: {what}"),
            StoreError::Io { what } => write!(f, "file problem: {what}"),
            StoreError::Sqlite { code, message } => write!(f, "SQLite {code}: {message}"),
            StoreError::AccountMismatch => f.write_str("the database holds another account"),
            StoreError::BadData { what } => write!(f, "bad data: {what}"),
            StoreError::Cancelled => f.write_str("stopped before the commit"),
            StoreError::Injected(step) => write!(f, "injected failure at {step}"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        use rusqlite::ErrorCode;
        match &error {
            rusqlite::Error::SqliteFailure(failure, _)
                if matches!(
                    failure.code,
                    ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt
                ) =>
            {
                StoreError::Damaged
            }
            rusqlite::Error::SqliteFailure(failure, message) => StoreError::Sqlite {
                code: format!("{:?}", failure.code),
                message: message.clone().unwrap_or_default(),
            },
            other => StoreError::Sqlite {
                code: "Other".to_owned(),
                message: other.to_string(),
            },
        }
    }
}

impl From<std::io::Error> for StoreError {
    fn from(error: std::io::Error) -> Self {
        StoreError::Io {
            what: error.kind().to_string(),
        }
    }
}

/// The points of [`Store::open_with`] where a test hook runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenStep {
    /// The file was looked at (or created), and no connection to write has been made.
    AfterInspect,
    /// The file passed the check inside a transaction. WAL mode is not set yet.
    BeforeWal,
}

/// An open store.
pub struct Store {
    path: PathBuf,
    writer: Mutex<Connection>,
    readers: Mutex<Vec<Connection>>,
    /// Puts open changes to Jira on top of what the readers show (`overlay.rs`). Empty until the
    /// engine opens its outbox.
    overlay: Mutex<Option<crate::overlay::OverlaySource>>,
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Store").finish_non_exhaustive()
    }
}

/// The `O_NOFOLLOW` flag, for `OpenOptions::custom_flags`.
fn no_follow() -> i32 {
    rustix::fs::OFlags::NOFOLLOW.bits() as i32
}

fn unsafe_file(what: &str) -> StoreError {
    StoreError::Unsafe {
        what: what.to_owned(),
    }
}

/// Refuses a file that is not a regular file, or that `owner` does not own.
pub fn check_meta(meta: &fs::Metadata, owner: u32) -> Result<(), StoreError> {
    if !meta.file_type().is_file() {
        return Err(unsafe_file("it is a link or not a regular file"));
    }
    if meta.uid() != owner {
        return Err(unsafe_file("it is owned by another user"));
    }
    Ok(())
}

/// Checks a store file without following a link: it must not exist, or be a regular file owned by
/// `owner`. Nothing is created or changed. (`symlink_metadata` does not follow.)
pub fn check_regular(path: &Path, owner: u32) -> Result<(), StoreError> {
    match fs::symlink_metadata(path) {
        Ok(meta) => check_meta(&meta, owner),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn me() -> u32 {
    rustix::process::geteuid().as_raw()
}

/// Sets mode 0600 on one store file. It opens the file with `O_NOFOLLOW` and changes the mode of
/// the open file (`fchmod`), so a link is never followed. A file that does not exist is fine.
fn secure_one(path: &Path) -> Result<(), StoreError> {
    let opened = OpenOptions::new()
        .read(true)
        .custom_flags(no_follow())
        .open(path);
    let file = match opened {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) if rustix::io::Errno::from_io_error(&error) == Some(rustix::io::Errno::LOOP) => {
            return Err(unsafe_file("it is a link"));
        }
        Err(error) => return Err(error.into()),
    };
    let meta = file.metadata()?;
    check_meta(&meta, me())?;
    if meta.permissions().mode() & 0o777 != 0o600 {
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

/// The database, WAL and shared-memory files of `db`.
fn files_of(db: &Path) -> [PathBuf; 3] {
    let with = |suffix: &str| {
        let mut name = db.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    };
    [db.to_owned(), with("-wal"), with("-shm")]
}

/// What an existing file is.
#[derive(Debug, PartialEq, Eq)]
enum Found {
    New,
    Ours { version: i64 },
}

/// Looks at an existing file without changing it: the header, then a read-only connection.
fn inspect(path: &Path) -> Result<Found, StoreError> {
    let mut head = [0u8; 16];
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(no_follow())
        .open(path)?;
    let length = file.metadata()?.len();
    if length == 0 {
        return Ok(Found::New);
    }
    let read = file.read(&mut head)?;
    if read < 16 || &head != SQLITE_MAGIC {
        return Err(StoreError::NotOurs);
    }
    drop(file);
    let conn = Connection::open_with_flags(path, READ_FLAGS)?;
    conn.busy_timeout(BUSY)?;
    let app: i64 = conn.pragma_query_value(None, "application_id", |row| row.get(0))?;
    let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let tables: i64 = conn.query_row("SELECT count(*) FROM sqlite_master", [], |row| row.get(0))?;
    if app == 0 && version == 0 && tables == 0 {
        return Ok(Found::New);
    }
    if app != schema::APPLICATION_ID {
        return Err(StoreError::NotOurs);
    }
    Ok(Found::Ours { version })
}

fn configure(conn: &Connection) -> Result<(), StoreError> {
    conn.busy_timeout(BUSY)?;
    conn.pragma_update(None, "foreign_keys", true)?;
    Ok(())
}

impl Store {
    /// Opens the database `file` in `dir`, which `folders::prepare_private` made. Creates and
    /// migrates it if it is new. A file that is not ours, is damaged, is newer, is a link, or is
    /// owned by another user is an error, and is not changed. This never changes the folder.
    pub fn open(dir: &Path, file: &str) -> Result<Self, StoreError> {
        Self::open_with(dir, file, schema::MIGRATIONS, &mut |_| {})
    }

    /// [`Store::open`] with another list of migrations and a hook that runs between the steps of
    /// opening. For tests of upgrades and of files that change in the middle.
    ///
    /// Order, so that a file that we refuse is never changed: (1) links and owners are checked
    /// without following; (2) a new file is created with mode 0600 and `O_EXCL`; an old one is
    /// inspected through a read-only connection; (3) a read-write connection checks inside a
    /// transaction that is rolled back (application ID, version) and writes nothing; (4) only
    /// then WAL mode is set (SQLite cannot do that inside a transaction); (5) each migration
    /// repeats the check inside its own transaction. The race that is left: the file can still
    /// be replaced between (3) and (4), and then (4) sets the journal mode flag of that file
    /// (a header byte, not its data). Everything after (4) re-checks and changes nothing.
    pub fn open_with(
        dir: &Path,
        file: &str,
        migrations: &[&str],
        hook: &mut dyn FnMut(OpenStep),
    ) -> Result<Self, StoreError> {
        if file.is_empty() || file.contains('/') || file.starts_with('.') {
            return Err(StoreError::Io {
                what: "bad file name".to_owned(),
            });
        }
        // SQLITE_OPEN_NOFOLLOW refuses a link in ANY part of the path (on macOS /var is one), so
        // the folder is resolved once and the file is opened by its real path.
        let dir = fs::canonicalize(dir)?;
        let path = dir.join(file);
        for each in files_of(&path) {
            check_regular(&each, me())?;
        }
        let created = OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(no_follow())
            .mode(0o600)
            .open(&path);
        match created {
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                // A link would have failed `create_new` too: it is refused here.
                check_regular(&path, me())?;
                match inspect(&path)? {
                    Found::New => {}
                    Found::Ours { version } if version > migrations.len() as i64 => {
                        return Err(StoreError::Newer {
                            found: version,
                            supported: migrations.len() as i64,
                        });
                    }
                    Found::Ours { .. } => {}
                }
            }
            Err(error) => return Err(error.into()),
        }
        hook(OpenStep::AfterInspect);
        let mut writer = Connection::open_with_flags(&path, WRITE_FLAGS)?;
        configure(&writer)?;
        schema::verify(&mut writer, migrations)?;
        hook(OpenStep::BeforeWal);
        let mode: String = writer.query_row("PRAGMA journal_mode", [], |row| row.get(0))?;
        if !mode.eq_ignore_ascii_case("wal") {
            let mode: String = writer.query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))?;
            if !mode.eq_ignore_ascii_case("wal") {
                return Err(StoreError::Io {
                    what: "WAL mode is not available here".to_owned(),
                });
            }
        }
        schema::migrate_with(&mut writer, migrations)?;
        let store = Self {
            path,
            writer: Mutex::new(writer),
            readers: Mutex::new(Vec::new()),
            overlay: Mutex::new(None),
        };
        store.secure_files()?;
        Ok(store)
    }

    /// Sets `synchronous=FULL` and `fullfsync=ON` on the writer connection, so that a commit is
    /// on disk before it returns (also through a power failure; `fullfsync` makes macOS flush the
    /// drive's cache). Used by the outbox, never by the issue cache. Blocking.
    pub fn make_durable(&self) -> Result<(), StoreError> {
        let conn = self.writer.lock().unwrap_or_else(|p| p.into_inner());
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.pragma_update(None, "fullfsync", true)?;
        conn.pragma_update(None, "checkpoint_fullfsync", true)?;
        Ok(())
    }

    /// The value of `PRAGMA synchronous` on the writer connection (2 is FULL). For tests.
    pub fn synchronous_level(&self) -> Result<i64, StoreError> {
        let conn = self.writer.lock().unwrap_or_else(|p| p.into_inner());
        Ok(conn.pragma_query_value(None, "synchronous", |row| row.get(0))?)
    }

    /// Sets where the readers get the table of open changes (see `overlay.rs`).
    pub fn set_overlay(&self, source: crate::overlay::OverlaySource) {
        *self.overlay.lock().unwrap_or_else(|p| p.into_inner()) = Some(source);
    }

    /// The table of open changes, or `None`. Reads the outbox in its own transaction.
    pub fn overlay(&self) -> Option<crate::overlay::Overlay> {
        let source = self
            .overlay
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()?;
        source(self)
    }

    /// The path of the database file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Sets mode 0600 on the database, WAL and shared-memory files that exist. A link, or a file
    /// that is not a regular file owned by us, is an error and is not followed.
    pub fn secure_files(&self) -> Result<(), StoreError> {
        for file in files_of(&self.path) {
            secure_one(&file)?;
        }
        Ok(())
    }

    /// Runs `f` on the writer connection, inside one `IMMEDIATE` transaction. `f` returns `Ok` to
    /// commit and `Err` to roll back.
    pub fn write<R>(
        &self,
        f: impl FnOnce(&Transaction<'_>) -> Result<R, StoreError>,
    ) -> Result<R, StoreError> {
        self.write_within(None, f)
    }

    /// [`Store::write`] that gives up after `wait`, for a write that must never hold up a sync's
    /// save or wait long for it: it waits at most `wait` for the writer connection and for SQLite's
    /// lock. A timeout is [`StoreError::Io`] ("busy") and changes nothing.
    pub fn write_quick<R>(
        &self,
        wait: Duration,
        f: impl FnOnce(&Transaction<'_>) -> Result<R, StoreError>,
    ) -> Result<R, StoreError> {
        self.write_within(Some(wait), f)
    }

    fn write_within<R>(
        &self,
        wait: Option<Duration>,
        f: impl FnOnce(&Transaction<'_>) -> Result<R, StoreError>,
    ) -> Result<R, StoreError> {
        // Links are checked again before each write: the window for a swap is one transaction.
        for each in files_of(&self.path) {
            check_regular(&each, me())?;
        }
        let mut conn = match wait {
            None => self.writer.lock().unwrap_or_else(|p| p.into_inner()),
            Some(wait) => {
                let end = std::time::Instant::now() + wait;
                loop {
                    match self.writer.try_lock() {
                        Ok(conn) => break conn,
                        Err(std::sync::TryLockError::Poisoned(p)) => break p.into_inner(),
                        Err(std::sync::TryLockError::WouldBlock) => {
                            if std::time::Instant::now() >= end {
                                return Err(StoreError::Io {
                                    what: "the database is busy".to_owned(),
                                });
                            }
                            std::thread::sleep(Duration::from_millis(5));
                        }
                    }
                }
            }
        };
        if let Some(wait) = wait {
            conn.busy_timeout(wait)?;
        }
        let result: Result<R, StoreError> = (|| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let value = f(&tx)?;
            tx.commit()?;
            Ok(value)
        })();
        if wait.is_some() {
            let _ = conn.busy_timeout(BUSY);
        }
        drop(conn);
        let value = result?;
        // The data is committed. The files were made with mode 0600 and SQLite gives the WAL and
        // shared-memory files the same mode, so a failed chmod here must not turn a commit into
        // a reported failure.
        let _ = self.secure_files();
        Ok(value)
    }

    /// Runs `f` on a read-only connection, in one read transaction, so every query in `f` sees
    /// the same data. It never waits for a write to finish.
    pub fn read<R>(
        &self,
        f: impl FnOnce(&Transaction<'_>) -> Result<R, StoreError>,
    ) -> Result<R, StoreError> {
        let pooled = self.readers.lock().unwrap_or_else(|p| p.into_inner()).pop();
        let mut conn = match pooled {
            Some(conn) => conn,
            None => {
                let conn = Connection::open_with_flags(&self.path, READ_FLAGS)?;
                configure(&conn)?;
                conn.pragma_update(None, "query_only", true)?;
                conn
            }
        };
        let result = (|| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Deferred)?;
            f(&tx)
        })();
        let mut pool = self.readers.lock().unwrap_or_else(|p| p.into_inner());
        if pool.len() < KEEP_READERS {
            pool.push(conn);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_application_id_is_the_text_proj() {
        assert_eq!(schema::APPLICATION_ID, 1_886_547_818);
        assert_eq!(&schema::APPLICATION_ID.to_be_bytes()[4..], b"proj");
    }
}
