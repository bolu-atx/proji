//! The details of one issue, in the engine (story 4.1). They use the SAME state as the syncs: the
//! hold, the pause, the retry policy, the stop signal and the clock. Rules (each has a test):
//!
//! - **Account first.** Before the first request with a client, `/myself` is checked against the
//!   account that the file holds. The checked client is kept for [`CLIENT_FOR`] and dropped after a
//!   401, a settings or account problem, or any change of the settings it was made from. With no
//!   saved account (no sync has finished) nothing is fetched.
//! - **Hold and pause.** No request goes out during a `Retry-After` hold, an automatic or an
//!   explicit one. A `RateLimited` answer sets the hold for everything. While automatic syncs are
//!   paused, an AUTOMATIC refresh sends nothing, and an explicit one may try. A 401 pauses automatic
//!   syncs exactly as a sync's 401 does. A 403 or 404 for the one issue pauses nothing: the issue
//!   is "not available" and the saved details stay.
//! - **One fetch.** At most one runs. A new request for any issue cancels the old one, also in
//!   its wait or in the middle of a request.
//! - **The wait.** An automatic refresh first waits [`AUTO_WAIT`] (on the retry policy's sleeper,
//!   so a test injects it). A refresh that was replaced before the wait ended sends nothing. Then it
//!   sends requests only if the details are missing, are older than [`FRESH_FOR`], or the saved
//!   issue's `updated` is newer than the one the details were fetched with ([`needs_refresh`]).
//!   An explicit refresh skips the wait and these checks.
//! - **Known issues only.** Only a saved issue, or an end of a saved link (story 4.2: the pane opens
//!   linked issues that are not saved), is fetched. Anything else is `NotSaved`, with no request. The
//!   same account, hold, pause, one-fetch, wait and save rules apply to both.
//! - **Save.** One transaction, after every request worked (`store/details.rs`). A failed or
//!   cancelled fetch changes nothing. The save touches the issue rows and the revision only to update
//!   the pull request summary that the read found (story 6.11), never anything else.
//! - **Stop.** `Engine::stop` cancels the wait, the request and the save at once. Nothing is left
//!   running: the work is tasks of the caller's runtime, not threads of the engine.

use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use super::{Engine, lock_live};
use crate::api::{ApiError, Client};
use crate::detail::{FetchError, is_issue_id};
use crate::detail_view::{self as view, DetailsRead, DetailsRefresh, DetailsView, RefreshOutcome};
use crate::store::details::{self as saved, Freshness, Saved};
use crate::store::{StoreError, name};
use crate::sync::cancel::Cancel;
use crate::sync::clock::{parse_stamp, stamp};
use crate::sync::kind::Settings;
use crate::sync::status::Wait;
use crate::sync::{SyncError, Where, problem};

/// How long an automatic refresh waits before its first request, so that moving quickly over
/// issues sends nothing for the ones that were only passed.
pub const AUTO_WAIT: Duration = Duration::from_millis(300);
/// Saved details younger than this are fresh.
pub const FRESH_FOR: Duration = Duration::from_secs(5 * 60);
/// A checked client is kept this long.
pub const CLIENT_FOR: Duration = Duration::from_secs(5 * 60);

/// Why a refresh starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The pane opened an issue: wait, check, and ask only if the details are old.
    Auto,
    /// A person asked (Cmd+R): no wait, no check.
    Explicit,
}

/// The engine's details state.
#[derive(Default)]
pub struct Gate {
    serial: u64,
    current: Option<(u64, Arc<Cancel>)>,
    cached: Option<Cached>,
}

struct Cached {
    client: Client,
    settings: Settings,
    account_id: String,
    checked: Duration,
}

/// Runs after each step of a details save. For tests; it may fail or wait.
pub type DetailsHook =
    Arc<dyn Fn(saved::DetailStep) -> Result<(), StoreError> + Send + Sync + 'static>;

/// True if an automatic refresh must ask Jira: the details are missing, older than [`FRESH_FOR`]
/// (or from the future), or the saved issue was updated after the details were fetched. Unknown is
/// never proof of a change: an issue with no `updated` value is not newer.
pub fn needs_refresh(fresh: &Freshness, now: SystemTime) -> bool {
    let Some(fetched) = fresh.fetched_at.as_deref() else {
        return true;
    };
    match parse_stamp(fetched).map(|at| now.duration_since(at)) {
        Some(Ok(age)) if age <= FRESH_FOR => {}
        _ => return true,
    }
    match (&fresh.issue_updated, &fresh.details_updated) {
        (Some(issue), Some(fetched_with)) => {
            match (parse_stamp(issue), parse_stamp(fetched_with)) {
                (Some(issue), Some(fetched_with)) => issue > fetched_with,
                _ => issue != fetched_with,
            }
        }
        _ => false,
    }
}

