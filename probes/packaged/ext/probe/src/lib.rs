//! The packaged-app probe's Rust side: data folders, SQLite and the keychain.
//!
//! The probe is test code. It must never ship in the normal app.

mod session;
mod store;
mod vault;

use nsh_core::prelude::*;

pub use vault::TokenState;

/// Change this text, then package again, to prove that a new build runs.
const BUILD: &str = "rust-build-1";

#[native_module("probe")]
fn native(registry: &mut Registry) {
    registry.module::<Probe>();
}

/// The data and config folders the probe uses.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct Folders {
    /// The folder that holds the SQLite file.
    pub data_dir: String,
    /// The settings folder.
    pub config_dir: String,
}

/// The probe's calls. Each call that touches a folder or the keychain is
/// async and runs its work in `blocking`. Errors are short and never hold
/// the fake token.
#[module]
pub struct Probe;

fn joined<T, E>(result: Result<Result<T, String>, E>) -> Result<T, String> {
    result.map_err(|_| "the task stopped".to_owned())?
}

/// Runs a keychain call, but only if both folders are set and usable. The
/// probe refuses to touch anything otherwise.
fn guarded<T>(call: impl FnOnce() -> Result<T, vault::VaultError>) -> Result<T, String> {
    session::resolve_system()?;
    call().map_err(|error| error.to_string())
}

#[module]
impl Probe {
    /// The build marker of the Rust side.
    pub fn build() -> String {
        BUILD.to_owned()
    }

    /// Checks both folders and creates them if needed. Fails if a variable is
    /// missing or its folder cannot be used.
    pub async fn folders() -> Result<Folders, String> {
        let dirs = joined(blocking(session::resolve_system).await)?;
        Ok(Folders {
            data_dir: dirs.data.display().to_string(),
            config_dir: dirs.config.display().to_string(),
        })
    }

    /// Saves `value` in SQLite, in the data folder.
    pub async fn save_value(value: String) -> Result<(), String> {
        joined(
            blocking(move || {
                let dirs = session::resolve_system()?;
                session::save_value(&dirs, &value)
            })
            .await,
        )
    }

    /// Reads the saved value, or null if there is none.
    pub async fn read_value() -> Result<Option<String>, String> {
        joined(
            blocking(|| {
                let dirs = session::resolve_system()?;
                session::read_value(&dirs)
            })
            .await,
        )
    }

    /// Saves the fake token in the real keychain.
    pub async fn save_token() -> Result<(), String> {
        joined(blocking(|| guarded(|| vault::save_token(&vault::Keychain))).await)
    }

    /// Says whether the real keychain holds the fake token.
    pub async fn check_token() -> Result<TokenState, String> {
        joined(blocking(|| guarded(|| vault::check_token(&vault::Keychain))).await)
    }

    /// Deletes the probe's own keychain entry. Returns false if there was none.
    pub async fn clean_token() -> Result<bool, String> {
        joined(blocking(|| guarded(|| vault::clean_token(&vault::Keychain))).await)
    }
}
