//! The fake token and the seam around the keychain.
//!
//! The packaged app uses [`Keychain`], the real macOS keychain. Tests use a
//! fake store and never create a [`Keychain`]. The only token is
//! [`FAKE_TOKEN`]. It never goes in an error, in `Debug` output, in SQLite or
//! in NSH `Storage`, and TSX never sees it.

use nsh_core::prelude::*;

/// The keychain service name for this probe. Never the real app's name.
pub const SERVICE: &str = "com.boluatx.proji.probe.packaged";
/// The one account name this probe uses.
pub const ACCOUNT: &str = "probe-fake-token";
/// An obviously fake token. It protects nothing.
pub const FAKE_TOKEN: &str = "FAKE-proji-probe-token-0000-not-a-secret";

/// Why a keychain call failed. It carries no text from the system, because
/// that text could hold the secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultError {
    /// There is no keychain store.
    Unavailable,
    /// The system refused access, for example after a denied prompt.
    Denied,
    /// Any other failure.
    Failed,
}

impl std::fmt::Display for VaultError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            VaultError::Unavailable => "keychain unavailable",
            VaultError::Denied => "keychain access denied",
            VaultError::Failed => "keychain call failed",
        })
    }
}

impl std::error::Error for VaultError {}

/// The calls the probe needs from a credential store. Each call names the
/// exact service and account.
pub trait CredentialStore {
    /// Saves `secret`, replacing an entry with the same service and account.
    fn set(&self, service: &str, account: &str, secret: &str) -> Result<(), VaultError>;
    /// Reads the entry. `None` means there is none.
    fn get(&self, service: &str, account: &str) -> Result<Option<String>, VaultError>;
    /// Deletes the entry. Returns false if there was none.
    fn delete(&self, service: &str, account: &str) -> Result<bool, VaultError>;
}

/// The real macOS keychain, through the `keyring` crate.
pub struct Keychain;

fn map_error(error: keyring::Error) -> VaultError {
    match error {
        keyring::Error::NoDefaultStore => VaultError::Unavailable,
        keyring::Error::NoStorageAccess(_) => VaultError::Denied,
        _ => VaultError::Failed,
    }
}

impl CredentialStore for Keychain {
    fn set(&self, service: &str, account: &str, secret: &str) -> Result<(), VaultError> {
        keyring::Entry::new(service, account)
            .and_then(|entry| entry.set_password(secret))
            .map_err(map_error)
    }

    fn get(&self, service: &str, account: &str) -> Result<Option<String>, VaultError> {
        let entry = keyring::Entry::new(service, account).map_err(map_error)?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(map_error(error)),
        }
    }

    fn delete(&self, service: &str, account: &str) -> Result<bool, VaultError> {
        let entry = keyring::Entry::new(service, account).map_err(map_error)?;
        match entry.delete_credential() {
            Ok(()) => Ok(true),
            Err(keyring::Error::NoEntry) => Ok(false),
            Err(error) => Err(map_error(error)),
        }
    }
}

/// What the keychain holds for the probe's entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum TokenState {
    /// The entry exists and holds the fake token.
    Matches,
    /// The entry exists and holds something else.
    Different,
    /// There is no entry.
    Missing,
}

/// Saves the fake token under the probe's service and account.
pub fn save_token(store: &dyn CredentialStore) -> Result<(), VaultError> {
    store.set(SERVICE, ACCOUNT, FAKE_TOKEN)
}

/// Compares the entry with the fake token. The token never leaves this
/// function.
pub fn check_token(store: &dyn CredentialStore) -> Result<TokenState, VaultError> {
    Ok(match store.get(SERVICE, ACCOUNT)? {
        None => TokenState::Missing,
        Some(secret) if secret == FAKE_TOKEN => TokenState::Matches,
        Some(_) => TokenState::Different,
    })
}

/// Deletes the exact entry. It never searches for other entries.
pub fn clean_token(store: &dyn CredentialStore) -> Result<bool, VaultError> {
    store.delete(SERVICE, ACCOUNT)
}