#[derive(Clone, Copy)]
pub(super) enum Halt {
    Superseded,
    Closed,
}

pub(super) struct Parts {
    pub(super) outcome: RefreshOutcome,
    pub(super) text: Option<String>,
    pub(super) details: Option<DetailsView>,
}

/// Why `run` ended early.
pub(super) enum Flow {
    Halt(Halt),
    Done(Box<Parts>),
}

impl From<Halt> for Flow {
    fn from(halt: Halt) -> Self {
        Flow::Halt(halt)
    }
}

pub(super) fn said(outcome: RefreshOutcome, text: String) -> Flow {
    Flow::Done(Box::new(Parts {
        outcome,
        text: Some(text),
        details: None,
    }))
}

fn plain(outcome: RefreshOutcome) -> Parts {
    Parts {
        outcome,
        text: None,
        details: None,
    }
}

pub(super) async fn on_blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, StoreError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| StoreError::Io {
            what: "the task stopped".to_owned(),
        })
}

impl Engine {
    fn gate(&self) -> MutexGuard<'_, Gate> {
        self.details.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Cancels the running refresh, if any, and starts a new one.
    fn details_begin(&self) -> (u64, Arc<Cancel>) {
        let mut gate = self.gate();
        if let Some((_, old)) = gate.current.take() {
            old.cancel();
        }
        self.details_next(&mut gate)
    }

    fn details_next(&self, gate: &mut Gate) -> (u64, Arc<Cancel>) {
        gate.serial += 1;
        let mine = self.new_cancel();
        gate.current = Some((gate.serial, mine.clone()));
        (gate.serial, mine)
    }

    fn details_end(&self, serial: u64) {
        let mut gate = self.gate();
        if gate.current.as_ref().is_some_and(|(s, _)| *s == serial) {
            gate.current = None;
        }
    }

    /// Cancels the running refresh: the pane shows something that is not an issue.
    pub fn cancel_details(&self) {
        if let Some((_, old)) = self.gate().current.take() {
            old.cancel();
        }
    }

    pub(super) fn drop_client(&self) {
        self.gate().cached = None;
        // A search was made with the old sign-in: it ends too.
        self.cancel_search();
    }

    /// A sync loaded its sign-in again: a kept client with another email or token goes.
    pub(super) fn drop_client_unless(&self, fresh: &Client) {
        let mut gate = self.gate();
        if gate
            .cached
            .as_ref()
            .is_some_and(|kept| !kept.client.same_sign_in(fresh))
        {
            gate.cached = None;
        }
    }

    /// `client` with a gate that is asked before every send and every retry: closed once proji is
    /// ending and during a hold, and for an automatic refresh also during a pause. The kept client has no gate, so
    /// the engine does not hold itself.
    pub(super) fn gated(self: &Arc<Self>, client: &Client, mode: Mode) -> Client {
        let engine = self.clone();
        client.clone().with_gate(Arc::new(move || {
            !engine.stopping()
                && engine.hold().is_none()
                && !(mode == Mode::Auto && engine.pause_why().is_some())
        }))
    }

    pub(super) fn halt(&self) -> Halt {
        if self.cancel.is_set() {
            Halt::Closed
        } else {
            Halt::Superseded
        }
    }

    /// Runs `future` unless the engine stops or a newer request replaces this one.
    pub(super) async fn guarded<T>(
        &self,
        mine: &Cancel,
        future: impl Future<Output = T>,
    ) -> Result<T, Halt> {
        match self.cancel.guard(mine.guard(future)).await {
            Ok(Ok(value)) => Ok(value),
            _ => Err(self.halt()),
        }
    }

    pub(super) fn hold(&self) -> Option<Wait> {
        let now = (self.mono)();
        lock_live(&self.live).hold.filter(|wait| wait.mono > now)
    }

    pub(super) fn pause_why(&self) -> Option<String> {
        lock_live(&self.live)
            .paused
            .as_ref()
            .map(|problem| problem.title.clone())
    }

