//! The data of ONE board (story 7.1): settings, columns, sprints, the ordered lists, estimates and
//! board issues, saved in ONE transaction after every page of every list was read. A failure at any
//! step keeps all the old data. Rules, each tested:
//!
//! - Order belongs to a list: one row for each place of an issue in a sprint list or in the backlog,
//!   for THIS board. An issue on two boards has two sets of places and two estimates.
//! - An estimate belongs to a board and an issue, in four states (`unknown`, `none`, `value`,
//!   `invalid`). Zero is a value. Boards that do not use an estimate field save none.
//! - The save never writes `issues`. An issue that is saved in `issues` (normal or context) is only
//!   a place in a list: the issue sync owns its fields, and a board list (which has no start field
//!   and may be older) never overwrites it. Any other issue is saved in `board_issues`, and a copy
//!   that is not older than the saved one replaces it (the `updated` time decides). Of the copies
//!   on several lists, the newest counts. A copy with no time never replaces one that has a time. Dates that the board list did not send stay unknown.
//! - Parents that a board issue names and nobody has saved are saved as partial board issues (the
//!   key, title, status and type that the child's reply carries), so the epic on a card can be found.
//! - The links of a board issue are saved with it (not in `links`, which other views read). A list
//!   that was read completely replaces the saved list of that issue; an unreadable entry only adds.
//! - Board issues that no saved board needs go in this save.

use std::collections::{BTreeMap, HashSet};

use rusqlite::{OptionalExtension, Transaction};

use super::{BoardHook, BoardMark, BoardSaved, BoardStep, check_account, tidy_pool};
use crate::boards::issues::{BoardIssue, Estimate};
use crate::boards::{BoardConfig, ConstraintType, EstimationType, Sprint, SprintState};
use crate::issue::{Direction, Field, Issue, IssueRef, Link, unknown};
use crate::store::save::{POOL_UPSERT, upsert_with};
use crate::store::{Store, StoreError};

/// One list of a board: a sprint, or the backlog.
#[derive(Debug, Clone, PartialEq)]
pub struct MemberList {
    /// The sprint ID, or `None` for the backlog.
    pub sprint: Option<u64>,
    /// The issues in Jira's order.
    pub issues: Vec<BoardIssue>,
}

/// What to save for one board.
#[derive(Debug, Clone)]
pub struct DataSave {
    /// The account that the step checked.
    pub account_id: String,
    /// When the reads started, UTC. It is the age of the data.
    pub started_at: String,
    /// The board.
    pub board: u64,
    /// Its configuration.
    pub config: BoardConfig,
    /// Active and future sprints, in Jira's order.
    pub open: Vec<Sprint>,
    /// The newest closed sprints, the newest first.
    pub closed: Vec<Sprint>,
    /// True if more closed sprints exist than were kept.
    pub closed_more: bool,
    /// The list of each sprint above, and the backlog.
    pub lists: Vec<MemberList>,
}

/// What [`save_data`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataSaved {
    /// Saved.
    Saved(BoardSaved),
    /// The board is not in the store (it was deleted since the list was read). Nothing was saved.
    BoardMissing,
}

fn sprint_state(state: &SprintState) -> &str {
    match state {
        SprintState::Active => "active",
        SprintState::Future => "future",
        SprintState::Closed => "closed",
        SprintState::Unknown(text) => text,
    }
}

pub(super) fn int(id: u64) -> Result<i64, StoreError> {
    i64::try_from(id).map_err(|_| StoreError::BadData {
        what: "a board or sprint ID is too large".to_owned(),
    })
}

