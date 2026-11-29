//! The probe's folders and the operations on them.
//!
//! The probe never uses the normal data folder. It refuses to save or read
//! unless both `PROJI_DATA_DIR` and `PROJI_CONFIG_DIR` are set and usable.

use std::path::{Path, PathBuf};

use jira::folders::{self, Env, Kind};

use crate::store;

/// The probe's two folders. Both come from environment variables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dirs {
    /// The folder for the database.
    pub data: PathBuf,
    /// The folder for settings. The probe only checks that it is usable.
    pub config: PathBuf,
}

fn locate(kind: Kind, env: Env, home: Option<&Path>) -> Result<folders::Located, String> {
    let located = folders::locate(kind, env, home).map_err(|error| error.to_string())?;
    if !located.overridden {
        return Err(format!(
            "{} is not set. The probe never uses the normal folder.",
            kind.var()
        ));
    }
    Ok(located)
}

/// Finds and prepares both folders, or says why it cannot. It decides on both
/// variables before it creates any folder.
pub fn resolve(env: Env, home: Option<&Path>) -> Result<Dirs, String> {
    let data = locate(Kind::Data, env, home)?;
    let config = locate(Kind::Config, env, home)?;
    Ok(Dirs {
        data: folders::prepare(&data).map_err(|error| error.to_string())?,
        config: folders::prepare(&config).map_err(|error| error.to_string())?,
    })
}

/// [`resolve`] with the real environment.
pub fn resolve_system() -> Result<Dirs, String> {
    let home = std::env::home_dir();
    resolve(&|name| std::env::var_os(name), home.as_deref())
}

/// Saves `value` in the database in the data folder.
pub fn save_value(dirs: &Dirs, value: &str) -> Result<(), String> {
    let connection = store::open(&dirs.data.join(store::FILE_NAME))?;
    store::set(&connection, value)
}

/// Reads the saved value from the data folder.
pub fn read_value(dirs: &Dirs) -> Result<Option<String>, String> {
    let connection = store::open(&dirs.data.join(store::FILE_NAME))?;
    store::get(&connection)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::{self, FAKE_TOKEN, fake::Memory};
    use std::ffi::OsString;
    use std::fs;

    fn env_for(
        data: Option<&Path>,
        config: Option<&Path>,
    ) -> impl Fn(&str) -> Option<OsString> + use<> {
        let data = data.map(|path| path.as_os_str().to_owned());
        let config = config.map(|path| path.as_os_str().to_owned());
        move |name| match name {
            folders::DATA_VAR => data.clone(),
            folders::CONFIG_VAR => config.clone(),
            _ => None,
        }
    }

    fn dirs_in(temp: &Path) -> Dirs {
        let env = env_for(Some(&temp.join("data")), Some(&temp.join("config")));
        resolve(&env, None).unwrap()
    }

    #[test]
    fn a_saved_value_survives_closing_and_reopening() {
        let temp = tempfile::tempdir().unwrap();
        let dirs = dirs_in(temp.path());
        assert_eq!(read_value(&dirs).unwrap(), None);
        save_value(&dirs, "first").unwrap();
        assert_eq!(read_value(&dirs).unwrap().as_deref(), Some("first"));
        save_value(&dirs, "second").unwrap();
        // Each call opens and drops its own connection, so this is a reopen.
        assert_eq!(read_value(&dirs).unwrap().as_deref(), Some("second"));
        // A new `Dirs` for the same folders sees it too, as after a restart.
        let again = dirs_in(temp.path());
        assert_eq!(read_value(&again).unwrap().as_deref(), Some("second"));
    }

    #[test]
    fn both_variables_are_required() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("home");
        fs::create_dir(&home).unwrap();
        let data = temp.path().join("data");
        let config = temp.path().join("config");
        for env in [
            env_for(None, None),
            env_for(Some(&data), None),
            env_for(None, Some(&config)),
        ] {
            let error = resolve(&env, Some(&home)).unwrap_err();
            assert!(error.contains("never uses the normal folder"), "{error}");
        }
        assert_eq!(fs::read_dir(&home).unwrap().count(), 0);
        assert!(!data.exists() && !config.exists());
    }

    #[test]
    fn a_bad_folder_is_an_error_and_nothing_falls_back() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("home");
        fs::create_dir(&home).unwrap();
        let file = temp.path().join("file");
        fs::write(&file, b"x").unwrap();
        let config = temp.path().join("config");
        let env = env_for(Some(&file), Some(&config));
        assert!(resolve(&env, Some(&home)).is_err());
        assert_eq!(fs::read_dir(&home).unwrap().count(), 0);
    }

    #[test]
    fn the_token_is_in_neither_the_database_nor_any_error_text() {
        let temp = tempfile::tempdir().unwrap();
        let dirs = dirs_in(temp.path());
        let vault = Memory::default();

        vault::save_token(&vault).unwrap();
        save_value(&dirs, "plain value").unwrap();
        assert_eq!(
            vault::check_token(&vault).unwrap(),
            vault::TokenState::Matches
        );

        // The database, its journal and its WAL file hold no token.
        for entry in fs::read_dir(&dirs.data).unwrap() {
            let bytes = fs::read(entry.unwrap().path()).unwrap();
            assert!(
                !bytes
                    .windows(FAKE_TOKEN.len())
                    .any(|window| window == FAKE_TOKEN.as_bytes())
            );
        }

        // Error text and `Debug` output hold none either.
        let mut text = format!("{dirs:?} {:?}", read_value(&dirs));
        text.push_str(&resolve(&env_for(None, None), None).unwrap_err());
        text.push_str(
            &read_value(&Dirs {
                data: temp.path().join("missing"),
                config: dirs.config.clone(),
            })
            .unwrap_err(),
        );
        assert!(!text.contains(FAKE_TOKEN));
    }
}
