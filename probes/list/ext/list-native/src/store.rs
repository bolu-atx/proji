//! Temporary WAL store. A writer and reader use independent SQLite connections.
use std::{
    path::Path,
    sync::{Arc, Mutex},
};

use nsh_core::prelude::*;
use rusqlite::{Connection, Row, params};
use tempfile::TempDir;

use crate::fixture::{Fixture, IssueRow};

type Result<T> = std::result::Result<T, String>;

/// A list issue and its durable sibling ordering position.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct StoredIssue {
    /// Only the fields rendered by the list.
    pub issue: IssueRow,
    /// Ordering position, independent of the issue ID or key.
    pub position: f64,
}

/// One consistent snapshot, either complete or changes since the requested revision.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ListSnapshot {
    /// Revision read in the same SQLite transaction as the issues.
    pub revision: u32,
    /// Current values of the requested issues, ordered by position then ID.
    pub issues: Vec<StoredIssue>,
    /// IDs removed since the requested revision.
    pub removed: Vec<String>,
}

pub struct Store {
    // Drop connections before their temporary folder, including on setup failure.
    pub writer: Connection,
    pub reader: Arc<Mutex<Option<Connection>>>,
    pub folder: TempDir,
}

const FIELDS: &str =
    "id,key,project,parent_id,level,issue_type,status,status_category,title,position";
pub(crate) const ALL: &str = "SELECT id,key,project,parent_id,level,issue_type,status,status_category,title,position FROM issues ORDER BY position,id";
pub(crate) const DELTA: &str = "SELECT id,key,project,parent_id,level,issue_type,status,status_category,title,position FROM issues INDEXED BY issue_revision WHERE revision>? ORDER BY position,id";

fn decode(row: &Row<'_>) -> rusqlite::Result<StoredIssue> {
    Ok(StoredIssue {
        issue: IssueRow {
            id: row.get(0)?,
            key: row.get(1)?,
            project: row.get(2)?,
            parent_id: row.get(3)?,
            level: row.get(4)?,
            issue_type: row.get(5)?,
            status: row.get(6)?,
            status_category: row.get(7)?,
            title: row.get(8)?,
        },
        position: row.get(9)?,
    })
}

