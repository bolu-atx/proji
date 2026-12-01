//! Read-only Jira Software boards, sprints and board issues (story 7.1).
//!
//! Wraps six endpoints. The public spec read on 2026-11-29
//! (`handover/session3/reference/jira-spec/boards-extract.json`) is the source
//! for every path, parameter and field:
//!
//! | Data | Endpoint |
//! | --- | --- |
//! | Boards of a project | `GET /rest/agile/1.0/board` with `projectKeyOrId` |
//! | One board's configuration | `GET /rest/agile/1.0/board/{boardId}/configuration` |
//! | Sprints of a board | `GET /rest/agile/1.0/board/{boardId}/sprint` with `state` |
//! | Issues on a board | `GET /rest/software/1.0/board/{boardId}/issue` |
//! | Issues in a sprint | `GET /rest/software/1.0/board/{boardId}/sprint/{sprintId}/issue` |
//! | Backlog of a board | `GET /rest/software/1.0/board/{boardId}/backlog` |
//!
//! The deprecated `/rest/agile/1.0/` issue lists are never used. The newer
//! `/rest/software/1.0/` ones page with `nextPageToken` and order by rank.
//!
//! What the spec confirms and what stays open: 403 is no valid license; 404 is
//! a missing or hidden board (undocumented for the list); 400 is a failure.
//! Sprints order by state, then backlog position, with no newest-first
//! ordering, so every closed sprint is read and the newest are chosen by
//! completion time. Project types, boards and permissions that work are unnamed, and
//! `total` may be absent: paging follows `isLast`, then `total`.
//!
//! Every list reads every page and fails as a whole on any page error. No
//! call retries: [`Client::get`] follows the client's own retry policy. No
//! error or `Debug` output holds a token or a reply body. No SQL, sync engine
//! or TSX: this module only reads and parses.

pub mod issues;

use std::collections::HashSet;

use serde_json::Value;

use crate::api::{ApiError, Client};
use crate::issue::utc;
use crate::permission::Project;

/// Boards per agile page. The spec default is 50.
const AGILE_PAGE_SIZE: u64 = 50;
/// A guard against a reply that never ends.
const MAX_PAGES: usize = 10_000;

/// What a boards request answered. 403 is [`Availability::NotPermitted`] and
/// 404 is [`Availability::NotAvailable`]. 401, 429, timeouts, network errors,
/// bad replies and any other status are [`Availability::Failed`]: 400 is a
/// failure because the spec only says the request was invalid.
#[derive(Debug, Clone, PartialEq)]
pub enum Availability<T> {
    /// The board data. A list is complete: every page was read.
    Available(T),
    /// 403. The account may not do this.
    NotPermitted,
    /// 404. No Jira Software, the feature is off, or the board is hidden.
    NotAvailable,
    /// Anything else, with the API error.
    Failed(ApiError),
}

/// Maps a request outcome onto [`Availability`].
fn to_availability<T>(result: Result<T, ApiError>) -> Availability<T> {
    match result {
        Ok(value) => Availability::Available(value),
        Err(ApiError::Forbidden) => Availability::NotPermitted,
        Err(ApiError::NotFound) => Availability::NotAvailable,
        Err(error) => Availability::Failed(error),
    }
}

/// Percent-encodes one query value. Letters, digits and `-_.~` stay; every
/// other byte becomes `%XX` in uppercase hex.
fn encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// True for a safe estimate field ID: `customfield_<digits>`. The same rule
/// as `start_date_field` in `config.rs`: anything else is never requested.
fn is_field_id(id: &str) -> bool {
    let digits = id.strip_prefix("customfield_").unwrap_or("");
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

/// A whole non-negative ID from a reply: a JSON number, or plain digits as
/// text. Anything else is unreadable.
fn id_number(value: Option<&Value>) -> Option<u64> {
    match value {
        Some(Value::Number(number)) => number.as_u64(),
        Some(Value::String(text))
            if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) =>
        {
            text.parse().ok()
        }
        _ => None,
    }
}

/// One board's text field. Missing, `null` or non-text is a bad reply.
fn required_text(value: &Value, key: &str) -> Result<String, ApiError> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or(ApiError::BadReply)
}

/// An optional text field. Missing or `null` is none; anything else must be
/// text.
fn optional_text(value: &Value, key: &str) -> Result<Option<String>, ApiError> {
    match value.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(ApiError::BadReply),
    }
}

/// The kind of a board, as Jira sends it. Unknown values are kept, never
/// guessed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoardType {
    /// A scrum board.
    Scrum,
    /// A kanban board.
    Kanban,
    /// A simple board.
    Simple,
    /// Another value, as Jira sent it.
    Other(String),
}

