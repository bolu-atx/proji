//! The board step of the engine (story 7.1). Rules (each has a test):
//!
//! - **A separate step.** It runs on the sync worker AFTER the issue sync has committed, with the
//!   same file lock, the same one-runner flag, the same hold, pause, retry policy, stop signal and
//!   clock. It never fails, undoes or delays the issue sync, and never changes its times, state or
//!   failure count (`live.failure`, `failures`, `last_end` are not touched). A board problem is
//!   saved on the board (`boards.problem`, `boards.availability`) and read with it, so it never
//!   looks like a sync failure.
//! - **What runs.** After a full sync: the list of boards (one request for each configured project),
//!   then the older done work of the wanted boards (`older.rs`), then the wanted boards that are due. After a delta: only the wanted boards that are due, so a
//!   delta with no due board sends no board request. A person's request (`refresh_board`) skips the
//!   five minute wait, never the other rules. Only WANTED, scrum boards are ever read, at most
//!   `MAX_WANTED` of them, in order of their last try. A try, good or bad, starts the five minutes.
//!   A person's full sync ("Sync now") makes every wanted board due at once.
//! - **Waits.** No request goes out during a hold. An automatic step sends nothing while automatic
//!   syncs are paused. A person's request may try. The step checks the account (`/myself`) first when
//!   no sync just did.
//! - **What stops all requests.** A 401, a wait that Jira asked for (`Retry-After`), a settings or
//!   account problem: the same pause and hold as a sync's, shared with every request, and the step
//!   ends. A 403 or 404 for a board or a list only makes that board or list unavailable, and keeps
//!   its data. Every other error keeps the old data with its age. A timeout or a lost connection ends
//!   the step, so nothing retries in a tight loop.
//! - **A delta never waits long.** The step gives way: before every request the gate closes if a
//!   person's full sync is queued, or if the schedule has been due for [`YIELD_AFTER`] (30 s). The
//!   board that was read then keeps its old data and is read again later. So a delta waits at most
//!   `YIELD_AFTER` plus one request: normally a second or two, and at worst the request time limit
//!   (30 s) and one retry wait (30 s).
//! - **Save.** One transaction for the list, one for each board, after every page worked. A failed or
//!   stopped read changes nothing. One change event follows a commit that moved the revision.
//! - **A save of the settings or the token** (`Engine::settings_saved`, `reset.rs`) ends the step. The
//!   step is tied to the settings generation from BEFORE its sync began (`Context::generation`), or from
//!   its own start if no sync led to it. When the generation moves on: the gate closes (no further
//!   request with the old client, also one that a person asked for), an answer that comes after is
//!   dropped (nothing is saved or noted, no ask is forgotten, a 401 pauses and drops nothing), and
//!   the boards are read again soon: a step after a sync queues one full sync, a step for asked boards
//!   runs again at once. A `Retry-After` still counts: it comes from the server, not from the token.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime};

use super::{Engine, Wake, lock_live, pauses};
use crate::api::{ApiError, Client};
use crate::boards_view::{
    BoardRefresh, BoardRefreshOutcome, WantedOutcome, WantedResult, describe_list, describe_raw,
    refresh_text, wanted_text,
};
use crate::store::boards::data::{self, DataSave, DataSaved, Note};
use crate::store::boards::list::{self, ListResult, ListSave, ProjectList, Wanted};
use crate::store::boards::read::{self, BoardRaw, BoardsRead};
use crate::store::boards::{BoardSaved, BoardStep};
use crate::store::{StoreError, name};
use crate::sync::boards::{
    KEEP_UNLISTED, MAX_LISTED, MAX_WANTED, REFRESH_EVERY, ReadFail, YIELD_AFTER, read_board, reread,
};
use crate::sync::clock::stamp;
use crate::sync::kind::{Kind, Settings};
use crate::sync::status::Wait;
use crate::sync::{SyncError, Where, problem};

