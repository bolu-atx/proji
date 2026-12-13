//! The details of one issue from Jira: the fields the pane shows, the description and EVERY comment.
//!
//! Reads only, by the issue's ID (never its key, which a move changes):
//! `GET /rest/api/3/issue/{id}?fields=...` and then
//! `GET /rest/api/3/issue/{id}/comment?startAt=N&maxResults=100&orderBy=created` for each page,
//! oldest first. Then the GitHub pull requests (story 4.6, `pull_requests.rs`), whose problems never
//! fail the read. Rules:
//!
//! - The reply must be for the issue that was asked for.
//! - Missing data is unknown, never empty. A property is in [`IssueDetail::props`] only if the reply
//!   had it: `null` is saved as `null` (known to be empty), an absent or unreadable field is left
//!   out. The description and each comment body are [`Doc`]s with the same three states.
//! - The comments are complete or the whole read is an error. A bad total, a page that does not
//!   start where it was asked to, a page with no new comments before the total is reached, a
//!   comment ID that comes twice, a total that changes, or more than [`MAX_COMMENT_PAGES`] pages is
//!   [`ApiError::BadReply`], never a short list that looks complete.
//! - Only the account ID and the display name of a person are kept. No email is read or saved.
//! - Descriptions and comment bodies stay raw ADF JSON here. `store/details.rs` saves them as they
//!   are, and `detail_view.rs` converts them (`adf.rs`) when they are read.
//!
//! `before` runs before each request. When it returns `false` the read stops with
//! [`FetchError::Stopped`] and sends nothing more: the engine uses it for a hold or a stop.

use serde_json::{Map, Value, json};

use crate::api::{ApiError, Client};
use crate::day::Day;
use crate::issue::{id_of, utc};
use crate::pull_requests::PullRequests;

#[cfg(test)]
#[path = "detail_tests.rs"]
mod tests;

/// Comments per page. Jira may send fewer.
pub const COMMENT_PAGE: usize = 100;
/// The most comment pages that are read. More is a bad reply.
pub const MAX_COMMENT_PAGES: usize = 100;

/// Why a read of details failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchError {
    /// A request failed, or the reply cannot be trusted.
    Api(ApiError),
    /// `before` said stop: no request was sent for the step that it stopped.
    Stopped,
}

impl From<ApiError> for FetchError {
    fn from(error: ApiError) -> Self {
        FetchError::Api(error)
    }
}

/// A body from a reply, with the three states that matter.
#[derive(Debug, Clone, PartialEq)]
pub enum Doc {
    /// The field is not in the reply, or is not an ADF document. Unknown.
    Unknown,
    /// The field is `null`: Jira says that there is nothing.
    None,
    /// An ADF document, as sent.
    Doc(Value),
}

/// One comment, raw.
#[derive(Debug, Clone, PartialEq)]
pub struct CommentRaw {
    /// The comment ID.
    pub id: String,
    /// The author's account ID, if the reply had one.
    pub author_id: Option<String>,
    /// The author's display name, if the reply had one.
    pub author_name: Option<String>,
    /// When it was written, as UTC `YYYY-MM-DDTHH:MM:SSZ`.
    pub created: Option<String>,
    /// The body.
    pub body: Doc,
}

/// One issue's details, raw.
#[derive(Debug, Clone, PartialEq)]
pub struct IssueDetail {
    /// The issue ID. Equal to the one that was asked for.
    pub id: String,
    /// The issue key at the time of the read.
    pub key: String,
    /// The `updated` value of the issue that was read, as UTC.
    pub updated: Option<String>,
    /// The known properties: see the module text. Keys: `type`, `status`, `priority`, `assignee`,
    /// `reporter` (objects with `accountId` and `displayName`), `labels`, `versions`, `created`,
    /// `updated`, `due`, `start`, `parent`, and for the marks `statusCategory` and `priorityId`.
    pub props: Map<String, Value>,
    /// The description.
    pub description: Doc,
    /// Every comment, oldest first.
    pub comments: Vec<CommentRaw>,
    /// The GitHub pull requests (story 4.6, `pull_requests.rs`).
    pub pull_requests: PullRequests,
    /// The overall summary of the same read, for the issue's marker (story 6.11). `Absent`: not read.
    pub pull_summary: crate::pull_summary::PullField,
}

