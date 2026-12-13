//! Jira issues as typed values.
//!
//! Adapted from ghit's `jira/search.rs` (`map_issue`, `map_links`, `utc`). The
//! differences are on purpose, see `docs/relationships.md` and
//! `docs/timeline.md`:
//!
//! - Every issue, parent and link is kept, also in other projects. ghit drops
//!   them.
//! - Issue, link and link type IDs are kept. The key is data, not identity.
//! - Both direction names of a link type are kept, with the direction of the
//!   link as seen from this issue.
//! - The issue type keeps its `hierarchyLevel`, when Jira sends it.
//! - A date that is missing from the reply is not the same as a date that is
//!   `null`. See [`DateField`].

#[cfg(test)]
#[path = "issue_tests.rs"]
mod tests;

use serde_json::Value;

use crate::api::ApiError;
use crate::day::Day;

/// The fields every search asks for, besides the start date field.
pub const BASE_FIELDS: [&str; 14] = [
    "summary",
    "status",
    "issuetype",
    "parent",
    "issuelinks",
    "duedate",
    "project",
    "labels",
    "assignee",
    "reporter",
    "created",
    "updated",
    "priority",
    "fixVersions",
];

/// The field names to request. `start_field` is the configured start date
/// field, if any.
pub fn request_fields(start_field: Option<&str>) -> Vec<String> {
    let mut fields: Vec<String> = BASE_FIELDS.iter().map(|name| (*name).to_owned()).collect();
    if let Some(id) = start_field {
        fields.push(id.to_owned());
    }
    fields
}

/// What one date field says in one reply.
///
/// - [`DateField::Absent`]: the field is not in the reply. The date is
///   **unknown**. A sync keeps the date it saved before.
/// - [`DateField::Empty`]: the field is `null`. The date is **empty** in Jira.
///   A sync clears the saved date.
/// - [`DateField::Day`]: a calendar day.
/// - [`DateField::Invalid`]: the field is there, but it is not a plain
///   `YYYY-MM-DD` day (for example it has a time). It is treated as unknown,
///   like `Absent`, and never saved as a date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateField {
    /// Not in the reply.
    Absent,
    /// `null` in the reply.
    Empty,
    /// A calendar day.
    Day(Day),
    /// Present, but not a plain day.
    Invalid,
}

/// What a relationship field (`parent`, `issuelinks`) says in one reply. A field
/// with the wrong type is never "none": it is [`Field::Invalid`], so that a sync
/// cannot mistake it for a removed parent or link.
///
/// - `Absent`: not in the reply. Unknown.
/// - `Null`: `null`. For `parent` this means the issue has no parent.
///   (`issuelinks` is never `Null`: Jira documents an array, so `null` is
///   `Invalid`.)
/// - `Value`: read.
/// - `Invalid`: present, but with the wrong type or unreadable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Field<T> {
    /// Not in the reply.
    Absent,
    /// `null` in the reply.
    Null,
    /// Read from the reply.
    Value(T),
    /// Present, but not readable.
    Invalid,
}

impl<T> Field<T> {
    /// The value, if the reply had a readable one.
    pub fn value(&self) -> Option<&T> {
        match self {
            Field::Value(value) => Some(value),
            _ => None,
        }
    }

    /// The value, by value.
    pub fn into_value(self) -> Option<T> {
        match self {
            Field::Value(value) => Some(value),
            _ => None,
        }
    }
}

/// The links of one issue. A link that cannot be read is counted, not dropped
/// without a trace: if `unreadable` is not 0, the list is **incomplete**, and a
/// sync must not treat a link that is missing from it as removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Links {
    /// The links that were read.
    pub items: Vec<Link>,
    /// How many entries could not be read.
    pub unreadable: usize,
}

impl Links {
    /// True if every entry of `issuelinks` was read.
    pub fn is_complete(&self) -> bool {
        self.unreadable == 0
    }
}

/// A status and its category.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    /// The status ID. Boards map statuses to columns by ID. `None` if the reply has none: a sync
    /// then keeps the saved ID (unknown is not cleared).
    pub id: Option<String>,
    /// The status name.
    pub name: Option<String>,
    /// The category key: `new`, `indeterminate` or `done`.
    pub category: Option<String>,
}

