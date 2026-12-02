//! Which saved files a queued change depends on (story 8.10): the settings, the token file and the
//! permission for real changes.
//!
//! A queued change waits, and meanwhile a person can turn changes off and on again, or save another
//! token. What the files say can then be the same as before. So the queue compares which FILES they
//! are. Each save of one of them puts a new file in place, so it has another identity: the device,
//! the file number and the time of its last change of any kind (`ctime`, which no program can set).
//! This also works when another process made the change, and when the old queued changes could not be
//! cancelled.
//!
//! Only the facts about the files are read, never what is in them: no token is opened here. A link
//! is not followed. If the facts of one file cannot be read, there is no stamp, and nothing is
//! queued or sent.
//!
//! Something else can change a file's `ctime` too, such as a change of its mode. Then the queued
//! changes are not sent. That is the safe side.

use std::os::unix::fs::MetadataExt;
use std::path::Path;

use super::file;
use crate::{config, credentials};

/// The identity of one file: `-` if there is none, or `None` if that cannot be told.
fn identity(path: &Path) -> Option<String> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => Some(format!(
            "{}.{}.{}.{}",
            meta.dev(),
            meta.ino(),
            meta.ctime(),
            meta.ctime_nsec()
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some("-".to_owned()),
        Err(_) => None,
    }
}

/// The stamp of the saved files in the config folder `dir`. `None` if it cannot be told. Blocking.
pub fn of(dir: &Path) -> Option<String> {
    let files = [config::FILE_NAME, credentials::FILE_NAME, file::FILE_NAME];
    let parts: Option<Vec<String>> = files.iter().map(|name| identity(&dir.join(name))).collect();
    parts.map(|parts| parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Puts a new file in place, as each save does.
    fn save(dir: &Path, name: &str, text: &str) {
        let new = dir.join("new.tmp");
        std::fs::write(&new, text).unwrap();
        std::fs::rename(&new, dir.join(name)).unwrap();
    }

    #[test]
    fn nothing_changed_gives_the_same_stamp() {
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), file::FILE_NAME, "a");
        let first = of(dir.path()).unwrap();
        assert_eq!(
            std::fs::read(dir.path().join(file::FILE_NAME)).unwrap(),
            b"a"
        );
        assert_eq!(of(dir.path()).unwrap(), first);
    }

    #[test]
    fn off_and_on_again_with_the_same_text_gives_another_stamp() {
        for name in [config::FILE_NAME, credentials::FILE_NAME, file::FILE_NAME] {
            let dir = tempfile::tempdir().unwrap();
            save(dir.path(), name, "the same");
            let on = of(dir.path()).unwrap();
            std::fs::remove_file(dir.path().join(name)).unwrap();
            let off = of(dir.path()).unwrap();
            save(dir.path(), name, "the same");
            let again = of(dir.path()).unwrap();
            assert_ne!(on, off, "{name}");
            assert_ne!(off, again, "{name}");
            assert_ne!(on, again, "{name}");
            // Also when it was never off in between.
            save(dir.path(), name, "the same");
            assert_ne!(of(dir.path()).unwrap(), again, "{name}");
        }
    }

    #[test]
    fn the_same_file_under_another_name_is_not_the_same_stamp() {
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), config::FILE_NAME, "x");
        let one = of(dir.path()).unwrap();
        std::fs::rename(
            dir.path().join(config::FILE_NAME),
            dir.path().join(file::FILE_NAME),
        )
        .unwrap();
        assert_ne!(of(dir.path()).unwrap(), one);
    }

    #[test]
    fn a_folder_that_cannot_be_looked_into_gives_no_stamp() {
        let dir = tempfile::tempdir().unwrap();
        let not_a_folder = dir.path().join("file");
        std::fs::write(&not_a_folder, "").unwrap();
        assert_eq!(of(&not_a_folder), None);
    }

    #[test]
    fn the_stamp_holds_nothing_from_the_files() {
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), credentials::FILE_NAME, "made-up-secret");
        let stamp = of(dir.path()).unwrap();
        assert!(
            stamp
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, '.' | '/' | '-')),
            "{stamp}"
        );
    }
}
