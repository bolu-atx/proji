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
use crate::endpoint::Endpoint;
use crate::pending::Place;
use crate::pending::Words;
use crate::pending::moves::PlaceList;
use crate::permission::{self, Action, Here, Permission, Project, Refusal, file};
use crate::sync::boards::ReadFail;
use crate::sync::cancel::Cancel;
use crate::writes_view::say;

use super::details::on_blocking;
use super::{Engine, Options, Settings};
use permit::{Now, Permit, grant};
use place::{MoveFacts, MoveNow};

pub(crate) mod permit;
pub(crate) mod place;

/// Reads the saved permission. The real one reads `real-changes.toml` in the config folder; an
/// engine without one has no permission. Only this crate can make one, so that no other code can
/// put a permission in place of the file.
#[derive(Clone)]
pub struct PermissionSource(pub(crate) ReadPermission);

type ReadPermission = Arc<dyn Fn() -> Result<Option<Permission>, file::Failure> + Send + Sync>;

/// The permission as it was just read.
pub(super) struct Found {
    /// What is allowed, if anything is.
    pub(super) permission: Option<Permission>,
    /// True if this engine already kept exactly this one for the screens. They can still be about to
    /// draw it.
    shown: bool,
}

/// A read that is still running.
pub type Reading<'a, T> = Pin<Box<dyn Future<Output = Result<T, ApiError>> + Send + 'a>>;

/// The same for the reads of a board, which can also stop.
pub type BoardReading<'a, T> = Pin<Box<dyn Future<Output = Result<T, ReadFail>> + Send + 'a>>;

/// What is asked of Jira right before a change on a real site, with the client
/// that sends it. Only unit tests can answer them in its place ([`reads`]).
pub trait RealReads: Send + Sync {
    /// The account ID of who is signed in.
    fn signed_in<'a>(&'a self, client: &'a Client) -> Reading<'a, String>;
    /// The project of one issue.
    fn project<'a>(&'a self, client: &'a Client, issue_id: &'a str) -> Reading<'a, Project>;
    /// Everything that a move needs to know about the board. Only a move asks it.
    fn board<'a>(
        &'a self,
        client: &'a Client,
        cancel: &'a Cancel,
        board: u64,
    ) -> BoardReading<'a, MoveFacts>;
    /// One complete list, after a move. Only a move asks it.
    fn list<'a>(
        &'a self,
        client: &'a Client,
        cancel: &'a Cancel,
        board: u64,
        place: Place,
    ) -> BoardReading<'a, PlaceList>;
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

    fn board<'a>(
        &'a self,
        client: &'a Client,
        cancel: &'a Cancel,
        board: u64,
    ) -> BoardReading<'a, MoveFacts> {
        Box::pin(place::read_facts(client, cancel, board))
    }

    fn list<'a>(
        &'a self,
        client: &'a Client,
        cancel: &'a Cancel,
        board: u64,
        place: Place,
    ) -> BoardReading<'a, PlaceList> {
        Box::pin(place::read_list(client, cancel, board, place))
    }
}

/// Who answers these questions: Jira. Only a unit test can put something else there. The option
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
    /// The permission that the change began with. It must still be the same one at the end.
    pub permission: Permission,
}

/// Where the issues of a move are, and where they go, as the person saw them.
#[derive(Debug, Clone)]
pub(super) struct Route {
    pub(super) board: u64,
    /// One place for each issue, in their order.
    pub(super) from: Vec<Place>,
    pub(super) to: Place,
}

impl Engine {
    /// The permission as it is now. A file that cannot be read gives words, never a permission. If
    /// it is not the one kept for the screens, they are told to look again.
    pub(super) async fn permission(self: &Arc<Self>) -> Result<Found, Words> {
        let source = self.permission_source.clone();
        let read = on_blocking(move || (source.0)())
            .await
            .ok()
            .and_then(Result::ok);
        // The screens say what was last read: an unreadable file is shown as no permission.
        let shown = self.remember_permission(read.clone().flatten());
        if !shown {
            self.changes_updated();
        }
        let permission = read.ok_or_else(say::permission_unreadable)?;
        Ok(Found { permission, shown })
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
    /// account and this action are allowed on this site, by the permission kept for the
    /// screens.
    pub(super) async fn real_before(
        self: &Arc<Self>,
        found: &Found,
        endpoint: &Endpoint,
        account: &str,
        issue_id: &str,
        action: Action,
    ) -> Result<(), Words> {
        let project = self.saved_project(issue_id).await;
        let here = Here {
            endpoint,
            db_name: &self.db_name,
            account,
            saved_project: project.as_ref(),
            action,
        };
        permission::allowed_here(found.permission.as_ref(), &here).map_err(say::real_refused)?;
        // Another process changed it: the menu still names what was allowed before.
        if !found.shown {
            return Err(say::real_refused(Refusal::Changed));
        }
        Ok(())
    }

    /// Everything again, with what is true now, and the permit for the one request. Any question
    /// that gets no answer means no. `route` is for a move only: only a move can have more than one issue.
    pub(super) async fn real_permit(
        self: &Arc<Self>,
        client: &Client,
        account: &str,
        issues: &[String],
        real: &Real,
        route: Option<&Route>,
        mine: &Cancel,
    ) -> Result<Permit, Words> {
        let issue_id = issues.first().map_or("", String::as_str);
        // The questions to Jira first, so that the file and the engine are looked at last. The board
        // needs the most requests, so it is the very first.
        let mut facts = None;
        if let Some(route) = route {
            match self
                .real_reads
                .board(client, &self.cancel, route.board)
                .await
            {
                Ok(read) => facts = Some(read),
                Err(ReadFail::Api(error)) => self.read_failed_at(error, mine.generation()),
                Err(_) => {}
            }
        }
        let signed_in = self.real_reads.signed_in(client).await;
        let signed_in =
            signed_in.inspect_err(|error| self.read_failed_at(*error, mine.generation()));
        let jira_project = self.real_reads.project(client, issue_id).await;
        let jira_project =
            jira_project.inspect_err(|error| self.read_failed_at(*error, mine.generation()));
        let allowed = self.permission().await?.permission;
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
                && settings.as_ref() == Some(&real.settings)
                && allowed.as_ref() == Some(&real.permission),
            moved: route.map(|route| MoveNow {
                board: route.board,
                from: &route.from,
                to: route.to,
                facts: facts.as_ref(),
            }),
        };
        grant(allowed.as_ref(), &here, &now, issues).map_err(say::real_refused)
    }
}

#[cfg(test)]
mod tests;
