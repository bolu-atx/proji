//! The store file: creating, migrating, refusing files that are not ours, permissions, names,
//! WAL and readers. Every test uses its own temporary folder. None of these tests has been run.

mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use jira::store::{Store, StoreError, name, schema};

fn open(dir: &Path) -> Result<Store, StoreError> {
    Store::open(dir, "test.sqlite")
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn raw(path: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(path).unwrap()
}

#[test]
fn a_new_database_has_the_schema_the_version_and_one_state_row() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(dir.path()).unwrap();
    store
        .read(|tx| {
            let version: i64 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
            assert_eq!(version, schema::LATEST);
            let app: i64 = tx.pragma_query_value(None, "application_id", |r| r.get(0))?;
            assert_eq!(app, schema::APPLICATION_ID);
            let mut tables: Vec<String> = tx
                .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")?
                .query_map([], |r| r.get(0))?
                .collect::<Result<_, _>>()?;
            tables.retain(|t| !t.starts_with("sqlite_"));
            assert_eq!(
                tables,
                [
                    "board_column_statuses",
                    "board_columns",
                    "board_estimates",
                    "board_issues",
                    "board_links",
                    "board_lists",
                    "board_members",
                    "board_older_done",
                    "board_older_parents",
                    "board_older_reads",
                    "board_projects",
                    "board_sprints",
                    "boards",
                    "comments",
                    "details",
                    "issues",
                    "link_targets",
                    "links",
                    "parent_unavailable",
                    "priorities",
                    "projects",
                    "pull_requests",
                    "sync_state"
                ]
            );
            let (rows, revision, synced): (i64, i64, Option<String>) = tx.query_row(
                "SELECT count(*), max(revision), max(last_started_at) FROM sync_state",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            assert_eq!((rows, revision, synced), (1, 0, None));
            Ok(())
        })
        .unwrap();
}

#[test]
fn the_writer_uses_wal_and_foreign_keys_and_a_busy_timeout() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(dir.path()).unwrap();
    store
        .write(|tx| {
            let journal: String = tx.pragma_query_value(None, "journal_mode", |r| r.get(0))?;
            assert_eq!(journal, "wal");
            let keys: i64 = tx.pragma_query_value(None, "foreign_keys", |r| r.get(0))?;
            assert_eq!(keys, 1);
            let timeout: i64 = tx.pragma_query_value(None, "busy_timeout", |r| r.get(0))?;
            assert!(timeout >= 1000, "busy_timeout is {timeout} ms");
            Ok(())
        })
        .unwrap();
}

#[test]
fn reopening_keeps_the_data_and_does_not_migrate_again() {
    let dir = tempfile::tempdir().unwrap();
    {
        let store = open(dir.path()).unwrap();
        store
            .write(|tx| {
                tx.execute("UPDATE sync_state SET revision = 7", [])?;
                Ok(())
            })
            .unwrap();
    }
    let store = open(dir.path()).unwrap();
    let revision = jira::store::read::state(&store).unwrap().revision;
    assert_eq!(revision, 7);
}

const EXTRA: [&str; 2] = [
    "CREATE TABLE extra_a (x INTEGER); INSERT INTO extra_a VALUES (1);",
    "CREATE TABLE extra_b (y INTEGER);",
];

fn ladder(upto: usize) -> Vec<&'static str> {
    let mut list: Vec<&'static str> = schema::MIGRATIONS.to_vec();
    list.extend_from_slice(&EXTRA[..upto]);
    list
}

#[test]
fn each_migration_runs_once_and_in_order_on_an_older_database() {
    let dir = tempfile::tempdir().unwrap();
    drop(Store::open_with(dir.path(), "test.sqlite", &ladder(0), &mut |_| {}).unwrap());
    // Upgrade by one version, then by one more.
    for (upto, expected) in [(1, schema::LATEST + 1), (2, schema::LATEST + 2)] {
        drop(Store::open_with(dir.path(), "test.sqlite", &ladder(upto), &mut |_| {}).unwrap());
        let conn = raw(&dir.path().join("test.sqlite"));
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, expected);
    }
    let conn = raw(&dir.path().join("test.sqlite"));
    let rows: i64 = conn
        .query_row("SELECT count(*) FROM extra_a", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 1, "migration 2 ran exactly once");
    let b: i64 = conn
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE name = 'extra_b'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(b, 1, "migration 3 ran");
}