/// The project a board belongs to, when the reply names one. A board kept in
/// a user location names none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardProject {
    /// The project ID.
    pub id: Option<String>,
    /// The project key.
    pub key: Option<String>,
    /// The project name.
    pub name: Option<String>,
}

/// One board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    /// The board ID.
    pub id: u64,
    /// The board name. Private boards hide it; those replies are rejected
    /// because this client never asks for private boards.
    pub name: String,
    /// The board type, as Jira sends it.
    pub kind: BoardType,
    /// The project the board belongs to, if the reply names one.
    pub project: Option<BoardProject>,
}

/// The boards of one project, in Jira's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardList {
    /// The boards, in Jira's order. A repeated ID keeps its first position
    /// and counts once.
    pub boards: Vec<Board>,
    /// True if an ID repeated across pages: Jira moved boards while pages
    /// were read. Read the list again for a settled order.
    pub moved: bool,
}

/// The projects of one board, in Jira's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardProjects {
    /// The projects.
    pub projects: Vec<Project>,
    /// True if an ID repeated across pages (as in [`BoardList`]).
    pub moved: bool,
}

/// The project of one board reply. A non-object location, or a project ID
/// that is not a number or digits, is a bad reply.
fn parse_project(location: Option<&Value>) -> Result<Option<BoardProject>, ApiError> {
    let location = match location {
        Some(location) if location.is_object() => location,
        None | Some(Value::Null) => return Ok(None),
        Some(_) => return Err(ApiError::BadReply),
    };
    let id = match location.get("projectId") {
        None | Some(Value::Null) => None,
        value => Some(id_number(value).ok_or(ApiError::BadReply)?.to_string()),
    };
    let key = optional_text(location, "projectKey")?;
    let name = optional_text(location, "projectName")?;
    if id.is_none() && key.is_none() && name.is_none() {
        return Ok(None);
    }
    Ok(Some(BoardProject { id, key, name }))
}

/// Reads one board. ID, name and type are required; anything else is a bad
/// reply.
fn parse_board(value: &Value) -> Result<Board, ApiError> {
    let id = id_number(value.get("id")).ok_or(ApiError::BadReply)?;
    let kind = match value.get("type").and_then(Value::as_str) {
        Some("scrum") => BoardType::Scrum,
        Some("kanban") => BoardType::Kanban,
        Some("simple") => BoardType::Simple,
        Some(other) => BoardType::Other(other.to_owned()),
        None => return Err(ApiError::BadReply),
    };
    Ok(Board {
        id,
        name: required_text(value, "name")?,
        kind,
        project: parse_project(value.get("location"))?,
    })
}

/// One column of a board, in the board's order. A column without statuses is
/// kept, with no status IDs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardColumn {
    /// The column name.
    pub name: String,
    /// The status IDs mapped to this column, in Jira's order.
    pub status_ids: Vec<String>,
    /// The least issues the column should hold, if set.
    pub min: Option<u32>,
    /// The most issues the column should hold, if set.
    pub max: Option<u32>,
}

/// How the column limits count issues, as Jira sends it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConstraintType {
    /// No constraint.
    None,
    /// Count issues.
    IssueCount,
    /// Count issues, excluding subtasks.
    IssueCountExclSubs,
    /// Another value, as Jira sent it.
    Other(String),
}

/// How a board estimates issues, as Jira sends it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EstimationType {
    /// No estimates.
    None,
    /// Issue counts, not a field.
    IssueCount,
    /// The estimate field below.
    Field,
    /// Another value, as Jira sent it.
    Other(String),
}

/// How a board estimates issues.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Estimation {
    /// The estimation type, as Jira sends it.
    pub kind: EstimationType,
    /// The estimate field's ID, when the type is field.
    pub field_id: Option<String>,
    /// The estimate field's display name, when the type is field.
    pub field_name: Option<String>,
}

/// One board's configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardConfig {
    /// The board ID.
    pub id: u64,
    /// The board name.
    pub name: String,
    /// The columns in the board's order. Columns without statuses are kept.
    pub columns: Vec<BoardColumn>,
    /// How the column limits count issues, if Jira names one.
    pub constraint: Option<ConstraintType>,
    /// How the board estimates issues. A missing estimation is read as none.
    pub estimation: Estimation,
    /// The ranking custom field's ID, if Jira names one.
    pub ranking_field_id: Option<u64>,
}

