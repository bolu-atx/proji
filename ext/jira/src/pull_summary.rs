//! The pull request summary of an issue (story 6.11), read in bulk with the sync search: no request
//! per issue.
//!
//! Jira's "Development" field is found by its schema (`custom` ends in `:devsummarycf`), never by
//! name or ID. A real site (2026-12-12) sent its value as a **string**, not JSON:
//!
//! ```text
//! {pullrequest={dataType=pullrequest, state=DECLINED, stateCount=1}, json={"cachedValue":{"errors":[],
//! "summary":{"pullrequest":{"overall":{"count":1,"state":"DECLINED","open":false,...},...}}},"isStale":true}}
//! ```
//!
//! Only the JSON after `json=` is read: `cachedValue.summary.pullrequest.overall` (`count`, `state`,
//! `open`). It is Jira's cached summary and can be out of date (`isStale`). The dev-status summary of
//! story 4.6 has the same `summary.pullrequest.overall` shape, so opening an issue's details updates
//! it (see `docs/architecture.md`).
//!
//! Nothing here ever fails a sync: a value that cannot be read is [`PullField::Unknown`].

use std::collections::HashMap;

use serde_json::Value;

use crate::fields::FieldInfo;
use crate::issue::Issue;

#[cfg(test)]
#[path = "pull_summary_tests.rs"]
mod tests;

/// The end of the schema's `custom` text of the Development field.
const SCHEMA_END: &str = ":devsummarycf";

/// The overall state that Jira gives for all the pull requests of an issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overall {
    /// `OPEN`.
    Open,
    /// `MERGED`.
    Merged,
    /// `DECLINED`.
    Declined,
    /// Any other state.
    Other,
}

impl Overall {
    /// The saved name.
    pub fn name(self) -> &'static str {
        match self {
            Overall::Open => "open",
            Overall::Merged => "merged",
            Overall::Declined => "declined",
            Overall::Other => "other",
        }
    }

    /// From Jira's state or a saved name (any case). Anything else is `Other`.
    pub fn of(name: &str) -> Self {
        match name.to_ascii_lowercase().as_str() {
            "open" => Overall::Open,
            "merged" => Overall::Merged,
            "declined" => Overall::Declined,
            _ => Overall::Other,
        }
    }
}

/// A summary with at least one pull request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    /// How many pull requests. Always above 0.
    pub count: u32,
    /// The overall state.
    pub state: Overall,
    /// True if any of them is open.
    pub open: bool,
    /// Jira's `overall.lastUpdated`, in milliseconds since 1970, if it gave one. It says how fresh a
    /// cached value is (see `store/save/upsert.rs`).
    pub updated: Option<i64>,
}

/// What one reply says about the pull requests of an issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PullField {
    /// Not asked for (the site has no Development field). The saved summary is kept.
    Absent,
    /// No pull requests: the field is missing from the reply, `null`, empty, or its count is 0.
    /// Jira leaves an empty field out of a search reply, so a missing field is "none" here.
    None,
    /// The value could not be read.
    Unknown,
    /// At least one pull request.
    Some(Summary),
}

/// The ID of the Development field, from the site's field list. `None` if the site has none.
pub fn find_field(fields: &[FieldInfo]) -> Option<String> {
    fields
        .iter()
        .find(|field| {
            field
                .schema_custom
                .as_deref()
                .is_some_and(|custom| custom.ends_with(SCHEMA_END))
                && crate::boards::is_field_id(&field.id)
        })
        .map(|field| field.id.clone())
}

/// Reads `summary.pullrequest.overall` of a summary object: the `cachedValue` of the field, or the
/// reply of the dev-status summary. Errors (`errors` not empty), no `summary` or a `summary` with no
/// `pullrequest` is `Unknown`: it never says "none".
pub fn of_summary(value: &Value) -> PullField {
    if value
        .get("errors")
        .and_then(Value::as_array)
        .is_some_and(|errors| !errors.is_empty())
    {
        return PullField::Unknown;
    }
    let Some(summary) = value.get("summary").filter(|s| s.is_object()) else {
        return PullField::Unknown;
    };
    let Some(pulls) = summary.get("pullrequest") else {
        return PullField::Unknown;
    };
    let Some(overall) = pulls.get("overall") else {
        return PullField::Unknown;
    };
    let Some(count) = overall.get("count").and_then(Value::as_u64) else {
        return PullField::Unknown;
    };
    if count == 0 {
        return PullField::None;
    }
    PullField::Some(Summary {
        count: u32::try_from(count).unwrap_or(u32::MAX),
        state: overall
            .get("state")
            .and_then(Value::as_str)
            .map_or(Overall::Other, Overall::of),
        open: overall.get("open").and_then(Value::as_bool) == Some(true),
        updated: overall
            .get("lastUpdated")
            .and_then(Value::as_str)
            .and_then(millis),
    })
}

