//! The files around the store: a file that changes in the middle of opening, links and other
//! files that are not safe, owners, and the folder. None of these tests has been run.

mod common;

use std::cell::RefCell;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use jira::folders::{FolderError, Located, prepare_private};
use jira::store::{OpenStep, Store, StoreError, check_regular, schema};

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn euid() -> u32 {
    rustix::process::geteuid().as_raw()
}

fn names(dir: &Path) -> Vec<String> {
    let mut list: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    list.sort();
    list
}

fn open_hooked(dir: &Path, hook: &mut dyn FnMut(OpenStep)) -> Result<Store, StoreError> {
    Store::open_with(dir, "test.sqlite", schema::MIGRATIONS, hook)
}

// ---- a file that changes between the steps of opening ----------------------------------------

#[test]
fn a_file_replaced_by_a_foreign_database_after_the_inspection_is_refused_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.sqlite");
    let expected: RefCell<Vec<u8>> = RefCell::default();
    let result = open_hooked(dir.path(), &mut |step| {
        if step == OpenStep::AfterInspect {
            fs::remove_file(&path).unwrap();
            let conn = rusqlite::Connection::open(&path).unwrap();
            conn.execute_batch("CREATE TABLE notes (t TEXT); INSERT INTO notes VALUES ('mine');")
                .unwrap();
            drop(conn);
            *expected.borrow_mut() = fs::read(&path).unwrap();
        }
    });
    assert_eq!(result.unwrap_err(), StoreError::NotOurs);
    assert_eq!(
        fs::read(&path).unwrap(),
        *expected.borrow(),
        "not one byte changed"
    );
    assert_eq!(names(dir.path()), ["test.sqlite"], "no WAL file was made");
}

#[test]
fn a_file_replaced_by_a_newer_proji_database_after_the_inspection_is_refused_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.sqlite");
    let expected: RefCell<Vec<u8>> = RefCell::default();
    let result = open_hooked(dir.path(), &mut |step| {
        if step == OpenStep::AfterInspect {
            fs::remove_file(&path).unwrap();
            let conn = rusqlite::Connection::open(&path).unwrap();
            conn.pragma_update(None, "application_id", schema::APPLICATION_ID)
                .unwrap();
            conn.pragma_update(None, "user_version", 99).unwrap();
            drop(conn);
            *expected.borrow_mut() = fs::read(&path).unwrap();
        }
    });
    assert_eq!(
        result.unwrap_err(),
        StoreError::Newer {
            found: 99,
            supported: schema::LATEST
        }
    );
    assert_eq!(fs::read(&path).unwrap(), *expected.borrow());
}

#[test]
fn a_file_replaced_by_text_after_the_inspection_is_an_error_and_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.sqlite");
    let result = open_hooked(dir.path(), &mut |step| {
        if step == OpenStep::AfterInspect {
            fs::write(&path, b"this used to be a database, now it is a note").unwrap();
        }
    });
    assert!(matches!(
        result.unwrap_err(),
        StoreError::Damaged | StoreError::NotOurs
    ));
    assert_eq!(
        fs::read(&path).unwrap(),
        b"this used to be a database, now it is a note"
    );
}

#[test]
fn a_file_upgraded_after_the_check_and_before_wal_mode_is_never_migrated() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.sqlite");
    let result = open_hooked(dir.path(), &mut |step| {
        if step == OpenStep::BeforeWal {
            // A newer proji upgrades the file in the gap. (It is ours, and empty so far.)
            let conn = rusqlite::Connection::open(&path).unwrap();
            conn.pragma_update(None, "application_id", schema::APPLICATION_ID)
                .unwrap();
            conn.pragma_update(None, "user_version", 99).unwrap();
        }
    });
    assert_eq!(
        result.unwrap_err(),
        StoreError::Newer {
            found: 99,
            supported: schema::LATEST
        }
    );
    let conn = rusqlite::Connection::open(&path).unwrap();
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    let tables: i64 = conn
        .query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))
        .unwrap();
    assert_eq!((version, tables), (99, 0), "no migration ran");
}

#[test]
fn a_file_with_nothing_to_migrate_is_still_checked_before_it_is_used() {
    let dir = tempfile::tempdir().unwrap();
    drop(Store::open(dir.path(), "test.sqlite").unwrap());
    let path = dir.path().join("test.sqlite");
    let result = open_hooked(dir.path(), &mut |step| {
        if step == OpenStep::BeforeWal {
            rusqlite::Connection::open(&path)
                .unwrap()
                .pragma_update(None, "user_version", 50)
                .unwrap();
        }
    });
    assert_eq!(
        result.unwrap_err(),
        StoreError::Newer {
            found: 50,
            supported: schema::LATEST
        }
    );
}