fn save_settings(tx: &Transaction<'_>, input: &DataSave, board: i64) -> Result<(), StoreError> {
    let config = &input.config;
    let constraint = config.constraint.as_ref().map(|kind| match kind {
        ConstraintType::None => "none".to_owned(),
        ConstraintType::IssueCount => "issueCount".to_owned(),
        ConstraintType::IssueCountExclSubs => "issueCountExclSubs".to_owned(),
        ConstraintType::Other(text) => text.clone(),
    });
    let estimation = match &config.estimation.kind {
        EstimationType::None => "none".to_owned(),
        EstimationType::IssueCount => "issueCount".to_owned(),
        EstimationType::Field => "field".to_owned(),
        EstimationType::Other(text) => text.clone(),
    };
    let ranking = config.ranking_field_id.map(int).transpose()?;
    tx.execute(
        "UPDATE boards SET constraint_type = ?2, estimation_kind = ?3, estimation_field_id = ?4,
             estimation_field_name = ?5, ranking_field_id = ?6, closed_more = ?7,
             synced_at = ?8, attempt_at = ?8, problem = NULL, problem_at = NULL,
             availability_at = CASE WHEN availability = 'ok' THEN availability_at ELSE ?8 END,
             availability = 'ok'
         WHERE id = ?1",
        rusqlite::params![
            board,
            constraint,
            estimation,
            config.estimation.field_id,
            config.estimation.field_name,
            ranking,
            i64::from(input.closed_more),
            input.started_at,
        ],
    )?;
    Ok(())
}

fn save_columns(tx: &Transaction<'_>, input: &DataSave, board: i64) -> Result<(), StoreError> {
    tx.execute("DELETE FROM board_columns WHERE board_id = ?1", [board])?;
    tx.execute(
        "DELETE FROM board_column_statuses WHERE board_id = ?1",
        [board],
    )?;
    for (position, column) in input.config.columns.iter().enumerate() {
        let position = int(position as u64)?;
        tx.execute(
            "INSERT INTO board_columns (board_id, position, name, min_issues, max_issues)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![board, position, column.name, column.min, column.max],
        )?;
        for (place, status) in column.status_ids.iter().enumerate() {
            tx.execute(
                "INSERT INTO board_column_statuses (board_id, column_position, position, status_id)
                 VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![board, position, int(place as u64)?, status],
            )?;
        }
    }
    Ok(())
}

fn save_sprints(tx: &Transaction<'_>, input: &DataSave, board: i64) -> Result<(), StoreError> {
    tx.execute("DELETE FROM board_sprints WHERE board_id = ?1", [board])?;
    for (place, sprint) in input.open.iter().chain(input.closed.iter()).enumerate() {
        tx.execute(
            "INSERT INTO board_sprints (board_id, sprint_id, position, name, state, start_at,
                 end_at, complete_at, origin_board_id, goal)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            rusqlite::params![
                board,
                int(sprint.id)?,
                int(place as u64)?,
                sprint.name,
                sprint_state(&sprint.state),
                sprint.start,
                sprint.end,
                sprint.complete,
                sprint.origin_board_id.map(int).transpose()?,
                sprint.goal,
            ],
        )?;
    }
    Ok(())
}

fn save_members(tx: &Transaction<'_>, input: &DataSave, board: i64) -> Result<(), StoreError> {
    tx.execute("DELETE FROM board_members WHERE board_id = ?1", [board])?;
    tx.execute("DELETE FROM board_estimates WHERE board_id = ?1", [board])?;
    let uses_field = input.config.estimation.kind == EstimationType::Field;
    let mut estimated: HashSet<&str> = HashSet::new();
    for list in &input.lists {
        let (kind, sprint) = match list.sprint {
            Some(id) => ("sprint", int(id)?),
            None => ("backlog", 0),
        };
        for (position, entry) in list.issues.iter().enumerate() {
            tx.execute(
                "INSERT INTO board_members (board_id, list_kind, sprint_id, position, issue_id)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![board, kind, sprint, int(position as u64)?, entry.issue.id],
            )?;
            if uses_field && estimated.insert(entry.issue.id.as_str()) {
                let (state, value) = match entry.estimate {
                    Estimate::Absent => ("unknown", None),
                    Estimate::Null => ("none", None),
                    Estimate::Value(number) => ("value", Some(number)),
                    Estimate::Invalid => ("invalid", None),
                };
                tx.execute(
                    "INSERT INTO board_estimates (board_id, issue_id, state, value)
                     VALUES (?1, ?2, ?3, ?4)",
                    rusqlite::params![board, entry.issue.id, state, value],
                )?;
            }
        }
    }
    Ok(())
}

fn is_saved_issue(tx: &Transaction<'_>, id: &str) -> Result<bool, StoreError> {
    Ok(tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM issues WHERE id = ?1)",
        [id],
        |row| row.get(0),
    )?)
}

