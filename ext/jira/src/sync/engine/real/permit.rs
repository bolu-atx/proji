//! The leave to send one request to a real site (story 8.6).
//!
//! [`grant`] and [`Now`] are visible only in `real.rs` and the modules in it, so `Engine::real_permit`,
//! which asks Jira and reads the permission, is the only way to a [`Permit`]. Other code can hold one
//! and use it up, but cannot make one.

use reqwest::Method;

use super::place::MoveNow;
use crate::permission::{Action, Here, Permission, Project, Refusal, allowed_here};
use crate::writes::batches::MAX_BATCH;
use crate::writes::ids::check_issue_list;

/// What is known right before a request.
#[derive(Debug, Clone, Copy)]
pub(super) struct Now<'a> {
    /// Who Jira says is signed in, asked just now with the client that sends.
    pub(super) signed_in: Option<&'a str>,
    /// The project that Jira says the issue is in, asked just now.
    pub(super) jira_project: Option<&'a Project>,
    /// True during a hold or a pause.
    pub(super) held: bool,
    /// True if the settings and the token are as they were when this change began, and proji is not
    /// stopping.
    pub(super) unchanged: bool,
    /// What a move needs. Only a move has it.
    pub(super) moved: Option<MoveNow<'a>>,
}

/// The whole check, except the place of a move. Every part must pass.
fn decide<'a>(
    permission: Option<&'a Permission>,
    here: &Here<'_>,
    now: &Now<'_>,
) -> Result<&'a Permission, Refusal> {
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
    Ok(permission)
}

/// The leave to send ONE request to a real site: its method, its whole address and, if the address
/// does not name its issues, the exact text of its body (story 8.9). Only [`grant`] makes one, it
/// cannot be copied, and sending it uses it up.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Permit {
    method: Method,
    address: String,
    /// The exact text of the body. `None` only for a change whose address names its one issue.
    body: Option<String>,
}

impl Permit {
    /// True if this permit is for a move: only a move's permit covers a body.
    pub(crate) fn is_move(&self) -> bool {
        self.body.is_some()
    }

    /// True for exactly the request this permit was made for.
    /// `body` is the text that is sent, not something that becomes it later.
    pub(crate) fn allows(&self, method: &Method, address: &str, body: Option<&str>) -> bool {
        self.method == *method
            && self.address == address
            && address.starts_with("https://")
            && self.body.as_deref().is_none_or(|exact| body == Some(exact))
    }
}

/// [`decide`], and if it passes, the permit for the one request that makes this change.
pub(super) fn grant(
    permission: Option<&Permission>,
    here: &Here<'_>,
    now: &Now<'_>,
    issues: &[String],
) -> Result<Permit, Refusal> {
    let permission = decide(permission, here, now)?;
    if check_issue_list(issues, MAX_BATCH).is_err() {
        return Err(Refusal::BadIssue);
    }
    let to = match (here.action, &now.moved) {
        (Action::Move, Some(moved)) => Some(moved.check(&permission.project, issues)?),
        (Action::Move, None) => return Err(Refusal::BoardUnknown),
        (_, None) => None,
        (_, Some(_)) => return Err(Refusal::BadIssue),
    };
    let request = here.action.request(issues, to).ok_or(Refusal::BadIssue)?;
    Ok(Permit {
        method: request.method,
        address: here.endpoint.url(&request.path),
        body: request.body,
    })
}

#[cfg(test)]
mod tests;
