//! The permission to change issues on a REAL Jira site (story 8.6). It is off unless a person turned
//! it on in Settings.
//!
//! It names one site, one account, one project and a list of actions. Rust checks all of it again
//! right before each request (`sync/engine/real.rs`), against what Jira says then. A part that is missing, not
//! readable or not known means no.
//!
//! - The saved form is the private file `real-changes.toml` in the config folder (`file`). Only
//!   Settings writes it.
//! - A request goes to a real site only with a `Permit` for exactly its method and address.
//!   `Client::send_once` refuses a real address without it. Permits are made in
//!   `sync/engine/real/permit.rs`, which only `sync/engine/real.rs` can ask for one.
//! - A move between sprints or the backlog (story 8.9) is one action, for up to 50 issues.
//!   Its address does not name them, so its permit also covers the exact text of the body.
//! - There is no action for ranking: no permit can exist for it.
//! - For a local test server the permission counts for nothing: the rules of `sync/engine/writes.rs`
//!   stay as they are, and [`allowed_here`] refuses.

pub mod file;
pub mod stamp;

use reqwest::Method;

use crate::config::normalize_site;
use crate::endpoint::Endpoint;
use crate::store::name;
use crate::writes::{is_account_id, is_numeric_id};

/// What a person can allow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Change the status, also by moving a Sprint card to another column.
    Status,
    /// Change the assignee.
    Assignee,
    /// Add a comment.
    Comment,
    /// Add or remove one label.
    Labels,
    /// Set, move or clear the parent of one issue (story 8.12).
    Parent,
    /// Move issues between sprints and the backlog. Never a new order.
    Move,
}

/// Where a move puts its issues.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MoveTo {
    /// A sprint.
    Sprint(u64),
    /// The backlog of this board.
    Backlog(u64),
}

/// One request, as its permit covers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Request {
    pub(crate) method: Method,
    pub(crate) path: String,
    /// The exact text of the body, if the address does not name the issue.
    pub(crate) body: Option<String>,
}

/// Every action, in the order screens show them.
pub const ACTIONS: [Action; 6] = [
    Action::Status,
    Action::Assignee,
    Action::Comment,
    Action::Labels,
    Action::Parent,
    Action::Move,
];

impl Action {
    /// The word in the permission file.
    pub fn word(self) -> &'static str {
        match self {
            Action::Status => "status",
            Action::Assignee => "assignee",
            Action::Comment => "comment",
            Action::Labels => "labels",
            Action::Parent => "parent",
            Action::Move => "move",
        }
    }

    /// The action that a word of the file names.
    pub fn from_word(word: &str) -> Option<Action> {
        ACTIONS.into_iter().find(|action| action.word() == word)
    }

    /// The one request that makes this change to one issue, or that moves all of `issues`. `to` is for
    /// a move only: a move without it, or another action with it, has no request.
    pub(crate) fn request(self, issues: &[String], to: Option<MoveTo>) -> Option<Request> {
        let one = match issues {
            [one] => format!("/rest/api/3/issue/{one}"),
            _ => String::new(),
        };
        if self != Action::Move && one.is_empty() {
            return None;
        }
        let issue = one;
        let (method, path) = match (self, to) {
            (Action::Status, None) => (Method::POST, format!("{issue}/transitions")),
            (Action::Assignee, None) => (Method::PUT, format!("{issue}/assignee")),
            (Action::Comment, None) => (Method::POST, format!("{issue}/comment")),
            (Action::Labels | Action::Parent, None) => (Method::PUT, issue),
            (Action::Move, Some(to)) => {
                let place = match to {
                    MoveTo::Sprint(sprint) => format!("sprint/{sprint}"),
                    MoveTo::Backlog(board) => format!("backlog/{board}"),
                };
                return Some(Request {
                    method: Method::POST,
                    path: format!("/rest/agile/1.0/{place}/issue"),
                    body: Some(serde_json::json!({"issues": issues}).to_string()),
                });
            }
            _ => return None,
        };
        Some(Request {
            method,
            path,
            body: None,
        })
    }
}