// ---- links and files that are not regular ----------------------------------------------------

fn target_in(dir: &Path) -> (PathBuf, Vec<u8>) {
    let target = dir.join("target.txt");
    fs::write(
        &target,
        b"the target of a link: must stay exactly like this",
    )
    .unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o644)).unwrap();
    let bytes = fs::read(&target).unwrap();
    (target, bytes)
}

fn assert_target_untouched(target: &Path, bytes: &[u8]) {
    assert_eq!(fs::read(target).unwrap(), bytes);
    assert_eq!(mode(target), 0o644, "the mode of the target did not change");
}

#[test]
fn a_database_that_is_a_link_is_refused_and_its_target_is_not_changed() {
    let dir = tempfile::tempdir().unwrap();
    let (target, bytes) = target_in(dir.path());
    symlink(&target, dir.path().join("test.sqlite")).unwrap();
    let error = Store::open(dir.path(), "test.sqlite").unwrap_err();
    assert!(matches!(error, StoreError::Unsafe { .. }), "{error}");
    assert_target_untouched(&target, &bytes);
    assert_eq!(
        names(dir.path()),
        ["target.txt", "test.sqlite"],
        "nothing was created"
    );
}

#[test]
fn a_database_that_is_a_dangling_link_is_refused_and_the_target_is_not_created() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing");
    symlink(&missing, dir.path().join("test.sqlite")).unwrap();
    let error = Store::open(dir.path(), "test.sqlite").unwrap_err();
    assert!(matches!(error, StoreError::Unsafe { .. }), "{error}");
    assert!(
        !missing.exists(),
        "the link was not followed to create its target"
    );
}

#[test]
fn a_wal_or_shared_memory_file_that_is_a_link_is_refused_before_anything_is_made() {
    for suffix in ["-wal", "-shm"] {
        let dir = tempfile::tempdir().unwrap();
        let (target, bytes) = target_in(dir.path());
        symlink(&target, dir.path().join(format!("test.sqlite{suffix}"))).unwrap();
        let error = Store::open(dir.path(), "test.sqlite").unwrap_err();
        assert!(
            matches!(error, StoreError::Unsafe { .. }),
            "{suffix}: {error}"
        );
        assert_target_untouched(&target, &bytes);
        assert!(
            !dir.path().join("test.sqlite").exists(),
            "{suffix}: no database was created"
        );
    }
}

#[test]
fn a_database_that_is_a_directory_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("test.sqlite")).unwrap();
    let error = Store::open(dir.path(), "test.sqlite").unwrap_err();
    assert!(matches!(error, StoreError::Unsafe { .. }), "{error}");
}

#[test]
fn a_lock_file_that_is_a_link_is_refused_and_its_target_is_not_changed() {
    let dir = tempfile::tempdir().unwrap();
    let (target, bytes) = target_in(dir.path());
    let db = dir.path().join("test.sqlite");
    symlink(&target, dir.path().join("test.sqlite.lock")).unwrap();
    let error = jira::sync::lock::try_lock(&db).unwrap_err();
    assert!(matches!(error, StoreError::Unsafe { .. }), "{error}");
    assert_target_untouched(&target, &bytes);
    // A dangling link: the target is not created either.
    fs::remove_file(dir.path().join("test.sqlite.lock")).unwrap();
    let missing = dir.path().join("missing");
    symlink(&missing, dir.path().join("test.sqlite.lock")).unwrap();
    assert!(jira::sync::lock::try_lock(&db).is_err());
    assert!(!missing.exists());
}

#[test]
fn a_file_owned_by_another_user_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test.sqlite");
    fs::write(&file, b"x").unwrap();
    // We cannot make a file that someone else owns, so the check is given another user's ID.
    assert!(check_regular(&file, euid()).is_ok());
    let error = check_regular(&file, euid() + 1).unwrap_err();
    assert!(matches!(error, StoreError::Unsafe { .. }), "{error}");
    // A file that is not there is fine: the store makes it.
    assert!(check_regular(&dir.path().join("nothing"), euid()).is_ok());
}