/// What to do with the links of one board issue: the readable entries, and whether the list is
/// complete (so that saved links it does not name may go).
struct LinkSet<'a> {
    items: Vec<(&'a Link, String)>,
    complete: bool,
}

fn link_set(issue: &Issue) -> Option<LinkSet<'_>> {
    let Field::Value(links) = &issue.links else {
        // Absent, null or invalid: unknown, never "no links".
        return None;
    };
    let mut items = Vec::new();
    let mut unreadable = links.unreadable;
    for link in &links.items {
        match (
            link.id.as_ref().filter(|id| !id.is_empty()),
            link.other.id.as_ref().filter(|id| !id.is_empty()),
        ) {
            (Some(id), Some(_)) => items.push((link, id.clone())),
            _ => unreadable += 1,
        }
    }
    Some(LinkSet {
        items,
        complete: unreadable == 0,
    })
}

fn save_links(tx: &Transaction<'_>, issue: &Issue) -> Result<(), StoreError> {
    let Some(set) = link_set(issue) else {
        return Ok(());
    };
    if set.complete {
        tx.execute("DELETE FROM board_links WHERE issue_id = ?1", [&issue.id])?;
    }
    for (link, id) in set.items {
        let other = &link.other;
        tx.execute(
            "INSERT OR REPLACE INTO board_links (issue_id, link_id, type_id, type_name, inward,
                 outward, outgoing, other_id, other_key, other_summary, other_status_name,
                 other_status_category)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            rusqlite::params![
                issue.id,
                id,
                link.type_id,
                link.type_name,
                link.inward,
                link.outward,
                i64::from(link.direction == Direction::Outward),
                other.id,
                other.key,
                other.summary,
                other.status.as_ref().and_then(|s| s.name.clone()),
                other.status.as_ref().and_then(|s| s.category.clone()),
            ],
        )?;
    }
    Ok(())
}

/// Saves a parent that a child named, if nobody saved it: only what the child's reply carries.
fn save_parent(
    tx: &Transaction<'_>,
    parent: &IssueRef,
    fetched_at: &str,
) -> Result<(), StoreError> {
    let (Some(id), Some(key)) = (&parent.id, &parent.key) else {
        return Ok(());
    };
    if is_saved_issue(tx, id)? {
        return Ok(());
    }
    let status = parent.status.as_ref();
    let kind = parent.issue_type.as_ref();
    tx.execute(
        // A later reply can know more. Only a partial row is filled in, and unknown data never
        // replaces known data. A status changes as a whole: its name, category and ID stay together.
        "INSERT INTO board_issues (id, key, summary, status_name, status_category,
             status_id, type_id, type_name, type_level, type_subtask, fetched_at, partial,
             unknown_fields)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 1, ?13)
         ON CONFLICT (id) DO UPDATE SET
             key = excluded.key,
             summary = COALESCE(excluded.summary, summary),
             status_name = CASE WHEN ?12 THEN excluded.status_name ELSE status_name END,
             status_category = CASE WHEN ?12 THEN excluded.status_category ELSE status_category END,
             status_id = CASE WHEN ?12 THEN excluded.status_id ELSE status_id END,
             type_id = COALESCE(excluded.type_id, type_id),
             type_name = COALESCE(excluded.type_name, type_name),
             type_level = COALESCE(excluded.type_level, type_level),
             type_subtask = COALESCE(excluded.type_subtask, type_subtask),
             fetched_at = excluded.fetched_at
         WHERE board_issues.partial = 1",
        rusqlite::params![
            id,
            key,
            parent.summary,
            status.and_then(|s| s.name.clone()),
            status.and_then(|s| s.category.clone()),
            status.and_then(|s| s.id.clone()),
            kind.and_then(|k| k.id.clone()),
            kind.and_then(|k| k.name.clone()),
            kind.and_then(|k| k.hierarchy_level),
            kind.and_then(|k| k.subtask),
            fetched_at,
            status.is_some(),
            // A child names no assignee, labels, due date or reporter: none of them is "none".
            unknown::ASSIGNEE | unknown::LABELS | unknown::DUE | unknown::REPORTER,
        ],
    )?;
    Ok(())
}