#[test]
fn a_failed_migration_rolls_back_alone_and_the_version_stays() {
    let dir = tempfile::tempdir().unwrap();
    let mut list = ladder(1);
    list.push("CREATE TABLE half (z INTEGER); THIS IS NOT SQL;");
    list.push("CREATE TABLE never (w INTEGER);");
    let error = Store::open_with(dir.path(), "test.sqlite", &list, &mut |_| {}).unwrap_err();
    assert!(matches!(error, StoreError::Sqlite { .. }), "{error}");
    let conn = raw(&dir.path().join("test.sqlite"));
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(
        version,
        schema::LATEST + 1,
        "the migrations before the failed one stay done"
    );
    let names: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(names.contains(&"extra_a".to_owned()));
    assert!(
        !names.contains(&"half".to_owned()),
        "the failed migration left nothing"
    );
    assert!(
        !names.contains(&"never".to_owned()),
        "later migrations did not run"
    );
    drop(conn);
    // With a good list, the upgrade goes on from where it stopped.
    drop(Store::open_with(dir.path(), "test.sqlite", &ladder(2), &mut |_| {}).unwrap());
    let conn = raw(&dir.path().join("test.sqlite"));
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(version, schema::LATEST + 2);
}

#[test]
fn a_newer_database_is_refused_and_its_file_is_not_touched() {
    let dir = tempfile::tempdir().unwrap();
    drop(open(dir.path()).unwrap());
    let path = dir.path().join("test.sqlite");
    {
        let conn = raw(&path);
        conn.pragma_update(None, "user_version", 99).unwrap();
    }
    let before = fs::read(&path).unwrap();
    let error = open(dir.path()).unwrap_err();
    assert_eq!(
        error,
        StoreError::Newer {
            found: 99,
            supported: schema::LATEST
        }
    );
    assert_eq!(
        fs::read(&path).unwrap(),
        before,
        "the file is byte for byte the same"
    );
}

#[test]
fn a_text_file_is_not_ours_and_is_not_touched() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.sqlite");
    fs::write(&path, b"this is a note, not a database, and it must stay").unwrap();
    let before = fs::read(&path).unwrap();
    assert_eq!(open(dir.path()).unwrap_err(), StoreError::NotOurs);
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn another_programs_sqlite_file_is_not_ours_and_is_not_touched() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.sqlite");
    {
        let conn = raw(&path);
        conn.execute_batch("CREATE TABLE notes (t TEXT); INSERT INTO notes VALUES ('keep me');")
            .unwrap();
    }
    let before = fs::read(&path).unwrap();
    assert_eq!(open(dir.path()).unwrap_err(), StoreError::NotOurs);
    assert_eq!(fs::read(&path).unwrap(), before);
    // Also a file with an application ID that is not ours.
    {
        let conn = raw(&path);
        conn.pragma_update(None, "application_id", 12345).unwrap();
    }
    let before = fs::read(&path).unwrap();
    assert_eq!(open(dir.path()).unwrap_err(), StoreError::NotOurs);
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn a_damaged_database_is_an_error_and_is_not_touched() {
    let dir = tempfile::tempdir().unwrap();
    drop(open(dir.path()).unwrap());
    let path = dir.path().join("test.sqlite");
    let mut bytes = fs::read(&path).unwrap();
    // Keep the 100 byte header (so it still looks like ours), spoil the rest of the first page.
    for byte in bytes.iter_mut().take(4096).skip(100) {
        *byte = 0xFF;
    }
    fs::write(&path, &bytes).unwrap();
    for wal in ["test.sqlite-wal", "test.sqlite-shm"] {
        let _ = fs::remove_file(dir.path().join(wal));
    }
    let error = open(dir.path()).unwrap_err();
    assert_eq!(error, StoreError::Damaged, "{error}");
    assert_eq!(fs::read(&path).unwrap(), bytes);
}

