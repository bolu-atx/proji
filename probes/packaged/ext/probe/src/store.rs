//! One SQLite value, saved and read through a file.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

/// The name of the database file inside the data folder.
pub const FILE_NAME: &str = "probe.sqlite";
/// The one key the probe saves.
pub const KEY: &str = "probe_value";

/// Opens the database at `path` and creates its table if needed.
pub fn open(path: &Path) -> Result<Connection, String> {
    let connection =
        Connection::open(path).map_err(|error| format!("cannot open database: {error}"))?;
    connection
        .execute(
            "CREATE TABLE IF NOT EXISTS probe_kv (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
            [],
        )
        .map_err(|error| format!("cannot prepare database: {error}"))?;
    Ok(connection)
}

/// Saves `value` under [`KEY`].
pub fn set(connection: &Connection, value: &str) -> Result<(), String> {
    connection
        .execute(
            "INSERT INTO probe_kv (key, value) VALUES (?1, ?2) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![KEY, value],
        )
        .map(|_| ())
        .map_err(|error| format!("cannot save value: {error}"))
}

/// Reads the value under [`KEY`]. `None` means nothing was saved.
pub fn get(connection: &Connection) -> Result<Option<String>, String> {
    connection
        .query_row(
            "SELECT value FROM probe_kv WHERE key = ?1",
            params![KEY],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| format!("cannot read value: {error}"))
}
