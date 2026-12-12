//! Reads for the write flows. These run on [`crate::api::Client`] (any
//! endpoint) and may retry: they change nothing.
//!
//! - [`Client::allowed_transitions`]: an issue's allowed changes, with the
//!   `transitions.fields` expand the spec describes. Unclear data counts as
//!   "needs more fields", never as none.
//! - [`Client::assignable_people`]: people who can take one issue (at most 50
//!   per page). Query text is encoded, no emails are kept, and people without
//!   an ID are left out.
//! - [`Client::comment_page`]: one page of comments, parsed with the same
//!   strict rules as [`crate::detail`] (a bad total, a page that starts
//!   elsewhere, or a repeated comment ID is [`ApiError::BadReply`]).

use serde_json::Value;

use crate::api::{ApiError, Client};
use crate::detail::{self, CommentRaw};
use crate::permission::Project;
use crate::writes::ids::{is_account_id, is_issue_id};

/// The most people one page holds. The spec default and the cap used here.
pub const ASSIGNABLE_PAGE: usize = 50;

/// One status change the issue may take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowedChange {
    /// The change (transition) ID, for the write request.
    pub id: String,
    /// The change name.
    pub name: String,
    /// The status the change leads to.
    pub to_id: String,
    /// The status name.
    pub to_name: String,
    /// The status category key (`new`, `indeterminate`, `done`), if known.
    pub to_category: Option<String>,
    /// Whether the change is available now.
    pub available: bool,
    /// Whether the change has a screen.
    pub has_screen: bool,
    /// True when the app must open the issue in Jira instead: the change has
    /// a screen, a required field has no default value, or the reply left
    /// something unreadable. Unclear data counts as needing more, never none.
    pub needs_fields: bool,
}

/// One person who can take the issue. No email is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssignablePerson {
    /// The account ID, for the write request.
    pub account_id: String,
    /// The display name.
    pub display_name: Option<String>,
    /// Whether the person is active.
    pub active: bool,
}

/// One page of comments: the comments and the total, oldest first.
#[derive(Debug, Clone, PartialEq)]
pub struct CommentPage {
    /// The comments of this page, oldest first.
    pub comments: Vec<CommentRaw>,
    /// The total the reply names.
    pub total: usize,
}

