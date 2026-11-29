//! Where proji keeps its data and configuration.
//!
//! `PROJI_DATA_DIR` and `PROJI_CONFIG_DIR` choose the folders. The Rust `dirs`
//! crate ignores `XDG_*` on macOS, so tests and probes need these variables.
//!
//! If a variable is set but its folder cannot be used, the caller gets an
//! error. The code never falls back to the normal folder. When a variable is
//! not set, the normal macOS folder for `com.boluatx.proji` is used.
//!
//! [`locate`] only decides and creates nothing. [`prepare`] creates the folder
//! and checks that it is writable. Callers pass the environment in as a
//! function, so tests do not change the process environment.

use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The bundle ID. Saved data can depend on it, so it never changes.
pub const APP_ID: &str = "com.boluatx.proji";
/// The variable that chooses the data folder.
pub const DATA_VAR: &str = "PROJI_DATA_DIR";
/// The variable that chooses the configuration folder.
pub const CONFIG_VAR: &str = "PROJI_CONFIG_DIR";

/// Reads an environment variable. `None` means it is not set.
pub type Env<'a> = &'a dyn Fn(&str) -> Option<OsString>;

/// Which folder to find.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The folder for the database and other saved data.
    Data,
    /// The folder for settings.
    Config,
}

impl Kind {
    /// The variable that overrides this folder.
    pub fn var(self) -> &'static str {
        match self {
            Kind::Data => DATA_VAR,
            Kind::Config => CONFIG_VAR,
        }
    }
}

/// A folder that [`locate`] chose. Nothing has been created yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    /// The absolute path.
    pub path: PathBuf,
    /// True if an environment variable chose it, false for the normal folder.
    pub overridden: bool,
}

/// Why a folder cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderError {
    /// The variable is set to an empty value.
    Empty {
        /// The variable.
        var: &'static str,
    },
    /// The variable is not an absolute path.
    Relative {
        /// The variable.
        var: &'static str,
        /// Its value.
        path: PathBuf,
    },
    /// The path exists and is not a folder.
    NotADirectory {
        /// The path.
        path: PathBuf,
    },
    /// The folder cannot be created.
    Create {
        /// The path.
        path: PathBuf,
        /// What the system said.
        reason: String,
    },
    /// The folder exists, but proji cannot write to it.
    NotWritable {
        /// The path.
        path: PathBuf,
        /// What the system said.
        reason: String,
    },
    /// A folder that was chosen with a variable is not safe: another user owns it, or the group
    /// or others can write to it. proji does not change it, and does not use it.
    Unsafe {
        /// The path.
        path: PathBuf,
        /// Why.
        reason: String,
    },
    /// No variable is set and the home folder is unknown.
    NoHome,
}

impl fmt::Display for FolderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FolderError::Empty { var } => write!(f, "{var} is set but empty"),
            FolderError::Relative { var, path } => {
                write!(f, "{var} must be an absolute path, got {}", path.display())
            }
            FolderError::NotADirectory { path } => {
                write!(f, "{} exists and is not a folder", path.display())
            }
            FolderError::Create { path, reason } => {
                write!(f, "cannot create {}: {reason}", path.display())
            }
            FolderError::NotWritable { path, reason } => {
                write!(f, "cannot write to {}: {reason}", path.display())
            }
            FolderError::Unsafe { path, reason } => {
                write!(f, "{} is not safe to use: {reason}", path.display())
            }
            FolderError::NoHome => write!(f, "the home folder is unknown"),
        }
    }
}

impl std::error::Error for FolderError {}

/// The normal macOS folder for proji, under `home`. Creates nothing.
fn normal_folder(home: &Path) -> PathBuf {
    home.join("Library")
        .join("Application Support")
        .join(APP_ID)
}

/// Decides which folder to use. Creates nothing.
///
/// A set variable must be a non-empty absolute path, and the path must not be
/// an existing file. Any other case is an error: the normal folder is used
/// only when the variable is not set.
pub fn locate(kind: Kind, env: Env, home: Option<&Path>) -> Result<Located, FolderError> {
    let var = kind.var();
    match env(var) {
        Some(value) if value.is_empty() => Err(FolderError::Empty { var }),
        Some(value) => {
            let path = PathBuf::from(value);
            if !path.is_absolute() {
                return Err(FolderError::Relative { var, path });
            }
            if path.exists() && !path.is_dir() {
                return Err(FolderError::NotADirectory { path });
            }
            Ok(Located {
                path,
                overridden: true,
            })
        }
        None => {
            let home = home.ok_or(FolderError::NoHome)?;
            Ok(Located {
                path: normal_folder(home),
                overridden: false,
            })
        }
    }
}