/// A column limit. Missing or `null` is none; anything else must be a whole
/// number that fits in a `u32`.
fn optional_limit(column: &Value, key: &str) -> Result<Option<u32>, ApiError> {
    match column.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(number)) => match number.as_u64().and_then(|n| u32::try_from(n).ok()) {
            Some(n) => Ok(Some(n)),
            None => Err(ApiError::BadReply),
        },
        Some(_) => Err(ApiError::BadReply),
    }
}

/// The statuses of one column. Missing or `null` is no statuses: the column
/// is kept. Every entry must name a text ID.
fn column_statuses(column: &Value) -> Result<Vec<String>, ApiError> {
    match column.get("statuses") {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(list)) => list
            .iter()
            .map(|status| required_text(status, "id"))
            .collect(),
        Some(_) => Err(ApiError::BadReply),
    }
}

/// Reads one board configuration. IDs, names, columns and the estimation
/// type are required; anything else is a bad reply.
fn parse_config(value: &Value) -> Result<BoardConfig, ApiError> {
    let columns = value
        .get("columnConfig")
        .and_then(|config| config.get("columns"))
        .and_then(Value::as_array)
        .ok_or(ApiError::BadReply)?;
    let mut parsed = Vec::with_capacity(columns.len());
    for column in columns {
        parsed.push(BoardColumn {
            name: required_text(column, "name")?,
            status_ids: column_statuses(column)?,
            min: optional_limit(column, "min")?,
            max: optional_limit(column, "max")?,
        });
    }
    let constraint = match value
        .get("columnConfig")
        .and_then(|config| config.get("constraintType"))
    {
        None | Some(Value::Null) => None,
        Some(Value::String(kind)) => Some(match kind.as_str() {
            "none" => ConstraintType::None,
            "issueCount" => ConstraintType::IssueCount,
            "issueCountExclSubs" => ConstraintType::IssueCountExclSubs,
            other => ConstraintType::Other(other.to_owned()),
        }),
        Some(_) => return Err(ApiError::BadReply),
    };
    let estimation = match value.get("estimation") {
        None | Some(Value::Null) => Estimation {
            kind: EstimationType::None,
            field_id: None,
            field_name: None,
        },
        Some(estimation) => {
            let kind = match estimation.get("type").and_then(Value::as_str) {
                Some("none") => EstimationType::None,
                Some("issueCount") => EstimationType::IssueCount,
                Some("field") => EstimationType::Field,
                Some(other) => EstimationType::Other(other.to_owned()),
                None => return Err(ApiError::BadReply),
            };
            let (field_id, field_name) = if kind == EstimationType::Field {
                let field = estimation.get("field").ok_or(ApiError::BadReply)?;
                let id = required_text(field, "fieldId")?;
                let name = optional_text(field, "displayName")?;
                (Some(id), name)
            } else {
                (None, None)
            };
            Estimation {
                kind,
                field_id,
                field_name,
            }
        }
    };
    let ranking_field_id = match value
        .get("ranking")
        .and_then(|ranking| ranking.get("rankCustomFieldId"))
    {
        None | Some(Value::Null) => None,
        value => Some(id_number(value).ok_or(ApiError::BadReply)?),
    };
    Ok(BoardConfig {
        id: id_number(value.get("id")).ok_or(ApiError::BadReply)?,
        name: required_text(value, "name")?,
        columns: parsed,
        constraint,
        estimation,
        ranking_field_id,
    })
}

/// The state of a sprint, as Jira sends it. Unknown values are kept, never
/// guessed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SprintState {
    /// An active sprint.
    Active,
    /// A future sprint.
    Future,
    /// A closed sprint.
    Closed,
    /// Another value, as Jira sent it.
    Unknown(String),
}

/// One sprint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sprint {
    /// The sprint ID.
    pub id: u64,
    /// The sprint name.
    pub name: String,
    /// The sprint state, as Jira sends it.
    pub state: SprintState,
    /// When it starts, as UTC `YYYY-MM-DDTHH:MM:SSZ`, if Jira names one.
    pub start: Option<String>,
    /// When it ends, as UTC `YYYY-MM-DDTHH:MM:SSZ`, if Jira names one.
    pub end: Option<String>,
    /// When it was completed, as UTC `YYYY-MM-DDTHH:MM:SSZ`, if Jira names one.
    pub complete: Option<String>,
    /// The board the sprint was created on, if Jira names it.
    pub origin_board_id: Option<u64>,
    /// The sprint goal, if Jira names one.
    pub goal: Option<String>,
}

/// The open sprints of one board, in Jira's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SprintList {
    /// The sprints, in Jira's order. A repeated ID keeps its first position
    /// and counts once.
    pub sprints: Vec<Sprint>,
    /// True if an ID repeated across pages: Jira moved sprints while pages
    /// were read. Read the list again for a settled order.
    pub moved: bool,
}