fn save_issues(tx: &Transaction<'_>, input: &DataSave) -> Result<(), StoreError> {
    // An issue can be on several lists (such as a closed and an open sprint), read at different
    // times: the newest copy counts. A copy with no time never beats one that has a time.
    let mut newest: BTreeMap<&str, &Issue> = BTreeMap::new();
    for entry in input.lists.iter().flat_map(|list| &list.issues) {
        let issue = &entry.issue;
        let best = newest.entry(issue.id.as_str()).or_insert(issue);
        if issue.updated > best.updated {
            *best = issue;
        }
    }
    let mut parents: Vec<&IssueRef> = Vec::new();
    for issue in newest.into_values() {
        if let Field::Value(parent) = &issue.parent {
            parents.push(parent);
        }
        // The issue sync owns an issue that it saved. This is only a place in a list.
        if is_saved_issue(tx, &issue.id)? {
            continue;
        }
        let changed = upsert_with(tx, &POOL_UPSERT, issue, false, None, &input.started_at)?;
        if changed > 0 {
            tx.execute(
                "UPDATE board_issues SET partial = 0 WHERE id = ?1",
                [&issue.id],
            )?;
            save_links(tx, issue)?;
        }
    }
    for parent in parents {
        save_parent(tx, parent, &input.started_at)?;
    }
    Ok(())
}

/// Saves one board's data in one transaction. See the module text. A parent that is unreadable or
/// has no ID in a list fails the save, as it fails a sync: nothing is saved.
pub fn save_data(
    store: &Store,
    input: &DataSave,
    hook: BoardHook<'_>,
) -> Result<DataSaved, StoreError> {
    let board = int(input.board)?;
    store.write(|tx| {
        let mark = BoardMark::take(tx)?;
        check_account(tx, &input.account_id)?;
        hook(BoardStep::Account)?;
        let exists: Option<i64> = tx
            .query_row("SELECT id FROM boards WHERE id = ?1", [board], |row| {
                row.get(0)
            })
            .optional()?;
        if exists.is_none() {
            return Ok(DataSaved::BoardMissing);
        }
        save_settings(tx, input, board)?;
        hook(BoardStep::Boards)?;
        save_columns(tx, input, board)?;
        hook(BoardStep::Columns)?;
        save_sprints(tx, input, board)?;
        hook(BoardStep::Sprints)?;
        save_members(tx, input, board)?;
        hook(BoardStep::Members)?;
        save_issues(tx, input)?;
        hook(BoardStep::Issues)?;
        tidy_pool(tx, true)?;
        hook(BoardStep::Cleanup)?;
        hook(BoardStep::BeforeCommit)?;
        let (revision, changed) = mark.finish(tx)?;
        Ok(DataSaved::Saved(BoardSaved { revision, changed }))
    })
}

/// What a failed try leaves on the board row. The data stays as it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    /// Jira answered 403 for the board.
    NotPermitted,
    /// Jira answered 404 for the board.
    NotAvailable,
    /// Any other failure: a short code (`offline`, `status`, `reply`, `moved`, `contradiction`,
    /// `too_big`). It is kept with the time.
    Problem(String),
}

/// Records a failed try for one board: no data changes, the old data keeps its age. A try that
/// ended with 403 or 404 changes the board's state. Returns the save result.
pub fn note_failure(
    store: &Store,
    account_id: &str,
    board: u64,
    at: &str,
    note: &Note,
) -> Result<BoardSaved, StoreError> {
    let board = int(board)?;
    store.write(|tx| {
        let mark = BoardMark::take(tx)?;
        check_account(tx, account_id)?;
        match note {
            Note::NotPermitted | Note::NotAvailable => {
                let state = if *note == Note::NotPermitted {
                    "not_permitted"
                } else {
                    "not_available"
                };
                tx.execute(
                    "UPDATE boards SET attempt_at = ?2,
                         availability_at = CASE WHEN availability = ?3 THEN availability_at
                             ELSE ?2 END,
                         availability = ?3, problem = NULL, problem_at = NULL
                     WHERE id = ?1",
                    rusqlite::params![board, at, state],
                )?;
            }
            Note::Problem(code) => {
                tx.execute(
                    "UPDATE boards SET attempt_at = ?2, problem = ?3, problem_at = ?2
                     WHERE id = ?1",
                    rusqlite::params![board, at, code],
                )?;
            }
        }
        let (revision, changed) = mark.finish(tx)?;
        Ok(BoardSaved { revision, changed })
    })
}