/// What Jira shows now for one issue's status and assignee, read by ID. A value that Jira does not
/// give is unknown, never "none": an unassigned issue has `assignee: null`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentValues {
    /// The status ID.
    pub status_id: String,
    /// The status name.
    pub status_name: Option<String>,
    /// The assignee's account ID, or `None` for unassigned.
    pub assignee: Option<String>,
}

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// Percent-encodes query text for the assignable search.
fn encode_query(query: &str) -> String {
    let mut out = String::with_capacity(query.len());
    for byte in query.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Reads one required field: true if it is required and has no default value.
/// Unreadable counts as required-without-default (needs more), never as none.
fn field_needs_more(field: &Value) -> bool {
    if !field.is_object() {
        return true;
    }
    let required = field
        .get("required")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    if !required {
        return false;
    }
    let has_default = field
        .get("hasDefaultValue")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    !has_default
}

/// Parses one transition. `None` only if there is no usable ID at all.
fn parse_change(item: &Value) -> Option<AllowedChange> {
    let id = match item.get("id") {
        Some(Value::String(id)) if super::ids::is_change_id(id) => id.clone(),
        _ => return None,
    };
    let name = text(item, "name").unwrap_or_default();
    let to = item.get("to").filter(|to| to.is_object());
    let (to_id, to_name, to_category, to_clear) = match to {
        Some(to) => (
            text(to, "id").unwrap_or_default(),
            text(to, "name").unwrap_or_default(),
            to.get("statusCategory")
                .and_then(|category| text(category, "key")),
            text(to, "id").is_some() && text(to, "name").is_some(),
        ),
        None => (String::new(), String::new(), None, false),
    };
    let available = item
        .get("isAvailable")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let has_screen = item
        .get("hasScreen")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut needs_fields = has_screen || !to_clear || name.is_empty();
    match item.get("fields") {
        Some(Value::Object(fields)) => {
            for field in fields.values() {
                if field_needs_more(field) {
                    needs_fields = true;
                    break;
                }
            }
        }
        // Absent or unreadable after asking for the expand: unclear, so more.
        _ => needs_fields = true,
    }
    Some(AllowedChange {
        id,
        name,
        to_id,
        to_name,
        to_category,
        available,
        has_screen,
        needs_fields,
    })
}

impl Client {
    /// Reads an issue's allowed changes (`GET
    /// /rest/api/3/issue/{id}/transitions?expand=transitions.fields`). Only
    /// changes with `available` and without `needs_fields` may be done by ID
    /// with no fields; anything else opens the issue in Jira instead.
    pub async fn allowed_transitions(
        &self,
        issue_id: &str,
    ) -> Result<Vec<AllowedChange>, ApiError> {
        if !is_issue_id(issue_id) {
            return Err(ApiError::NotFound);
        }
        let reply = self
            .get(&format!(
                "/rest/api/3/issue/{issue_id}/transitions?expand=transitions.fields"
            ))
            .await?;
        let list = reply
            .get("transitions")
            .and_then(Value::as_array)
            .ok_or(ApiError::BadReply)?;
        let mut out = Vec::with_capacity(list.len());
        for item in list {
            match parse_change(item) {
                Some(change) => out.push(change),
                None => return Err(ApiError::BadReply),
            }
        }
        Ok(out)
    }

    /// Reads the status and the assignee of one issue by ID (`GET /rest/api/3/issue/{id}?fields=status,assignee`).
    /// A reply with no status ID, or with no `assignee` key at all, is [`ApiError::BadReply`]: the
    /// old value of a change must never be guessed.
    pub async fn issue_current(&self, issue_id: &str) -> Result<CurrentValues, ApiError> {
        if !is_issue_id(issue_id) {
            return Err(ApiError::NotFound);
        }
        let reply = self
            .get(&format!(
                "/rest/api/3/issue/{issue_id}?fields=status,assignee"
            ))
            .await?;
        let fields = reply.get("fields").ok_or(ApiError::BadReply)?;
        let status = fields.get("status").filter(|s| s.is_object());
        let status_id = status
            .and_then(|s| text(s, "id"))
            .filter(|id| super::ids::is_numeric_id(id))
            .ok_or(ApiError::BadReply)?;
        let assignee = match fields.get("assignee") {
            Some(Value::Null) => None,
            Some(person) if person.is_object() => Some(
                text(person, "accountId")
                    .filter(|id| is_account_id(id))
                    .ok_or(ApiError::BadReply)?,
            ),
            _ => return Err(ApiError::BadReply),
        };
        Ok(CurrentValues {
            status_id,
            status_name: status.and_then(|s| text(s, "name")),
            assignee,
        })
    }

    /// Reads the project of one issue by ID (`GET /rest/api/3/issue/{id}?fields=project`). A reply
    /// without both the ID and the key is [`ApiError::BadReply`]: a project is never guessed.
    pub async fn issue_project(&self, issue_id: &str) -> Result<Project, ApiError> {
        if !is_issue_id(issue_id) {
            return Err(ApiError::NotFound);
        }
        let reply = self
            .get(&format!("/rest/api/3/issue/{issue_id}?fields=project"))
            .await?;
        let project = reply
            .get("fields")
            .and_then(|fields| fields.get("project"))
            .ok_or(ApiError::BadReply)?;
        let id = text(project, "id").filter(|id| super::ids::is_numeric_id(id));
        let key = text(project, "key").filter(|key| crate::permission::is_project_key(key));
        id.zip(key)
            .map(|(id, key)| Project { id, key })
            .ok_or(ApiError::BadReply)
    }

    /// Reads the labels of one issue by ID (`GET /rest/api/3/issue/{id}?fields=labels`). A reply
    /// without a list of text labels is [`ApiError::BadReply`]: a missing list is never "no labels".
    pub async fn issue_labels(&self, issue_id: &str) -> Result<Vec<String>, ApiError> {
        if !is_issue_id(issue_id) {
            return Err(ApiError::NotFound);
        }
        let reply = self
            .get(&format!("/rest/api/3/issue/{issue_id}?fields=labels"))
            .await?;
        reply
            .get("fields")
            .and_then(|fields| fields.get("labels"))
            .and_then(Value::as_array)
            .and_then(|list| {
                list.iter()
                    .map(|item| item.as_str().map(str::to_owned))
                    .collect::<Option<Vec<_>>>()
            })
            .ok_or(ApiError::BadReply)
    }

    /// Reads the parent of one issue by ID (`GET /rest/api/3/issue/{id}?fields=parent`): its ID, or
    /// `None` when the issue has no parent. A reply with no `fields`, or a parent with no ID, is
    /// [`ApiError::BadReply`]. A missing `parent` key is no parent: Jira leaves out empty fields.
    pub async fn issue_parent(&self, issue_id: &str) -> Result<Option<String>, ApiError> {
        if !is_issue_id(issue_id) {
            return Err(ApiError::NotFound);
        }
        let reply = self
            .get(&format!("/rest/api/3/issue/{issue_id}?fields=parent"))
            .await?;
        let fields = reply
            .get("fields")
            .filter(|f| f.is_object())
            .ok_or(ApiError::BadReply)?;
        match fields.get("parent") {
            None | Some(Value::Null) => Ok(None),
            Some(parent) => text(parent, "id")
                .filter(|id| is_issue_id(id))
                .map(Some)
                .ok_or(ApiError::BadReply),
        }
    }

    /// Reads people who can take one issue (`GET
    /// /rest/api/3/user/assignable/search?issueId={id}&query={q}&maxResults=50`).
    /// One page of at most [`ASSIGNABLE_PAGE`] people. People without an
    /// account ID are left out; no email is kept. Page rules: the caller pages
    /// with `start_at` (0 for the first page).
    pub async fn assignable_people(
        &self,
        issue_id: &str,
        query: &str,
        start_at: usize,
    ) -> Result<Vec<AssignablePerson>, ApiError> {
        if !is_issue_id(issue_id) {
            return Err(ApiError::NotFound);
        }
        let reply = self
            .get(&format!(
                "/rest/api/3/user/assignable/search?issueId={issue_id}&query={}&maxResults={ASSIGNABLE_PAGE}&startAt={start_at}",
                encode_query(query),
            ))
            .await?;
        let list = reply.as_array().ok_or(ApiError::BadReply)?;
        let mut out = Vec::new();
        for item in list {
            let Some(account) = text(item, "accountId") else {
                continue;
            };
            if !is_account_id(&account) {
                continue;
            }
            out.push(AssignablePerson {
                account_id: account,
                display_name: text(item, "displayName"),
                active: item.get("active").and_then(Value::as_bool).unwrap_or(false),
            });
        }
        Ok(out)
    }

    /// Reads EVERY comment of an issue, page by page. The list is complete or it is an error: a
    /// total that changes while reading, an empty page too early, a repeated ID or too many pages
    /// is [`ApiError::BadReply`].
    pub async fn all_comments(&self, issue_id: &str) -> Result<Vec<CommentRaw>, ApiError> {
        let mut all: Vec<CommentRaw> = Vec::new();
        let mut first_total = None;
        for _ in 0..detail::MAX_COMMENT_PAGES {
            let page = self.comment_page(issue_id, all.len()).await?;
            if *first_total.get_or_insert(page.total) != page.total {
                return Err(ApiError::BadReply);
            }
            if page.comments.is_empty() && all.len() < page.total {
                return Err(ApiError::BadReply);
            }
            for comment in page.comments {
                if all.iter().any(|seen| seen.id == comment.id) {
                    return Err(ApiError::BadReply);
                }
                all.push(comment);
            }
            if all.len() == page.total {
                return Ok(all);
            }
            if all.len() > page.total {
                return Err(ApiError::BadReply);
            }
        }
        Err(ApiError::BadReply)
    }

    /// Reads one page of comments (`GET
    /// /rest/api/3/issue/{id}/comment?startAt={start}&maxResults=100&orderBy=created`),
    /// with the same strict rules as [`crate::detail`].
    pub async fn comment_page(
        &self,
        issue_id: &str,
        start: usize,
    ) -> Result<CommentPage, ApiError> {
        if !is_issue_id(issue_id) {
            return Err(ApiError::NotFound);
        }
        let reply = self
            .get(&format!(
                "/rest/api/3/issue/{issue_id}/comment?startAt={start}&maxResults={}&orderBy=created",
                detail::COMMENT_PAGE,
            ))
            .await?;
        let total = collector_expected(&reply)?;
        let mut collector = detail::Collector::default();
        // A fresh collector holds nothing, so this one push checks every rule
        // (total, start, repeats) for this page.
        let _ = collector.push(&reply, start)?;
        Ok(CommentPage {
            comments: collector.finish(),
            total,
        })
    }
}

/// The total a comment reply names, or `BadReply`.
fn collector_expected(reply: &Value) -> Result<usize, ApiError> {
    reply
        .get("total")
        .and_then(Value::as_u64)
        .and_then(|total| usize::try_from(total).ok())
        .ok_or(ApiError::BadReply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unclear_transition_data_needs_more_fields() {
        // No `fields` map after asking for the expand: unclear, so more.
        let change = parse_change(&json!({
            "id": "5", "name": "Close", "isAvailable": true, "hasScreen": false,
            "to": {"id": "6", "name": "Closed", "statusCategory": {"key": "done"}}
        }))
        .unwrap();
        assert!(change.needs_fields, "missing fields map must need more");
        // A required field without a default needs more; with one it does not.
        let with_default = parse_change(&json!({
            "id": "5", "name": "Close", "isAvailable": true, "hasScreen": false,
            "to": {"id": "6", "name": "Closed"},
            "fields": {"resolution": {"required": true, "hasDefaultValue": true}}
        }))
        .unwrap();
        assert!(!with_default.needs_fields);
        let required = parse_change(&json!({
            "id": "5", "name": "Close", "isAvailable": true, "hasScreen": false,
            "to": {"id": "6", "name": "Closed"},
            "fields": {"resolution": {"required": true, "hasDefaultValue": false}}
        }))
        .unwrap();
        assert!(required.needs_fields);
        // A screen always needs more, even with no required fields.
        let screen = parse_change(&json!({
            "id": "7", "name": "Review", "isAvailable": true, "hasScreen": true,
            "to": {"id": "8", "name": "In Review"}, "fields": {}
        }))
        .unwrap();
        assert!(screen.needs_fields);
        // No usable ID is a bad reply, not a silent skip.
        assert!(parse_change(&json!({"name": "Close"})).is_none());
    }

    #[test]
    fn query_text_is_encoded() {
        assert_eq!(encode_query("john doe"), "john%20doe");
        assert_eq!(encode_query("a+b@c"), "a%2Bb%40c");
        assert_eq!(encode_query("plain"), "plain");
    }
}