/// A project, by both of its names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    /// Jira's project ID.
    pub id: String,
    /// The project key.
    pub key: String,
}

/// What a person allowed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Permission {
    /// The site's `https` address, as in `config.toml`.
    pub site: String,
    /// The account that may make changes.
    pub account_id: String,
    /// The one project whose issues may change.
    pub project: Project,
    /// The allowed actions: at least one, each once.
    pub actions: Vec<Action>,
}

/// True for a project key that the file can hold.
pub fn is_project_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 64
        && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

impl Permission {
    /// True if every part is of a form that can match something real.
    pub fn is_well_formed(&self) -> bool {
        let mut seen = Vec::new();
        self.site.starts_with("https://")
            && normalize_site(&self.site, false).is_ok_and(|site| site == self.site)
            && is_account_id(&self.account_id)
            && is_numeric_id(&self.project.id)
            && is_project_key(&self.project.key)
            && !self.actions.is_empty()
            && self.actions.iter().all(|action| {
                let new = !seen.contains(action);
                seen.push(*action);
                new
            })
    }
}

/// Why a change may not go to a real site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// This is a local test server or its data: the permission counts for nothing there.
    NotReal,
    /// There is no permission, or it cannot be read.
    NoPermission,
    /// The permission is for another site, or the saved issues are of another site.
    OtherSite,
    /// Who is signed in is not known.
    AccountUnknown,
    /// Another account is signed in, or the saved issues are of another account.
    OtherAccount,
    /// The project of the issue is not known.
    ProjectUnknown,
    /// The issue is in another project.
    OtherProject,
    /// The permission does not name this action.
    NotAllowed,
    /// Jira asked to wait, or the sign-in is paused.
    Held,
    /// The settings changed, or proji is stopping.
    Changed,
    /// Jira did not give everything that a move needs.
    BoardUnknown,
    /// An issue is not in the place that the person saw, or not only there.
    NotThere,
    /// The target sprint is not an open sprint of this board.
    BadTarget,
    /// The issue ID cannot be part of a request, or there is no such request.
    BadIssue,
}

/// The parts of the check that are known without asking Jira.
#[derive(Debug, Clone, Copy)]
pub struct Here<'a> {
    /// Where requests go.
    pub endpoint: &'a Endpoint,
    /// The name of the file of the saved issues: a hash of its site.
    pub db_name: &'a str,
    /// The account that the saved issues belong to.
    pub account: &'a str,
    /// The project of the saved copy of the issue.
    pub saved_project: Option<&'a Project>,
    /// What the person wants to do.
    pub action: Action,
}

/// The check without Jira: used before anything is saved, and again right before the request.
pub fn allowed_here<'a>(
    permission: Option<&'a Permission>,
    here: &Here<'_>,
) -> Result<&'a Permission, Refusal> {
    let base = here.endpoint.base();
    if here.endpoint.local || name::is_test_name(here.db_name) || !base.starts_with("https://") {
        return Err(Refusal::NotReal);
    }
    let permission = permission
        .filter(|permission| permission.is_well_formed())
        .ok_or(Refusal::NoPermission)?;
    // The address that gets the request, and the site that the saved issues came from.
    if permission.site != base || name::file_name(&permission.site, None) != here.db_name {
        return Err(Refusal::OtherSite);
    }
    if permission.account_id != here.account {
        return Err(Refusal::OtherAccount);
    }
    let saved = here.saved_project.ok_or(Refusal::ProjectUnknown)?;
    if *saved != permission.project {
        return Err(Refusal::OtherProject);
    }
    if !permission.actions.contains(&here.action) {
        return Err(Refusal::NotAllowed);
    }
    Ok(permission)
}

#[cfg(test)]
mod tests;
