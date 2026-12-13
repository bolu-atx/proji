//! Reads of the saved boards, for TSX (story 7.1). They need no network and no token. One read is
//! one SQLite read transaction, so the revision and every list belong together. The `text` fields
//! are empty here: `boards_view.rs` writes the words. Nothing here is ready to draw as rows: that is
//! 7.2 and 7.3. It is the raw saved structure.

use std::collections::HashSet;

use nsh_core::prelude::*;
use rusqlite::{OptionalExtension, Transaction};

use super::BoardState;
use crate::store::{Store, StoreError};

/// What a project's list of boards can say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum ListState {
    /// The list was never read.
    Unknown,
    /// The last read of the list worked.
    Listed,
    /// Jira answered 403 for the list.
    NotPermitted,
    /// Jira answered 404 for the list.
    NotAvailable,
    /// The last read of the list failed. The saved boards are kept.
    Failed,
}

/// How an estimate was read, on one board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum EstimateState {
    /// Not in Jira's reply: unknown. Never zero, never "no estimate".
    Unknown,
    /// Jira says the issue has no estimate.
    None,
    /// A number. Zero is a number.
    Value,
    /// The field was there, but not a number.
    Invalid,
}

/// Where a saved issue lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum IssueSource {
    /// A normal issue of the sync.
    Synced,
    /// A context issue (saved as a parent).
    Context,
    /// A board issue: saved for boards only.
    Board,
}

/// One board, as the list shows it.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct BoardSummary {
    /// The board ID.
    pub id: u32,
    /// The board name.
    pub name: String,
    /// The board type as Jira sends it: `scrum`, `kanban`, `simple`, or another word.
    pub kind: String,
    /// The project key of the board's location, if it has one.
    pub project_key: Option<String>,
    /// The project name of the board's location.
    pub project_name: Option<String>,
    /// True if the user wants the board synced.
    pub wanted: bool,
    /// What the board's saved data says about the board.
    pub state: BoardState,
    /// True if Jira no longer lists the board. Its data is kept.
    pub not_listed: bool,
    /// True if data was ever saved for the board.
    pub has_data: bool,
    /// When the saved data was read (UTC): its age. `None` if there is none.
    pub synced_at: Option<String>,
    /// The code of the last failed try that kept the old data, if the last try failed.
    pub problem: Option<String>,
    /// When it failed (UTC).
    pub problem_at: Option<String>,
    /// One ready sentence about the board's state, its age and its last problem. `None` if there
    /// is nothing to add.
    pub text: Option<String>,
}

/// The boards of one project.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct BoardsRead {
    /// The revision these rows belong to.
    pub revision: u32,
    /// The project key.
    pub project: String,
    /// What the project's list says.
    pub list_state: ListState,
    /// When the list was last read completely (UTC), if it was.
    pub listed_at: Option<String>,
    /// One ready sentence about the list, if there is something to say.
    pub list_text: Option<String>,
    /// The boards, in the order of their IDs.
    pub boards: Vec<BoardSummary>,
    /// The most boards that can be wanted at once.
    pub wanted_limit: u32,
}

/// One column of a board.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ColumnRaw {
    /// The name.
    pub name: String,
    /// The status IDs of the column, in Jira's order. Empty for a column with no statuses.
    pub status_ids: Vec<String>,
    /// The least issues the column should hold, if set.
    pub min: Option<u32>,
    /// The most issues the column should hold, if set.
    pub max: Option<u32>,
}

