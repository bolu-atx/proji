//! What TSX gets about a Jira search (story 6.2): the rows of the "From Jira" section and every
//! sentence, ready to draw. TSX adds no wording and no data logic.
//!
//! The text the person typed is never part of these values, except in the label that Rust makes
//! for the search row (`finder::jira_row_text`, which is not saved anywhere). The page token and
//! the JQL never leave the engine: TSX gets a local search number.

use nsh_core::prelude::*;

use crate::remote_search::{self, RemoteIssue};
use crate::views::StatusKind;

/// How a search request ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum JiraOutcome {
    /// A page was loaded. `rows` has every issue loaded so far.
    Loaded,
    /// The search ran and Jira has no match. `text` says so.
    NoMatches,
    /// Nothing was sent: no text to search for, no saved project, or no finished sync yet.
    NotSearched,
    /// Jira could not be reached. The rows that were loaded stay.
    Offline,
    /// The account may not search these projects.
    NoPermission,
    /// Jira asked proji to wait. No request goes out until then.
    Waiting,
    /// Anything else that went wrong. `text` says what.
    Failed,
    /// A newer search, new text or a closed window replaced this one: drop the answer.
    Superseded,
    /// The session was closed.
    Stopped,
}

/// One issue from Jira, ready to draw.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct JiraRow {
    /// Jira's issue ID.
    pub id: String,
    /// The issue key.
    pub key: String,
    /// The title.
    pub title: String,
    /// The icon.
    pub status_kind: StatusKind,
    /// The status name.
    pub status_name: String,
    /// The project key, if Jira sent one.
    pub project_key: Option<String>,
    /// The parent's key, if Jira sent one.
    pub parent_key: Option<String>,
    /// The words after the title, as in quick find.
    pub meta: String,
    /// True if the issue is already saved here as a normal issue. Only then can it open in the list.
    pub saved: bool,
    /// `From Jira, saved here.` or `From Jira, not saved here.`
    pub source_text: String,
    /// The name a screen reader says. It holds `From Jira`.
    pub name: String,
}

impl From<&RemoteIssue> for JiraRow {
    fn from(item: &RemoteIssue) -> Self {
        Self {
            id: item.id.clone(),
            key: item.key.clone(),
            title: item.title.clone(),
            status_kind: item.status_kind,
            status_name: item.status_name.clone(),
            project_key: item.project_key.clone(),
            parent_key: item.parent_key.clone(),
            meta: crate::finder::meta(
                &item.status_name,
                item.project_key.as_deref(),
                item.parent_key.as_deref(),
            ),
            saved: item.saved,
            source_text: item.source_text.clone(),
            name: item.name.clone(),
        }
    }
}

/// The answer to a start, a next page or a check of the saved issues.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct JiraRead {
    /// The local number of the search that this answer is for. The first request of a search gives
    /// it, and every later request names it.
    pub number: u32,
    /// How the request ended.
    pub outcome: JiraOutcome,
    /// The sentence for an outcome that is not `loaded`, else `None`.
    pub text: Option<String>,
    /// Every issue loaded so far, in Jira's order, each once.
    pub rows: Vec<JiraRow>,
    /// How many issues are loaded. Never a total: Jira does not say how many there are.
    pub loaded: u32,
    /// `12 loaded from Jira`, or `None` before anything loaded.
    pub loaded_text: Option<String>,
    /// True if a next page can be asked for.
    pub more: bool,
    /// The label of the button that loads it.
    pub more_text: Option<String>,
}

/// The text about how many issues are loaded.
pub fn loaded_text(count: usize) -> String {
    format!("{count} loaded from Jira")
}

/// The words for a row of the section when the person asks for more.
pub fn more_text() -> String {
    "Load more from Jira".to_owned()
}

/// The rows of the issues that were loaded.
pub fn rows_of(items: &[RemoteIssue]) -> Vec<JiraRow> {
    items.iter().map(JiraRow::from).collect()
}

/// Sets `saved`, the source text and the name of each item again, by ID, from the saved set.
pub fn mark_saved(items: &mut [RemoteIssue], saved: &dyn Fn(&str) -> bool) {
    for item in items {
        item.saved = saved(&item.id);
        item.source_text = remote_search::source_text(item.saved);
        item.name = remote_search::accessible_name(
            &item.key,
            &item.title,
            &item.status_name,
            item.parent_key.as_deref(),
            item.saved,
        );
    }
}

/// An answer with no rows: a refusal, or a request that was replaced.
pub fn bare(number: u32, outcome: JiraOutcome, text: Option<String>) -> JiraRead {
    JiraRead {
        number,
        outcome,
        text,
        rows: Vec::new(),
        loaded: 0,
        loaded_text: None,
        more: false,
        more_text: None,
    }
}
