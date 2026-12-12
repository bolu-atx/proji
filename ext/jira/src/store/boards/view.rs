//! What Planning and Sprint read about one board (stories 7.2 and 7.3), in ONE read transaction:
//! the raw board (`read::read_in`), which parents Jira marked as not available, and what the
//! saved data knows about the other end of each link.
//!
//! Which copy of an issue counts (`docs/relationships.md`, "Context issues"): a saved normal or
//! context issue (`issues`) wins over a board-only issue (`board_issues`), which wins over what a
//! link target or a link says (`link_targets`, the link's own copy). This module only gathers the
//! copies. It changes nothing, and it never writes `issues`, so no other view can change because of
//! a board read.

use std::collections::HashSet;

use rusqlite::Transaction;

use crate::store::boards::below::{self, AllBelow, Below};
use crate::store::boards::read::{self, BoardRaw};
use crate::store::{Store, StoreError};

/// What is known about one issue that a link names and the board's lists do not hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndData {
    /// Jira's issue ID.
    pub id: String,
    /// The key, if a copy knows it.
    pub key: Option<String>,
    /// The status category key, if a copy knows it.
    pub category: Option<String>,
}

/// One board, as Planning and Sprint read it.
#[derive(Debug, Clone)]
pub struct ViewData {
    /// The raw board.
    pub raw: BoardRaw,
    /// The account ID of the last sync, if known: in Planning by person, that person is first.
    pub account_id: Option<String>,
    /// The IDs of the parents that Jira marked as not available. The marker wins over a saved copy.
    pub parent_unavailable: HashSet<String>,
    /// The other ends of the links that are not issues of the board's own read, with the best copy.
    pub ends: Vec<EndData>,
    /// The saved issues below the epics, also the ones on no list of the board. Only the epic
    /// progress of Planning uses them, so only [`read_planning`] fills it.
    pub below: Vec<Below>,
    /// The epics whose older done work is not known to be complete (`below::AllBelow`).
    pub older_missing: Vec<String>,
    /// The open changes of the current site and account (`crate::overlay`), read AFTER the board in
    /// its own snapshot. A change that ends between the two reads is missed until the next board
    /// read: the safe side, since a missed change only drops words while the rows stay synced. A
    /// damaged move row gives a note on its first issue and never hides the board. Status and assignee
    /// entries are words and the assignee filter only. An open move puts its issue in its new place
    /// (story 8.10, `agile::pending::relocate`); the lanes, limits, totals, counts, points and the
    /// order of the synced issues ignore all of them.
    pub overlay: Option<crate::overlay::Overlay>,
}

/// Reads one board in one transaction, then the open changes. Never writes.
pub fn read_view(store: &Store, board: u32) -> Result<ViewData, StoreError> {
    read_with(store, board, false)
}

/// [`read_view`] for Planning: also the issues below the epics, in the same transaction.
pub fn read_planning(store: &Store, board: u32) -> Result<ViewData, StoreError> {
    read_with(store, board, true)
}

fn read_with(store: &Store, board: u32, epics: bool) -> Result<ViewData, StoreError> {
    let mut data = read_board(store, board, epics)?;
    data.overlay = crate::overlay::Overlay::for_store(store);
    if let Some(overlay) = &data.overlay {
        pending_parents(store, &mut data.raw, overlay)?;
    }
    Ok(data)
}

/// Puts the open parent changes on the issues (story 8.12), so a card shows its new epic. A new
/// parent that the board read does not hold is read too, with its own parents, as a parent that is
/// not a member. Epic progress (`below`) was read with the synced parents and stays so.
fn pending_parents(
    store: &Store,
    raw: &mut BoardRaw,
    overlay: &crate::overlay::Overlay,
) -> Result<(), StoreError> {
    let missing = overlay.apply_board(&mut raw.issues);
    if missing.is_empty() || !raw.found {
        return Ok(());
    }
    let mut known: HashSet<String> = raw.issues.iter().map(|issue| issue.id.clone()).collect();
    let mut more = Vec::new();
    store.read(|tx| read::chain(tx, missing, &mut known, &HashSet::new(), &mut more))?;
    raw.issues.extend(more);
    raw.issues.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(())
}

