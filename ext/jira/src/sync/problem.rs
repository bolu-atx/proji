//! The text of every store and sync problem. Rust writes it, so TSX has no logic.
//!
//! The text names settings and kinds of problems. It never holds a token, an email, a path,
//! a value from a reply or data from the database.

use crate::problem::{self, Scope};
use crate::report::{Problem, ProblemCode};
use crate::store::StoreError;
use crate::sync::{SyncError, Where};

fn make(code: ProblemCode, title: &str, fix: &str) -> Problem {
    Problem {
        code,
        title: title.to_owned(),
        fix: fix.to_owned(),
        setting: None,
        project: None,
    }
}

/// A problem with the database file or the data folder.
pub fn store(error: &StoreError) -> Problem {
    match error {
        StoreError::NotOurs => make(
            ProblemCode::StoreNotOurs,
            "The database file is not a proji database",
            "proji left the file as it is. Move it away, or choose another data folder with PROJI_DATA_DIR.",
        ),
        StoreError::Damaged => make(
            ProblemCode::StoreDamaged,
            "The database cannot be read",
            "proji left the file as it is. Restore it from a backup, or move it away so that proji can sync again.",
        ),
        StoreError::Newer { .. } => make(
            ProblemCode::StoreNewer,
            "The database is from a newer proji",
            "Update proji. The file was left as it is.",
        ),
        StoreError::Unsafe { .. } => make(
            ProblemCode::StoreUnsafe,
            "A database file is not safe to use",
            "proji did not use or change it. A database file must be a regular file that you own, not a link. Move it away, or choose another data folder with PROJI_DATA_DIR.",
        ),
        StoreError::BadData { .. } => make(
            ProblemCode::SyncBadData,
            "Jira sent data that proji will not save",
            "Nothing was saved. Try again. If it stays, report it as a bug.",
        ),
        StoreError::AccountMismatch => sync(&SyncError::AccountChanged),
        StoreError::Cancelled => sync(&SyncError::Stopped),
        StoreError::Io { .. } | StoreError::Sqlite { .. } | StoreError::Injected(_) => make(
            ProblemCode::StoreFailed,
            "The database could not be used",
            "Nothing was saved. Check that the data folder has free space and can be written, then sync again.",
        ),
    }
}

/// A problem with the data folder (see `folders.rs`).
pub fn folder(error: &crate::folders::FolderError) -> Problem {
    let mut found = make(
        ProblemCode::StoreFolder,
        "The data folder cannot be used",
        "Fix the data folder, or unset PROJI_DATA_DIR.",
    );
    found.fix = format!("Fix the data folder. {error}.");
    found.setting = Some(crate::folders::Kind::Data.var().to_owned());
    found
}

/// A sync is already running.
pub fn already_running() -> Problem {
    make(
        ProblemCode::SyncRunning,
        "A sync is already running",
        "Wait for it to finish. proji runs one sync at a time for each database.",
    )
}

/// Jira asked proji to slow down. `again` is the time (ready to read) when proji tries again, if
/// it is known.
pub fn rate_limited(again: Option<&str>) -> Problem {
    let fix = match again {
        Some(time) => format!(
            "Jira asked proji to slow down. proji tries again at {time}. Nothing was saved."
        ),
        None => "Jira asked proji to slow down. proji tries again after a short wait. Nothing was saved."
            .to_owned(),
    };
    make(ProblemCode::RateLimited, "Jira asks proji to wait", &fix)
}

/// Why a sync saved nothing.
pub fn sync(error: &SyncError) -> Problem {
    match error {
        SyncError::Setup(found) => (**found).clone(),
        SyncError::Api(error, Where::Account) | SyncError::Api(error, Where::Lookup) => {
            problem::api(*error, Scope::Account)
        }
        SyncError::Api(error, Where::Project(key) | Where::Search(key)) => {
            problem::api(*error, Scope::Project(key))
        }
        SyncError::AccountChanged => make(
            ProblemCode::AccountChanged,
            "The token belongs to another Jira account",
            "Use the token of the account whose issues are saved here. proji never mixes the data of two accounts. Nothing was saved.",
        ),
        SyncError::SettingsChanged => make(
            ProblemCode::SettingsChanged,
            "The site changed after proji started",
            "Restart proji, so that it opens the data of the new site. Nothing was saved.",
        ),
        SyncError::BadParent => make(
            ProblemCode::SyncBadData,
            "Jira sent a parent that proji cannot read",
            "Nothing was saved. Try again. If it stays, report it as a bug.",
        ),
        SyncError::LookupFailed(_) => make(
            ProblemCode::SyncLookupFailed,
            "Some issues could not be looked up",
            "Nothing was saved. Check your network and sync again.",
        ),
        SyncError::ChainTooDeep => make(
            ProblemCode::SyncChainTooDeep,
            "The parent chain is too long",
            "Nothing was saved. proji follows at most 50 levels of parents. Report this as a bug.",
        ),
        SyncError::TooSlow => make(
            ProblemCode::SyncTooSlow,
            "Reading the issues took too long",
            "Nothing was saved. The 90-day window moved while proji read one project. Try again with a faster connection.",
        ),
        SyncError::Store(error) => store(error),
        SyncError::Stopped => make(
            ProblemCode::SyncStopped,
            "The sync was stopped",
            "Nothing was saved. Start it again when you want.",
        ),
    }
}