/// One sprint of a board.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SprintRaw {
    /// The sprint ID.
    pub id: u32,
    /// The name.
    pub name: String,
    /// `active`, `future`, `closed`, or another word as Jira sent it.
    pub state: String,
    /// When it starts (UTC), if Jira says.
    pub start: Option<String>,
    /// When it ends (UTC), if Jira says.
    pub end: Option<String>,
    /// When it was completed (UTC), if Jira says.
    pub complete: Option<String>,
    /// The start in this Mac's time zone, as words. `None` if there is no date.
    pub start_text: Option<String>,
    /// The end in this Mac's time zone, as words.
    pub end_text: Option<String>,
    /// The completion in this Mac's time zone, as words.
    pub complete_text: Option<String>,
    /// The dates as one sentence, or a sentence that says the sprint has no dates.
    pub dates_text: String,
    /// The sprint goal, if any.
    pub goal: Option<String>,
    /// The board that the sprint was made on, if Jira says.
    pub origin_board_id: Option<u32>,
}

/// One place in a list.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct MemberRaw {
    /// The issue ID. Read the issue in `issues`.
    pub issue_id: String,
    /// True if Jira said the issue is not available. Its place stays, with no data.
    pub unavailable: bool,
    /// How the estimate on THIS board was read. `unknown` if the board has no estimate field.
    pub estimate_state: EstimateState,
    /// The estimate, if `estimate_state` is `value`.
    pub estimate: Option<f64>,
    /// Why there is no issue data, ready to show, if the issue is not available or not saved.
    pub text: Option<String>,
}

/// One list of a board: a sprint, or the backlog.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ListRaw {
    /// The sprint ID, or empty for the backlog.
    pub sprint_id: Option<u32>,
    /// The places, in Jira's order (its rank).
    pub members: Vec<MemberRaw>,
}

/// A saved issue that a board shows or needs.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct BoardIssueRaw {
    /// Jira's issue ID.
    pub id: String,
    /// The key.
    pub key: String,
    /// Where it lives.
    pub source: IssueSource,
    /// True if it is on a list of this board (false: only a parent of one).
    pub member: bool,
    /// True if only the key, title, status and type are known (a parent that a child named).
    pub partial: bool,
    /// The fields that are not known (bits of `issue::unknown`).
    pub unknown_fields: u32,
    /// The project key.
    pub project_key: Option<String>,
    /// The title.
    pub summary: Option<String>,
    /// The status ID. The columns map statuses by ID.
    pub status_id: Option<String>,
    /// The status name.
    pub status_name: Option<String>,
    /// The status category.
    pub status_category: Option<String>,
    /// The issue type ID.
    pub type_id: Option<String>,
    /// The issue type name.
    pub type_name: Option<String>,
    /// Jira's `hierarchyLevel`, if Jira sent it.
    pub type_level: Option<i32>,
    /// True for a subtask type, if Jira said.
    pub type_subtask: Option<bool>,
    /// The parent's issue ID.
    pub parent_id: Option<String>,
    /// The labels.
    pub labels: Vec<String>,
    /// The assignee's account ID.
    pub assignee_account_id: Option<String>,
    /// The assignee's display name.
    pub assignee_name: Option<String>,
    /// When it was created (UTC).
    pub created: Option<String>,
    /// When it last changed (UTC).
    pub updated: Option<String>,
    /// The due date, `YYYY-MM-DD`.
    pub due_date: Option<String>,
    /// The start date, `YYYY-MM-DD`. Board lists do not send it, so a board issue has none.
    pub start_date: Option<String>,
    /// The saved pull request summary (story 6.11): `pr_state`, `pr_count`, `pr_open`.
    pub pr_state: Option<String>,
    /// How many pull requests.
    pub pr_count: Option<u32>,
    /// True if any is open.
    pub pr_open: Option<bool>,
}

/// A link of a member, as saved.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct BoardLinkRaw {
    /// The member that holds the link.
    pub issue_id: String,
    /// Jira's link ID.
    pub link_id: String,
    /// The link type name.
    pub type_name: String,
    /// The type's inward text.
    pub inward: String,
    /// The type's outward text.
    pub outward: String,
    /// True if the member is the source (the outward text applies).
    pub outgoing: bool,
    /// The issue at the other end.
    pub other_id: String,
    /// Its key.
    pub other_key: Option<String>,
    /// Its title.
    pub other_summary: Option<String>,
    /// Its status name, as the link or the issue says.
    pub other_status_name: Option<String>,
    /// Its status category.
    pub other_status_category: Option<String>,
}