#[test]
fn an_empty_file_is_a_new_database() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("test.sqlite"), b"").unwrap();
    assert!(open(dir.path()).is_ok());
}

#[test]
fn opening_never_changes_the_folder_and_every_database_file_is_0600() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    fs::create_dir(&data).unwrap();
    fs::set_permissions(&data, fs::Permissions::from_mode(0o755)).unwrap();
    let store = open(&data).unwrap();
    store
        .write(|tx| {
            tx.execute("UPDATE sync_state SET revision = 1", [])?;
            Ok(())
        })
        .unwrap();
    assert_eq!(
        mode(&data),
        0o755,
        "the store never changes the mode of a folder"
    );
    let db = data.join("test.sqlite");
    assert_eq!(mode(&db), 0o600);
    for suffix in ["-wal", "-shm"] {
        let file = data.join(format!("test.sqlite{suffix}"));
        assert!(file.exists(), "{suffix} exists while the store is open");
        assert_eq!(mode(&file), 0o600, "{suffix}");
    }
    // A read connection opened later does not change this.
    store.read(|_| Ok(())).unwrap();
    assert_eq!(mode(&data.join("test.sqlite-shm")), 0o600);
}

#[test]
fn the_file_name_is_stable_safe_and_different_for_each_site_and_test_server() {
    let real = name::file_name("https://example.atlassian.net", None);
    // A fixed value: a change here would orphan every saved database.
    assert_eq!(real, "jira-example.atlassian.net-996b624595dcd02b.sqlite");
    let test = name::file_name(
        "https://example.atlassian.net",
        Some("http://127.0.0.1:8080"),
    );
    assert_eq!(test, "jira-_test-127.0.0.1-8080-d8ed3d94b6afcc78.sqlite");
    let names = [
        real.clone(),
        name::file_name("https://other.atlassian.net", None),
        name::file_name("http://example.atlassian.net", None),
        name::file_name("https://example.atlassian.net:8443", None),
        test.clone(),
        name::file_name(
            "https://example.atlassian.net",
            Some("http://127.0.0.1:8081"),
        ),
        name::file_name("https://other.atlassian.net", Some("http://127.0.0.1:8080")),
    ];
    for (i, a) in names.iter().enumerate() {
        for b in &names[i + 1..] {
            assert_ne!(a, b);
        }
        // `_` marks test-server files (a real site's name never has one).
        assert!(
            a.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || ".-_".contains(c)),
            "{a}"
        );
        assert!(!a.starts_with('.') && a.ends_with(".sqlite"));
    }
    assert_eq!(real, name::file_name("https://example.atlassian.net", None));
    // A very long or odd host stays safe.
    let odd = name::file_name("https://[::1]:1/", Some("http://127.0.0.1:1"));
    assert!(!odd.contains('/') && !odd.contains(':'));
    let long = name::file_name(&format!("https://{}.example.net", "a".repeat(400)), None);
    assert!(long.len() < 100, "{}", long.len());
}

#[test]
fn a_reader_cannot_write() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(dir.path()).unwrap();
    let result = store.read(|tx| {
        tx.execute("UPDATE sync_state SET revision = 5", [])?;
        Ok(())
    });
    assert!(result.is_err(), "a read connection must refuse to write");
    assert_eq!(jira::store::read::state(&store).unwrap().revision, 0);
}

