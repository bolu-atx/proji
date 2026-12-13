//! Issue search: the JQL, the `search/jql` paging client and the lookup of
//! issues by ID.
//!
//! The JQL builders are copied from ghit's `jira/search.rs` with their tests.
//! The client uses Jira's current paged search, `POST /rest/api/3/search/jql`
//! with `nextPageToken`, and `POST /rest/api/3/issue/bulkfetch` for lookups by
//! ID. Not copied: the row cap, the sidebar rows, the `Retry-After` handling
//! (story 3.2) and ghit's `/` query translation (`jira/query.rs`, which is
//! built on GitHub search syntax).

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;

mod confirm;

pub use confirm::{Changed, Checked};

use serde_json::{Value, json};

use crate::api::{ApiError, Client};
use crate::issue::{Issue, id_of, parse_issue, request_fields};

/// Issues per page. Jira may send fewer when many fields are requested. The
/// documented most is 5000.
const PAGE_SIZE: usize = 100;
/// The documented most for one bulk fetch that asks for all navigable fields.
const BULK_SIZE: usize = 100;
/// A guard against a reply that never ends.
const MAX_PAGES: usize = 10_000;

/// Quotes a JQL string value.
pub fn quote(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The JQL of one sync. `delta_minutes` reaches back that far for changed
/// issues only (relative times need no time zone, unlike absolute ones, which
/// Jira reads in the account's zone). Otherwise it lists every open issue plus
/// the closed ones updated within `closed_hours` (0 = all).
///
/// This is ghit's form (newest change first, `updated` for closed issues). The full sync of
/// story 2.4 does not use it: see `sync/jql.rs` (oldest first, `statusCategoryChangedDate`).
/// Story 3.1 may reuse the delta part.
pub fn jql(project: &str, delta_minutes: Option<i64>, closed_hours: u64) -> String {
    let key = quote(project);
    let filter = match (delta_minutes, closed_hours) {
        (Some(minutes), _) => format!(" AND updated >= {}", quote(&format!("-{minutes}m"))),
        (None, 0) => String::new(),
        (None, hours) => format!(
            " AND (statusCategory != Done OR (statusCategory = Done AND updated >= {}))",
            quote(&format!("-{hours}h"))
        ),
    };
    format!("project = {key}{filter} ORDER BY updated DESC")
}

/// Minutes from `since` to `now`, with a margin for clock skew and the minute
/// resolution of JQL times.
pub fn delta_minutes(
    since: chrono::DateTime<chrono::Utc>,
    now: chrono::DateTime<chrono::Utc>,
) -> i64 {
    (now - since).num_minutes().max(0) + 3
}

/// One page of search results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// The issues on this page.
    pub issues: Vec<Issue>,
    /// The token for the next page. `None` on the last page.
    pub next_page_token: Option<String>,
}

/// Reads one search reply.
///
/// The spec (`SearchAndReconcileResults` in Atlassian's OpenAPI file) says that
/// `isLast` "Indicates whether this is the last page of the paginated response"
/// and that `nextPageToken` is a "Continuation token to fetch the next page. If
/// this result represents the last or the only page this token will be null."
/// So a reply is complete only if `isLast` is `true` and there is no token. It
/// goes on only if `isLast` is `false` and there is a non-empty text token. Any
/// other shape is a bad reply, because treating it as the last page could lose
/// issues, and an error loses none:
///
/// - `isLast` missing or not a boolean (the spec does not say a reply may omit
///   it, and a reply with neither field could be a last page or a cut-off one);
/// - `isLast` false with no token (more pages are promised and none can be read);
/// - `isLast` true with a token (the two fields disagree);
/// - a token that is empty or not text.
pub(crate) fn parse_page(page: &Value, start_field: Option<&str>) -> Result<Page, ApiError> {
    let issues = page
        .get("issues")
        .and_then(Value::as_array)
        .ok_or(ApiError::BadReply)?
        .iter()
        .map(|issue| parse_issue(issue, start_field))
        .collect::<Result<Vec<_>, _>>()?;
    let last = page
        .get("isLast")
        .and_then(Value::as_bool)
        .ok_or(ApiError::BadReply)?;
    let token = match page.get("nextPageToken") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) if !text.is_empty() => Some(text.clone()),
        Some(_) => return Err(ApiError::BadReply),
    };
    match (last, token) {
        (true, None) => Ok(Page {
            issues,
            next_page_token: None,
        }),
        (false, Some(token)) => Ok(Page {
            issues,
            next_page_token: Some(token),
        }),
        _ => Err(ApiError::BadReply),
    }
}

/// The result of a lookup by ID. Every distinct requested ID is in exactly one
/// of the three lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    /// The issues Jira returned, for requested IDs.
    pub found: Vec<Issue>,
    /// IDs whose lookup failed, or could not be matched to a result. Keep what
    /// you have saved for these. Never remove them.
    pub failed: Vec<String>,
    /// IDs that Jira answered for, without an issue and without an error: the
    /// issue does not exist or the account may not see it.
    pub not_found: Vec<String>,
}

