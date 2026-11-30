//! The permission to change issues on a REAL Jira site (story 8.6). It is off unless a person turned
//! it on in Settings.
//!
//! It names one site, one account, one project and a list of actions. Rust checks all of it again
//! right before each request ([`decide`]), against what Jira says then. A part that is missing, not
//! readable or not known means no.
//!
//! - The saved form is the private file `real-changes.toml` in the config folder (`file`). Only
//!   Settings writes it.
//! - A request goes to a real site only with a [`Permit`] for exactly its method and address, and
//!   only [`grant`] makes one. `Client::send_once` refuses a real address without it.
//! - There is no action for a move between sprints or the backlog, or for ranking: no permit can
//!   exist for them.
//! - For a local test server the permission counts for nothing: the rules of `sync/engine/writes.rs`
//!   stay as they are, and [`decide`] refuses.

pub mod file;

use reqwest::Method;

use crate::config::normalize_site;
use crate::endpoint::Endpoint;
use crate::store::name;
use crate::writes::{is_account_id, is_issue_id, is_numeric_id};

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
}

/// Every action, in the order screens show them.
pub const ACTIONS: [Action; 4] = [
    Action::Status,
    Action::Assignee,
    Action::Comment,
    Action::Labels,
];

impl Action {
    /// The word in the permission file.
    pub fn word(self) -> &'static str {
        match self {
            Action::Status => "status",
            Action::Assignee => "assignee",
            Action::Comment => "comment",
            Action::Labels => "labels",
        }
    }

    /// The action that a word of the file names.
    pub fn from_word(word: &str) -> Option<Action> {
        ACTIONS.into_iter().find(|action| action.word() == word)
    }

    /// The one request that makes this change to one issue.
    fn request(self, issue_id: &str) -> (Method, String) {
        let issue = format!("/rest/api/3/issue/{issue_id}");
        match self {
            Action::Status => (Method::POST, format!("{issue}/transitions")),
            Action::Assignee => (Method::PUT, format!("{issue}/assignee")),
            Action::Comment => (Method::POST, format!("{issue}/comment")),
            Action::Labels => (Method::PUT, issue),
        }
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
    /// The issue ID cannot be part of a request.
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

/// The check without Jira: used before anything is saved, and again as part of [`decide`].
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

/// What is known right before a request.
#[derive(Debug, Clone, Copy)]
pub struct Now<'a> {
    /// Who Jira says is signed in, asked just now with the client that sends.
    pub signed_in: Option<&'a str>,
    /// The project that Jira says the issue is in, asked just now.
    pub jira_project: Option<&'a Project>,
    /// True during a hold or a pause.
    pub held: bool,
    /// True if the settings and the token are as they were when this change began, and proji is not
    /// stopping.
    pub unchanged: bool,
}

/// The whole check. Every part must pass.
pub fn decide(
    permission: Option<&Permission>,
    here: &Here<'_>,
    now: &Now<'_>,
) -> Result<(), Refusal> {
    let permission = allowed_here(permission, here)?;
    let signed_in = now.signed_in.ok_or(Refusal::AccountUnknown)?;
    if signed_in != permission.account_id {
        return Err(Refusal::OtherAccount);
    }
    let project = now.jira_project.ok_or(Refusal::ProjectUnknown)?;
    if *project != permission.project {
        return Err(Refusal::OtherProject);
    }
    if now.held {
        return Err(Refusal::Held);
    }
    if !now.unchanged {
        return Err(Refusal::Changed);
    }
    Ok(())
}

/// The leave to send ONE request to a real site: its method and its whole address. Only [`grant`]
/// makes one, it cannot be copied, and sending it uses it up.
#[derive(Debug, PartialEq, Eq)]
pub struct Permit {
    method: Method,
    address: String,
}

impl Permit {
    /// True for exactly the request this permit was made for.
    pub(crate) fn allows(&self, method: &Method, address: &str) -> bool {
        self.method == *method && self.address == address && address.starts_with("https://")
    }
}

/// [`decide`], and if it passes, the permit for the one request that makes this change.
pub fn grant(
    permission: Option<&Permission>,
    here: &Here<'_>,
    now: &Now<'_>,
    issue_id: &str,
) -> Result<Permit, Refusal> {
    decide(permission, here, now)?;
    if !is_issue_id(issue_id) {
        return Err(Refusal::BadIssue);
    }
    let (method, path) = here.action.request(issue_id);
    Ok(Permit {
        method,
        address: here.endpoint.url(&path),
    })
}

#[cfg(test)]
mod tests;
