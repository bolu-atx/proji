//! The issue lists of a board, of a sprint and of a backlog (story 7.1).
//!
//! Three endpoints, all `GET` on `/rest/software/1.0/`, all paged with
//! `nextPageToken`, all ordered by rank (Jira's order):
//!
//! | List | Endpoint |
//! | --- | --- |
//! | Board | `/rest/software/1.0/board/{boardId}/issue` |
//! | Sprint | `/rest/software/1.0/board/{boardId}/sprint/{sprintId}/issue` |
//! | Backlog | `/rest/software/1.0/board/{boardId}/backlog` |
//!
//! Every page is read, in Jira's order, with the existing issue parser and
//! field list (`request_fields`, `parse_issue`). The estimate field is also
//! requested when its ID is given and safe (see `super::is_field_id`): an
//! unsafe ID is never sent, and every estimate is then [`Estimate::Absent`].
//! Order and membership come from the list only.

use std::collections::HashSet;

use serde_json::Value;

use super::{MAX_PAGES, encode, is_field_id, to_availability};
use crate::api::{ApiError, Client};
use crate::issue::{Issue, parse_issue};

/// Issues per software page. The documented most is 5000; 100 keeps replies
/// small when many fields are asked for.
const ISSUE_PAGE_SIZE: u64 = 100;

/// One issue's estimate, in four states. Zero is a number. Non-finite numbers
/// cannot appear in JSON, but are invalid all the same.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Estimate {
    /// The field is not in the reply (or no estimate ID was given): unknown.
    Absent,
    /// The field is `null`: the issue has no estimate.
    Null,
    /// A finite number.
    Value(f64),
    /// The field is there but is not a finite number.
    Invalid,
}

/// One issue of a board list, with its estimate.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardIssue {
    /// The issue, read with the existing parser.
    pub issue: Issue,
    /// Its estimate in this list.
    pub estimate: Estimate,
}

/// One board list: every page, in Jira's order.
#[derive(Debug, Clone, PartialEq)]
pub struct IssueList {
    /// The issues, in Jira's order. A repeated ID keeps its first position
    /// and counts once.
    pub issues: Vec<BoardIssue>,
    /// True if an ID repeated across pages: Jira moved issues while pages
    /// were read. Read the list again for a settled order.
    pub moved: bool,
}

/// Reads one issue's estimate. `field` is the checked estimate ID, or none
/// when no ID was given or it was unsafe: then every estimate is absent.
fn estimate_of(entry: &Value, field: Option<&str>) -> Estimate {
    let Some(id) = field else {
        return Estimate::Absent;
    };
    match entry.get("fields").and_then(|fields| fields.get(id)) {
        None => Estimate::Absent,
        Some(Value::Null) => Estimate::Null,
        Some(Value::Number(number)) => match number.as_f64() {
            Some(n) if n.is_finite() => Estimate::Value(n),
            _ => Estimate::Invalid,
        },
        Some(_) => Estimate::Invalid,
    }
}

/// The issues of one software page, and the token of the next page.
type SoftwarePage = (Vec<BoardIssue>, Option<String>);

/// One software page: the issues with their estimates, and the next token.
/// Like `search::parse_page`: `isLast` is required, and the token must agree
/// with it. An empty non-last page is a bad reply: it makes no progress.
fn parse_software_page(
    reply: &Value,
    estimate: Option<&str>,
    pull_field: Option<&str>,
) -> Result<SoftwarePage, ApiError> {
    let entries = reply
        .get("issues")
        .and_then(Value::as_array)
        .ok_or(ApiError::BadReply)?;
    let last = reply
        .get("isLast")
        .and_then(Value::as_bool)
        .ok_or(ApiError::BadReply)?;
    let token = match reply.get("nextPageToken") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) if !text.is_empty() => Some(text.clone()),
        Some(_) => return Err(ApiError::BadReply),
    };
    let mut issues = Vec::with_capacity(entries.len());
    for entry in entries {
        let mut issue = parse_issue(entry, None)?;
        issue.pulls = crate::pull_summary::read(entry, pull_field);
        issues.push(BoardIssue {
            issue,
            estimate: estimate_of(entry, estimate),
        });
    }
    match (last, &token) {
        (true, None) => Ok((issues, None)),
        (false, Some(next)) if !issues.is_empty() => Ok((issues, Some(next.clone()))),
        _ => Err(ApiError::BadReply),
    }
}

/// Reads every software page from `base`, which holds the path. Issues keep
/// Jira's order; a repeated ID keeps its first position, counts once and sets
/// the flag. A repeated token, an empty non-last page, or more than
/// [`MAX_PAGES`] pages is a bad reply: a partial list is never returned as
/// complete.
async fn read_software(
    client: &Client,
    base: &str,
    estimate: Option<&str>,
) -> Result<IssueList, ApiError> {
    let safe = estimate.filter(|id| is_field_id(id));
    let mut fields = client.wanted_fields(None);
    if let Some(id) = safe {
        fields.push(id.to_owned());
    }
    let first = format!(
        "{base}?fields={}&maxResults={ISSUE_PAGE_SIZE}",
        encode(&fields.join(","))
    );
    let mut issues: Vec<BoardIssue> = Vec::new();
    let mut known: HashSet<String> = HashSet::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut moved = false;
    let mut token: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let path = match &token {
            None => first.clone(),
            Some(next) => format!("{first}&nextPageToken={}", encode(next)),
        };
        let (page, next) =
            parse_software_page(&client.get(&path).await?, safe, client.pull_field())?;
        let before = issues.len();
        for entry in page {
            if !known.insert(entry.issue.id.clone()) {
                moved = true;
                continue;
            }
            issues.push(entry);
        }
        let Some(next) = next else {
            return Ok(IssueList { issues, moved });
        };
        // Nothing new, and more is promised: it would never end.
        if issues.len() == before {
            return Err(ApiError::BadReply);
        }
        if !seen.insert(next.clone()) {
            return Err(ApiError::BadReply);
        }
        token = Some(next);
    }
    Err(ApiError::BadReply)
}

impl Client {
    /// Lists the issues on a board, every page, in Jira's order. `estimate`
    /// is the board's estimate field ID, if it has one; it is requested only
    /// when safe (see [`Estimate`]).
    pub async fn board_issues(
        &self,
        board: u64,
        estimate: Option<&str>,
    ) -> super::Availability<IssueList> {
        let base = format!("/rest/software/1.0/board/{board}/issue");
        to_availability(read_software(self, &base, estimate).await)
    }

    /// Lists the issues in a sprint on a board, every page, in Jira's order.
    /// `estimate` is the board's estimate field ID, if it has one.
    pub async fn sprint_issues(
        &self,
        board: u64,
        sprint: u64,
        estimate: Option<&str>,
    ) -> super::Availability<IssueList> {
        let base = format!("/rest/software/1.0/board/{board}/sprint/{sprint}/issue");
        to_availability(read_software(self, &base, estimate).await)
    }

    /// Lists the issues in a board's backlog, every page, in Jira's order.
    /// `estimate` is the board's estimate field ID, if it has one.
    pub async fn backlog_issues(
        &self,
        board: u64,
        estimate: Option<&str>,
    ) -> super::Availability<IssueList> {
        let base = format!("/rest/software/1.0/board/{board}/backlog");
        to_availability(read_software(self, &base, estimate).await)
    }
}