fn read_board(store: &Store, board: u32, epics: bool) -> Result<ViewData, StoreError> {
    store.read(|tx| {
        let raw = read::read_in(tx, board)?;
        let account_id = tx.query_row(
            "SELECT account_id FROM sync_state WHERE id = 1",
            [],
            |row| row.get(0),
        )?;
        if !raw.found {
            return Ok(ViewData {
                raw,
                account_id,
                parent_unavailable: HashSet::new(),
                ends: Vec::new(),
                below: Vec::new(),
                older_missing: Vec::new(),
                overlay: None,
            });
        }
        let parent_unavailable = unavailable_parents(tx, &raw)?;
        let ends = ends(tx, &raw)?;
        let below = if epics {
            below::read(tx, &raw, board)?
        } else {
            AllBelow::default()
        };
        Ok(ViewData {
            raw,
            account_id,
            parent_unavailable,
            ends,
            below: below.issues,
            older_missing: below.missing,
            overlay: None,
        })
    })
}

pub(super) fn json(ids: &[String]) -> String {
    serde_json::to_string(ids).unwrap_or_else(|_| "[]".to_owned())
}

fn unavailable_parents(
    tx: &Transaction<'_>,
    raw: &BoardRaw,
) -> Result<HashSet<String>, StoreError> {
    let mut parents: Vec<String> = raw
        .issues
        .iter()
        .filter_map(|issue| issue.parent_id.clone())
        .collect();
    parents.sort();
    parents.dedup();
    let mut statement = tx.prepare(
        "SELECT parent_id FROM parent_unavailable WHERE parent_id IN (SELECT value FROM json_each(?1))",
    )?;
    let found = statement
        .query_map([json(&parents)], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<HashSet<String>>>()?;
    Ok(found)
}

/// The best copy of every link end that is not an issue of the read. `issues` first, then
/// `board_issues`, then `link_targets`, and last what the link itself carries.
fn ends(tx: &Transaction<'_>, raw: &BoardRaw) -> Result<Vec<EndData>, StoreError> {
    let own: HashSet<&str> = raw.issues.iter().map(|issue| issue.id.as_str()).collect();
    let mut wanted: Vec<String> = raw
        .links
        .iter()
        .filter(|link| !own.contains(link.other_id.as_str()))
        .map(|link| link.other_id.clone())
        .collect();
    wanted.sort();
    wanted.dedup();
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let list = json(&wanted);
    let mut found: Vec<EndData> = Vec::new();
    let mut have: HashSet<String> = HashSet::new();
    for table in ["issues", "board_issues", "link_targets"] {
        let mut statement = tx.prepare(&format!(
            "SELECT id, key, status_category FROM {table}
             WHERE id IN (SELECT value FROM json_each(?1))"
        ))?;
        let rows = statement
            .query_map([&list], |row| {
                Ok(EndData {
                    id: row.get(0)?,
                    key: row.get(1)?,
                    category: row.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for row in rows {
            if have.insert(row.id.clone()) {
                found.push(row);
            }
        }
    }
    // What the link itself says, for an end that no table has.
    for link in &raw.links {
        if !own.contains(link.other_id.as_str()) && have.insert(link.other_id.clone()) {
            found.push(EndData {
                id: link.other_id.clone(),
                key: link.other_key.clone(),
                category: link.other_status_category.clone(),
            });
        }
    }
    Ok(found)
}

/// The projects, the boards of one project and every wanted board, in one transaction.
#[derive(Debug, Clone)]
pub struct PickerData {
    /// The revision.
    pub revision: u32,
    /// The saved projects: key and name.
    pub projects: Vec<(String, Option<String>)>,
    /// The boards of the asked project.
    pub listed: Option<read::BoardsRead>,
    /// Every wanted board.
    pub wanted: Vec<read::BoardSummary>,
}

impl PickerData {
    /// Nothing saved: the store is not open.
    pub fn empty() -> PickerData {
        PickerData {
            revision: 0,
            projects: Vec::new(),
            listed: None,
            wanted: Vec::new(),
        }
    }
}

/// Reads what the board choice needs. `project` is the key of the project whose boards to list.
pub fn read_picker(
    store: &Store,
    project: Option<&str>,
    limit: usize,
) -> Result<PickerData, StoreError> {
    store.read(|tx| {
        let projects = tx
            .prepare("SELECT key, name FROM projects ORDER BY key")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<Vec<(String, Option<String>)>>>()?;
        let listed = match project {
            Some(key) if projects.iter().any(|(saved, _)| saved == key) => {
                Some(read::project_in(tx, key, limit)?)
            }
            _ => None,
        };
        let mut statement = tx.prepare(&format!("{} WHERE wanted = 1 ORDER BY id", read::BOARD))?;
        let wanted = statement
            .query_map([], read::board_row)?
            .map(|row| row.map(|row| row.summary))
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(PickerData {
            revision: read::revision(tx)?,
            projects,
            listed,
            wanted,
        })
    })
}