/// An issue type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueType {
    /// The type ID.
    pub id: Option<String>,
    /// The name. Sites can rename types, so never use it for logic.
    pub name: Option<String>,
    /// Jira's `hierarchyLevel`: `None` if the reply has none. See
    /// `docs/relationships.md` for what the values mean.
    pub hierarchy_level: Option<i32>,
    /// Whether the type is a subtask type.
    pub subtask: Option<bool>,
}

/// A person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    /// The account ID. Assignment needs it.
    pub account_id: Option<String>,
    /// The display name.
    pub display_name: Option<String>,
}

/// An issue priority. Jira sites name and order their own priorities: the ID and the name are
/// data, never a rank.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Priority {
    /// The priority ID.
    pub id: Option<String>,
    /// The priority name.
    pub name: Option<String>,
}

/// A fix version of an issue (Jira's `fixVersions`). The ID is unique, the name is not: two
/// projects can have a version with the same name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    /// The version ID.
    pub id: String,
    /// The version name.
    pub name: Option<String>,
}

/// An issue that is named by another issue: a parent or a link target. Jira
/// sends only some fields for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueRef {
    /// The issue ID.
    pub id: Option<String>,
    /// The issue key.
    pub key: Option<String>,
    /// The title.
    pub summary: Option<String>,
    /// The status.
    pub status: Option<Status>,
    /// The type.
    pub issue_type: Option<IssueType>,
}

/// Which way a link points, as seen from the issue that holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// This issue is the source: Jira's `outwardIssue` is the other issue.
    Outward,
    /// This issue is the target: Jira's `inwardIssue` is the other issue.
    Inward,
}

/// One link between two issues, as one of them reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// The link ID. The same link has the same ID on both issues.
    pub id: Option<String>,
    /// The link type ID.
    pub type_id: Option<String>,
    /// The link type name, such as `Blocks`.
    pub type_name: String,
    /// The type's inward text, such as `is blocked by`.
    pub inward: String,
    /// The type's outward text, such as `blocks`.
    pub outward: String,
    /// Which way the link points from this issue.
    pub direction: Direction,
    /// The other issue. It can be in another project.
    pub other: IssueRef,
}

impl Link {
    /// The text for this issue's side, such as `blocks`. If the type has no
    /// text for that side, the type name.
    pub fn label(&self) -> &str {
        let text = match self.direction {
            Direction::Outward => &self.outward,
            Direction::Inward => &self.inward,
        };
        if text.is_empty() {
            &self.type_name
        } else {
            text
        }
    }
}

/// One issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    /// The issue ID. It never changes, also when the key does.
    pub id: String,
    /// The issue key.
    pub key: String,
    /// The ID of the project.
    pub project_id: Option<String>,
    /// The key of the project.
    pub project_key: Option<String>,
    /// The title.
    pub summary: Option<String>,
    /// The status.
    pub status: Option<Status>,
    /// The type.
    pub issue_type: Option<IssueType>,
    /// The parent. It can be in another project. See [`Field`].
    pub parent: Field<IssueRef>,
    /// The links on this issue. [`Field::Absent`] means the reply has no
    /// `issuelinks` field, which is not the same as no links. See [`Links`] for
    /// entries that could not be read.
    pub links: Field<Links>,
    /// The labels. Empty also when the reply did not give them: see `unknown`.
    pub labels: Vec<String>,
    /// The assignee, if any.
    pub assignee: Option<Person>,
    /// The reporter, if any.
    pub reporter: Option<Person>,
    /// Which of `labels`, `assignee` and `reporter` the reply did not give (bits of [`unknown`]).
    /// The due date says that itself ([`DateField::Absent`]).
    pub unknown: u8,
    /// When it was created, as UTC `YYYY-MM-DDTHH:MM:SSZ`.
    pub created: Option<String>,
    /// When it last changed, as UTC `YYYY-MM-DDTHH:MM:SSZ`.
    pub updated: Option<String>,
    /// Jira's `duedate`.
    pub due: DateField,
    /// The configured start date field. [`DateField::Absent`] if none is set.
    pub start: DateField,
    /// The priority. Same four states as the dates: `Absent` and `Invalid` keep what is saved,
    /// `Null` clears it.
    pub priority: Field<Priority>,
    /// The fix versions. `Absent` and `Invalid` (also an array with one entry that cannot be read)
    /// keep what is saved. `Null` and an empty array clear it.
    pub versions: Field<Vec<Version>>,
    /// The pull request summary of the Development field (story 6.11). `parse_issue` never reads it:
    /// the client fills it when the site has the field (`pull_summary::fill`).
    pub pulls: crate::pull_summary::PullField,
}