    /// Reads the saved details of one issue, ready to draw. Blocking: SQLite and the conversion of
    /// every document. A problem with the database is an error.
    pub fn read_details(&self, issue_id: &str) -> Result<DetailsRead, StoreError> {
        let found = saved::read(&self.store, issue_id)?;
        Ok(match found {
            Some(mut found) => {
                // Open changes to Jira show on the pane, in words (`overlay.rs`).
                let overlay = self.store.overlay();
                if let Some(overlay) = &overlay {
                    overlay.apply_detail_labels(issue_id, &mut found.props);
                }
                let mut details = view::build(&found, &self.shown());
                if let Some(overlay) = &overlay {
                    overlay.apply_details(issue_id, &mut details);
                }
                DetailsRead {
                    issue_id: issue_id.to_owned(),
                    details: Some(details),
                    text: None,
                }
            }
            None => DetailsRead {
                issue_id: issue_id.to_owned(),
                details: None,
                text: Some(view::not_saved_text()),
            },
        })
    }

    /// Refreshes the details of one issue. See the module text for the rules. It never panics and
    /// never rejects: every way it can end is an outcome with a ready sentence.
    pub async fn refresh_details(self: &Arc<Self>, issue_id: String, mode: Mode) -> DetailsRefresh {
        let (serial, mine) = self.details_begin();
        let result = self.details_run(&issue_id, mode, &mine).await;
        self.details_end(serial);
        let parts = match result {
            Ok(parts) => parts,
            Err(Flow::Done(parts)) => *parts,
            Err(Flow::Halt(Halt::Superseded)) => plain(RefreshOutcome::Superseded),
            Err(Flow::Halt(Halt::Closed)) => plain(RefreshOutcome::Stopped),
        };
        DetailsRefresh {
            issue_id,
            outcome: parts.outcome,
            text: parts.text,
            details: parts.details,
        }
    }

    /// An explicit refresh that nobody waits for. It does nothing while another refresh runs. One
    /// that starts later replaces it as usual.
    pub(super) async fn refresh_details_if_free(self: &Arc<Self>, issue_id: String) {
        let begun = {
            let mut gate = self.gate();
            let free = gate.current.is_none();
            free.then(|| self.details_next(&mut gate))
        };
        if let Some((serial, mine)) = begun {
            let _ = self.details_run(&issue_id, Mode::Explicit, &mine).await;
            self.details_end(serial);
        }
    }

    async fn details_run(
        self: &Arc<Self>,
        id: &str,
        mode: Mode,
        mine: &Arc<Cancel>,
    ) -> Result<Parts, Flow> {
        if self.cancel.is_set() {
            return Err(Halt::Closed.into());
        }
        if !is_issue_id(id) {
            return Err(said(
                RefreshOutcome::NotAvailable,
                view::not_available_text(None, &self.shown()),
            ));
        }
        if mode == Mode::Auto {
            self.guarded(mine, (self.retry.sleep)(AUTO_WAIT)).await?;
        }
        let fresh = {
            let (store, wanted) = (self.store.clone(), id.to_owned());
            on_blocking(move || saved::freshness(&store, &wanted))
                .await
                .and_then(|result| result)
                .map_err(|_| {
                    said(
                        RefreshOutcome::Failed,
                        view::save_failed_text(None, &self.shown()),
                    )
                })?
        };
        let saved_at = fresh.fetched_at.as_deref();
        let Some(account) = fresh.account_id.clone() else {
            return Err(said(RefreshOutcome::NoAccount, view::no_account_text()));
        };
        if !fresh.issue_saved && !fresh.link_end {
            return Err(said(RefreshOutcome::NotSaved, view::issue_not_saved_text()));
        }
        if mode == Mode::Auto && !needs_refresh(&fresh, (self.clock)()) {
            return Ok(plain(RefreshOutcome::Fresh));
        }
        if let Some(wait) = self.hold() {
            return Err(said(
                RefreshOutcome::Waiting,
                view::waiting_text(wait.wall, &self.shown()),
            ));
        }
        if mode == Mode::Auto
            && let Some(why) = self.pause_why()
        {
            return Err(said(
                RefreshOutcome::Paused,
                view::paused_text(&why, saved_at, &self.shown()),
            ));
        }
        let (client, start_field) = self.details_client(&account, saved_at, mode, mine).await?;
        let client = self.gated(&client, mode);
        let before = || {
            !self.cancel.is_set()
                && !mine.is_set()
                && self.hold().is_none()
                && !(mode == Mode::Auto && self.pause_why().is_some())
        };
        let started = stamp((self.clock)());
        let fetched = self
            .guarded(
                mine,
                client.issue_detail(id, start_field.as_deref(), &before),
            )
            .await?;
        let detail = match fetched {
            Ok(detail) => detail,
            Err(FetchError::Stopped | FetchError::Api(ApiError::Held)) => {
                return Err(self.stopped_flow(mode, saved_at, mine));
            }
            Err(FetchError::Api(error)) => return Err(self.api_flow(error, false, saved_at, mine)),
        };
        // The save runs unguarded: its hook stops it at the next step, and it rolls back.
        let result = {
            let (store, engine, mine) = (self.store.clone(), self.clone(), mine.clone());
            let account = account.clone();
            on_blocking(move || {
                saved::save(&store, &account, &started, &detail, &mut |step| {
                    if let Some(hook) = &engine.details_hook {
                        hook(step)?;
                    }
                    if engine.cancel.is_set() || mine.is_set() {
                        return Err(StoreError::Cancelled);
                    }
                    Ok(())
                })
            })
            .await
            .and_then(|result| result)
        };
        match result {
            Ok(Saved::Saved) => {}
            // The marker changed: the screens read the rows again (story 6.11).
            Ok(Saved::Marked(revision)) => {
                raise_revision(&mut lock_live(&self.live).stored.revision, revision);
                let _ = self.wake.send(super::Wake::Committed(revision));
            }
            Ok(Saved::IssueGone) => {
                return Err(said(RefreshOutcome::NotSaved, view::issue_not_saved_text()));
            }
            Err(StoreError::Cancelled) => return Err(self.halt().into()),
            Err(StoreError::AccountMismatch) => {
                return Err(self.account_flow(SyncError::AccountChanged, mine));
            }
            Err(_) => {
                return Err(said(
                    RefreshOutcome::Failed,
                    view::save_failed_text(saved_at, &self.shown()),
                ));
            }
        }
        let read = {
            let (engine, wanted) = (self.clone(), id.to_owned());
            on_blocking(move || engine.read_details(&wanted))
                .await
                .and_then(|result| result)
        };
        match read {
            Ok(DetailsRead {
                details: Some(details),
                ..
            }) => Ok(Parts {
                outcome: RefreshOutcome::Updated,
                text: None,
                details: Some(details),
            }),
            // The details were saved, but cannot be read back now. The pane reads them again.
            _ => Err(said(
                RefreshOutcome::Failed,
                view::save_failed_text(saved_at, &self.shown()),
            )),
        }
    }