/// A time as Jira writes it (`2026-12-01T10:00:00.000+0000`) or as RFC 3339, in milliseconds since
/// 1970. `None` if it cannot be read.
pub fn millis(text: &str) -> Option<i64> {
    chrono::DateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S%.f%z")
        .or_else(|_| chrono::DateTime::parse_from_rfc3339(text))
        .ok()
        .map(|time| time.timestamp_millis())
}

/// Reads the field's text. Only the JSON after `json=` is read; the rest is ignored.
pub fn parse_text(text: &str) -> PullField {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed == "{}" {
        return PullField::None;
    }
    let Some(at) = trimmed.find("json=") else {
        return PullField::Unknown;
    };
    // The JSON object ends before the `}` that closes the outer text: read one value, ignore the rest.
    let mut values = serde_json::Deserializer::from_str(&trimmed[at + 5..]).into_iter::<Value>();
    match values.next() {
        Some(Ok(json)) => json
            .get("cachedValue")
            .map_or(PullField::Unknown, of_summary),
        _ => PullField::Unknown,
    }
}

/// Reads the field `field` of one issue of a reply. `None` (no field on the site) is `Absent`.
pub fn read(entry: &Value, field: Option<&str>) -> PullField {
    let Some(field) = field else {
        return PullField::Absent;
    };
    match entry.get("fields").and_then(|fields| fields.get(field)) {
        None | Some(Value::Null) => PullField::None,
        Some(Value::String(text)) => parse_text(text),
        Some(_) => PullField::Unknown,
    }
}

/// Sets the summary of each issue from its entry in `reply` (`reply.issues`), matched by ID.
pub fn fill(issues: &mut [Issue], reply: &Value, field: Option<&str>) {
    if field.is_none() {
        return;
    }
    let entries: HashMap<&str, &Value> = reply
        .get("issues")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some((entry.get("id")?.as_str()?, entry)))
        .collect();
    for issue in issues {
        if let Some(entry) = entries.get(issue.id.as_str()) {
            issue.pulls = read(entry, field);
        }
    }
}

/// The saved columns of a summary. `None` for `Absent`: keep what is saved.
pub fn columns(field: PullField) -> Option<Columns> {
    match field {
        PullField::Absent => None,
        PullField::None => Some(Columns::bare("none")),
        PullField::Unknown => Some(Columns::bare("unknown")),
        PullField::Some(s) => Some(Columns {
            state: s.state.name(),
            count: Some(s.count),
            open: Some(s.open),
            updated: s.updated,
        }),
    }
}

/// The saved columns `pr_state`, `pr_count`, `pr_open`, and Jira's `lastUpdated` of the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Columns {
    /// `pr_state`.
    pub state: &'static str,
    /// `pr_count`.
    pub count: Option<u32>,
    /// `pr_open`.
    pub open: Option<bool>,
    /// `overall.lastUpdated` in milliseconds, if Jira gave it.
    pub updated: Option<i64>,
}

impl Columns {
    fn bare(state: &'static str) -> Self {
        Columns {
            state,
            count: None,
            open: None,
            updated: None,
        }
    }
}

/// From the saved columns. A row with no summary (NULL) is `Absent`: no marker.
pub fn from_columns(state: Option<&str>, count: Option<i64>, open: Option<i64>) -> PullField {
    match state {
        None => PullField::Absent,
        Some("none") => PullField::None,
        Some("unknown") => PullField::Unknown,
        Some(name) => match count.and_then(|c| u32::try_from(c).ok()).filter(|c| *c > 0) {
            Some(count) => PullField::Some(Summary {
                count,
                state: Overall::of(name),
                open: open == Some(1),
                updated: None,
            }),
            None => PullField::Unknown,
        },
    }
}

/// The words for the tooltip and for VoiceOver. `None` when no marker is shown.
pub fn words(field: PullField) -> Option<String> {
    match field {
        PullField::Absent | PullField::None => None,
        PullField::Unknown => Some("Pull requests not known".to_owned()),
        PullField::Some(s) => {
            let noun = if s.count == 1 {
                "pull request"
            } else {
                "pull requests"
            };
            let state = match s.state {
                Overall::Other => String::new(),
                known => format!(", {}", known.name()),
            };
            let open = if s.open && s.state != Overall::Open {
                ", one or more open"
            } else {
                ""
            };
            Some(format!("{} {noun}{state}{open}", s.count))
        }
    }
}
