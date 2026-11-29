//! Remote text search (story 6.2): search the selected projects in Jira by text.
//!
//! Pure client code: no SQL, no sync engine, no TSX. The JQL comes from
//! [`jql::prepare`], pages are read one at a time through `POST
//! /rest/api/3/search/jql`, and failures become ready texts. Nothing here
//! writes anything, and it has no way to: it holds no store, no engine and no
//! session, only `&Client` borrows passed in by the caller.
//!
//! ## The 400 rule
//!
//! Jira answers 400 for a `key = "..."` clause whose key does not exist. A
//! 400 on the first page of a key-shaped query is therefore tried once more
//! without the key part (text only): the JQL is built so that only the key
//! clause can be at fault (the text part is fully escaped), and the retry
//! still finds the text. The retry happens at most once, only on the first
//! page, and only for key-shaped queries. Any other 400, and any later one,
//! is an error: retrying those could loop or hide a broken query.

#[cfg(test)]
#[path = "remote_search_tests.rs"]
mod tests;

pub mod jql;

pub use jql::{EmptyQuery, MAX_TEXT_CHARS, Query, prepare};

use std::collections::HashSet;

use serde_json::{Value, json};

use crate::api::{ApiError, Client};
use crate::issue::{Issue, request_fields};
use crate::report::{Problem, ProblemCode};
use crate::views::StatusKind;

/// Issues returned for one page. The request also asks for at most this many.
pub const PAGE_SIZE: usize = 50;

/// One found issue, ready to draw. TSX draws these rows and handles input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteIssue {
    /// Jira's issue ID. It never changes.
    pub id: String,
    /// The issue key, such as `APP-142`.
    pub key: String,
    /// The title, or `No title` when Jira sent none.
    pub title: String,
    /// The icon, from the status category.
    pub status_kind: StatusKind,
    /// The status name, or `No status` when Jira sent none.
    pub status_name: String,
    /// The key of the project, if Jira sent one.
    pub project_key: Option<String>,
    /// The parent's key, if Jira sent one.
    pub parent_key: Option<String>,
    /// When it last changed, as UTC `YYYY-MM-DDTHH:MM:SSZ`, if known.
    pub updated: Option<String>,
    /// True if the caller's set of saved IDs holds this issue.
    pub saved: bool,
    /// Where the issue comes from and whether it is saved here. Rust writes
    /// it so that TSX has no data wording.
    pub source_text: String,
    /// The name a screen reader says.
    pub name: String,
}

/// The sentence that says where the issue comes from and whether it is saved
/// here. Rust writes it so that TSX has no data wording.
pub fn source_text(saved: bool) -> String {
    if saved {
        "From Jira, saved here.".to_owned()
    } else {
        "From Jira, not saved here.".to_owned()
    }
}

/// The name a screen reader says for one found issue.
pub fn accessible_name(
    key: &str,
    title: &str,
    status_name: &str,
    parent_key: Option<&str>,
    saved: bool,
) -> String {
    let mut name = crate::find::accessible_name(key, title, status_name, parent_key);
    name.push(' ');
    name.push_str(&source_text(saved));
    name
}

/// Maps one reply issue to a row. Missing data stays unknown under the
/// fallbacks of each field.
fn map_issue(issue: &Issue, saved_ids: &HashSet<String>) -> RemoteIssue {
    let title = issue
        .summary
        .clone()
        .unwrap_or_else(|| "No title".to_owned());
    let status_name = issue
        .status
        .as_ref()
        .and_then(|status| status.name.clone())
        .unwrap_or_else(|| "No status".to_owned());
    let category = issue
        .status
        .as_ref()
        .and_then(|status| status.category.as_deref());
    let parent_key = issue.parent.value().and_then(|parent| parent.key.clone());
    let saved = saved_ids.contains(&issue.id);
    let source = source_text(saved);
    let name = accessible_name(
        &issue.key,
        &title,
        &status_name,
        parent_key.as_deref(),
        saved,
    );
    RemoteIssue {
        id: issue.id.clone(),
        key: issue.key.clone(),
        title,
        status_kind: crate::views::text::status_kind(category),
        status_name,
        project_key: issue.project_key.clone(),
        parent_key,
        updated: issue.updated.clone(),
        saved,
        source_text: source,
        name,
    }
}

