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
