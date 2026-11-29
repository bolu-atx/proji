//! Search Jira, only when a person asks (story 6.2). It follows the SAME rules as the details of one
//! issue (`details.rs`): the same hold, pause, stop signal, retry policy, kept client and checked
//! account. Rules (each has a test, `tests/engine_search.rs`):
//!
//! - **On request only.** Nothing here runs unless TSX calls [`Engine::search_start`] (the person
//!   chose "Search Jira" or its key) or [`Engine::search_more`] (the person asked for the next
//!   page). Typing never calls them.
//! - **Saved projects only, and the saved account.** The projects are the ones in the database, and
//!   the account is the one the saved data came from. With no finished sync there is no account:
//!   nothing is sent. The client is the kept one or a new one whose `/myself` was checked against
//!   that account and whose site is the saved data's site (`details_client`).
//! - **The gate.** Before every send and every retry the client asks the engine: closed during a
//!   `Retry-After` hold. A search is started by a person, so it is "explicit": a pause of the
//!   automatic syncs does not stop it, exactly as it does not stop `Cmd+R` in the details.
//! - **The wait.** A `Retry-After` (`SearchError::RateLimited { wait }`) sets the engine's hold like a
//!   sync does (`fail`): the later end counts, and the sidebar shows it. A 401 pauses the automatic
//!   syncs and drops the kept client, as it does for details. A 403 or a network problem changes
//!   nothing in the engine.
//! - **One at a time.** A new search, new text, `cancel_search` (the window closed), the end of the
//!   session and a change of account (`drop_client`) cancel the running search, also in the middle of
//!   a request, and its answer is dropped (`Superseded` or `Stopped`).
//! - **The page token.** The engine keeps the search (the JQL, the token) in memory. TSX gets only a
//!   local search number. The token only works for the same search ID and JQL (`remote_search`), and
//!   `search_more` checks that the account and the projects are the same.
//! - **Nothing is saved.** Not an issue, a link, a project, a time, the revision or a removal. This
//!   file holds no write. The text lives in memory, in the running search, until the search ends,
//!   and it is never in a log, an error or a message.

use std::sync::{Arc, Mutex, MutexGuard};

use super::Engine;
use super::details::{Flow, Halt, Mode, on_blocking};
use crate::api::ApiError;
use crate::detail_view as view;
use crate::detail_view::RefreshOutcome;
use crate::finder;
use crate::remote_search::{self, Cursor, RemoteIssue, Search, SearchError};
use crate::remote_view::{self as wire, JiraOutcome, JiraRead};
use crate::store::{Store, StoreError};
use crate::sync::cancel::Cancel;
use crate::sync::{SyncError, Where};

/// The running search.
struct Run {
    number: u32,
    account: String,
    projects: Vec<String>,
    search: Search,
    next: Option<Cursor>,
    items: Vec<RemoteIssue>,
}

#[derive(Default)]
struct State {
    /// Counts the requests. A request that ended removes only its own entry.
    serial: u64,
    /// The number of the newest search.
    number: u32,
    current: Option<(u64, Arc<Cancel>)>,
    run: Option<Run>,
}

/// What the engine keeps for search: the state, and the index of the saved issues that says which
/// results are saved.
#[derive(Default)]
pub struct Parts {
    state: Mutex<State>,
    find: finder::Service,
}

/// The saved account and projects.
struct Scope {
    account: Option<String>,
    projects: Vec<String>,
}

/// Reads the scope in one read transaction. Blocking.
fn read_scope(store: &Store) -> Result<Scope, StoreError> {
    store.read(|tx| {
        let account: Option<String> = tx.query_row(
            "SELECT account_id FROM sync_state WHERE id = 1",
            [],
            |row| row.get(0),
        )?;
        let projects = tx
            .prepare_cached("SELECT key FROM projects ORDER BY key")?
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        Ok(Scope { account, projects })
    })
}

fn read_failed() -> String {
    "The saved issues cannot be read now. Try again.".to_owned()
}

fn changed_text() -> String {
    "The account or the projects changed. Search again.".to_owned()
}

fn joined(error: &SearchError) -> String {
    let problem = error.problem();
    format!("{}. {}", problem.title, problem.fix)
}