#[test]
fn a_database_inside_a_linked_folder_path_still_opens() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real");
    fs::create_dir(&real).unwrap();
    symlink(&real, dir.path().join("link")).unwrap();
    // On macOS the temporary folder itself is under a link (/var), so this also covers that.
    let store = Store::open(&dir.path().join("link"), "test.sqlite").unwrap();
    assert_eq!(
        store.path().parent().unwrap(),
        fs::canonicalize(&real).unwrap()
    );
}

#[test]
fn securing_the_files_does_not_follow_a_link_and_does_not_mind_a_missing_file() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), "test.sqlite").unwrap();
    let wal = dir.path().join("test.sqlite-wal");
    let shm = dir.path().join("test.sqlite-shm");
    // Missing files are not an error, and the error text is not compared.
    let _ = fs::remove_file(&wal);
    let _ = fs::remove_file(&shm);
    store.secure_files().unwrap();
    // A link in place of the WAL file is refused, and the mode of its target stays.
    let (target, bytes) = target_in(dir.path());
    symlink(&target, &wal).unwrap();
    let error = store.secure_files().unwrap_err();
    assert!(matches!(error, StoreError::Unsafe { .. }), "{error}");
    assert_target_untouched(&target, &bytes);
    // A write also refuses it.
    let error = store.write(|_| Ok(())).unwrap_err();
    assert!(matches!(error, StoreError::Unsafe { .. }), "{error}");
}

// ---- the folder ------------------------------------------------------------------------------

fn chosen(path: &Path) -> Located {
    Located {
        path: path.to_owned(),
        overridden: true,
    }
}

#[test]
fn a_new_chosen_folder_is_0700_and_its_parents_keep_their_mode() {
    let root = tempfile::tempdir().unwrap();
    fs::set_permissions(root.path(), fs::Permissions::from_mode(0o755)).unwrap();
    let wanted = root.path().join("a").join("data");
    prepare_private(&chosen(&wanted)).unwrap();
    assert_eq!(mode(&wanted), 0o700);
    fs::create_dir(root.path().join("b")).unwrap();
    assert_eq!(
        mode(&root.path().join("a")),
        mode(&root.path().join("b")),
        "a parent keeps the default mode: it is not made private"
    );
    assert_eq!(mode(root.path()), 0o755);
}

#[test]
fn an_existing_chosen_folder_keeps_its_mode_and_works() {
    let root = tempfile::tempdir().unwrap();
    for wanted in [0o755, 0o750, 0o700, 0o711] {
        let dir = root.path().join(format!("data-{wanted:o}"));
        fs::create_dir(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(wanted)).unwrap();
        let path = prepare_private(&chosen(&dir)).unwrap();
        assert_eq!(
            mode(&dir),
            wanted,
            "the mode of an existing chosen folder is not changed"
        );
        let store = Store::open(&path, "test.sqlite").unwrap();
        assert_eq!(mode(&dir), wanted);
        assert_eq!(mode(store.path()), 0o600, "the files are 0600 anyway");
    }
}

#[test]
fn an_existing_chosen_folder_that_group_or_others_can_write_is_refused_and_not_touched() {
    let root = tempfile::tempdir().unwrap();
    for bad in [0o775, 0o777, 0o757, 0o770] {
        let dir = root.path().join(format!("data-{bad:o}"));
        fs::create_dir(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(bad)).unwrap();
        let error = prepare_private(&chosen(&dir)).unwrap_err();
        assert!(
            matches!(error, FolderError::Unsafe { .. }),
            "{bad:o}: {error}"
        );
        assert_eq!(mode(&dir), bad, "{bad:o}: not changed");
        assert!(
            names(&dir).is_empty(),
            "{bad:o}: not even a scratch file was written"
        );
    }
}

#[test]
fn proji_s_own_normal_folder_is_made_0700() {
    let root = tempfile::tempdir().unwrap();
    let own = root
        .path()
        .join("Library")
        .join("Application Support")
        .join("com.boluatx.proji");
    fs::create_dir_all(&own).unwrap();
    fs::set_permissions(&own, fs::Permissions::from_mode(0o755)).unwrap();
    prepare_private(&Located {
        path: own.clone(),
        overridden: false,
    })
    .unwrap();
    assert_eq!(mode(&own), 0o700);
    // And a normal folder that does not exist yet is made, private.
    let fresh = root.path().join("fresh");
    prepare_private(&Located {
        path: fresh.clone(),
        overridden: false,
    })
    .unwrap();
    assert_eq!(mode(&fresh), 0o700);
}