/// The raw saved structure of one board.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct BoardRaw {
    /// The revision these rows belong to.
    pub revision: u32,
    /// False if no board has this ID.
    pub found: bool,
    /// The board. `None` if it was not found.
    pub board: Option<BoardSummary>,
    /// How the column limits count issues, as Jira said.
    pub constraint_type: Option<String>,
    /// How the board estimates: `none`, `issueCount`, `field`, or another word.
    pub estimation_kind: Option<String>,
    /// The estimate field's ID, when the board uses a field.
    pub estimation_field_id: Option<String>,
    /// The estimate field's name.
    pub estimation_field_name: Option<String>,
    /// The ranking field's ID, if Jira said.
    pub ranking_field_id: Option<u32>,
    /// True if more closed sprints exist than are saved.
    pub closed_more: bool,
    /// The words about the closed sprints limit, if it applies.
    pub closed_text: Option<String>,
    /// The columns in the board's order.
    pub columns: Vec<ColumnRaw>,
    /// Active and future sprints, then the newest closed ones, as Jira ordered them.
    pub sprints: Vec<SprintRaw>,
    /// The list of each sprint, and the backlog (`sprint_id` empty).
    pub lists: Vec<ListRaw>,
    /// Every issue on a list, and the parents of these.
    pub issues: Vec<BoardIssueRaw>,
    /// The links of the issues on the lists.
    pub links: Vec<BoardLinkRaw>,
}

impl BoardRaw {
    /// The answer for a board that is not saved.
    pub fn not_found(revision: u32) -> Self {
        Self {
            revision,
            found: false,
            board: None,
            constraint_type: None,
            estimation_kind: None,
            estimation_field_id: None,
            estimation_field_name: None,
            ranking_field_id: None,
            closed_more: false,
            closed_text: None,
            columns: Vec::new(),
            sprints: Vec::new(),
            lists: Vec::new(),
            issues: Vec::new(),
            links: Vec::new(),
        }
    }
}