    /// A client for the details of this account: the kept one if it is still good, else a new one
    /// whose account was checked.
    pub(super) async fn details_client(
        self: &Arc<Self>,
        account: &str,
        saved_at: Option<&str>,
        mode: Mode,
        mine: &Arc<Cancel>,
    ) -> Result<(Client, Option<String>), Flow> {
        let source = self.settings_source.clone();
        let current = self
            .guarded(mine, on_blocking(move || source()))
            .await?
            .map_err(|_| {
                said(
                    RefreshOutcome::Failed,
                    view::save_failed_text(saved_at, &self.shown()),
                )
            })?;
        let current = match current {
            Ok(settings) => settings,
            Err(problem) => {
                return Err(self.account_flow(SyncError::Setup(Box::new(problem)), mine));
            }
        };
        {
            let mut gate = self.gate();
            let now = (self.mono)();
            let good = gate.cached.as_ref().is_some_and(|kept| {
                now.saturating_sub(kept.checked) <= CLIENT_FOR
                    && kept.settings == current
                    && kept.account_id == account
            });
            if good && let Some(kept) = &gate.cached {
                return Ok((kept.client.clone(), kept.settings.start_field.clone()));
            }
            gate.cached = None;
        }
        let prepare = self.prepare.clone();
        let prepared = self
            .guarded(mine, on_blocking(move || prepare()))
            .await?
            .map_err(|_| {
                said(
                    RefreshOutcome::Failed,
                    view::save_failed_text(saved_at, &self.shown()),
                )
            })?;
        let prepared = match prepared {
            Ok(prepared) => prepared,
            Err(failure) => {
                return Err(self.account_flow(SyncError::Setup(Box::new(failure.problem)), mine));
            }
        };
        let endpoint = prepared.client.endpoint();
        let wanted = name::file_name(
            &prepared.config.site,
            endpoint.local.then(|| endpoint.base()),
        );
        if wanted != self.db_name {
            return Err(self.account_flow(SyncError::SettingsChanged, mine));
        }
        let settings = Settings::of(&prepared.config);
        let client = prepared
            .client
            .clone()
            .with_retry(self.retry.clone())
            .with_wait_report(self.wait_report());
        let asking = self.gated(&client, mode);
        let who = self.guarded(mine, asking.myself()).await?;
        match who {
            Err(ApiError::Held) => return Err(self.stopped_flow(mode, saved_at, mine)),
            Err(error) => return Err(self.api_flow(error, true, saved_at, mine)),
            Ok(who) if who.account_id != account => {
                return Err(self.account_flow(SyncError::AccountChanged, mine));
            }
            Ok(_) => {}
        }
        let start_field = settings.start_field.clone();
        {
            // The client was made with the sign-in of the start of this request. If the settings or
            // the token were saved since, it is not kept: `settings_saved` counts first and clears
            // the kept client after, so under this lock a kept client is never an old one.
            let mut gate = self.gate();
            if self.generation() == mine.generation() {
                gate.cached = Some(Cached {
                    client: client.clone(),
                    settings,
                    account_id: account.to_owned(),
                    checked: (self.mono)(),
                });
            }
        }
        Ok((client, start_field))
    }