impl Store {
    pub fn new(seed: u32) -> Result<Self> {
        let folder = tempfile::tempdir().map_err(|e| e.to_string())?;
        let writer =
            Connection::open(folder.path().join("issues.sqlite")).map_err(|e| e.to_string())?;
        writer.execute_batch("PRAGMA journal_mode=WAL;
            CREATE TABLE state(revision INTEGER NOT NULL); INSERT INTO state VALUES(0);
            CREATE TABLE issues(id TEXT PRIMARY KEY,key TEXT NOT NULL,project TEXT NOT NULL,parent_id TEXT,level INTEGER NOT NULL,issue_type TEXT NOT NULL,status TEXT NOT NULL,status_category TEXT NOT NULL,title TEXT NOT NULL,position REAL NOT NULL,revision INTEGER NOT NULL);
            CREATE INDEX issue_order ON issues(position,id);
            CREATE INDEX issue_revision ON issues(revision);
            CREATE INDEX issue_parent ON issues(parent_id);
            CREATE TABLE removed(id TEXT PRIMARY KEY,revision INTEGER NOT NULL);
            CREATE INDEX removed_revision ON removed(revision);") .map_err(|e| e.to_string())?;
        let reader = Arc::new(Mutex::new(Some(Self::open_reader(folder.path())?)));
        let mut store = Self {
            writer,
            reader,
            folder,
        };
        let rows = Fixture::issues(seed)
            .into_iter()
            .enumerate()
            .map(|(i, issue)| StoredIssue {
                issue,
                position: i as f64,
            })
            .collect::<Vec<_>>();
        store.save(&rows, &[], false)?;
        Ok(store)
    }

    fn open_reader(path: &Path) -> Result<Connection> {
        let conn = Connection::open(path.join("issues.sqlite")).map_err(|e| e.to_string())?;
        conn.execute_batch("PRAGMA query_only=ON")
            .map_err(|e| e.to_string())?;
        Ok(conn)
    }

    // All batch preparation happens before entry. Data and revision share one commit.
    pub fn save(
        &mut self,
        rows: &[StoredIssue],
        removed: &[String],
        rollback: bool,
    ) -> Result<u32> {
        self.save_with(rows, removed, rollback, || {})
    }

    pub fn save_with(
        &mut self,
        rows: &[StoredIssue],
        removed: &[String],
        rollback: bool,
        before_commit: impl FnOnce(),
    ) -> Result<u32> {
        let tx = self.writer.transaction().map_err(|e| e.to_string())?;
        let revision: u32 = tx
            .query_row("SELECT revision+1 FROM state", [], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        {
            let sql = format!(
                "INSERT INTO issues({FIELDS},revision) VALUES(?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET key=excluded.key,project=excluded.project,parent_id=excluded.parent_id,level=excluded.level,issue_type=excluded.issue_type,status=excluded.status,status_category=excluded.status_category,title=excluded.title,position=excluded.position,revision=excluded.revision"
            );
            let mut upsert = tx.prepare_cached(&sql).map_err(|e| e.to_string())?;
            for row in rows {
                let r = &row.issue;
                upsert
                    .execute(params![
                        r.id,
                        r.key,
                        r.project,
                        r.parent_id,
                        r.level,
                        r.issue_type,
                        r.status,
                        r.status_category,
                        r.title,
                        row.position,
                        revision
                    ])
                    .map_err(|e| e.to_string())?;
                tx.execute("DELETE FROM removed WHERE id=?", [&r.id])
                    .map_err(|e| e.to_string())?;
            }
            for id in removed {
                tx.execute("DELETE FROM issues WHERE id=?", [id])
                    .map_err(|e| e.to_string())?;
                tx.execute("INSERT INTO removed VALUES(?,?) ON CONFLICT(id) DO UPDATE SET revision=excluded.revision", params![id,revision]).map_err(|e| e.to_string())?;
            }
        }
        tx.execute("UPDATE state SET revision=?", [revision])
            .map_err(|e| e.to_string())?;
        if rollback {
            return Err("injected rollback".into());
        }
        before_commit();
        tx.commit().map_err(|e| e.to_string())?;
        Ok(revision)
    }

    /// Every issue, read on the writer's own connection. The worker prepares a batch from this, so
    /// the UI's read connection is never locked for it. Call it outside a write transaction.
    pub fn current_rows(&self) -> Result<Vec<StoredIssue>> {
        let mut query = self.writer.prepare_cached(ALL).map_err(|e| e.to_string())?;
        query
            .query_map([], decode)
            .map_err(|e| e.to_string())?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| e.to_string())
    }

    /// The committed revision, read on the writer's connection.
    pub fn revision(&self) -> Result<u32> {
        self.writer
            .query_row("SELECT revision FROM state", [], |r| r.get(0))
            .map_err(|e| e.to_string())
    }

    #[cfg(test)]
    pub fn read(&self, since: Option<u32>) -> Result<ListSnapshot> {
        read(&self.reader, since)
    }
}

pub fn read(reader: &Mutex<Option<Connection>>, since: Option<u32>) -> Result<ListSnapshot> {
    let mut conn = reader.lock().map_err(|e| e.to_string())?;
    snapshot(conn.as_mut().ok_or("store stopped")?, since)
}

fn snapshot(conn: &mut Connection, since: Option<u32>) -> Result<ListSnapshot> {
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let revision = tx
        .query_row("SELECT revision FROM state", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let mut query = tx
        .prepare_cached(if since.is_some() { DELTA } else { ALL })
        .map_err(|e| e.to_string())?;
    let issues = if let Some(since) = since {
        query.query_map([since], decode)
    } else {
        query.query_map([], decode)
    }
    .map_err(|e| e.to_string())?
    .collect::<rusqlite::Result<Vec<_>>>()
    .map_err(|e| e.to_string())?;
    let removed = match since {
        Some(since) => tx
            .prepare_cached("SELECT id FROM removed WHERE revision>?")
            .map_err(|e| e.to_string())?
            .query_map([since], |r| r.get(0))
            .map_err(|e| e.to_string())?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?,
        None => vec![],
    };
    Ok(ListSnapshot {
        revision,
        issues,
        removed,
    })
}

pub fn issue(reader: &Mutex<Option<Connection>>, id: &str) -> Result<Option<StoredIssue>> {
    let mut conn = reader.lock().map_err(|e| e.to_string())?;
    let tx = conn
        .as_mut()
        .ok_or("store stopped")?
        .transaction()
        .map_err(|e| e.to_string())?;
    let sql = format!("SELECT {FIELDS} FROM issues WHERE id=?");
    use rusqlite::OptionalExtension;
    tx.query_row(&sql, [id], decode)
        .optional()
        .map_err(|e| e.to_string())
}