/// The closed sprints of one board: the newest ones, by completion time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosedSprints {
    /// The newest closed sprints, the one completed last first, at most the
    /// asked limit.
    pub sprints: Vec<Sprint>,
    /// True if more closed sprints exist than were returned.
    pub has_more: bool,
    /// True if an ID repeated across pages while reading. Read the list again
    /// for a settled order.
    pub moved: bool,
}

/// One sprint date. Missing or `null` is none; text is converted to UTC like
/// issues; anything else is a bad reply.
fn sprint_date(sprint: &Value, key: &str) -> Result<Option<String>, ApiError> {
    match sprint.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(stamp)) => Ok(Some(utc(stamp))),
        Some(_) => Err(ApiError::BadReply),
    }
}

/// Reads one sprint. ID, name and state are required; anything
/// else is a bad reply.
fn parse_sprint(value: &Value) -> Result<Sprint, ApiError> {
    let state = match value.get("state").and_then(Value::as_str) {
        Some("active") => SprintState::Active,
        Some("future") => SprintState::Future,
        Some("closed") => SprintState::Closed,
        Some(other) => SprintState::Unknown(other.to_owned()),
        None => return Err(ApiError::BadReply),
    };
    Ok(Sprint {
        id: id_number(value.get("id")).ok_or(ApiError::BadReply)?,
        name: required_text(value, "name")?,
        state,
        start: sprint_date(value, "startDate")?,
        end: sprint_date(value, "endDate")?,
        complete: sprint_date(value, "completeDate")?,
        origin_board_id: match value.get("originBoardId") {
            None | Some(Value::Null) => None,
            id => Some(id_number(id).ok_or(ApiError::BadReply)?),
        },
        goal: optional_text(value, "goal")?,
    })
}

/// What one agile page says.
struct AgilePage {
    values: Vec<Value>,
    last: Option<bool>,
    total: Option<u64>,
}

/// One agile page: the raw entries, whether it is last, and the total, if
/// Jira sends them. A missing `values` list, or a mistyped `isLast` or
/// `total`, is a bad reply.
fn parse_agile_page(reply: &Value) -> Result<AgilePage, ApiError> {
    let values = reply
        .get("values")
        .and_then(Value::as_array)
        .ok_or(ApiError::BadReply)?
        .clone();
    let last = match reply.get("isLast") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(done)) => Some(*done),
        Some(_) => return Err(ApiError::BadReply),
    };
    let total = match reply.get("total") {
        None | Some(Value::Null) => None,
        Some(Value::Number(number)) => Some(number.as_u64().ok_or(ApiError::BadReply)?),
        Some(_) => return Err(ApiError::BadReply),
    };
    Ok(AgilePage {
        values,
        last,
        total,
    })
}

/// Reads every agile page from `base` (path plus fixed query). Entries keep
/// Jira's order; a repeated ID keeps its first position, counts once and sets
/// the flag. An empty page that promises more, or more than [`MAX_PAGES`]
/// pages, is a bad reply: a partial list is never complete.
async fn read_agile(client: &Client, base: &str) -> Result<(Vec<Value>, bool), ApiError> {
    let mut entries: Vec<Value> = Vec::new();
    let mut known: HashSet<String> = HashSet::new();
    let mut moved = false;
    let mut start = 0u64;
    for _ in 0..MAX_PAGES {
        let joint = if base.contains('?') { '&' } else { '?' };
        let path = format!("{base}{joint}startAt={start}&maxResults={AGILE_PAGE_SIZE}");
        let AgilePage {
            values,
            last,
            total,
        } = parse_agile_page(&client.get(&path).await?)?;
        if values.is_empty() {
            let done = last != Some(false) && total.is_none_or(|count| start >= count);
            if done {
                return Ok((entries, moved));
            }
            return Err(ApiError::BadReply);
        }
        let before = entries.len();
        for value in &values {
            let id = id_number(value.get("id")).ok_or(ApiError::BadReply)?;
            if !known.insert(id.to_string()) {
                moved = true;
                continue;
            }
            entries.push(value.clone());
        }
        start += values.len() as u64;
        // `isLast` decides when Jira sends it. `total` counts only without it, so a page that
        // promises more never ends the list.
        if last.unwrap_or_else(|| total.is_some_and(|count| start >= count)) {
            return Ok((entries, moved));
        }
        // Nothing new, and more is promised: the same page would come for ever.
        if entries.len() == before {
            return Err(ApiError::BadReply);
        }
    }
    Err(ApiError::BadReply)
}