/// Runs after each step of a board save. For tests; it may fail or wait.
pub type BoardHook = Arc<dyn Fn(BoardStep) -> Result<(), StoreError> + Send + Sync + 'static>;

/// What a sync that just committed hands to the board step: the client that it used (its account was
/// just checked), the configured projects and the account ID that it saved.
pub struct Context {
    /// The client of the sync, with the retry policy.
    pub client: Client,
    /// The configured project keys.
    pub projects: Vec<String>,
    /// The saved account ID.
    pub account_id: String,
    /// The days that the sync kept closed issues for.
    pub closed_days: u32,
    /// The settings generation from BEFORE the sync began (`Engine::run`). The client was made with
    /// the settings of that time.
    pub generation: u64,
}

/// The boards that a person asked for.
#[derive(Default)]
pub struct Asks {
    /// Asked, and not tried yet.
    pending: BTreeSet<u64>,
    /// What was pending when the last step started.
    seen: BTreeSet<u64>,
    /// A save of the settings ended the last step before it was done: run it again.
    again: bool,
    /// The boards whose older done work was tried since the start of the app, the last one at the end.
    pub(super) older_tried: Vec<u64>,
}

/// Why a step runs.
#[derive(Clone, Copy)]
enum Why {
    /// A sync just committed.
    Sync { full: bool, manual: bool },
    /// A person asked for a board.
    Asked,
}

/// What to do after one board.
enum Flow {
    Next,
    Stop,
}