/// The sentence and outcome of a `details_client` flow that ended with a text.
fn client_outcome(outcome: RefreshOutcome, text: Option<String>) -> (JiraOutcome, String) {
    match outcome {
        RefreshOutcome::Waiting => (JiraOutcome::Waiting, text.unwrap_or_default()),
        RefreshOutcome::Offline => (JiraOutcome::Offline, joined(&SearchError::Network)),
        RefreshOutcome::NoAccount => (
            JiraOutcome::NotSearched,
            "Jira search starts after the first sync has finished.".to_owned(),
        ),
        _ => (
            JiraOutcome::Failed,
            text.unwrap_or_else(|| joined(&SearchError::BadReply)),
        ),
    }
}

fn read_of(run: &Run, outcome: JiraOutcome, text: Option<String>) -> JiraRead {
    JiraRead {
        number: run.number,
        outcome,
        text,
        rows: wire::rows_of(&run.items),
        loaded: u32::try_from(run.items.len()).unwrap_or(u32::MAX),
        loaded_text: (!run.items.is_empty()).then(|| wire::loaded_text(run.items.len())),
        more: run.next.is_some(),
        more_text: run.next.is_some().then(wire::more_text),
    }
}

impl Engine {
    fn search_state(&self) -> MutexGuard<'_, State> {
        self.search
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The index of the saved issues, shared with quick find.
    pub fn find_service(&self) -> &finder::Service {
        &self.search.find
    }

    /// Cancels the running search, if any, and forgets it: the window closed, or the account
    /// changed.
    pub fn cancel_search(&self) {
        let mut state = self.search_state();
        if let Some((_, old)) = state.current.take() {
            old.cancel();
        }
        state.run = None;
    }

    fn search_end(&self, serial: u64) {
        let mut state = self.search_state();
        if state.current.as_ref().is_some_and(|(s, _)| *s == serial) {
            state.current = None;
        }
    }

    /// Runs `body` as the one running request: it cancels the old one first.
    fn search_open(&self, number: Option<u32>) -> (u64, u32, Arc<Cancel>) {
        let mut state = self.search_state();
        if let Some((_, old)) = state.current.take() {
            old.cancel();
        }
        if number.is_none() {
            state.run = None;
            state.number = state.number.wrapping_add(1);
        }
        state.serial += 1;
        let mine = self.new_cancel();
        state.current = Some((state.serial, mine.clone()));
        (state.serial, number.unwrap_or(state.number), mine)
    }

    /// Searches Jira for `text`, in the saved projects, and loads the first page. See the module
    /// text. It never panics and never rejects: every end is an outcome with a ready sentence.
    pub async fn search_start(self: &Arc<Self>, text: String) -> JiraRead {
        let (serial, number, mine) = self.search_open(None);
        let result = self.search_first(number, &text, &mine).await;
        self.search_end(serial);
        match result {
            Ok(read) => read,
            Err(halt) => halted(number, halt),
        }
    }

    async fn search_first(
        self: &Arc<Self>,
        number: u32,
        text: &str,
        mine: &Arc<Cancel>,
    ) -> Result<JiraRead, Halt> {
        if self.cancel.is_set() {
            return Err(Halt::Closed);
        }
        let Some(scope) = self.search_scope(mine).await? else {
            return Ok(wire::bare(number, JiraOutcome::Failed, Some(read_failed())));
        };
        let Some(account) = scope.account else {
            return Ok(refusal(
                number,
                JiraOutcome::NotSearched,
                "Jira search starts after the first sync has finished.".to_owned(),
            ));
        };
        let query = match remote_search::prepare(u64::from(number), text, &scope.projects) {
            Ok(query) => query,
            Err(empty) => {
                return Ok(refusal(number, JiraOutcome::NotSearched, empty.message()));
            }
        };
        if let Some(wait) = self.hold() {
            return Ok(self.waiting(number, wait.wall));
        }
        let client = match self
            .details_client(&account, None, Mode::Explicit, mine)
            .await
        {
            Ok((client, _)) => self.gated(&client, Mode::Explicit),
            Err(flow) => return self.client_flow(number, flow),
        };
        let Some(built) = self.search_index(mine).await? else {
            return Ok(wire::bare(number, JiraOutcome::Failed, Some(read_failed())));
        };
        let mut search = Search::start(&query);
        let page = self
            .guarded(mine, search.first_page(&client, built.saved_ids()))
            .await?;
        let page = match page {
            Ok(page) => page,
            Err(error) => {
                let (outcome, text) = self.search_error(&error, mine)?;
                return Ok(refusal(number, outcome, text));
            }
        };
        let run = Run {
            number,
            account,
            projects: scope.projects,
            search,
            next: page.next,
            items: page.items,
        };
        let read = if run.items.is_empty() && run.next.is_none() {
            read_of(
                &run,
                JiraOutcome::NoMatches,
                Some("Jira found no match in the saved projects.".to_owned()),
            )
        } else {
            read_of(&run, JiraOutcome::Loaded, None)
        };
        let mut state = self.search_state();
        // `search_open` cancels while it holds this lock: a signal that is not set here means that no
        // newer request has started.
        if mine.is_set() || self.cancel.is_set() {
            return Err(self.halt());
        }
        state.run = Some(run);
        Ok(read)
    }