fn small(value: i64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

pub(super) fn revision(tx: &Transaction<'_>) -> Result<u32, StoreError> {
    let revision: i64 =
        tx.query_row("SELECT revision FROM sync_state WHERE id = 1", [], |row| {
            row.get(0)
        })?;
    Ok(small(revision))
}

pub(super) const BOARD: &str =
    "SELECT id, name, kind, project_key, project_name, wanted, availability,
    not_listed_since IS NOT NULL, synced_at, problem, problem_at, constraint_type, estimation_kind,
    estimation_field_id, estimation_field_name, ranking_field_id, closed_more FROM boards";

pub(super) struct Row {
    pub(super) summary: BoardSummary,
    pub(super) constraint_type: Option<String>,
    pub(super) estimation_kind: Option<String>,
    pub(super) estimation_field_id: Option<String>,
    pub(super) estimation_field_name: Option<String>,
    pub(super) ranking_field_id: Option<i64>,
    pub(super) closed_more: bool,
}

pub(super) fn board_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Row> {
    let synced_at: Option<String> = row.get(8)?;
    Ok(Row {
        summary: BoardSummary {
            id: small(row.get(0)?),
            name: row.get(1)?,
            kind: row.get(2)?,
            project_key: row.get(3)?,
            project_name: row.get(4)?,
            wanted: row.get::<_, i64>(5)? == 1,
            state: BoardState::from_db(&row.get::<_, String>(6)?),
            not_listed: row.get(7)?,
            has_data: synced_at.is_some(),
            synced_at,
            problem: row.get(9)?,
            problem_at: row.get(10)?,
            text: None,
        },
        constraint_type: row.get(11)?,
        estimation_kind: row.get(12)?,
        estimation_field_id: row.get(13)?,
        estimation_field_name: row.get(14)?,
        ranking_field_id: row.get(15)?,
        closed_more: row.get::<_, Option<i64>>(16)?.unwrap_or(0) == 1,
    })
}

/// The boards that the list of `project` named, and the state of that list. A board that more
/// than one project lists is in each project's answer.
pub fn read_project(store: &Store, project: &str, limit: usize) -> Result<BoardsRead, StoreError> {
    store.read(|tx| project_in(tx, project, limit))
}

/// The same read, inside a transaction that the caller opened.
pub(super) fn project_in(
    tx: &Transaction<'_>,
    project: &str,
    limit: usize,
) -> Result<BoardsRead, StoreError> {
    {
        let list: Option<(String, Option<String>)> = tx
            .query_row(
                "SELECT availability, listed_at FROM board_lists WHERE project_key = ?1",
                [project],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let (list_state, listed_at) = match list {
            None => (ListState::Unknown, None),
            Some((state, listed_at)) => (
                match state.as_str() {
                    "ok" => ListState::Listed,
                    "not_permitted" => ListState::NotPermitted,
                    "not_available" => ListState::NotAvailable,
                    _ => ListState::Failed,
                },
                listed_at,
            ),
        };
        let mut statement = tx.prepare(&format!(
            "{BOARD} WHERE id IN (SELECT board_id FROM board_projects WHERE project_key = ?1)
             ORDER BY id"
        ))?;
        let boards = statement
            .query_map([project], board_row)?
            .map(|row| row.map(|row| row.summary))
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(BoardsRead {
            revision: revision(tx)?,
            project: project.to_owned(),
            list_state,
            listed_at,
            list_text: None,
            boards,
            wanted_limit: small(i64::try_from(limit).unwrap_or(i64::MAX)),
        })
    }
}

pub(super) fn columns(tx: &Transaction<'_>, board: i64) -> Result<Vec<ColumnRaw>, StoreError> {
    let mut statuses = tx.prepare(
        "SELECT status_id FROM board_column_statuses
         WHERE board_id = ?1 AND column_position = ?2 ORDER BY position",
    )?;
    let mut out = Vec::new();
    let mut statement = tx.prepare(
        "SELECT position, name, min_issues, max_issues FROM board_columns
         WHERE board_id = ?1 ORDER BY position",
    )?;
    let rows = statement
        .query_map([board], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<i64>>(2)?,
                row.get::<_, Option<i64>>(3)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (position, name, min, max) in rows {
        let status_ids = statuses
            .query_map(rusqlite::params![board, position], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        out.push(ColumnRaw {
            name,
            status_ids,
            min: min.map(small),
            max: max.map(small),
        });
    }
    Ok(out)
}

pub(super) fn sprints(tx: &Transaction<'_>, board: i64) -> Result<Vec<SprintRaw>, StoreError> {
    let mut statement = tx.prepare(
        "SELECT sprint_id, name, state, start_at, end_at, complete_at, goal, origin_board_id
         FROM board_sprints WHERE board_id = ?1 ORDER BY position",
    )?;
    let rows = statement
        .query_map([board], |row| {
            Ok(SprintRaw {
                id: small(row.get(0)?),
                name: row.get(1)?,
                state: row.get(2)?,
                start: row.get(3)?,
                end: row.get(4)?,
                complete: row.get(5)?,
                start_text: None,
                end_text: None,
                complete_text: None,
                dates_text: String::new(),
                goal: row.get(6)?,
                origin_board_id: row.get::<_, Option<i64>>(7)?.map(small),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub(super) fn lists(tx: &Transaction<'_>, board: i64) -> Result<Vec<ListRaw>, StoreError> {
    let mut statement = tx.prepare(
        "SELECT m.list_kind, m.sprint_id, m.issue_id, m.unavailable, e.state, e.value
         FROM board_members m
         LEFT JOIN board_estimates e ON e.board_id = m.board_id AND e.issue_id = m.issue_id
         LEFT JOIN board_sprints s ON s.board_id = m.board_id AND s.sprint_id = m.sprint_id
             AND m.list_kind = 'sprint'
         WHERE m.board_id = ?1
         ORDER BY m.list_kind = 'backlog', s.position, m.sprint_id, m.position",
    )?;
    let rows = statement
        .query_map([board], |row| {
            let kind: String = row.get(0)?;
            let sprint: i64 = row.get(1)?;
            let state: Option<String> = row.get(4)?;
            Ok((
                (kind == "sprint").then_some(small(sprint)),
                MemberRaw {
                    issue_id: row.get(2)?,
                    unavailable: row.get::<_, i64>(3)? == 1,
                    estimate_state: match state.as_deref() {
                        Some("none") => EstimateState::None,
                        Some("value") => EstimateState::Value,
                        Some("invalid") => EstimateState::Invalid,
                        _ => EstimateState::Unknown,
                    },
                    estimate: row.get(5)?,
                    text: None,
                },
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut out: Vec<ListRaw> = Vec::new();
    for (sprint_id, member) in rows {
        match out.last_mut() {
            Some(last) if last.sprint_id == sprint_id => last.members.push(member),
            _ => out.push(ListRaw {
                sprint_id,
                members: vec![member],
            }),
        }
    }
    Ok(out)
}

const ISSUE_COLUMNS: &str = "id, key, project_key, summary, status_id, status_name,
    status_category, type_id, type_name, type_level, type_subtask, parent_id, labels,
    assignee_account_id, assignee_name, created, updated, due_date, start_date, unknown_fields,
    pr_state, pr_count, pr_open";

fn issue_rows(
    tx: &Transaction<'_>,
    ids: &[String],
    out: &mut Vec<BoardIssueRaw>,
    members: &HashSet<String>,
) -> Result<(), StoreError> {
    let list = serde_json::to_string(ids).unwrap_or_else(|_| "[]".to_owned());
    for (table, source) in [("issues", None), ("board_issues", Some(IssueSource::Board))] {
        let partial = if table == "issues" {
            "0, is_context"
        } else {
            "partial, 2"
        };
        let mut statement = tx.prepare(&format!(
            "SELECT {ISSUE_COLUMNS}, {partial} FROM {table}
             WHERE id IN (SELECT value FROM json_each(?1))"
        ))?;
        let rows = statement
            .query_map([&list], |row| {
                let labels: String = row.get(12)?;
                let flag: i64 = row.get(24)?;
                let id: String = row.get(0)?;
                Ok(BoardIssueRaw {
                    member: members.contains(&id),
                    id,
                    key: row.get(1)?,
                    source: source.unwrap_or(if flag == 1 {
                        IssueSource::Context
                    } else {
                        IssueSource::Synced
                    }),
                    partial: row.get::<_, i64>(23)? == 1,
                    project_key: row.get(2)?,
                    summary: row.get(3)?,
                    status_id: row.get(4)?,
                    status_name: row.get(5)?,
                    status_category: row.get(6)?,
                    type_id: row.get(7)?,
                    type_name: row.get(8)?,
                    type_level: row.get(9)?,
                    type_subtask: row.get(10)?,
                    parent_id: row.get(11)?,
                    labels: serde_json::from_str(&labels).unwrap_or_default(),
                    assignee_account_id: row.get(13)?,
                    assignee_name: row.get(14)?,
                    created: row.get(15)?,
                    updated: row.get(16)?,
                    due_date: row.get(17)?,
                    start_date: row.get(18)?,
                    unknown_fields: row.get(19)?,
                    pr_state: row.get(20)?,
                    pr_count: row.get(21)?,
                    pr_open: row.get(22)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        out.extend(rows);
    }
    Ok(())
}

/// The longest parent chain that is followed.
const MAX_CHAIN: usize = 50;

/// Adds the saved issues `wanted` and their parents, up to [`MAX_CHAIN`] steps, to `out`. An ID in
/// `known` is not read again, and every ID read is added to it.
pub(super) fn chain(
    tx: &Transaction<'_>,
    mut wanted: Vec<String>,
    known: &mut HashSet<String>,
    members: &HashSet<String>,
    out: &mut Vec<BoardIssueRaw>,
) -> Result<(), StoreError> {
    for _ in 0..MAX_CHAIN {
        wanted.retain(|id| known.insert(id.clone()));
        if wanted.is_empty() {
            break;
        }
        let before = out.len();
        issue_rows(tx, &wanted, out, members)?;
        wanted = out[before..]
            .iter()
            .filter_map(|issue| issue.parent_id.clone())
            .collect();
        wanted.sort();
        wanted.dedup();
    }
    Ok(())
}

pub(super) fn issues_and_links(
    tx: &Transaction<'_>,
    lists: &[ListRaw],
) -> Result<(Vec<BoardIssueRaw>, Vec<BoardLinkRaw>), StoreError> {
    let members: HashSet<String> = lists
        .iter()
        .flat_map(|list| list.members.iter().map(|m| m.issue_id.clone()))
        .collect();
    let mut wanted: Vec<String> = members.iter().cloned().collect();
    wanted.sort();
    let mut issues: Vec<BoardIssueRaw> = Vec::new();
    chain(tx, wanted, &mut HashSet::new(), &members, &mut issues)?;
    issues.sort_by(|a, b| a.id.cmp(&b.id));
    let ids: Vec<String> = {
        let mut ids: Vec<String> = members.into_iter().collect();
        ids.sort();
        ids
    };
    let list = serde_json::to_string(&ids).unwrap_or_else(|_| "[]".to_owned());
    // Board issues keep their own links. Normal and context issues keep theirs in `links`, with
    // the other end's data from the saved issue or from `link_targets`.
    let mut links: Vec<BoardLinkRaw> = Vec::new();
    {
        let mut statement = tx.prepare(
            "SELECT issue_id, link_id, type_name, inward, outward, outgoing, other_id, other_key,
                    other_summary, other_status_name, other_status_category
             FROM board_links WHERE issue_id IN (SELECT value FROM json_each(?1))
             ORDER BY issue_id, link_id",
        )?;
        let rows = statement
            .query_map([&list], |row| {
                Ok(BoardLinkRaw {
                    issue_id: row.get(0)?,
                    link_id: row.get(1)?,
                    type_name: row.get(2)?,
                    inward: row.get(3)?,
                    outward: row.get(4)?,
                    outgoing: row.get::<_, i64>(5)? == 1,
                    other_id: row.get(6)?,
                    other_key: row.get(7)?,
                    other_summary: row.get(8)?,
                    other_status_name: row.get(9)?,
                    other_status_category: row.get(10)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        links.extend(rows);
    }
    for outgoing in [true, false] {
        let (mine, other) = if outgoing {
            ("source_id", "target_id")
        } else {
            ("target_id", "source_id")
        };
        let mut statement = tx.prepare(&format!(
            "SELECT l.{mine}, l.id, l.type_name, l.inward, l.outward, l.{other},
                    COALESCE(i.key, t.key), COALESCE(i.summary, t.summary),
                    COALESCE(i.status_name, t.status_name),
                    COALESCE(i.status_category, t.status_category)
             FROM links l
             LEFT JOIN issues i ON i.id = l.{other}
             LEFT JOIN link_targets t ON t.id = l.{other}
             WHERE l.{mine} IN (SELECT value FROM json_each(?1))
             ORDER BY l.{mine}, l.id"
        ))?;
        let rows = statement
            .query_map([&list], |row| {
                Ok(BoardLinkRaw {
                    issue_id: row.get(0)?,
                    link_id: row.get(1)?,
                    type_name: row.get(2)?,
                    inward: row.get(3)?,
                    outward: row.get(4)?,
                    outgoing,
                    other_id: row.get(5)?,
                    other_key: row.get(6)?,
                    other_summary: row.get(7)?,
                    other_status_name: row.get(8)?,
                    other_status_category: row.get(9)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        links.extend(rows);
    }
    links.sort_by(|a, b| (&a.issue_id, &a.link_id).cmp(&(&b.issue_id, &b.link_id)));
    Ok((issues, links))
}

/// Reads the raw saved structure of one board in one read transaction. `found` is false if no
/// board has this ID.
pub fn read_board(store: &Store, board: u32) -> Result<BoardRaw, StoreError> {
    store.read(|tx| read_in(tx, board))
}

/// The same read, inside a transaction that the caller opened, so that it can read more in the
/// same snapshot (Planning and Sprint do).
pub fn read_in(tx: &Transaction<'_>, board: u32) -> Result<BoardRaw, StoreError> {
    let id = i64::from(board);
    let row = tx
        .query_row(&format!("{BOARD} WHERE id = ?1"), [id], board_row)
        .optional()?;
    let Some(row) = row else {
        return Ok(BoardRaw::not_found(revision(tx)?));
    };
    let lists = lists(tx, id)?;
    let (issues, links) = issues_and_links(tx, &lists)?;
    Ok(BoardRaw {
        revision: revision(tx)?,
        found: true,
        board: Some(row.summary),
        constraint_type: row.constraint_type,
        estimation_kind: row.estimation_kind,
        estimation_field_id: row.estimation_field_id,
        estimation_field_name: row.estimation_field_name,
        ranking_field_id: row.ranking_field_id.map(small),
        closed_more: row.closed_more,
        closed_text: None,
        columns: columns(tx, id)?,
        sprints: sprints(tx, id)?,
        lists,
        issues,
        links,
    })
}

/// The saved ID of the account, and the IDs of the wanted boards that are due, for the step. Due:
/// wanted, a type that is supported, never tried or last tried at or before `retry_before` (UTC),
/// or asked for by the user (`asked`). The user's boards come first, then the oldest try.
pub fn due_boards(
    store: &Store,
    retry_before: &str,
    asked: &[u64],
) -> Result<(Option<String>, Vec<u64>), StoreError> {
    store.read(|tx| {
        let account: Option<String> = tx.query_row(
            "SELECT account_id FROM sync_state WHERE id = 1",
            [],
            |row| row.get(0),
        )?;
        let mut statement = tx.prepare(
            "SELECT id FROM boards
             WHERE wanted = 1 AND availability <> 'unsupported' AND kind IN ('scrum', 'simple')
               AND (attempt_at IS NULL OR attempt_at <= ?1
                    OR id IN (SELECT value FROM json_each(?2)))
             ORDER BY id IN (SELECT value FROM json_each(?2)) DESC, attempt_at IS NOT NULL,
                      attempt_at, id",
        )?;
        let wanted = serde_json::to_string(asked).unwrap_or_else(|_| "[]".to_owned());
        let ids = statement
            .query_map(rusqlite::params![retry_before, wanted], |row| {
                row.get::<_, i64>(0)
            })?
            .map(|row| row.map(|id| u64::try_from(id).unwrap_or(0)))
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok((account, ids))
    })
}

/// The wanted board IDs that exist now, from the IDs `asked`. A board that is not saved, not
/// wanted, or not supported is left out.
pub fn askable(store: &Store, asked: &[u64]) -> Result<Vec<u64>, StoreError> {
    store.read(|tx| {
        let list = serde_json::to_string(asked).unwrap_or_else(|_| "[]".to_owned());
        let mut statement = tx.prepare(
            "SELECT id FROM boards WHERE wanted = 1 AND kind IN ('scrum', 'simple')
               AND availability <> 'unsupported' AND id IN (SELECT value FROM json_each(?1))
             ORDER BY id",
        )?;
        let ids = statement
            .query_map([list], |row| row.get::<_, i64>(0))?
            .map(|row| row.map(|id| u64::try_from(id).unwrap_or(0)))
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(ids)
    })
}