impl Client {
    /// Lists the boards of one project, every page, in Jira's order. `project`
    /// is sent as `projectKeyOrId`, encoded: a key or an ID, as Jira takes it.
    pub async fn boards_for_project(&self, project: &str) -> Availability<BoardList> {
        let base = format!("/rest/agile/1.0/board?projectKeyOrId={}", encode(project));
        to_availability(self.boards_pages(&base).await)
    }

    /// Reads the board pages behind [`Client::boards_for_project`].
    async fn boards_pages(&self, base: &str) -> Result<BoardList, ApiError> {
        let (values, moved) = read_agile(self, base).await?;
        let boards: Vec<Board> = values.iter().map(parse_board).collect::<Result<_, _>>()?;
        Ok(BoardList { boards, moved })
    }

    /// The project that one board itself names (`GET /rest/agile/1.0/board/{board}`). `None` if it
    /// does not name one with both an ID and a key. A reply about another board is a bad reply.
    pub async fn board_location(&self, board: u64) -> Availability<Option<Project>> {
        let read = self.get(&format!("/rest/agile/1.0/board/{board}")).await;
        to_availability(read.and_then(|reply| {
            let found = parse_board(&reply)?;
            if found.id != board {
                return Err(ApiError::BadReply);
            }
            let named = found.project.and_then(|one| one.id.zip(one.key));
            Ok(named.map(|(id, key)| Project { id, key }))
        }))
    }

    /// Every project that Jira lists for one board, every page
    /// (`GET /rest/agile/1.0/board/{board}/project`). A project with no ID or key is a bad reply.
    pub async fn board_projects(&self, board: u64) -> Availability<BoardProjects> {
        let base = format!("/rest/agile/1.0/board/{board}/project");
        to_availability(read_agile(self, &base).await.and_then(|(values, moved)| {
            let one = |value: &Value| {
                let id = id_number(value.get("id")).ok_or(ApiError::BadReply)?;
                Ok(Project {
                    id: id.to_string(),
                    key: required_text(value, "key")?,
                })
            };
            let projects = values.iter().map(one).collect::<Result<_, ApiError>>()?;
            Ok(BoardProjects { projects, moved })
        }))
    }

    /// Reads one board's configuration: columns in order with their status
    /// IDs and limits, the constraint type, the estimation and the ranking
    /// field. `board` goes in the path; it is digits by type.
    pub async fn board_configuration(&self, board: u64) -> Availability<BoardConfig> {
        to_availability(
            self.get(&format!("/rest/agile/1.0/board/{board}/configuration"))
                .await
                .and_then(|reply| parse_config(&reply)),
        )
    }

    /// Lists the active and future sprints of one board, every page, in Jira's
    /// order. Closed sprints need [`Client::closed_sprints`].
    pub async fn open_sprints(&self, board: u64) -> Availability<SprintList> {
        let query = encode("active,future");
        let base = format!("/rest/agile/1.0/board/{board}/sprint?state={query}");
        to_availability(self.open_pages(&base).await)
    }

    /// Reads the sprint pages behind [`Client::open_sprints`].
    async fn open_pages(&self, base: &str) -> Result<SprintList, ApiError> {
        let (values, moved) = read_agile(self, base).await?;
        let sprints: Vec<Sprint> = values.iter().map(parse_sprint).collect::<Result<_, _>>()?;
        Ok(SprintList { sprints, moved })
    }

    /// Lists the newest closed sprints of one board: at most `limit`, the one
    /// completed last first, with [`ClosedSprints::has_more`] set when more
    /// exist. Every page is read, because Jira orders sprints by backlog
    /// position, which is not a date. A sprint with no completion time is last.
    pub async fn closed_sprints(&self, board: u64, limit: usize) -> Availability<ClosedSprints> {
        let query = encode("closed");
        let base = format!("/rest/agile/1.0/board/{board}/sprint?state={query}");
        to_availability(self.closed_pages(&base, limit).await)
    }

    /// Reads the sprint pages behind [`Client::closed_sprints`].
    async fn closed_pages(&self, base: &str, limit: usize) -> Result<ClosedSprints, ApiError> {
        let (values, moved) = read_agile(self, base).await?;
        let mut all: Vec<Sprint> = values.iter().map(parse_sprint).collect::<Result<_, _>>()?;
        let has_more = all.len() > limit;
        // UTC text in one form sorts by time, and `None` is the smallest, so it goes last.
        all.sort_by(|a, b| (&b.complete, b.id).cmp(&(&a.complete, a.id)));
        all.truncate(limit);
        Ok(ClosedSprints {
            sprints: all,
            has_more,
            moved,
        })
    }
}