    /// Loads the next page of search `number`, if the person asks for it and one is left.
    pub async fn search_more(self: &Arc<Self>, number: u32) -> JiraRead {
        let (serial, mine, run) = {
            let mut state = self.search_state();
            let usable = state
                .run
                .as_ref()
                .is_some_and(|run| run.number == number && run.next.is_some());
            if !usable {
                return wire::bare(number, JiraOutcome::Superseded, None);
            }
            if let Some((_, old)) = state.current.take() {
                old.cancel();
            }
            state.serial += 1;
            let mine = self.new_cancel();
            state.current = Some((state.serial, mine.clone()));
            let run = state.run.take();
            (state.serial, mine, run)
        };
        let Some(mut run) = run else {
            return wire::bare(number, JiraOutcome::Superseded, None);
        };
        let result = self.search_next(&mut run, &mine).await;
        self.search_end(serial);
        match result {
            Ok(read) => {
                let mut state = self.search_state();
                if !mine.is_set() && !self.cancel.is_set() {
                    state.run = Some(run);
                }
                read
            }
            Err(halt) => halted(number, halt),
        }
    }

    async fn search_next(
        self: &Arc<Self>,
        run: &mut Run,
        mine: &Arc<Cancel>,
    ) -> Result<JiraRead, Halt> {
        if self.cancel.is_set() {
            return Err(Halt::Closed);
        }
        let Some(scope) = self.search_scope(mine).await? else {
            return Ok(read_of(run, JiraOutcome::Failed, Some(read_failed())));
        };
        if scope.account.as_deref() != Some(run.account.as_str()) || scope.projects != run.projects
        {
            // The token belongs to the old scope: it is never sent.
            run.next = None;
            return Ok(read_of(run, JiraOutcome::Failed, Some(changed_text())));
        }
        if let Some(wait) = self.hold() {
            let held = self.waiting(run.number, wait.wall);
            return Ok(read_of(run, held.outcome, held.text));
        }
        let client = match self
            .details_client(&run.account, None, Mode::Explicit, mine)
            .await
        {
            Ok((client, _)) => self.gated(&client, Mode::Explicit),
            Err(Flow::Halt(halt)) => return Err(halt),
            Err(Flow::Done(parts)) => {
                let (outcome, text) = client_outcome(parts.outcome, parts.text);
                return Ok(read_of(run, outcome, Some(text)));
            }
        };
        let Some(built) = self.search_index(mine).await? else {
            return Ok(read_of(run, JiraOutcome::Failed, Some(read_failed())));
        };
        let Some(cursor) = run.next.clone() else {
            return Ok(read_of(run, JiraOutcome::Loaded, None));
        };
        let page = self
            .guarded(
                mine,
                run.search.next_page(&client, &cursor, built.saved_ids()),
            )
            .await?;
        match page {
            Ok(page) => {
                run.items.extend(page.items);
                run.next = page.next;
                wire::mark_saved(&mut run.items, &|id| built.is_saved(id));
                Ok(read_of(run, JiraOutcome::Loaded, None))
            }
            Err(error) => {
                let (outcome, text) = self.search_error(&error, mine)?;
                // A token that cannot go on ends the paging. Any other failure keeps it, so that the
                // person can ask again.
                if matches!(
                    error,
                    SearchError::WrongSearch
                        | SearchError::RepeatedToken
                        | SearchError::NoProgress
                        | SearchError::BadRequest
                ) {
                    run.next = None;
                }
                Ok(read_of(run, outcome, Some(text)))
            }
        }
    }

    /// The saved flags of the loaded results, by ID, at the current revision. The window asks again
    /// when the revision changes. Nothing is requested from Jira.
    pub async fn search_recheck(self: &Arc<Self>, number: u32) -> JiraRead {
        let built = {
            let (store, find) = (self.store.clone(), self.search.find.clone());
            on_blocking(move || find.index(&store))
                .await
                .and_then(|result| result)
        };
        let Ok(built) = built else {
            return wire::bare(number, JiraOutcome::Failed, Some(read_failed()));
        };
        // The rows are marked where they are, under the lock: a page that came meanwhile stays.
        let mut state = self.search_state();
        match &mut state.run {
            Some(run) if run.number == number => {
                wire::mark_saved(&mut run.items, &|id| built.is_saved(id));
                read_of(run, JiraOutcome::Loaded, None)
            }
            _ => wire::bare(number, JiraOutcome::Superseded, None),
        }
    }