impl Engine {
    pub(super) fn asks(&self) -> std::sync::MutexGuard<'_, Asks> {
        self.board_asks.lock().unwrap_or_else(|p| p.into_inner())
    }

    // ---- What a Session can ask ----

    /// The boards of a project, as saved, with the words. Blocking. No network, no token.
    pub fn list_boards(&self, project: &str) -> Result<BoardsRead, StoreError> {
        let mut found = read::read_project(&self.store, project, MAX_WANTED)?;
        describe_list(&mut found, &self.shown());
        Ok(found)
    }

    /// The raw saved structure of one board, with the words. Blocking. No network, no token.
    pub fn read_board(&self, board: u32) -> Result<BoardRaw, StoreError> {
        let mut raw = read::read_board(&self.store, board)?;
        describe_raw(&mut raw, &self.shown());
        Ok(raw)
    }

    /// Says that a person wants a board synced, or does not. Blocking: a small write. A board that
    /// is not wanted is never read. The data of a board that is no longer wanted is kept.
    pub fn set_board_wanted(&self, board: u32, wanted: bool) -> Result<WantedResult, StoreError> {
        let result = list::set_wanted(&self.store, i64::from(board), wanted, MAX_WANTED)?;
        let outcome = match result {
            Wanted::Set(saved) => {
                self.committed(saved);
                WantedOutcome::Set
            }
            Wanted::NoSuchBoard => WantedOutcome::NoSuchBoard,
            Wanted::Unsupported => WantedOutcome::Unsupported,
            Wanted::TooMany => WantedOutcome::TooMany,
        };
        Ok(WantedResult {
            board,
            outcome,
            text: wanted_text(outcome),
        })
    }

    /// Reads one wanted board now (no five minute wait). It starts a board step if nothing runs,
    /// and otherwise the running worker reads the board after its sync. Blocking for a moment (a
    /// file lock): call it inside `blocking(...)`.
    pub fn refresh_board(self: &Arc<Self>, board: u32) -> Result<BoardRefresh, StoreError> {
        let done = |outcome| BoardRefresh {
            board,
            outcome,
            text: refresh_text(outcome),
        };
        if self.cancel.is_set() {
            return Ok(done(BoardRefreshOutcome::Stopped));
        }
        let id = u64::from(board);
        if read::askable(&self.store, &[id])?.is_empty() {
            return Ok(done(BoardRefreshOutcome::NotWanted));
        }
        self.asks().pending.insert(id);
        Ok(done(self.begin_boards()?))
    }

    // ---- The worker ----

    /// Starts a worker that only reads boards, if nothing runs and no hold is on.
    fn begin_boards(self: &Arc<Self>) -> Result<BoardRefreshOutcome, StoreError> {
        if self.cancel.is_set() {
            return Ok(BoardRefreshOutcome::Stopped);
        }
        if self.hold().is_some() {
            self.ensure_scheduler();
            self.wake_status();
            return Ok(BoardRefreshOutcome::Queued);
        }
        if self
            .running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            // The running worker reads the board when its sync ends. The schedule thread is the
            // net: it starts a worker if this one ended just before the ask came in.
            self.ensure_scheduler();
            return Ok(BoardRefreshOutcome::Queued);
        }
        let lock = match crate::sync::lock::try_lock(self.store.path()) {
            Ok(Some(lock)) => lock,
            Ok(None) => {
                self.running.store(false, Ordering::SeqCst);
                self.ensure_scheduler();
                return Ok(BoardRefreshOutcome::Queued);
            }
            Err(error) => {
                self.running.store(false, Ordering::SeqCst);
                return Err(error);
            }
        };
        {
            let mut live = lock_live(&self.live);
            live.running = true;
            live.kind = None;
            live.manual = false;
            live.progress = None;
        }
        let engine = self.clone();
        let spawned = std::thread::Builder::new()
            .name("proji-boards".to_owned())
            .spawn(move || {
                let _done = super::Done {
                    engine: engine.clone(),
                };
                let _held = lock;
                engine.work(None);
            });
        match spawned {
            Ok(handle) => {
                *self.worker.lock().unwrap_or_else(|p| p.into_inner()) = Some(handle);
                Ok(BoardRefreshOutcome::Started)
            }
            Err(error) => {
                lock_live(&self.live).running = false;
                self.running.store(false, Ordering::SeqCst);
                Err(error.into())
            }
        }
    }

    /// The schedule thread's look at the boards that a person asked for: it starts a worker if no
    /// sync runs and no hold is on. Returns when to look again, if a hold is on.
    pub(super) fn boards_tick(self: &Arc<Self>) -> Option<Duration> {
        if self.cancel.is_set() || self.asks().pending.is_empty() {
            return None;
        }
        if let Some(wait) = self.hold() {
            return Some(wait.mono.saturating_sub((self.mono)()));
        }
        if self.running.load(Ordering::SeqCst) {
            return None;
        }
        match self.begin_boards() {
            // Another process has the file lock. Nothing tells us when it ends: look again soon.
            Ok(BoardRefreshOutcome::Queued) | Err(_) => Some(Duration::from_secs(5)),
            Ok(_) => None,
        }
    }

    /// True if a person asked for a board after the last step started.
    pub(super) fn new_board_asks(&self) -> bool {
        let asks = self.asks();
        asks.again || asks.pending.iter().any(|id| !asks.seen.contains(id))
    }

    /// The step after a sync that committed.
    pub(super) fn boards_after_sync(self: &Arc<Self>, ran: Kind, manual: bool, context: Context) {
        let why = Why::Sync {
            full: ran == Kind::Full,
            manual,
        };
        self.board_step(why, Some(context));
    }

    /// The step for boards that a person asked for.
    pub(super) fn boards_asked(self: &Arc<Self>) {
        self.board_step(Why::Asked, None);
    }

    fn board_step(self: &Arc<Self>, why: Why, context: Option<Context>) {
        if self.cancel.is_set() {
            return;
        }
        let generation = context
            .as_ref()
            .map_or_else(|| self.generation(), |found| found.generation);
        {
            // The sidebar draws no sync for this step: not busy, no progress.
            let mut live = lock_live(&self.live);
            live.kind = None;
            live.manual = false;
            live.progress = None;
        }
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return;
        };
        runtime.block_on(self.board_run(why, context, generation));
        if self.generation() != generation {
            // The settings or the token were saved during the step. See the module text.
            match why {
                Why::Sync { .. } => lock_live(&self.live).queued = true,
                Why::Asked => self.asks().again = true,
            }
            let _ = self.poke.send(());
        }
    }

    // ---- The step ----

    /// True if the step must give way to a sync (see the module text).
    fn board_yield(&self) -> bool {
        let interval = Duration::from_secs(u64::from(self.configured().interval_seconds));
        let now = (self.mono)();
        let live = lock_live(&self.live);
        if live.queued {
            return true;
        }
        if !self.auto.load(Ordering::SeqCst) || live.paused.is_some() || live.backoff.is_some() {
            return false;
        }
        live.last_end
            .is_some_and(|end| now >= end + interval + YIELD_AFTER)
    }

    /// `client` with the gate of the step: closed when the settings or the token were saved since
    /// `generation`, during a hold, when a sync is due, and, for an automatic step, while automatic
    /// syncs are paused.
    fn board_gated(self: &Arc<Self>, client: &Client, manual: bool, generation: u64) -> Client {
        let engine = self.clone();
        client.clone().with_gate(Arc::new(move || {
            engine.generation() == generation
                && engine.hold().is_none()
                && !engine.board_yield()
                && (manual || engine.pause_why().is_none())
        }))
    }

    /// What every request shares: a pause for 401 and for a settings or account problem, a hold for
    /// a wait that Jira asked for. It touches nothing of the issue sync's result. An error that
    /// would pause, from a step that began under an older settings `generation`, is IGNORED (it may
    /// be the old token's, and the pause or the dropped client would hit the new one). The check
    /// runs under the lock of the state, as in `fail_at`. A wait from Jira always counts.
    pub(super) fn board_halt(&self, error: &SyncError, generation: u64) {
        let (now, mono) = ((self.clock)(), (self.mono)());
        let stale = || self.generation() != generation;
        if pauses(error) {
            if stale() {
                return;
            }
            self.drop_client();
        }
        {
            let mut live = lock_live(&self.live);
            match error {
                SyncError::Api(ApiError::RateLimited { wait }, _) => {
                    let new = Wait {
                        mono: mono + *wait,
                        wall: now + *wait,
                    };
                    live.hold = Some(live.hold.filter(|old| old.mono > new.mono).unwrap_or(new));
                }
                other if pauses(other) => {
                    if stale() {
                        return;
                    }
                    self.count_pause();
                    live.paused = Some(problem::sync(other));
                }
                _ => {}
            }
        }
        self.wake_status();
        let _ = self.poke.send(());
    }

    fn forget_asks(&self, ids: &[u64]) {
        let mut asks = self.asks();
        for id in ids {
            asks.pending.remove(id);
        }
    }

    pub(super) fn save_hook(&self, step: BoardStep, generation: u64) -> Result<(), StoreError> {
        if let Some(hook) = &self.board_hook {
            hook(step)?;
        }
        // A read made with the old sign-in is not saved: the save rolls back at its next step.
        if self.cancel.is_set() || self.generation() != generation {
            return Err(StoreError::Cancelled);
        }
        Ok(())
    }

    pub(super) fn committed(&self, saved: BoardSaved) {
        if saved.changed {
            // The status shows the revision of the saved data.
            lock_live(&self.live).stored.revision = saved.revision;
            let _ = self.wake.send(Wake::Committed(saved.revision));
        }
    }

    async fn board_run(self: &Arc<Self>, why: Why, context: Option<Context>, generation: u64) {
        if self.cancel.is_set() || self.generation() != generation {
            return;
        }
        let manual = match why {
            Why::Sync { manual, .. } => manual,
            Why::Asked => true,
        };
        let asked: Vec<u64> = {
            let mut asks = self.asks();
            asks.again = false;
            asks.seen = asks.pending.clone();
            asks.pending.iter().copied().collect()
        };
        let now = (self.clock)();
        // A person's full sync ("Sync now") makes every wanted board due at once. Any other step
        // waits for the five minutes.
        let wait = match why {
            Why::Sync { manual: true, .. } => Duration::ZERO,
            _ => REFRESH_EVERY,
        };
        let retry_before = stamp(now.checked_sub(wait).unwrap_or(SystemTime::UNIX_EPOCH));
        let Ok((saved_account, due)) = read::due_boards(&self.store, &retry_before, &asked) else {
            return;
        };
        // An ask for a board that cannot be read (deleted, not wanted, not supported) is dropped.
        let invalid: Vec<u64> = asked
            .iter()
            .copied()
            .filter(|id| !due.contains(id))
            .collect();
        self.forget_asks(&invalid);
        let Some(saved_account) = saved_account else {
            // No sync has finished: there is no account, and no board to save for it.
            self.forget_asks(&asked);
            return;
        };
        let need_list = matches!(why, Why::Sync { full: true, .. });
        if !need_list && due.is_empty() {
            return;
        }
        // Only a step after a sync has a context, so only it knows the days.
        let days = context.as_ref().map(|found| found.closed_days);
        let (client, projects, account) = match context {
            Some(found) => (found.client, found.projects, found.account_id),
            None => match self.board_client(&saved_account, manual, generation).await {
                Ok(found) => found,
                Err(code) => {
                    if let Some(code) = code
                        && self.generation() == generation
                    {
                        let at = stamp((self.clock)());
                        for id in &due {
                            if let Ok(saved) = data::note_failure(
                                &self.store,
                                &saved_account,
                                *id,
                                &at,
                                &Note::Problem(code.to_owned()),
                            ) {
                                self.committed(saved);
                            }
                        }
                    }
                    self.forget_asks(&due);
                    return;
                }
            },
        };
        let client = self.board_gated(&client, manual, generation);
        if need_list
            && !self
                .board_list(&client, &projects, &account, generation)
                .await
        {
            return;
        }
        // Before the boards: a board that hangs would use up the time until the next sync is due, after
        // each full sync. If this read is the slow one, the boards are read after the next delta.
        if let (true, Some(days)) = (need_list, days) {
            self.older_run(&client, &projects, &account, days, generation)
                .await;
        }
        for id in due {
            if self.cancel.is_set() {
                return;
            }
            match self.board_one(&client, &account, id, generation).await {
                Flow::Next => {
                    self.forget_asks(&[id]);
                }
                Flow::Stop => return,
            }
        }
    }

    /// A client for a step that follows no sync: the settings and the token are loaded again, the
    /// file name is checked, and the account is checked against the saved one. `Err(None)` ends the
    /// step quietly (a hold, a pause, a stop, or a problem that the pause already shows).
    /// `Err(Some(code))` is a problem to note on the boards.
    async fn board_client(
        self: &Arc<Self>,
        saved: &str,
        manual: bool,
        generation: u64,
    ) -> Result<(Client, Vec<String>, String), Option<&'static str>> {
        let prepared = match (self.prepare)() {
            Ok(prepared) => prepared,
            Err(failure) => {
                self.board_halt(&SyncError::Setup(Box::new(failure.problem)), generation);
                return Err(None);
            }
        };
        if self.generation() != generation {
            // Saved while the files were read: this client may hold the old token. The step ends
            // and runs again (`board_step`).
            return Err(None);
        }
        let endpoint = prepared.client.endpoint();
        let wanted = name::file_name(
            &prepared.config.site,
            endpoint.local.then(|| endpoint.base()),
        );
        if wanted != self.db_name {
            self.board_halt(&SyncError::SettingsChanged, generation);
            return Err(None);
        }
        let settings = Settings::of(&prepared.config);
        self.set_configured(settings);
        self.drop_client_unless(&prepared.client);
        let client = prepared
            .client
            .clone()
            .with_retry(self.retry.clone())
            .with_wait_report(self.wait_report());
        let asking = self.board_gated(&client, manual, generation);
        match self.cancel.guard(asking.myself()).await {
            Err(_) => Err(None),
            Ok(Ok(who)) if who.account_id == saved => {
                Ok((client, prepared.config.projects.clone(), saved.to_owned()))
            }
            Ok(Ok(_)) => {
                self.board_halt(&SyncError::AccountChanged, generation);
                Err(None)
            }
            Ok(Err(ApiError::Held)) => Err(None),
            Ok(Err(
                error @ (ApiError::Unauthorized | ApiError::Forbidden | ApiError::NotFound),
            )) => {
                self.board_halt(&SyncError::Api(error, Where::Account), generation);
                Err(None)
            }
            Ok(Err(error @ ApiError::RateLimited { .. })) => {
                self.board_halt(&SyncError::Api(error, Where::Account), generation);
                Err(None)
            }
            Ok(Err(ApiError::Timeout | ApiError::Network)) => Err(Some("offline")),
            Ok(Err(ApiError::Status(_))) => Err(Some("status")),
            Ok(Err(_)) => Err(Some("reply")),
        }
    }

    /// Reads and saves the list of boards of every configured project. Returns false if the step
    /// must end (a stop, a hold, a 401 or a wait, or Jira cannot be reached).
    async fn board_list(
        self: &Arc<Self>,
        client: &Client,
        projects: &[String],
        account: &str,
        generation: u64,
    ) -> bool {
        let started = (self.clock)();
        let mut lists: Vec<ProjectList> = Vec::new();
        let mut keep_going = true;
        for (index, project) in projects.iter().enumerate() {
            let found = reread(
                &self.cancel,
                || client.boards_for_project(project),
                |found| found.moved,
            )
            .await;
            let result = match found {
                Ok(found) => {
                    let complete = found.boards.len() <= MAX_LISTED;
                    ListResult::Listed {
                        boards: found.boards.into_iter().take(MAX_LISTED).collect(),
                        complete,
                    }
                }
                Err(ReadFail::NotPermitted) => ListResult::NotPermitted,
                Err(ReadFail::NotAvailable) => ListResult::NotAvailable,
                Err(ReadFail::Stopped | ReadFail::Api(ApiError::Held)) => return false,
                Err(ReadFail::Api(
                    error @ (ApiError::Unauthorized | ApiError::RateLimited { .. }),
                )) => {
                    self.board_halt(&SyncError::Api(error, Where::Account), generation);
                    return false;
                }
                Err(ReadFail::Api(ApiError::Timeout | ApiError::Network)) => {
                    keep_going = false;
                    ListResult::Failed
                }
                Err(_) => ListResult::Failed,
            };
            lists.push(ProjectList {
                key: project.clone(),
                result,
            });
            if !keep_going {
                // Nothing retries in a tight loop: the rest of the projects wait.
                lists.truncate(index + 1);
                break;
            }
        }
        let input = ListSave {
            account_id: account.to_owned(),
            now: stamp(started),
            delete_before: stamp(
                started
                    .checked_sub(KEEP_UNLISTED)
                    .unwrap_or(SystemTime::UNIX_EPOCH),
            ),
            skipped: lists.len() < projects.len(),
            lists,
        };
        if self.generation() != generation {
            // Read with the old sign-in and the old projects: not saved.
            return false;
        }
        match list::save_list(&self.store, &input, &mut |step| {
            self.save_hook(step, generation)
        }) {
            Ok(saved) => self.committed(saved),
            Err(StoreError::AccountMismatch) => {
                self.board_halt(&SyncError::AccountChanged, generation);
                return false;
            }
            Err(_) => return false,
        }
        keep_going
    }

    /// Records a failed try for one board and goes on or stops.
    fn note(&self, account: &str, board: u64, note: &Note, generation: u64) {
        let at = stamp((self.clock)());
        match data::note_failure(&self.store, account, board, &at, note) {
            Ok(saved) => self.committed(saved),
            Err(StoreError::AccountMismatch) => {
                self.board_halt(&SyncError::AccountChanged, generation);
            }
            Err(_) => {}
        }
    }

    async fn board_one(
        self: &Arc<Self>,
        client: &Client,
        account: &str,
        board: u64,
        generation: u64,
    ) -> Flow {
        let started = stamp((self.clock)());
        let read = match read_board(client, &self.cancel, board).await {
            Ok(read) => read,
            Err(fail) => return self.board_failed(account, board, fail, generation),
        };
        if self.generation() != generation {
            // Read with the old sign-in: not saved. The step ends and runs again.
            return Flow::Stop;
        }
        let input = DataSave {
            account_id: account.to_owned(),
            started_at: started,
            board,
            config: read.config,
            open: read.open,
            closed: read.closed,
            closed_more: read.closed_more,
            lists: read.lists,
        };
        match data::save_data(&self.store, &input, &mut |step| {
            self.save_hook(step, generation)
        }) {
            Ok(DataSaved::Saved(saved)) => {
                self.committed(saved);
                Flow::Next
            }
            Ok(DataSaved::BoardMissing) => Flow::Next,
            Err(StoreError::Cancelled) => Flow::Stop,
            Err(StoreError::AccountMismatch) => {
                self.board_halt(&SyncError::AccountChanged, generation);
                Flow::Stop
            }
            // The save rolled back. The old data stays. Say so, and go on to the next board.
            Err(_) => {
                self.note(
                    account,
                    board,
                    &Note::Problem("reply".to_owned()),
                    generation,
                );
                Flow::Next
            }
        }
    }

    fn board_failed(&self, account: &str, board: u64, fail: ReadFail, generation: u64) -> Flow {
        if self.generation() != generation {
            // The answer is the old sign-in's: nothing is noted, no ask is forgotten, no pause. A
            // wait that Jira asked for still counts. The step ends and runs again.
            if let ReadFail::Api(error @ ApiError::RateLimited { .. }) = fail {
                self.board_halt(&SyncError::Api(error, Where::Account), generation);
            }
            return Flow::Stop;
        }
        let problem = |code: &str| Note::Problem(code.to_owned());
        match fail {
            ReadFail::Stopped | ReadFail::Api(ApiError::Held) => return Flow::Stop,
            ReadFail::Api(error @ (ApiError::Unauthorized | ApiError::RateLimited { .. })) => {
                // After a wait that Jira asked for, the ask runs again. A 401 would only repeat.
                if error == ApiError::Unauthorized {
                    self.forget_asks(&[board]);
                }
                self.board_halt(&SyncError::Api(error, Where::Account), generation);
                return Flow::Stop;
            }
            ReadFail::NotPermitted => self.note(account, board, &Note::NotPermitted, generation),
            ReadFail::NotAvailable => self.note(account, board, &Note::NotAvailable, generation),
            ReadFail::Api(ApiError::Timeout | ApiError::Network) => {
                // Jira cannot be reached: the next board would fail the same way. This board was
                // tried, so its ask ends. Otherwise the schedule would start it again at once.
                self.forget_asks(&[board]);
                self.note(account, board, &problem("offline"), generation);
                return Flow::Stop;
            }
            ReadFail::Api(ApiError::Status(_)) => {
                self.note(account, board, &problem("status"), generation)
            }
            ReadFail::Api(_) => self.note(account, board, &problem("reply"), generation),
            ReadFail::Moved => self.note(account, board, &problem("moved"), generation),
            ReadFail::Contradiction => {
                self.note(account, board, &problem("contradiction"), generation);
            }
            ReadFail::NoSprints => self.note(account, board, &problem("no_sprints"), generation),
            ReadFail::TooBig => self.note(account, board, &problem("too_big"), generation),
            ReadFail::TooManySprints => {
                self.note(account, board, &problem("too_many_sprints"), generation);
            }
        }
        Flow::Next
    }
}