    /// A settings or account problem: the same pause as a sync's, and the kept client goes. If the
    /// settings or the token were saved since this request began, the problem may be the old
    /// sign-in's: it pauses nothing, drops nothing, and the request is `Superseded`.
    pub(super) fn account_flow(&self, error: SyncError, mine: &Cancel) -> Flow {
        if self.generation() != mine.generation() {
            return Flow::Halt(Halt::Superseded);
        }
        self.drop_client();
        self.fail_at(&error, mine.generation());
        self.wake_status();
        let _ = self.poke.send(());
        let found = problem::sync(&error);
        said(
            RefreshOutcome::Failed,
            format!("{}. {}", found.title, found.fix),
        )
    }

    /// `before` said stop and no request was sent: say why.
    fn stopped_flow(&self, mode: Mode, saved_at: Option<&str>, mine: &Cancel) -> Flow {
        if self.cancel.is_set() || mine.is_set() {
            return Flow::Halt(self.halt());
        }
        if let Some(wait) = self.hold() {
            return said(
                RefreshOutcome::Waiting,
                view::waiting_text(wait.wall, &self.shown()),
            );
        }
        match (mode, self.pause_why()) {
            (Mode::Auto, Some(why)) => said(
                RefreshOutcome::Paused,
                view::paused_text(&why, saved_at, &self.shown()),
            ),
            _ => Flow::Halt(Halt::Superseded),
        }
    }

    /// What a failed request does. `account` is true for the `/myself` check: there a 403 or 404 is
    /// a problem of the account, as in a sync. For the issue itself it only means "not available".
    pub(super) fn api_flow(
        &self,
        error: ApiError,
        account: bool,
        saved_at: Option<&str>,
        mine: &Cancel,
    ) -> Flow {
        let shown = self.shown();
        match error {
            ApiError::Unauthorized => {
                self.account_flow(SyncError::Api(error, Where::Account), mine)
            }
            // Both callers handle `Held` themselves: it only means that a hold or a pause came.
            ApiError::Held => Flow::Halt(self.halt()),
            ApiError::RateLimited { .. } => {
                // A wait comes from the server, not from the token: it counts for every generation.
                self.fail_at(&SyncError::Api(error, Where::Account), mine.generation());
                self.wake_status();
                let _ = self.poke.send(());
                let until = self.hold().map_or(shown.now, |wait| wait.wall);
                said(RefreshOutcome::Waiting, view::waiting_text(until, &shown))
            }
            ApiError::Forbidden | ApiError::NotFound if account => {
                self.account_flow(SyncError::Api(error, Where::Account), mine)
            }
            ApiError::Forbidden | ApiError::NotFound => said(
                RefreshOutcome::NotAvailable,
                view::not_available_text(saved_at, &shown),
            ),
            ApiError::Timeout | ApiError::Network => said(
                RefreshOutcome::Offline,
                view::offline_text(saved_at, &shown),
            ),
            ApiError::BadReply | ApiError::ClientBuild => said(
                RefreshOutcome::Failed,
                view::bad_reply_text(saved_at, &shown),
            ),
            // A 429 whose wait was short: its retries are used up. It is still a rate limit.
            ApiError::Status(status @ 429) => said(
                RefreshOutcome::Waiting,
                view::status_text(status, saved_at, &shown),
            ),
            ApiError::Status(status) => said(
                RefreshOutcome::Failed,
                view::status_text(status, saved_at, &shown),
            ),
        }
    }
}

/// The lock of the state, for `Engine::new`.
pub(super) fn new_gate() -> Mutex<Gate> {
    Mutex::new(Gate::default())
}

/// Sets the live revision to `revision` only if it is higher: a details save that commits before a
/// sync's save but reports after it never moves the revision back (story 6.11).
fn raise_revision(live: &mut i64, revision: i64) {
    *live = (*live).max(revision);
}

#[cfg(test)]
mod revision_tests {
    use super::raise_revision;

    #[test]
    fn the_live_revision_never_goes_back() {
        let mut live = 7;
        raise_revision(&mut live, 5);
        assert_eq!(live, 7);
        raise_revision(&mut live, 9);
        assert_eq!(live, 9);
    }
}