    /// The account and the projects that a search may ask for. `projects` keeps the rows of projects
    /// that left the settings, so only the saved projects that are STILL in the settings count. With
    /// unusable settings `details_client` says why, and nothing is sent. `None`: the read failed.
    async fn search_scope(&self, mine: &Arc<Cancel>) -> Result<Option<Scope>, Halt> {
        let (store, source) = (self.store.clone(), self.settings_source.clone());
        let read = self
            .guarded(mine, on_blocking(move || (read_scope(&store), source())))
            .await?;
        Ok(match read {
            Ok((Ok(mut scope), settings)) => {
                if let Ok(settings) = settings {
                    scope.projects.retain(|key| {
                        settings
                            .projects
                            .iter()
                            .any(|wanted| wanted.eq_ignore_ascii_case(key))
                    });
                }
                Some(scope)
            }
            _ => None,
        })
    }

    /// The index of the saved issues, built off the engine thread. `None` if the read failed.
    async fn search_index(&self, mine: &Arc<Cancel>) -> Result<Option<Arc<finder::Built>>, Halt> {
        let (store, find) = (self.store.clone(), self.search.find.clone());
        Ok(self
            .guarded(mine, on_blocking(move || find.index(&store)))
            .await?
            .and_then(|result| result)
            .ok())
    }

    fn waiting(&self, number: u32, until: std::time::SystemTime) -> JiraRead {
        let shown = self.shown();
        wire::bare(
            number,
            JiraOutcome::Waiting,
            Some(view::waiting_text(until, &shown)),
        )
    }

    fn client_flow(&self, number: u32, flow: Flow) -> Result<JiraRead, Halt> {
        match flow {
            Flow::Halt(halt) => Err(halt),
            Flow::Done(parts) => {
                let (outcome, text) = client_outcome(parts.outcome, parts.text);
                Ok(refusal(number, outcome, text))
            }
        }
    }

    /// What a failed request does to the engine, and its outcome and sentence. A 401 pauses the
    /// automatic syncs and drops the kept client (as in details). A wait sets the hold. Nothing
    /// else changes the engine.
    fn search_error(
        &self,
        error: &SearchError,
        mine: &Cancel,
    ) -> Result<(JiraOutcome, String), Halt> {
        match error {
            SearchError::Unauthorized => {
                let flow =
                    self.account_flow(SyncError::Api(ApiError::Unauthorized, Where::Account), mine);
                Ok(match flow {
                    Flow::Done(parts) => client_outcome(parts.outcome, parts.text),
                    Flow::Halt(halt) => return Err(halt),
                })
            }
            SearchError::RateLimited { wait: Some(wait) } => {
                let flow = self.api_flow(ApiError::RateLimited { wait: *wait }, false, None, mine);
                Ok(match flow {
                    Flow::Done(parts) => client_outcome(parts.outcome, parts.text),
                    Flow::Halt(halt) => return Err(halt),
                })
            }
            SearchError::RateLimited { wait: None } => Ok((JiraOutcome::Waiting, joined(error))),
            SearchError::Held => {
                if self.cancel.is_set() || mine.is_set() {
                    return Err(self.halt());
                }
                Ok(match self.hold() {
                    Some(wait) => (
                        JiraOutcome::Waiting,
                        view::waiting_text(wait.wall, &self.shown()),
                    ),
                    None => (JiraOutcome::Waiting, joined(error)),
                })
            }
            SearchError::Forbidden => Ok((JiraOutcome::NoPermission, joined(error))),
            SearchError::Timeout | SearchError::Network => {
                Ok((JiraOutcome::Offline, joined(error)))
            }
            _ => Ok((JiraOutcome::Failed, joined(error))),
        }
    }
}

/// An answer with no rows and a sentence.
fn refusal(number: u32, outcome: JiraOutcome, text: String) -> JiraRead {
    wire::bare(number, outcome, Some(text))
}

fn halted(number: u32, halt: Halt) -> JiraRead {
    let outcome = match halt {
        Halt::Superseded => JiraOutcome::Superseded,
        Halt::Closed => JiraOutcome::Stopped,
    };
    wire::bare(number, outcome, None)
}