#[test]
fn a_read_during_an_open_write_sees_the_old_data_and_does_not_wait() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(dir.path()).unwrap();
    store
        .write(|tx| {
            tx.execute("UPDATE sync_state SET revision = 1", [])?;
            Ok(())
        })
        .unwrap();
    store
        .write(|tx| {
            tx.execute("UPDATE sync_state SET revision = 2", [])?;
            // The write is open and not committed. A reader on another thread must not block
            // and must see the committed revision 1.
            let seen = std::thread::scope(|scope| {
                scope
                    .spawn(|| jira::store::read::state(&store).map(|s| s.revision))
                    .join()
                    .unwrap()
            });
            assert_eq!(seen.unwrap(), 1);
            Ok(())
        })
        .unwrap();
    assert_eq!(jira::store::read::state(&store).unwrap().revision, 2);
}

#[test]
fn one_read_is_one_snapshot_even_if_a_write_commits_in_the_middle() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(dir.path()).unwrap();
    store
        .read(|tx| {
            let first: i64 = tx.query_row("SELECT revision FROM sync_state", [], |r| r.get(0))?;
            store
                .write(|w| {
                    w.execute("UPDATE sync_state SET revision = revision + 1", [])?;
                    Ok(())
                })
                .unwrap();
            let second: i64 = tx.query_row("SELECT revision FROM sync_state", [], |r| r.get(0))?;
            assert_eq!(first, second, "the read transaction keeps its snapshot");
            Ok(())
        })
        .unwrap();
}

fn plan(store: &Store, sql: &str) -> String {
    store
        .read(|tx| {
            let mut statement = tx.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?;
            let rows: Vec<String> = statement
                .query_map(rusqlite::params![], |r| r.get::<_, String>(3))?
                .collect::<Result<_, _>>()?;
            Ok(rows.join(" | "))
        })
        .unwrap()
}

#[test]
fn every_common_query_uses_its_index() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(dir.path()).unwrap();
    // `INDEXED BY` makes SQLite refuse the query if the index is gone or cannot serve it, so the
    // partial indexes are proved without guessing what the planner prefers.
    let cases: [(&str, &str); 10] = [
        ("SELECT * FROM issues WHERE key = 'A-1'", "issues_key"),
        (
            "SELECT id FROM issues INDEXED BY issues_parent WHERE parent_id = '9'",
            "issues_parent",
        ),
        (
            "SELECT id FROM issues INDEXED BY issues_assignee WHERE assignee_account_id = 'acc-1'",
            "issues_assignee",
        ),
        (
            "SELECT id FROM issues WHERE project_id = '1' ORDER BY created, id",
            "issues_project",
        ),
        (
            "SELECT id FROM issues WHERE created > '2026-01-01T00:00:00Z' ORDER BY created, id LIMIT 100",
            "issues_created",
        ),
        (
            "SELECT id FROM issues INDEXED BY issues_start_field \
             WHERE start_field IS NOT NULL AND start_field != 'x'",
            "issues_start_field",
        ),
        (
            "SELECT id FROM issues INDEXED BY issues_context WHERE is_context = 1",
            "issues_context",
        ),
        ("SELECT id FROM links WHERE source_id = '1'", "links_source"),
        ("SELECT id FROM links WHERE target_id = '1'", "links_target"),
        (
            "SELECT key FROM issues WHERE id = '1'",
            "sqlite_autoindex_issues_1",
        ),
    ];
    for (sql, index) in cases {
        let found = plan(&store, sql);
        assert!(
            found.contains(index),
            "{sql}\n  plan: {found}\n  wanted: {index}"
        );
    }
}

#[test]
fn the_list_and_link_queries_join_by_primary_key() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(dir.path()).unwrap();
    let found = plan(&store, jira::store::read::LINKS_SQL);
    assert!(found.contains("sqlite_autoindex_issues_1"), "{found}");
    assert!(found.contains("sqlite_autoindex_link_targets_1"), "{found}");
    for scan in ["SCAN s", "SCAN t", "SCAN st", "SCAN tt"] {
        assert!(!found.contains(scan), "{scan} in {found}");
    }
    let found = plan(&store, jira::store::read::ISSUES_SQL);
    assert!(
        found.contains("sqlite_autoindex_parent_unavailable_1"),
        "{found}"
    );
}