/// The fields of the first request. `start_field` is the configured start date field.
pub fn fields(start_field: Option<&str>) -> String {
    let mut list = vec![
        "summary",
        "status",
        "issuetype",
        "priority",
        "assignee",
        "reporter",
        "labels",
        "created",
        "updated",
        "duedate",
        "fixVersions",
        "parent",
        "description",
    ];
    if let Some(field) = start_field {
        list.push(field);
    }
    list.join(",")
}

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// `{accountId, displayName}` of a person, or `None` if it is not a person object.
fn person(value: &Value) -> Option<Value> {
    value.is_object().then(|| {
        json!({"accountId": text(value, "accountId"), "displayName": text(value, "displayName")})
    })
}

fn names(value: &Value) -> Option<Value> {
    let list = value.as_array()?;
    Some(Value::Array(
        list.iter()
            .filter_map(|item| {
                item.as_str()
                    .or_else(|| item.get("name").and_then(Value::as_str))
            })
            .map(|name| Value::String(name.to_owned()))
            .collect(),
    ))
}

/// Puts one property: absent (or unreadable) leaves it out, `null` saves `null`.
fn put(
    props: &mut Map<String, Value>,
    fields: &Value,
    name: &str,
    key: &str,
    read: impl Fn(&Value) -> Option<Value>,
) {
    match fields.get(name) {
        None => {}
        Some(Value::Null) => {
            props.insert(key.to_owned(), Value::Null);
        }
        Some(value) => {
            if let Some(read) = read(value) {
                props.insert(key.to_owned(), read);
            }
        }
    }
}

fn day(value: &Value) -> Option<Value> {
    Day::parse(value.as_str()?).map(|day| Value::String(day.to_string()))
}

fn name_of(value: &Value) -> Option<Value> {
    text(value, "name").map(Value::String)
}

fn doc(fields: &Value, name: &str) -> Doc {
    match fields.get(name) {
        Some(Value::Null) => Doc::None,
        Some(value) if value.is_object() => Doc::Doc(value.clone()),
        _ => Doc::Unknown,
    }
}

/// Reads the issue reply. `asked` is the ID that the request was for.
pub fn parse_detail(
    reply: &Value,
    asked: &str,
    start_field: Option<&str>,
) -> Result<IssueDetail, ApiError> {
    let id = id_of(reply.get("id")).ok_or(ApiError::BadReply)?;
    if id != asked {
        return Err(ApiError::BadReply);
    }
    let key = text(reply, "key").ok_or(ApiError::BadReply)?;
    let empty = Value::Null;
    let fields = reply.get("fields").unwrap_or(&empty);
    let mut props = Map::new();
    put(&mut props, fields, "issuetype", "type", name_of);
    put(&mut props, fields, "status", "status", name_of);
    // For the marks of the pane (`detail_view/marks.rs`).
    put(&mut props, fields, "status", "statusCategory", |v| {
        text(v.get("statusCategory")?, "key").map(Value::String)
    });
    put(&mut props, fields, "priority", "priority", name_of);
    put(&mut props, fields, "priority", "priorityId", |v| {
        id_of(v.get("id")).map(Value::String)
    });
    put(&mut props, fields, "assignee", "assignee", person);
    put(&mut props, fields, "reporter", "reporter", person);
    put(&mut props, fields, "labels", "labels", |v| {
        v.as_array().map(|list| {
            Value::Array(
                list.iter()
                    .filter_map(|item| item.as_str().map(|s| Value::String(s.to_owned())))
                    .collect(),
            )
        })
    });
    put(&mut props, fields, "fixVersions", "versions", names);
    let stamp = |value: &Value| value.as_str().map(|at| Value::String(utc(at)));
    put(&mut props, fields, "created", "created", stamp);
    put(&mut props, fields, "updated", "updated", stamp);
    put(&mut props, fields, "duedate", "due", day);
    if let Some(field) = start_field {
        put(&mut props, fields, field, "start", day);
    }
    put(&mut props, fields, "parent", "parent", |v| {
        text(v, "key").map(Value::String)
    });
    let updated = props
        .get("updated")
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok(IssueDetail {
        id,
        key,
        updated,
        props,
        description: doc(fields, "description"),
        comments: Vec::new(),
        pull_requests: PullRequests::NotRead,
        pull_summary: crate::pull_summary::PullField::Absent,
    })
}

