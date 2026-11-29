//! The macOS keychain, behind a trait.
//!
//! [`SystemKeychain`] is the real keychain. **It has never been run.** The user
//! reported on 2026-11-29 that story 1.3 (the packaged-app probe, with its own
//! keychain code) is okay, with no notes for each step. That does not cover this
//! type. No automated test may call it. Every test uses a fake that implements [`Keychain`].
//! `SystemKeychain` is only built in `setup.rs`, and `tests/keychain_guard.rs`
//! fails if any other file names it. Only reading is needed now: saving comes
//! in story 6.3.

use crate::folders::APP_ID;
use crate::secret::Secret;

/// The keychain service name. It is the bundle ID, which never changes.
pub const SERVICE: &str = APP_ID;

/// Why a keychain read failed. It holds no text from the system, because that
/// text could hold a secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeychainError {
    /// There is no keychain store.
    Unavailable,
    /// The system refused access, for example after a denied prompt.
    Denied,
    /// Any other failure.
    Failed,
}

/// What proji needs from a keychain.
pub trait Keychain: Send + Sync {
    /// Reads the entry. `None` means there is no entry.
    fn get(&self, service: &str, account: &str) -> Result<Option<Secret>, KeychainError>;
}

/// The account name of the token: the email and the site host, as `email@host`.
pub fn account_name(site_host: &str, email: &str) -> String {
    format!("{email}@{site_host}")
}

/// The real keychain, through the `keyring` crate. Untested: see the module
/// docs.
pub struct SystemKeychain;

impl Keychain for SystemKeychain {
    fn get(&self, service: &str, account: &str) -> Result<Option<Secret>, KeychainError> {
        let entry = keyring::Entry::new(service, account).map_err(map_error)?;
        match entry.get_password() {
            Ok(value) => Ok(Some(Secret::new(value))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(map_error(error)),
        }
    }
}

fn map_error(error: keyring::Error) -> KeychainError {
    match error {
        keyring::Error::NoDefaultStore => KeychainError::Unavailable,
        keyring::Error::NoStorageAccess(_) => KeychainError::Denied,
        _ => KeychainError::Failed,
    }
}
