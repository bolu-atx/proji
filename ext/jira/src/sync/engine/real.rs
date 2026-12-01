//! Changes on a REAL Jira site (story 8.6): the checks of `permission.rs` with what is true now.
//!
//! Before anything is saved or sent, [`Engine::ready`] asks [`Engine::real_before`]: is there a
//! permission for this site, account, project and action? Right before the request, after the change
//! is saved as "Sending", [`Engine::real_permit`] asks again, and also asks Jira: who is signed in,
//! and which project the issue is in. It reads the permission file again. Only then is there a
//! permit, for this one request.
//!
//! For a local test server nothing here runs.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use crate::api::{ApiError, Client};
use crate::pending::Words;
use crate::permission::{self, Action, Here, Permission, Project, file};
use crate::sync::cancel::Cancel;
use crate::writes_view::say;

use super::details::on_blocking;
use super::{Engine, Options, Settings};
use permit::{Now, Permit, grant};

pub(crate) mod permit;

/// Reads the saved permission. The real one reads `real-changes.toml` in the config folder; an
/// engine without one has no permission.
pub type PermissionSource =
    Arc<dyn Fn() -> Result<Option<Permission>, file::Failure> + Send + Sync>;

/// A read that is still running.
pub type Reading<'a, T> = Pin<Box<dyn Future<Output = Result<T, ApiError>> + Send + 'a>>;

/// The two questions that are asked of Jira right before a change on a real site, with the client
/// that sends it. Only unit tests can answer them in its place ([`reads`]).
pub trait RealReads: Send + Sync {
    /// The account ID of who is signed in.
    fn signed_in<'a>(&'a self, client: &'a Client) -> Reading<'a, String>;
    /// The project of one issue.
    fn project<'a>(&'a self, client: &'a Client, issue_id: &'a str) -> Reading<'a, Project>;
}

/// Asks Jira.
struct FromJira;

impl RealReads for FromJira {
    fn signed_in<'a>(&'a self, client: &'a Client) -> Reading<'a, String> {
        Box::pin(async move { client.myself().await.map(|who| who.account_id) })
    }

    fn project<'a>(&'a self, client: &'a Client, issue_id: &'a str) -> Reading<'a, Project> {
        Box::pin(client.issue_project(issue_id))
    }
}

/// Who answers the two questions: Jira. Only a unit test can put something else there. The option
/// does not exist in any other build, so nothing else can make up the answers.
pub(super) fn reads(options: &Options) -> Arc<dyn RealReads> {
    #[cfg(test)]
    if let Some(fake) = &options.real_reads {
        return fake.clone();
    }
    let _ = options;
    Arc::new(FromJira)
}

/// What a change on a real site needs to be checked again right before it is sent.
#[derive(Debug, Clone)]
pub struct Real {
    /// What the person wants to do.
    pub action: Action,
    /// The settings as they were when the change began.
    pub settings: Settings,
}

impl Engine {
    /// The permission as it is now. A file that cannot be read gives words, never a permission.
    pub(super) async fn permission(self: &Arc<Self>) -> Result<Option<Permission>, Words> {
        let source = self.permission_source.clone();
        let read = on_blocking(move || source())
            .await
            .ok()
            .and_then(Result::ok);
        // The screens say what was last read: an unreadable file is shown as no permission.
        self.remember_permission(read.clone().flatten());
        read.ok_or_else(say::permission_unreadable)
    }

    /// The project of the saved copy of an issue: a normal issue, else a board's copy. `None` if
    /// it is not known.
    pub(super) async fn saved_project(self: &Arc<Self>, issue_id: &str) -> Option<Project> {
        let (store, id) = (self.store.clone(), issue_id.to_owned());
        on_blocking(move || {
            store.read(|tx| {
                let mut read = tx.prepare(
                    "SELECT project_id, project_key FROM issues WHERE id = ?1
                     UNION ALL
                     SELECT project_id, project_key FROM board_issues WHERE id = ?1",
                )?;
                let mut rows = read.query([&id])?;
                let Some(row) = rows.next()? else {
                    return Ok(None);
                };
                let (id, key): (Option<String>, Option<String>) = (row.get(0)?, row.get(1)?);
                Ok(id.zip(key).map(|(id, key)| Project { id, key }))
            })
        })
        .await
        .ok()?
        .ok()?
    }

    /// The check without Jira, before anything of a change is saved or asked: this issue, this
    /// account and this action are allowed on this site.
    pub(super) async fn real_before(
        self: &Arc<Self>,
        client: &Client,
        account: &str,
        issue_id: &str,
        action: Action,
    ) -> Result<(), Words> {
        let allowed = self.permission().await?;
        let project = self.saved_project(issue_id).await;
        let here = Here {
            endpoint: client.endpoint(),
            db_name: &self.db_name,
            account,
            saved_project: project.as_ref(),
            action,
        };
        permission::allowed_here(allowed.as_ref(), &here)
            .map(|_| ())
            .map_err(say::real_refused)
    }

    /// Everything again, with what is true now, and the permit for the one request. Any question
    /// that gets no answer means no.
    pub(super) async fn real_permit(
        self: &Arc<Self>,
        client: &Client,
        account: &str,
        issue_id: &str,
        real: &Real,
        mine: &Cancel,
    ) -> Result<Permit, Words> {
        // The questions to Jira first, so that the file and the engine are looked at last.
        let signed_in = self.real_reads.signed_in(client).await;
        let signed_in = signed_in.inspect_err(|error| self.read_failed_effects(*error));
        let jira_project = self.real_reads.project(client, issue_id).await;
        let jira_project = jira_project.inspect_err(|error| self.read_failed_effects(*error));
        let allowed = self.permission().await?;
        let saved_project = self.saved_project(issue_id).await;
        let source = self.settings_source.clone();
        let settings = on_blocking(move || source())
            .await
            .ok()
            .and_then(Result::ok);
        let here = Here {
            endpoint: client.endpoint(),
            db_name: &self.db_name,
            account,
            saved_project: saved_project.as_ref(),
            action: real.action,
        };
        let now = Now {
            signed_in: signed_in.as_deref().ok(),
            jira_project: jira_project.as_ref().ok(),
            held: self.hold().is_some() || self.pause_why().is_some(),
            unchanged: !self.cancel.is_set()
                && !mine.is_set()
                && self.generation() == mine.generation()
                && settings.as_ref() == Some(&real.settings),
        };
        grant(allowed.as_ref(), &here, &now, issue_id).map_err(say::real_refused)
    }
}

#[cfg(test)]
mod tests;