/// What a search request answered. Every variant has a ready text from
/// [`SearchError::problem`]: no search text, no JQL, no token and no reply
/// body ever reach the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchError {
    /// Jira answered 400 and the 400 rule does not apply (see the module
    /// docs): not the first page, or not a key-shaped query.
    BadRequest,
    /// 401: Jira does not accept the email and token.
    Unauthorized,
    /// 403: the account may not search these projects.
    Forbidden,
    /// 429, or a long `Retry-After`: Jira asked proji to slow down. There is no retry here. The
    /// caller must hold every request for `wait`, if Jira named a time.
    RateLimited {
        /// How long Jira asked proji to wait, if it was longer than a request waits for.
        wait: Option<std::time::Duration>,
    },
    /// The request ran past a time limit.
    Timeout,
    /// The server could not be reached or the connection broke.
    Network,
    /// The reply is not the JSON that Jira documents.
    BadReply,
    /// Nothing was sent: the client's gate was closed.
    Held,
    /// A cursor from another search (another ID or another JQL) was sent with
    /// this search. A token belongs to one query and is never reused.
    WrongSearch,
    /// A page token repeated: Jira moves results while pages are read, so the
    /// search ends instead of looping.
    RepeatedToken,
    /// A page added no new issue yet promises more. Reading on could loop, so
    /// the search ends.
    NoProgress,
    /// One reply held more issues than asked for (`maxResults`). A reply
    /// larger than the request is not understood.
    TooMany,
}

impl SearchError {
    /// The stable code for the problem.
    pub fn code(&self) -> ProblemCode {
        match self {
            SearchError::BadRequest | SearchError::BadReply | SearchError::TooMany => {
                ProblemCode::UnexpectedReply
            }
            SearchError::Unauthorized => ProblemCode::Unauthorized,
            SearchError::Forbidden => ProblemCode::Forbidden,
            SearchError::RateLimited { .. } => ProblemCode::RateLimited,
            SearchError::Timeout => ProblemCode::Timeout,
            SearchError::Network => ProblemCode::NoNetwork,
            SearchError::Held
            | SearchError::WrongSearch
            | SearchError::RepeatedToken
            | SearchError::NoProgress => ProblemCode::UnexpectedReply,
        }
    }

    /// The problem TSX shows. It names no search text, JQL, token or reply.
    pub fn problem(&self) -> Problem {
        let (title, fix) = match self {
            SearchError::BadRequest => (
                "Jira cannot run this search",
                "Change the text and try again. If this stays, report it as a bug.",
            ),
            SearchError::Unauthorized => (
                "Jira does not accept the token",
                "Check `email` in the config file, and make a new token for that account.",
            ),
            SearchError::Forbidden => (
                "No access to the projects",
                "Ask a Jira admin to give this account the Browse Projects permission for them.",
            ),
            SearchError::RateLimited { .. } => (
                "Jira asks proji to wait",
                "Jira asked proji to slow down. Wait a short while, then search again.",
            ),
            SearchError::Timeout => (
                "Jira did not answer in time",
                "Check your network and `site`, then search again.",
            ),
            SearchError::Network => (
                "Jira cannot be reached",
                "Check your network connection and `site`, then search again.",
            ),
            SearchError::BadReply => (
                "Jira sent an answer that proji does not understand",
                "Check that `site` is your Jira Cloud address. If it is, report this as a bug.",
            ),
            SearchError::Held => (
                "The search was not sent",
                "proji is holding all requests. Try the search again shortly.",
            ),
            SearchError::WrongSearch => (
                "This result is for another search",
                "Start the search again.",
            ),
            SearchError::RepeatedToken => (
                "The search did not finish",
                "Jira moved the results while they were read. Search again.",
            ),
            SearchError::NoProgress => (
                "The search did not finish",
                "Jira answered a page with nothing new. Search again.",
            ),
            SearchError::TooMany => (
                "Jira sent an answer that proji does not understand",
                "Jira sent more issues than asked for. Search again, and report this as a bug if it stays.",
            ),
        };
        Problem {
            code: self.code(),
            title: title.to_owned(),
            fix: fix.to_owned(),
            setting: None,
            project: None,
        }
    }
}

impl std::fmt::Display for SearchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let problem = self.problem();
        write!(f, "{}: {}", problem.title, problem.fix)
    }
}

impl std::error::Error for SearchError {}

impl From<ApiError> for SearchError {
    /// Maps a request failure. The search never retries: the sync owns the
    /// retry policy, and this client runs without one.
    fn from(error: ApiError) -> Self {
        match error {
            ApiError::Unauthorized => SearchError::Unauthorized,
            ApiError::Forbidden => SearchError::Forbidden,
            ApiError::Status(429) => SearchError::RateLimited { wait: None },
            ApiError::Status(400) => SearchError::BadRequest,
            ApiError::Timeout => SearchError::Timeout,
            ApiError::Network => SearchError::Network,
            ApiError::Held => SearchError::Held,
            ApiError::BadReply
            | ApiError::NotFound
            | ApiError::ClientBuild
            | ApiError::Status(_) => SearchError::BadReply,
            ApiError::RateLimited { wait } => SearchError::RateLimited { wait: Some(wait) },
        }
    }
}