/// The bits of `unknown_fields`: a field whose saved value is not known, which is not the same as
/// "none". The store adds [`unknown::DUE`] itself.
pub mod unknown {
    /// The assignee.
    pub const ASSIGNEE: u8 = 1;
    /// The labels.
    pub const LABELS: u8 = 2;
    /// The due date.
    pub const DUE: u8 = 4;
    /// The reporter. A reply that does not give it keeps the saved one.
    pub const REPORTER: u8 = 8;
}

fn unknown_fields(fields: &Value) -> u8 {
    let mut bits = 0;
    if !fields
        .get("assignee")
        .is_some_and(|v| v.is_object() || v.is_null())
    {
        bits |= unknown::ASSIGNEE;
    }
    if !fields
        .get("labels")
        .is_some_and(|v| v.is_array() || v.is_null())
    {
        bits |= unknown::LABELS;
    }
    if !fields
        .get("reporter")
        .is_some_and(|v| v.is_object() || v.is_null())
    {
        bits |= unknown::REPORTER;
    }
    bits
}

/// Jira's `2024-05-01T10:00:00.000+0000` as the UTC RFC 3339 form. Text that
/// cannot be read stays as it is.
pub(crate) fn utc(stamp: &str) -> String {
    chrono::DateTime::parse_from_str(stamp, "%Y-%m-%dT%H:%M:%S%.f%z")
        .or_else(|_| chrono::DateTime::parse_from_rfc3339(stamp))
        .map(|at| {
            at.with_timezone(&chrono::Utc)
                .format("%Y-%m-%dT%H:%M:%SZ")
                .to_string()
        })
        .unwrap_or_else(|_| stamp.to_owned())
}

/// An issue ID from a reply: text or a whole number.
pub(crate) fn id_of(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Number(number) => number
            .as_u64()
            .map(|n| n.to_string())
            .or_else(|| number.as_i64().map(|n| n.to_string())),
        _ => None,
    }
}

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn parse_status(value: Option<&Value>) -> Option<Status> {
    let value = value.filter(|value| value.is_object())?;
    Some(Status {
        id: id_of(value.get("id")),
        name: text(value, "name"),
        category: value
            .get("statusCategory")
            .and_then(|category| text(category, "key")),
    })
}

fn parse_type(value: Option<&Value>) -> Option<IssueType> {
    let value = value.filter(|value| value.is_object())?;
    Some(IssueType {
        id: text(value, "id"),
        name: text(value, "name"),
        hierarchy_level: value
            .get("hierarchyLevel")
            .and_then(Value::as_i64)
            .and_then(|level| i32::try_from(level).ok()),
        subtask: value.get("subtask").and_then(Value::as_bool),
    })
}

fn parse_person(value: Option<&Value>) -> Option<Person> {
    let value = value.filter(|value| value.is_object())?;
    Some(Person {
        account_id: text(value, "accountId"),
        display_name: text(value, "displayName"),
    })
}

fn parse_ref(value: &Value) -> Option<IssueRef> {
    if !value.is_object() {
        return None;
    }
    let id = text(value, "id");
    let key = text(value, "key");
    if id.is_none() && key.is_none() {
        return None;
    }
    let fields = value.get("fields");
    Some(IssueRef {
        id,
        key,
        summary: fields.and_then(|fields| text(fields, "summary")),
        status: parse_status(fields.and_then(|fields| fields.get("status"))),
        issue_type: parse_type(fields.and_then(|fields| fields.get("issuetype"))),
    })
}