/// [`locate`] with the real environment and the real home folder.
pub fn locate_system(kind: Kind) -> Result<Located, FolderError> {
    let home = std::env::home_dir();
    locate(kind, &|name| std::env::var_os(name), home.as_deref())
}

/// Creates the folder if needed and checks that proji can write to it.
pub fn prepare(located: &Located) -> Result<PathBuf, FolderError> {
    let path = &located.path;
    fs::create_dir_all(path).map_err(|error| {
        if path.exists() && !path.is_dir() {
            FolderError::NotADirectory { path: path.clone() }
        } else {
            FolderError::Create {
                path: path.clone(),
                reason: reason(&error),
            }
        }
    })?;
    // A scratch file proves that writing works. A read-only mode bit alone
    // does not, for example on a full or locked volume.
    let scratch = path.join(format!(".proji-write-check-{}", std::process::id()));
    fs::write(&scratch, b"").map_err(|error| FolderError::NotWritable {
        path: path.clone(),
        reason: reason(&error),
    })?;
    // The check passed. A failed cleanup does not make the folder unusable.
    let _ = fs::remove_file(&scratch);
    Ok(path.clone())
}

/// [`prepare`] for the folder of the issue database, which must be private.
///
/// - The normal folder (`overridden` is false) is proji's own: it is created and set to mode 0700.
/// - A folder chosen with a variable that does not exist yet is created by [`prepare`] and its
///   last part is set to 0700. Its parents keep their default mode.
/// - A chosen folder that already exists is **never changed**. Its mode stays as it is. It is
///   refused if another user owns it, or if the group or others can write to it (they could swap
///   the database files). A folder with mode 0755 is fine: it is only readable. The files in it
///   are 0600 anyway.
///
/// The check of an existing folder comes first, so a refused folder is not even written to. The
/// race that is left: the folder can change between the check and the use.
pub fn prepare_private(located: &Located) -> Result<PathBuf, FolderError> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let existed = fs::metadata(&located.path).ok();
    if located.overridden
        && let Some(meta) = &existed
        && meta.is_dir()
    {
        let owner = rustix::process::geteuid().as_raw();
        let unsafe_folder = |reason: &str| FolderError::Unsafe {
            path: located.path.clone(),
            reason: reason.to_owned(),
        };
        if meta.uid() != owner {
            return Err(unsafe_folder("another user owns it"));
        }
        if meta.permissions().mode() & 0o022 != 0 {
            return Err(unsafe_folder("the group or others can write to it"));
        }
    }
    let path = prepare(located)?;
    if !located.overridden || existed.is_none() {
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).map_err(|error| {
            FolderError::NotWritable {
                path: path.clone(),
                reason: reason(&error),
            }
        })?;
    }
    Ok(path)
}

