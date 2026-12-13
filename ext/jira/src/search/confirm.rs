//! The lookup by ID that decides a removal (story 3.3).
//!
//! It is stricter than [`Client::issues_by_id`]: the reply must account only for the IDs that were
//! asked for. An ID that Jira was not asked about, or one that appears twice (also once in `issues`
//! and once in `issueErrors`), is a bad reply, and the sync fails. A reply that does not say, for
//! each ID, "found", "error" or "not found" in a form that is fully understood leaves that ID in
//! `failed`: it is kept. The lookup also asks for `statuscategorychangedate`, which no other request
//! asks for, so the sync can tell an old closed issue from one that search has not shown yet.

use std::collections::{HashMap, HashSet};
use std::time::SystemTime;

use chrono::DateTime;
use serde_json::{Value, json};

use super::{BULK_SIZE, Fetched, sort_chunk};
use crate::api::{ApiError, Client};
use crate::issue::{Issue, id_of, utc};

/// When an issue's status category last changed, as one reply says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Changed {
    /// The reply has no such field, or it is `null`. Unknown.
    Absent,
    /// The field is there, but it is not a time. Unknown.
    Invalid,
    /// The time.
    At(SystemTime),
}

/// The result of a lookup that decides removals. Every distinct asked ID is in exactly one list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    /// The issues Jira returned, each with the time its status category last changed.
    pub found: Vec<(Issue, Changed)>,
    /// IDs with an error, or that could not be matched. Keep what is saved for them.
    pub failed: Vec<String>,
    /// IDs that a complete reply names neither as an issue nor as an error: not available.
    pub not_found: Vec<String>,
}

fn changed_of(entry: &Value) -> Changed {
    match entry
        .get("fields")
        .and_then(|fields| fields.get("statuscategorychangedate"))
    {
        None | Some(Value::Null) => Changed::Absent,
        Some(Value::String(text)) => DateTime::parse_from_rfc3339(&utc(text))
            .map_or(Changed::Invalid, |at| Changed::At(at.into())),
        Some(_) => Changed::Invalid,
    }
}

/// Fails if the reply names an ID that was not asked for, or names one twice.
fn only_asked(ids: &[String], reply: &Value) -> Result<(), ApiError> {
    let asked: HashSet<&str> = ids.iter().map(String::as_str).collect();
    let mut seen: HashSet<String> = HashSet::new();
    for list in ["issues", "issueErrors"] {
        for entry in reply
            .get(list)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            // An entry with no ID cannot be matched: the ID stays `failed` (see `sort_chunk`).
            let Some(id) = id_of(entry.get("id")) else {
                continue;
            };
            if !asked.contains(id.as_str()) || !seen.insert(id) {
                return Err(ApiError::BadReply);
            }
        }
    }
    Ok(())
}

impl Client {
    /// Looks `ids` up, 100 at a time, to decide whether saved issues may be removed. A request that
    /// fails as a whole is an error: nothing is returned. See the module text for the rules.
    pub async fn issues_to_check(
        &self,
        ids: &[String],
        start_field: Option<&str>,
    ) -> Result<Checked, ApiError> {
        let mut seen: HashSet<&str> = HashSet::new();
        let distinct: Vec<String> = ids
            .iter()
            .filter(|id| seen.insert(id.as_str()))
            .cloned()
            .collect();
        let mut fields = self.wanted_fields(start_field);
        fields.push("statuscategorychangedate".to_owned());
        let mut out = Checked {
            found: Vec::new(),
            failed: Vec::new(),
            not_found: Vec::new(),
        };
        for chunk in distinct.chunks(BULK_SIZE) {
            let body = json!({"issueIdsOrKeys": chunk, "fields": fields});
            let reply = self.post("/rest/api/3/issue/bulkfetch", &body).await?;
            only_asked(chunk, &reply)?;
            let mut part = Fetched {
                found: Vec::new(),
                failed: Vec::new(),
                not_found: Vec::new(),
            };
            sort_chunk(chunk, &reply, start_field, &mut part)?;
            crate::pull_summary::fill(&mut part.found, &reply, self.pull_field());
            let entries: HashMap<String, &Value> = reply
                .get("issues")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|entry| Some((id_of(entry.get("id"))?, entry)))
                .collect();
            for issue in part.found {
                let changed = entries
                    .get(&issue.id)
                    .map_or(Changed::Absent, |entry| changed_of(entry));
                out.found.push((issue, changed));
            }
            out.failed.extend(part.failed);
            out.not_found.extend(part.not_found);
        }
        Ok(out)
    }
}
