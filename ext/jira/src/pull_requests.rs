//! The GitHub pull requests of one issue (story 4.6), as the GitHub for Jira app links them, read with the details.
//!
//! Jira has no public API for them. This reads what Jira's own issue view reads (`/rest/dev-status/latest/`), which is
//! undocumented and can change without notice:
//!
//! 1. `GET /rest/dev-status/latest/issue/summary?issueId={id}`. `summary.pullrequest.overall.count` is how many there are,
//!    and `summary.pullrequest.byInstanceType` names each source (`oAuth-com.github.integration.production` for the GitHub
//!    app) with its own count.
//! 2. Only for a source with a count above 0: `GET /rest/dev-status/latest/issue/detail?issueId={id}&applicationType=
//!    {source}&dataType=pullrequest`. The source must be the key the summary gave: `GitHub` gives an empty list, and no
//!    `applicationType` gives a 500 (seen on a real site on 2026-12-03, #125).
//!
//! Every problem (an error status, a reply of another shape, too many sources) is [`PullRequests::Unavailable`], never an
//! error of the details read: the pane still shows the issue. Only a stop ends the read. Only a pull request whose URL is
//! `https://github.com/...` is kept. The author, the reviewers and every picture are not read.

use serde_json::Value;

use crate::api::Client;
use crate::detail::FetchError;
use crate::issue::utc;
use crate::pull_summary::{PullField, of_summary};

#[cfg(test)]
#[path = "pull_requests_tests.rs"]
mod tests;

/// The most sources that are read. More is a reply of another shape.
pub const MAX_SOURCES: usize = 5;
/// The most pull requests that are kept for one issue.
pub const MAX_PULL_REQUESTS: usize = 50;
/// The longest title that is kept, in characters. A longer one is cut.
const MAX_TITLE: usize = 500;

/// The state of a pull request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PullState {
    /// Open for review.
    Open,
    /// A draft.
    Draft,
    /// Merged.
    Merged,
    /// Closed without a merge.
    Declined,
    /// A state Jira did not name, or one proji does not know.
    Unknown,
}

impl PullState {
    /// The saved name.
    pub fn name(self) -> &'static str {
        match self {
            PullState::Open => "open",
            PullState::Draft => "draft",
            PullState::Merged => "merged",
            PullState::Declined => "declined",
            PullState::Unknown => "unknown",
        }
    }

    /// From a saved name or Jira's `status` (any case). Anything else is `Unknown`.
    pub fn of(name: &str) -> Self {
        match name.to_ascii_lowercase().as_str() {
            "open" => PullState::Open,
            "draft" => PullState::Draft,
            "merged" => PullState::Merged,
            "declined" | "closed" => PullState::Declined,
            _ => PullState::Unknown,
        }
    }
}

/// One pull request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequest {
    /// Its number on GitHub, as Jira gives it (`#2`).
    pub number: String,
    /// Its title.
    pub title: String,
    /// Its state.
    pub state: PullState,
    /// Its page on GitHub.
    pub url: String,
    /// The repository's name.
    pub repository: String,
    /// When it last changed (UTC), if Jira said.
    pub updated: Option<String>,
}

/// What a read found.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PullRequests {
    /// Not read: details saved before story 4.6.
    #[default]
    NotRead,
    /// The pull requests, maybe none.
    Read(Vec<PullRequest>),
    /// They could not be read.
    Unavailable,
}

/// A source key as the summary gives it. Anything else is not sent back in a URL.
fn is_source(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 100
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

/// The sources with pull requests, from the summary. `None` for a reply of another shape.
pub fn sources(summary: &Value) -> Option<Vec<String>> {
    let pulls = summary.get("summary")?.get("pullrequest")?;
    let total = pulls.get("overall")?.get("count")?.as_u64()?;
    if total == 0 {
        return Some(Vec::new());
    }
    let by = pulls.get("byInstanceType")?.as_object()?;
    let mut keys = Vec::new();
    for (key, source) in by {
        if source.get("count").and_then(Value::as_u64).unwrap_or(0) > 0 {
            if !is_source(key) {
                return None;
            }
            keys.push(key.clone());
        }
    }
    (keys.len() <= MAX_SOURCES).then_some(keys)
}

/// Only an `https://github.com/` address, with nothing that could hide another place.
fn github_url(text: &str) -> Option<String> {
    let rest = text.strip_prefix("https://github.com/")?;
    let clean = text.len() <= 2048
        && !rest.is_empty()
        && rest
            .chars()
            .all(|c| c.is_ascii_graphic() && c != '\\' && c != '@');
    clean.then(|| text.to_owned())
}

fn text(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// The pull requests of one detail reply. `None` for a reply of another shape. A pull request with no title or a URL that
/// is not GitHub's is left out.
pub fn parse_detail(reply: &Value) -> Option<Vec<PullRequest>> {
    let mut found = Vec::new();
    for source in reply.get("detail")?.as_array()? {
        for pull in source.get("pullRequests")?.as_array()? {
            let (Some(title), Some(url)) = (
                text(pull, "name"),
                text(pull, "url").and_then(|u| github_url(&u)),
            ) else {
                continue;
            };
            found.push(PullRequest {
                number: text(pull, "id").unwrap_or_default(),
                title: title.chars().take(MAX_TITLE).collect(),
                state: PullState::of(&text(pull, "status").unwrap_or_default()),
                url,
                repository: text(pull, "repositoryName").unwrap_or_default(),
                updated: text(pull, "lastUpdate").map(|at| utc(&at)),
            });
        }
    }
    Some(found)
}

/// Open and draft ones first, then the newest. The same pull request from two sources is kept once.
pub fn ordered(mut pulls: Vec<PullRequest>) -> Vec<PullRequest> {
    let rank = |state: PullState| matches!(state, PullState::Open | PullState::Draft) as u8;
    pulls.sort_by(|a, b| {
        rank(b.state)
            .cmp(&rank(a.state))
            .then_with(|| b.updated.cmp(&a.updated))
    });
    let mut seen = std::collections::HashSet::new();
    pulls.retain(|pull| seen.insert(pull.url.clone()));
    pulls.truncate(MAX_PULL_REQUESTS);
    pulls
}

impl Client {
    /// Reads the pull requests of the issue `id` (a checked issue ID), and the summary's overall count
    /// and state for the issue's marker (story 6.11, `pull_summary.rs`; `Absent` if the summary could
    /// not be read). `before` runs before each request.
    pub async fn pull_requests(
        &self,
        id: &str,
        before: &(dyn Fn() -> bool + Sync),
    ) -> Result<(PullRequests, PullField), FetchError> {
        if !before() {
            return Err(FetchError::Stopped);
        }
        let Ok(summary) = self
            .get(&format!(
                "/rest/dev-status/latest/issue/summary?issueId={id}"
            ))
            .await
        else {
            return Ok((PullRequests::Unavailable, PullField::Absent));
        };
        let overall = match of_summary(&summary) {
            PullField::Unknown => PullField::Absent,
            known => known,
        };
        let Some(keys) = sources(&summary) else {
            return Ok((PullRequests::Unavailable, overall));
        };
        let mut all = Vec::new();
        for key in keys {
            if !before() {
                return Err(FetchError::Stopped);
            }
            let path = format!(
                "/rest/dev-status/latest/issue/detail?issueId={id}&applicationType={key}&dataType=pullrequest"
            );
            match self.get(&path).await.ok().as_ref().and_then(parse_detail) {
                Some(found) => all.extend(found),
                None => return Ok((PullRequests::Unavailable, overall)),
            }
        }
        Ok((PullRequests::Read(ordered(all)), overall))
    }
}