/// Sorts one chunk of a bulk fetch reply into the three lists. `ids` are the
/// distinct IDs that were asked for. See [`Client::issues_by_id`].
///
/// The official reply (`BulkIssueResults`) is `issues` plus `issueErrors`, a list
/// of `{id, errorMessage}` that "is empty when there are no errors". An ID is
/// `not_found` only when the reply is fully understood: `issues` and
/// `issueErrors` are lists, and every entry could be matched. Otherwise each ID
/// in the chunk that was not returned is `failed`.
pub(crate) fn sort_chunk(
    ids: &[String],
    reply: &Value,
    start_field: Option<&str>,
    out: &mut Fetched,
) -> Result<(), ApiError> {
    let issues = reply
        .get("issues")
        .and_then(Value::as_array)
        .ok_or(ApiError::BadReply)?;
    let mut understood = true;
    let mut error_ids: Vec<String> = Vec::new();
    match reply.get("issueErrors") {
        Some(Value::Array(list)) => {
            for entry in list {
                match id_of(entry.get("id")) {
                    Some(id) if ids.contains(&id) => error_ids.push(id),
                    _ => understood = false,
                }
            }
        }
        _ => understood = false,
    }
    let mut found: Vec<Issue> = Vec::new();
    let mut bad_ids: Vec<String> = Vec::new();
    for entry in issues {
        match parse_issue(entry, start_field) {
            Ok(issue) if ids.contains(&issue.id) => found.push(issue),
            Ok(_) => {}
            Err(_) => match id_of(entry.get("id")) {
                Some(id) if ids.contains(&id) => bad_ids.push(id),
                _ => understood = false,
            },
        }
    }
    for id in ids {
        let is_failed = error_ids.contains(id) || bad_ids.contains(id);
        let issue = found.iter().position(|issue| &issue.id == id);
        match (is_failed, issue) {
            (false, Some(at)) => out.found.push(found.swap_remove(at)),
            (true, _) => out.failed.push(id.clone()),
            (false, None) if !understood => out.failed.push(id.clone()),
            (false, None) => out.not_found.push(id.clone()),
        }
    }
    Ok(())
}

impl Client {
    /// The fields an issue read asks for: [`request_fields`] and the Development field, if the site
    /// has one (story 6.11).
    pub(crate) fn wanted_fields(&self, start_field: Option<&str>) -> Vec<String> {
        let mut fields = request_fields(start_field);
        if let Some(id) = self.pull_field() {
            fields.push(id.to_owned());
        }
        fields
    }

    /// Runs `jql` and returns one page. `token` is the previous page's
    /// `next_page_token`, or `None` for the first page.
    pub async fn search_page(
        &self,
        jql: &str,
        start_field: Option<&str>,
        token: Option<&str>,
    ) -> Result<Page, ApiError> {
        let mut body = json!({
            "jql": jql,
            "fields": self.wanted_fields(start_field),
            "maxResults": PAGE_SIZE,
        });
        if let Some(token) = token {
            body["nextPageToken"] = json!(token);
        }
        let reply = self.post("/rest/api/3/search/jql", &body).await?;
        let mut page = parse_page(&reply, start_field)?;
        crate::pull_summary::fill(&mut page.issues, &reply, self.pull_field());
        Ok(page)
    }

    /// Like [`Client::search_page`], but only with `fields`: the rest of each issue is not known, so
    /// never save it as an issue.
    pub async fn search_fields(
        &self,
        jql: &str,
        fields: &[&str],
        token: Option<&str>,
    ) -> Result<Page, ApiError> {
        let mut body = json!({"jql": jql, "fields": fields, "maxResults": PAGE_SIZE});
        if let Some(token) = token {
            body["nextPageToken"] = json!(token);
        }
        let reply = self.post("/rest/api/3/search/jql", &body).await?;
        parse_page(&reply, None)
    }

    /// Runs `jql` and reads every page. There is no cap on the rows. A page
    /// token that repeats, or more than 10,000 pages, is a bad reply.
    pub async fn search_all(
        &self,
        jql: &str,
        start_field: Option<&str>,
    ) -> Result<Vec<Issue>, ApiError> {
        let mut issues = Vec::new();
        let mut token: Option<String> = None;
        let mut seen: Vec<String> = Vec::new();
        for _ in 0..MAX_PAGES {
            let page = self.search_page(jql, start_field, token.as_deref()).await?;
            issues.extend(page.issues);
            let Some(next) = page.next_page_token else {
                return Ok(issues);
            };
            if seen.contains(&next) {
                return Err(ApiError::BadReply);
            }
            seen.push(next.clone());
            token = Some(next);
        }
        Err(ApiError::BadReply)
    }

    /// Looks issues up by ID, 100 at a time, for context issues and for
    /// confirming removals. Repeated IDs are asked for once. A request that
    /// fails as a whole (HTTP error, timeout, no `issues` list) is an error:
    /// nothing is returned. Problems with single entries never discard the other
    /// IDs: they become `failed`. See [`Fetched`].
    pub async fn issues_by_id(
        &self,
        ids: &[String],
        start_field: Option<&str>,
    ) -> Result<Fetched, ApiError> {
        let mut distinct: Vec<String> = Vec::new();
        for id in ids {
            if !distinct.contains(id) {
                distinct.push(id.clone());
            }
        }
        let mut out = Fetched {
            found: Vec::new(),
            failed: Vec::new(),
            not_found: Vec::new(),
        };
        for chunk in distinct.chunks(BULK_SIZE) {
            let body = json!({
                "issueIdsOrKeys": chunk,
                "fields": self.wanted_fields(start_field),
            });
            let reply = self.post("/rest/api/3/issue/bulkfetch", &body).await?;
            let before = out.found.len();
            sort_chunk(chunk, &reply, start_field, &mut out)?;
            crate::pull_summary::fill(&mut out.found[before..], &reply, self.pull_field());
        }
        Ok(out)
    }
}