/// The token for the next page. It keeps the query it belongs to, so that it
/// can never be sent with another query. The token itself never appears in
/// errors or `Debug` output.
#[derive(Clone, PartialEq, Eq)]
pub struct Cursor {
    search_id: u64,
    jql: String,
    token: String,
}

impl Cursor {
    /// The caller's search ID, returned with every result.
    pub fn search_id(&self) -> u64 {
        self.search_id
    }
}

impl std::fmt::Debug for Cursor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cursor")
            .field("search_id", &self.search_id)
            .field("token", &"<held>")
            .finish()
    }
}

/// One page of a search, ready to draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemotePage {
    /// The caller's search ID, so that late results can be dropped.
    pub search_id: u64,
    /// At most [`PAGE_SIZE`] issues. IDs that repeated across pages count
    /// once: only the first copy is kept.
    pub items: Vec<RemoteIssue>,
    /// The token for the next page, bound to this query. `None` on the last
    /// page.
    pub next: Option<Cursor>,
}

/// A running search: the prepared query plus what earlier pages already
/// showed. The caller keeps it between pages; dropping it cancels the search.
#[derive(Debug, Clone)]
pub struct Search {
    query: Query,
    active_jql: String,
    seen_tokens: Vec<String>,
    seen_ids: HashSet<String>,
}

impl Search {
    /// Starts a search from a prepared query. Nothing is sent yet.
    pub fn start(query: &Query) -> Self {
        Self {
            query: query.clone(),
            active_jql: query.jql().to_owned(),
            seen_tokens: Vec::new(),
            seen_ids: HashSet::new(),
        }
    }

    /// The caller's search ID, returned with every result.
    pub fn search_id(&self) -> u64 {
        self.query.search_id()
    }

    /// Reads the first page. A 400 on a key-shaped query is tried once more
    /// without the key part (see the module docs); any other failure,
    /// including a 400 on that retry, is an error.
    pub async fn first_page(
        &mut self,
        client: &Client,
        saved_ids: &HashSet<String>,
    ) -> Result<RemotePage, SearchError> {
        match self.read_page(client, None, saved_ids).await {
            Err(SearchError::BadRequest) if self.query.key().is_some() => {
                self.active_jql = self.query.text_jql().to_owned();
                self.read_page(client, None, saved_ids).await
            }
            other => other,
        }
    }

    /// Reads the page after `cursor`. The cursor must belong to this search:
    /// a token from another search is never sent.
    pub async fn next_page(
        &mut self,
        client: &Client,
        cursor: &Cursor,
        saved_ids: &HashSet<String>,
    ) -> Result<RemotePage, SearchError> {
        if cursor.search_id != self.query.search_id() || cursor.jql != self.active_jql {
            return Err(SearchError::WrongSearch);
        }
        // `seen_tokens` already holds this token: it was added when Jira offered it. A repeat is
        // found in the reply (`read_page`), so a page that failed can be asked for again.
        self.read_page(client, Some(cursor.token.as_str()), saved_ids)
            .await
    }

    /// Sends one request and maps the reply to a page.
    async fn read_page(
        &mut self,
        client: &Client,
        token: Option<&str>,
        saved_ids: &HashSet<String>,
    ) -> Result<RemotePage, SearchError> {
        let body = request_body(&self.active_jql, token);
        let reply = client
            .post("/rest/api/3/search/jql", &body)
            .await
            .map_err(SearchError::from)?;
        let page = crate::search::parse_page(&reply, None).map_err(SearchError::from)?;
        if page.issues.len() > PAGE_SIZE {
            return Err(SearchError::TooMany);
        }
        if let Some(next) = &page.next_page_token {
            if self.seen_tokens.contains(next) {
                return Err(SearchError::RepeatedToken);
            }
            self.seen_tokens.push(next.clone());
        }
        let mut items = Vec::new();
        for issue in &page.issues {
            if self.seen_ids.insert(issue.id.clone()) {
                items.push(map_issue(issue, saved_ids));
            }
        }
        if items.is_empty() && page.next_page_token.is_some() {
            return Err(SearchError::NoProgress);
        }
        let next = page.next_page_token.map(|token| Cursor {
            search_id: self.query.search_id(),
            jql: self.active_jql.clone(),
            token,
        });
        Ok(RemotePage {
            search_id: self.query.search_id(),
            items,
            next,
        })
    }
}

/// The body of one `POST /rest/api/3/search/jql`. The first page sends no
/// token field at all.
fn request_body(jql: &str, token: Option<&str>) -> Value {
    let mut body = json!({
        "jql": jql,
        "fields": request_fields(None),
        "maxResults": PAGE_SIZE,
    });
    if let Some(token) = token {
        body["nextPageToken"] = json!(token);
    }
    body
}
