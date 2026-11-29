//! The SQLite store: one file for each site.
//!
//! - One writer connection, behind a mutex, and read connections that can only read (`query_only`
//!   and `SQLITE_OPEN_READ_ONLY`). WAL mode lets a read go on while a write is open.
//! - A database that is not ours, is damaged or is newer than this code is a clear error. The file
//!   is **never deleted, overwritten or changed**: it is inspected through a read-only connection
//!   first. (A rebuild is a later story and only when the user asks.)
//! - The folder has mode 0700 and the database, WAL and shared-memory files 0600.
//! - This module makes no network requests. Blocking: call it inside `blocking(...)`.

pub mod name;
pub mod read;
pub mod save;
pub mod schema;

use std::fs::{self, OpenOptions};
use std::io::Read;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};

/// How long a connection waits for a lock before it gives up.
const BUSY: Duration = Duration::from_secs(5);
/// Read connections kept for reuse.
const KEEP_READERS: usize = 4;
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

/// An open store.
pub struct Store {
    path: PathBuf,
    writer: Mutex<Connection>,
    readers: Mutex<Vec<Connection>>,
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Store").finish_non_exhaustive()
    }
}

fn set_mode(path: &Path, mode: u32) -> Result<(), StoreError> {
    let current = fs::metadata(path)?.permissions().mode() & 0o777;
    if current != mode {
        fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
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
    let mut file = fs::File::open(path)?;
    let length = file.metadata()?.len();
    if length == 0 {
        return Ok(Found::New);
    }
    let read = file.read(&mut head)?;
    if read < 16 || &head != SQLITE_MAGIC {
        return Err(StoreError::NotOurs);
    }
    drop(file);
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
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
    /// Opens the database `file` in `dir`, which `folders::prepare` made. Creates and migrates
    /// it if it is new. A file that is not ours, is damaged or is newer is an error, and is not
    /// changed.
    pub fn open(dir: &Path, file: &str) -> Result<Self, StoreError> {
        Self::open_with(dir, file, schema::MIGRATIONS)
    }

    /// [`Store::open`] with another list of migrations. For tests of upgrades.
    pub fn open_with(dir: &Path, file: &str, migrations: &[&str]) -> Result<Self, StoreError> {
        if file.is_empty() || file.contains('/') || file.starts_with('.') {
            return Err(StoreError::Io {
                what: "bad file name".to_owned(),
            });
        }
        set_mode(dir, 0o700)?;
        let path = dir.join(file);
        let created = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path);
        match created {
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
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
        let mut writer = Connection::open_with_flags(
            &path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        configure(&writer)?;
        let mode: String = writer.query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))?;
        if !mode.eq_ignore_ascii_case("wal") {
            return Err(StoreError::Io {
                what: "WAL mode is not available here".to_owned(),
            });
        }
        schema::migrate_with(&mut writer, migrations)?;
        let store = Self {
            path,
            writer: Mutex::new(writer),
            readers: Mutex::new(Vec::new()),
        };
        store.secure_files()?;
        Ok(store)
    }

    /// The path of the database file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Sets mode 0600 on the database, WAL and shared-memory files that exist.
    pub fn secure_files(&self) -> Result<(), StoreError> {
        for file in files_of(&self.path) {
            match set_mode(&file, 0o600) {
                Ok(()) => {}
                Err(StoreError::Io { what }) if what == "entity not found" => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    /// Runs `f` on the writer connection, inside one `IMMEDIATE` transaction. `f` returns `Ok` to
    /// commit and `Err` to roll back.
    pub fn write<R>(
        &self,
        f: impl FnOnce(&Transaction<'_>) -> Result<R, StoreError>,
    ) -> Result<R, StoreError> {
        let mut conn = self.writer.lock().unwrap_or_else(|p| p.into_inner());
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let value = f(&tx)?;
        tx.commit()?;
        drop(conn);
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
                let conn = Connection::open_with_flags(
                    &self.path,
                    OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
                )?;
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