#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    /// An in-memory store. It records every call.
    #[derive(Default)]
    pub struct Memory {
        pub entries: Mutex<HashMap<(String, String), String>>,
        pub calls: Mutex<Vec<(String, String, String)>>,
        pub fail_with: Mutex<Option<VaultError>>,
    }

    impl Memory {
        fn record(&self, call: &str, service: &str, account: &str) -> Result<(), VaultError> {
            self.calls
                .lock()
                .unwrap()
                .push((call.into(), service.into(), account.into()));
            match *self.fail_with.lock().unwrap() {
                Some(error) => Err(error),
                None => Ok(()),
            }
        }
    }

    impl CredentialStore for Memory {
        fn set(&self, service: &str, account: &str, secret: &str) -> Result<(), VaultError> {
            self.record("set", service, account)?;
            self.entries
                .lock()
                .unwrap()
                .insert((service.into(), account.into()), secret.into());
            Ok(())
        }

        fn get(&self, service: &str, account: &str) -> Result<Option<String>, VaultError> {
            self.record("get", service, account)?;
            Ok(self
                .entries
                .lock()
                .unwrap()
                .get(&(service.to_owned(), account.to_owned()))
                .cloned())
        }

        fn delete(&self, service: &str, account: &str) -> Result<bool, VaultError> {
            self.record("delete", service, account)?;
            Ok(self
                .entries
                .lock()
                .unwrap()
                .remove(&(service.to_owned(), account.to_owned()))
                .is_some())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::Memory;
    use super::*;

    fn other_entries() -> Vec<(&'static str, &'static str)> {
        vec![
            ("com.boluatx.proji", "probe-fake-token"),
            (SERVICE, "another-account"),
            ("com.boluatx.proji.probe.packaged.other", ACCOUNT),
            ("com.boluatx.proji.probe", ACCOUNT),
        ]
    }

    #[test]
    fn missing_then_saved_then_matching() {
        let store = Memory::default();
        assert_eq!(check_token(&store).unwrap(), TokenState::Missing);
        save_token(&store).unwrap();
        assert_eq!(check_token(&store).unwrap(), TokenState::Matches);
    }

    #[test]
    fn a_different_secret_is_reported_as_different() {
        let store = Memory::default();
        store.set(SERVICE, ACCOUNT, "something else").unwrap();
        assert_eq!(check_token(&store).unwrap(), TokenState::Different);
    }

    #[test]
    fn cleanup_removes_only_the_exact_entry() {
        let store = Memory::default();
        for (service, account) in other_entries() {
            store.set(service, account, "other secret").unwrap();
        }
        save_token(&store).unwrap();
        store.calls.lock().unwrap().clear();

        assert!(clean_token(&store).unwrap());
        assert!(
            !clean_token(&store).unwrap(),
            "a second cleanup finds nothing"
        );

        // One delete call each, always with the exact service and account.
        let calls = store.calls.lock().unwrap().clone();
        assert_eq!(calls.len(), 2);
        for (call, service, account) in calls {
            assert_eq!(
                (call.as_str(), service.as_str(), account.as_str()),
                ("delete", SERVICE, ACCOUNT)
            );
        }
        let entries = store.entries.lock().unwrap();
        assert_eq!(entries.len(), other_entries().len());
        for (service, account) in other_entries() {
            assert!(entries.contains_key(&(service.to_owned(), account.to_owned())));
        }
    }

    #[test]
    fn the_probe_never_uses_the_real_apps_names() {
        assert_ne!(SERVICE, "com.boluatx.proji");
        assert_eq!(SERVICE, "com.boluatx.proji.probe.packaged");
    }

    #[test]
    fn errors_and_debug_output_never_hold_the_token() {
        let store = Memory::default();
        save_token(&store).unwrap();
        let mut text = String::new();
        for error in [
            VaultError::Unavailable,
            VaultError::Denied,
            VaultError::Failed,
        ] {
            *store.fail_with.lock().unwrap() = Some(error);
            for result in [
                save_token(&store).map(|_| ()),
                check_token(&store).map(|_| ()),
                clean_token(&store).map(|_| ()),
            ] {
                let failure = result.unwrap_err();
                text.push_str(&format!("{failure} {failure:?}"));
            }
        }
        *store.fail_with.lock().unwrap() = None;
        text.push_str(&format!("{:?}", check_token(&store)));
        text.push_str(&format!("{:?}", TokenState::Matches));
        assert!(!text.contains(FAKE_TOKEN));
        assert!(!text.contains("FAKE"));
    }

    #[test]
    fn a_failing_store_is_an_error_not_missing() {
        let store = Memory::default();
        *store.fail_with.lock().unwrap() = Some(VaultError::Denied);
        assert_eq!(check_token(&store).unwrap_err(), VaultError::Denied);
    }
}