/// The links of one `issuelinks` array. An entry that cannot be read (not an
/// object, with neither or both of `outwardIssue` and `inwardIssue`, without a
/// link type object, or naming an issue without an ID and key) is counted in
/// [`Links::unreadable`].
fn parse_links(list: &[Value]) -> Links {
    let mut links = Links {
        items: Vec::new(),
        unreadable: 0,
    };
    for link in list {
        let Some(kind) = link.get("type").filter(|kind| kind.is_object()) else {
            links.unreadable += 1;
            continue;
        };
        let (direction, other) = match (link.get("outwardIssue"), link.get("inwardIssue")) {
            (Some(issue), None) => (Direction::Outward, parse_ref(issue)),
            (None, Some(issue)) => (Direction::Inward, parse_ref(issue)),
            _ => {
                links.unreadable += 1;
                continue;
            }
        };
        let Some(other) = other else {
            links.unreadable += 1;
            continue;
        };
        links.items.push(Link {
            id: text(link, "id"),
            type_id: text(kind, "id"),
            type_name: text(kind, "name").unwrap_or_default(),
            inward: text(kind, "inward").unwrap_or_default(),
            outward: text(kind, "outward").unwrap_or_default(),
            direction,
            other,
        });
    }
    links
}

fn parse_parent(fields: &Value) -> Field<IssueRef> {
    match fields.get("parent") {
        None => Field::Absent,
        Some(Value::Null) => Field::Null,
        Some(value) => parse_ref(value).map_or(Field::Invalid, Field::Value),
    }
}

fn parse_link_field(fields: &Value) -> Field<Links> {
    match fields.get("issuelinks") {
        None => Field::Absent,
        Some(Value::Array(list)) => Field::Value(parse_links(list)),
        Some(_) => Field::Invalid,
    }
}

fn parse_date(fields: &Value, name: &str) -> DateField {
    match fields.get(name) {
        None => DateField::Absent,
        Some(Value::Null) => DateField::Empty,
        Some(Value::String(text)) => Day::parse(text).map_or(DateField::Invalid, DateField::Day),
        Some(_) => DateField::Invalid,
    }
}

fn parse_priority(fields: &Value) -> Field<Priority> {
    match fields.get("priority") {
        None => Field::Absent,
        Some(Value::Null) => Field::Null,
        Some(value) if value.is_object() => {
            let id = id_of(value.get("id"));
            let name = text(value, "name");
            if id.is_none() && name.is_none() {
                Field::Invalid
            } else {
                Field::Value(Priority { id, name })
            }
        }
        Some(_) => Field::Invalid,
    }
}

fn parse_versions(fields: &Value) -> Field<Vec<Version>> {
    match fields.get("fixVersions") {
        None => Field::Absent,
        Some(Value::Null) => Field::Null,
        Some(Value::Array(list)) => {
            let mut versions: Vec<Version> = Vec::new();
            for entry in list {
                let Some(id) = id_of(entry.get("id")) else {
                    return Field::Invalid;
                };
                if !versions.iter().any(|seen| seen.id == id) {
                    versions.push(Version {
                        id,
                        name: text(entry, "name"),
                    });
                }
            }
            Field::Value(versions)
        }
        Some(_) => Field::Invalid,
    }
}

/// Reads one issue from a search or bulk fetch reply. An issue without a string
/// `id` and `key` is a bad reply.
pub fn parse_issue(value: &Value, start_field: Option<&str>) -> Result<Issue, ApiError> {
    let id = id_of(value.get("id")).ok_or(ApiError::BadReply)?;
    let key = text(value, "key").ok_or(ApiError::BadReply)?;
    let empty = Value::Null;
    let fields = value.get("fields").unwrap_or(&empty);
    let project = fields.get("project");
    let stamp = |name: &str| text(fields, name).map(|at| utc(&at));
    Ok(Issue {
        id,
        key,
        project_id: project.and_then(|project| text(project, "id")),
        project_key: project.and_then(|project| text(project, "key")),
        summary: text(fields, "summary"),
        status: parse_status(fields.get("status")),
        issue_type: parse_type(fields.get("issuetype")),
        parent: parse_parent(fields),
        links: parse_link_field(fields),
        labels: fields
            .get("labels")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        assignee: parse_person(fields.get("assignee")),
        reporter: parse_person(fields.get("reporter")),
        unknown: unknown_fields(fields),
        created: stamp("created"),
        updated: stamp("updated"),
        due: parse_date(fields, "duedate"),
        start: start_field.map_or(DateField::Absent, |name| parse_date(fields, name)),
        priority: parse_priority(fields),
        versions: parse_versions(fields),
        pulls: crate::pull_summary::PullField::Absent,
    })
}