fn reason(error: &io::Error) -> String {
    error.kind().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::os::unix::fs::PermissionsExt;

    fn env_of<'a>(vars: &'a [(&str, OsString)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        let map: HashMap<String, OsString> = vars
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.clone()))
            .collect();
        move |name| map.get(name).cloned()
    }

    fn located_at(path: &Path) -> Located {
        Located {
            path: path.to_owned(),
            overridden: true,
        }
    }

    #[test]
    fn an_absolute_variable_wins_for_each_kind() {
        let vars = [
            (DATA_VAR, OsString::from("/tmp/proji-data")),
            (CONFIG_VAR, OsString::from("/tmp/proji-config")),
        ];
        let env = env_of(&vars);
        let data = locate(Kind::Data, &env, None).unwrap();
        let config = locate(Kind::Config, &env, None).unwrap();
        assert_eq!(data.path, PathBuf::from("/tmp/proji-data"));
        assert_eq!(config.path, PathBuf::from("/tmp/proji-config"));
        assert!(data.overridden && config.overridden);
    }

    #[test]
    fn unset_variables_use_the_normal_macos_folder() {
        let env = env_of(&[]);
        let home = Path::new("/Users/someone");
        for kind in [Kind::Data, Kind::Config] {
            let located = locate(kind, &env, Some(home)).unwrap();
            assert_eq!(
                located.path,
                PathBuf::from("/Users/someone/Library/Application Support/com.boluatx.proji")
            );
            assert!(!located.overridden);
        }
    }

    #[test]
    fn unset_variables_without_a_home_are_an_error() {
        let env = env_of(&[]);
        assert_eq!(
            locate(Kind::Data, &env, None).unwrap_err(),
            FolderError::NoHome
        );
    }

    #[test]
    fn one_variable_does_not_change_the_other_folder() {
        let vars = [(DATA_VAR, OsString::from("/tmp/proji-data"))];
        let env = env_of(&vars);
        let home = Path::new("/Users/someone");
        let config = locate(Kind::Config, &env, Some(home)).unwrap();
        assert!(!config.overridden);
    }

    #[test]
    fn an_empty_variable_is_an_error_not_the_normal_folder() {
        let vars = [(DATA_VAR, OsString::new())];
        let env = env_of(&vars);
        let home = Path::new("/Users/someone");
        assert_eq!(
            locate(Kind::Data, &env, Some(home)).unwrap_err(),
            FolderError::Empty { var: DATA_VAR }
        );
    }

    #[test]
    fn a_relative_variable_is_an_error_not_the_normal_folder() {
        let vars = [(CONFIG_VAR, OsString::from("relative/folder"))];
        let env = env_of(&vars);
        let home = Path::new("/Users/someone");
        let error = locate(Kind::Config, &env, Some(home)).unwrap_err();
        assert!(matches!(error, FolderError::Relative { .. }), "{error}");
    }

    #[test]
    fn a_file_is_an_error_not_the_normal_folder() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("not-a-folder");
        fs::write(&file, b"x").unwrap();
        let vars = [(DATA_VAR, file.clone().into_os_string())];
        let env = env_of(&vars);
        let home = Path::new("/Users/someone");
        assert_eq!(
            locate(Kind::Data, &env, Some(home)).unwrap_err(),
            FolderError::NotADirectory { path: file }
        );
    }

    #[test]
    fn locating_creates_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let wanted = temp.path().join("not").join("made");
        let vars = [(DATA_VAR, wanted.clone().into_os_string())];
        let env = env_of(&vars);
        locate(Kind::Data, &env, None).unwrap();
        assert!(!wanted.exists());
        assert!(!temp.path().join("not").exists());

        // The normal folder is found without creating anything under home.
        let home = temp.path().join("home");
        fs::create_dir(&home).unwrap();
        locate(Kind::Data, &env_of(&[]), Some(&home)).unwrap();
        assert_eq!(fs::read_dir(&home).unwrap().count(), 0);
    }

    #[test]
    fn preparing_creates_nested_folders_and_leaves_nothing_behind() {
        let temp = tempfile::tempdir().unwrap();
        let wanted = temp.path().join("a").join("b");
        let path = prepare(&located_at(&wanted)).unwrap();
        assert_eq!(path, wanted);
        assert!(wanted.is_dir());
        assert_eq!(fs::read_dir(&wanted).unwrap().count(), 0);
    }

    #[test]
    fn preparing_fails_when_the_folder_cannot_be_created() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("file");
        fs::write(&file, b"x").unwrap();
        let error = prepare(&located_at(&file.join("child"))).unwrap_err();
        assert!(matches!(error, FolderError::Create { .. }), "{error}");
    }

    #[test]
    fn preparing_a_file_is_not_a_folder() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("file");
        fs::write(&file, b"x").unwrap();
        let error = prepare(&located_at(&file)).unwrap_err();
        assert!(
            matches!(error, FolderError::NotADirectory { .. }),
            "{error}"
        );
    }

    #[test]
    fn preparing_fails_when_the_folder_is_not_writable() {
        let temp = tempfile::tempdir().unwrap();
        let locked = temp.path().join("locked");
        fs::create_dir(&locked).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
        let result = prepare(&located_at(&locked));
        // Restore the mode first, so that the temporary folder can be removed.
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        let error = result.unwrap_err();
        assert!(matches!(error, FolderError::NotWritable { .. }), "{error}");
    }

    #[test]
    fn a_bad_variable_never_reaches_the_normal_folder() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("home");
        fs::create_dir(&home).unwrap();
        let file = temp.path().join("file");
        fs::write(&file, b"x").unwrap();
        let bad: Vec<OsString> = vec![
            OsString::new(),
            OsString::from("relative"),
            file.clone().into_os_string(),
            file.join("child").into_os_string(),
        ];
        for value in bad {
            let vars = [(DATA_VAR, value.clone())];
            let env = env_of(&vars);
            let outcome = locate(Kind::Data, &env, Some(&home))
                .and_then(|located| prepare(&located).map(|_| located));
            assert!(outcome.is_err(), "{value:?} must fail");
        }
        // Nothing was created in the (fake) normal folder.
        assert_eq!(fs::read_dir(&home).unwrap().count(), 0);
    }

    #[test]
    fn errors_name_the_variable_or_path() {
        let error = FolderError::Empty { var: DATA_VAR };
        assert_eq!(error.to_string(), "PROJI_DATA_DIR is set but empty");
    }
}