/// Collects the pages of the comments and checks every rule of the module text.
#[derive(Debug, Default)]
pub struct Collector {
    total: Option<usize>,
    comments: Vec<CommentRaw>,
    pages: usize,
}

/// What the collector wants next.
#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    /// Ask for the page that starts here.
    More(usize),
    /// Every comment is here.
    Done,
}

impl Collector {
    /// Where the next page starts (0 for the first).
    pub fn start_at(&self) -> usize {
        self.comments.len()
    }

    /// Takes one reply. `asked` is the `startAt` that the request had.
    pub fn push(&mut self, reply: &Value, asked: usize) -> Result<Next, ApiError> {
        self.pages += 1;
        if self.pages > MAX_COMMENT_PAGES {
            return Err(ApiError::BadReply);
        }
        let total = reply
            .get("total")
            .and_then(Value::as_u64)
            .and_then(|total| usize::try_from(total).ok())
            .filter(|total| *total <= MAX_COMMENT_PAGES * COMMENT_PAGE)
            .ok_or(ApiError::BadReply)?;
        match self.total {
            None => self.total = Some(total),
            // The list changed while it was read: it cannot be complete.
            Some(first) if first != total => return Err(ApiError::BadReply),
            Some(_) => {}
        }
        if reply.get("startAt").and_then(Value::as_u64) != u64::try_from(asked).ok() {
            return Err(ApiError::BadReply);
        }
        let page = reply
            .get("comments")
            .and_then(Value::as_array)
            .ok_or(ApiError::BadReply)?;
        if page.is_empty() && self.comments.len() < total {
            return Err(ApiError::BadReply);
        }
        for item in page {
            let comment = parse_comment(item)?;
            if self.comments.iter().any(|seen| seen.id == comment.id) {
                return Err(ApiError::BadReply);
            }
            self.comments.push(comment);
        }
        if self.comments.len() > total {
            return Err(ApiError::BadReply);
        }
        Ok(if self.comments.len() == total {
            Next::Done
        } else {
            Next::More(self.comments.len())
        })
    }

    /// The comments, once [`Next::Done`] came.
    pub fn finish(self) -> Vec<CommentRaw> {
        self.comments
    }
}

fn parse_comment(item: &Value) -> Result<CommentRaw, ApiError> {
    let id = id_of(item.get("id")).ok_or(ApiError::BadReply)?;
    let author = item.get("author").filter(|a| a.is_object());
    Ok(CommentRaw {
        id,
        author_id: author.and_then(|a| text(a, "accountId")),
        author_name: author.and_then(|a| text(a, "displayName")),
        created: text(item, "created").map(|at| utc(&at)),
        body: doc(item, "body"),
    })
}

/// True for an ID that Jira could have made: digits only. Never a key, never a path.
pub fn is_issue_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit())
}

impl Client {
    /// Reads one issue's details and every comment. See the module text.
    pub async fn issue_detail(
        &self,
        id: &str,
        start_field: Option<&str>,
        before: &(dyn Fn() -> bool + Sync),
    ) -> Result<IssueDetail, FetchError> {
        if !is_issue_id(id) {
            return Err(ApiError::NotFound.into());
        }
        if !before() {
            return Err(FetchError::Stopped);
        }
        let reply = self
            .get(&format!(
                "/rest/api/3/issue/{id}?fields={}",
                fields(start_field)
            ))
            .await?;
        let mut detail = parse_detail(&reply, id, start_field)?;
        let mut collector = Collector::default();
        let mut start = 0;
        loop {
            if !before() {
                return Err(FetchError::Stopped);
            }
            let page = self
                .get(&format!(
                    "/rest/api/3/issue/{id}/comment?startAt={start}&maxResults={COMMENT_PAGE}&orderBy=created"
                ))
                .await?;
            match collector.push(&page, start)? {
                Next::Done => break,
                Next::More(at) => start = at,
            }
        }
        detail.comments = collector.finish();
        (detail.pull_requests, detail.pull_summary) = self.pull_requests(id, before).await?;
        Ok(detail)
    }
}
