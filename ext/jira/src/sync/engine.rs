//! Runs one sync at a time, on its own thread, keeps the status and owns the schedule.
//!
//! - One sync at a time in this engine (a flag) and for each database across processes (an OS
//!   file lock, see `lock.rs`). A second request gets [`Start::AlreadyRunning`], or [`Start::Queued`]
//!   while a delta or a hold is on (see below), not a second sync.
//! - The worker is a plain thread with its own small runtime. It never runs on the engine
//!   (UI) thread. It holds only plain data. It sends [`Wake`] values through a channel, and a task
//!   on the engine thread turns them into UI callbacks (see `library.rs`).
//! - The schedule is a second plain thread (`schedule_loop`). It sleeps on a channel with a timeout
//!   and wakes at once on a poke (a sync ended, a request was queued, a stop). `schedule.rs` makes
//!   the decision, `kind.rs` picks full or delta. [`Engine::stop`] stops a running sync at once, also
//!   in the middle of a request or of a retry wait, and at the next step of a save (before the
//!   commit), and ends the schedule thread. A stopped sync saves nothing.
//! - A manual sync (`start_full_sync`) is always a full one. If a delta runs, it queues ONE full sync
//!   (more presses queue nothing more), which starts when the running sync ends, also if that one
//!   failed. During a hold (a `Retry-After` longer than a request waits for) no request goes out, a
//!   manual one included: the manual sync is queued and starts when the hold ends.
//! - After a sync that committed, the same worker runs the board step (`engine/boards.rs`, story 7.1): the list
//!   of boards after a full sync, then the wanted boards that are due. It uses the same lock, flag, hold and
//!   pause, and never changes the issue sync's state. A board that a person asked for is read by a worker that
//!   only runs boards, through the same lock.
//! - After a failure of a sync: 401, 403 and any settings or token problem PAUSE the automatic syncs
//!   until a manual sync succeeds. Other failures delay the next automatic try by 1, 2, then 5
//!   minutes. A manual sync may always be tried, except during a hold.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::api::{ApiError, Retry};
use crate::check::{Failure, Prepared};
use crate::report::{Problem, ProblemCode};
use crate::store::read;
use crate::store::save::{self, Step};
use crate::store::{Store, StoreError, name};
use crate::sync::cancel::Cancel;
use crate::sync::clock::{self, Clock, Mono, Shown, Zone, parse_stamp, readable, stamp};
use crate::sync::fetch::{self, Params};
use crate::sync::kind::{Kind, Settings, choose, needs_full};
use crate::sync::schedule::{self, Decision, Inputs, Origin};
use crate::sync::status::{Live, SyncStatus, Wait, build};
use crate::sync::{Progress, SyncError, delta, lock, problem};

pub mod boards;
pub mod details;
pub mod search;
pub mod writes;
pub mod writes_actions;
pub mod writes_check;
pub mod writes_read;
pub mod writes_state;

/// Builds a client and the settings. Called at the start of each sync, so a new token or a
/// changed setting counts. Blocking.
pub type Prepare = Arc<dyn Fn() -> Result<Prepared, Box<Failure>> + Send + Sync>;

/// Reads the settings that decide the kind and the schedule from the CURRENT settings file: no
/// token, no network. Blocking (it reads a file). A settings problem comes back as a problem, never
/// as "no field".
pub type SettingsSource = Arc<dyn Fn() -> Result<Settings, Problem> + Send + Sync>;

/// Runs after each step of the save. For tests; it may fail or wait.
pub type SaveHook = Arc<dyn Fn(Step) -> Result<(), StoreError> + Send + Sync>;

/// What the worker tells the engine thread. Plain data only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wake {
    /// A sync was committed and changed what a screen shows. The number is the new revision. Issues
    /// must be read again. A delta that changed nothing sends none.
    Committed(i64),
    /// The status changed: progress, a failure, or the end of a sync.
    Status,
    /// The changes to Jira were updated (stories 8.1 to 8.3). The number grows with each update.
    Changes(u32),
}

/// Settings of an engine that tests change.
#[derive(Default, Clone)]
pub struct Options {
    /// A fixed clock. The real clock if `None`.
    pub clock: Option<Clock>,
    /// A hook that runs after each step of the save.
    pub save_hook: Option<SaveHook>,
    /// A monotonic clock for timing the reads of a project and the schedule. The real one if `None`.
    pub monotonic: Option<Mono>,
    /// The zone for the words about time. The zone of this Mac if `None`.
    pub zone: Option<Zone>,
    /// The retry policy of the sync's requests. The standard one if `None`. Details use its sleeper
    /// for their 300 ms wait.
    pub retry: Option<Retry>,
    /// A hook that runs after each step of a details save.
    pub details_hook: Option<details::DetailsHook>,
    /// A hook that runs after each step of a board save (the list, or one board's data).
    pub board_hook: Option<boards::BoardHook>,
    /// A hook that runs at each step of a change to Jira. For tests: it can only fail or wait.
    pub write_hook: Option<crate::store::outbox::WriteHook>,
}

/// What [`Engine::start_full_sync`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// A sync runs now.
    Started,
    /// A full sync already runs, here or in another process. Nothing started.
    AlreadyRunning,
    /// A delta runs, or a hold is on: one full sync is queued and starts by itself.
    Queued,
    /// The turn was skipped without an error: another process holds the lock, or a hold is on.
    Skipped,
    /// The engine was stopped.
    Stopped,
}

/// Why a sync starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Begin {
    /// A person asked.
    Manual,
    /// The queued full sync. It counts as manual.
    Queued,
    /// The schedule.
    Auto,
}

/// The sync engine of one database.
pub struct Engine {
    store: Arc<Store>,
    prepare: Prepare,
    db_name: String,
    settings_source: SettingsSource,
    /// The settings as last read, or as the last sync used them.
    configured: Mutex<Settings>,
    live: Mutex<Live>,
    running: AtomicBool,
    cancel: Cancel,
    wake: UnboundedSender<Wake>,
    worker: Mutex<Option<JoinHandle<()>>>,
    scheduler: Mutex<Option<JoinHandle<()>>>,
    poke: Sender<()>,
    poke_receiver: Mutex<Option<Receiver<()>>>,
    /// True once `start_syncing` was called.
    auto: AtomicBool,
    /// True once the launch sync was started.
    launched: AtomicBool,
    clock: Clock,
    mono: Mono,
    zone: Zone,
    retry: Retry,
    save_hook: Option<SaveHook>,
    /// The state of the details of one issue (story 4.1).
    details: Mutex<details::Gate>,
    details_hook: Option<details::DetailsHook>,
    /// The search of Jira on request (story 6.2) and the index of quick find.
    search: search::Parts,
    /// The boards that a person asked to read now, until each was tried (story 7.1).
    board_asks: Mutex<boards::Asks>,
    board_hook: Option<boards::BoardHook>,
    /// The outbox and the state of the change flows (stories 8.1 to 8.3).
    writes: Mutex<writes_state::State>,
    write_hook: Option<crate::store::outbox::WriteHook>,
}

fn lock_live(live: &Mutex<Live>) -> MutexGuard<'_, Live> {
    live.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Clears the running flag when the worker ends, also if it panics.
struct Done {
    engine: Arc<Engine>,
}

impl Drop for Done {
    fn drop(&mut self) {
        {
            let mut live = lock_live(&self.engine.live);
            live.running = false;
            live.progress = None;
            live.kind = None;
            live.manual = false;
        }
        self.engine.running.store(false, Ordering::SeqCst);
        let _ = self.engine.wake.send(Wake::Status);
        // The schedule decides again.
        let _ = self.engine.poke.send(());
    }
}

/// True for a failure after which automatic syncs must stop: the person's account could be locked
/// by repeated bad sign-ins, or nothing can work until a setting or the token is fixed.
fn pauses(error: &SyncError) -> bool {
    matches!(
        error,
        SyncError::Setup(_)
            | SyncError::Api(ApiError::Unauthorized | ApiError::Forbidden, _)
            | SyncError::AccountChanged
            | SyncError::SettingsChanged
    )
}

impl Engine {
    /// Makes an engine for `store`. `db_name` is the file name that the settings map to: a sync
    /// refuses to run if the settings point to another file later. `settings_source` reads the
    /// settings that matter here from the current file, and `initial` is what it gave at opening.
    /// Returns the engine and the receiver of its wakes.
    pub fn new(
        store: Arc<Store>,
        prepare: Prepare,
        db_name: String,
        settings_source: SettingsSource,
        initial: Settings,
        options: Options,
    ) -> Result<(Arc<Self>, UnboundedReceiver<Wake>), StoreError> {
        let stored = read::state(&store)?;
        let (wake, receiver) = unbounded_channel();
        let (poke, poke_receiver) = channel();
        let clock = options.clock.unwrap_or_else(clock::system);
        let retry = options
            .retry
            .unwrap_or_else(|| Retry::standard(clock.clone()));
        let engine = Arc::new(Self {
            store,
            prepare,
            db_name,
            settings_source,
            configured: Mutex::new(initial),
            live: Mutex::new(Live::new(stored)),
            running: AtomicBool::new(false),
            cancel: Cancel::new(),
            wake,
            worker: Mutex::new(None),
            scheduler: Mutex::new(None),
            poke,
            poke_receiver: Mutex::new(Some(poke_receiver)),
            auto: AtomicBool::new(false),
            launched: AtomicBool::new(false),
            clock,
            mono: options.monotonic.unwrap_or_else(clock::monotonic),
            zone: options.zone.unwrap_or_else(clock::local_zone),
            retry,
            save_hook: options.save_hook,
            details: details::new_gate(),
            details_hook: options.details_hook,
            search: search::Parts::default(),
            board_asks: Mutex::new(boards::Asks::default()),
            board_hook: options.board_hook,
            writes: Mutex::new(writes_state::State::default()),
            write_hook: options.write_hook,
        });
        Ok((engine, receiver))
    }

    /// The store.
    pub fn store(&self) -> &Arc<Store> {
        &self.store
    }

    fn shown(&self) -> Shown {
        Shown {
            now: (self.clock)(),
            mono: (self.mono)(),
            zone: self.zone.clone(),
        }
    }

    /// The status, ready to draw. Never touches the disk or the network.
    pub fn status(&self) -> SyncStatus {
        build(&lock_live(&self.live), &self.configured(), &self.shown())
    }

    fn configured(&self) -> Settings {
        self.configured
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn set_configured(&self, settings: Settings) {
        *self
            .configured
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = settings;
    }

    /// True if a full sync is needed whatever the time is (none finished yet, the start field
    /// changed, or the project keys differ from the last full sync's), by the settings as last read
    /// (see [`Engine::needs_full_sync_now`]) or as the last sync used them.
    pub fn needs_full_sync(&self) -> bool {
        self.status().needs_full_sync
    }

    /// Reads the settings of the CURRENT file (no token, no network) and says whether a full sync is
    /// due. Blocking: it reads a file, so call it inside `blocking(...)`. A problem with the settings
    /// is an error and never "not needed".
    pub fn needs_full_sync_now(&self) -> Result<bool, Problem> {
        let settings = (self.settings_source)()?;
        self.set_configured(settings);
        Ok(self.needs_full_sync())
    }

    /// Starts a full sync on a new thread, unless one runs. Takes the file lock first, so a sync
    /// in another process also gives [`Start::AlreadyRunning`]. A delta that runs, or a hold, gives
    /// [`Start::Queued`]. Blocking for a moment (a file lock): call it inside `blocking(...)`.
    pub fn start_full_sync(self: &Arc<Self>) -> Result<Start, StoreError> {
        self.begin(Begin::Manual)
    }

    /// Starts the schedule: the launch sync, then deltas and full syncs by themselves. Only the
    /// first call does anything. Returns true if it did. It never blocks.
    pub fn start_syncing(self: &Arc<Self>) -> bool {
        if !self.enable_schedule() {
            return false;
        }
        self.ensure_scheduler();
        let _ = self.poke.send(());
        true
    }

    /// Turns the schedule on WITHOUT its thread: [`Engine::tick`] then decides, and a test drives it
    /// with a clock that it moves. Returns false if it was on already, or the engine was stopped.
    pub fn enable_schedule(&self) -> bool {
        !(self.cancel.is_set() || self.auto.swap(true, Ordering::SeqCst))
    }

    /// Starts one automatic sync now, as the schedule does when one is due: a delta if the rules
    /// allow it, else a full sync. A quiet delta is not `busy` in the status.
    pub fn start_auto_sync(self: &Arc<Self>) -> Result<Start, StoreError> {
        self.begin(Begin::Auto)
    }

    /// Asks a running sync to stop, stops new ones and ends the schedule. Returns at once.
    pub fn stop(&self) {
        self.cancel.cancel();
        let _ = self.poke.send(());
    }

    /// Waits for the worker of the last started sync to end. Never call it on the engine thread.
    pub fn join(&self) {
        let handle = self
            .worker
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        if let Some(handle) = handle {
            let _ = handle.join();
        }
    }

    /// Waits for the schedule thread and the worker to end. Call [`Engine::stop`] first. Never call
    /// it on the engine thread.
    pub fn join_all(&self) {
        let handle = self
            .scheduler
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        if let Some(handle) = handle {
            let _ = handle.join();
        }
        self.join();
    }

    fn wake_status(&self) {
        let _ = self.wake.send(Wake::Status);
    }

    /// Starts the schedule thread, once. It also starts a queued sync after a hold, so it runs even
    /// before `start_syncing`.
    fn ensure_scheduler(self: &Arc<Self>) {
        let mut slot = self
            .scheduler
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if slot.is_some() || self.cancel.is_set() {
            return;
        }
        let Some(receiver) = self
            .poke_receiver
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
        else {
            return;
        };
        let engine = self.clone();
        let spawned = std::thread::Builder::new()
            .name("proji-schedule".to_owned())
            .spawn(move || engine.schedule_loop(&receiver));
        if let Ok(handle) = spawned {
            *slot = Some(handle);
        }
    }

    /// The schedule thread. It ends when the engine is stopped or dropped.
    fn schedule_loop(self: &Arc<Self>, receiver: &Receiver<()>) {
        loop {
            if self.cancel.is_set() {
                return;
            }
            let decision = self.tick();
            // A board that a person asked for waits for a hold to end: wake then.
            let boards = self.boards_tick();
            let outcome = match (decision, boards) {
                (Decision::Run(_), _) => Ok(()),
                (Decision::Wait(wait), Some(soon)) => receiver.recv_timeout(wait.min(soon)),
                (Decision::Wait(wait), None) => receiver.recv_timeout(wait),
                (Decision::Idle, Some(soon)) => receiver.recv_timeout(soon),
                (Decision::Idle, None) => {
                    receiver.recv().map_err(|_| RecvTimeoutError::Disconnected)
                }
            };
            if matches!(outcome, Err(RecvTimeoutError::Disconnected)) {
                return;
            }
            // Pokes that piled up count once.
            while receiver.try_recv().is_ok() {}
        }
    }

    fn inputs(&self) -> Inputs {
        let configured = self.configured();
        let live = lock_live(&self.live);
        Inputs {
            now: (self.mono)(),
            wall: (self.clock)(),
            auto: self.auto.load(Ordering::SeqCst),
            launched: self.launched.load(Ordering::SeqCst),
            interval: Duration::from_secs(u64::from(configured.interval_seconds)),
            running: self.running.load(Ordering::SeqCst),
            queued: live.queued,
            paused: live.paused.is_some(),
            hold_until: live.hold.map(|wait| wait.mono),
            backoff_until: live.backoff.map(|wait| wait.mono),
            last_end: live.last_end,
            last_full: live
                .stored
                .last_full_finished_at
                .as_deref()
                .and_then(parse_stamp),
        }
    }

    /// One step of the schedule: decides, and starts a sync if one is due. The schedule thread calls
    /// it in a loop. Tests call it with a clock that they move, so they never wait. It starts a
    /// worker thread and returns at once.
    pub fn tick(self: &Arc<Self>) -> Decision {
        let decision = schedule::decide(&self.inputs());
        let Decision::Run(origin) = decision else {
            return decision;
        };
        let begin = match origin {
            Origin::Queued => Begin::Queued,
            Origin::Launch => {
                self.launched.store(true, Ordering::SeqCst);
                Begin::Auto
            }
            Origin::Auto => Begin::Auto,
        };
        match self.begin(begin) {
            Ok(Start::Started | Start::Stopped | Start::Queued) => decision,
            Ok(Start::AlreadyRunning | Start::Skipped) => {
                // Another process syncs, or a hold is on. This is not an error to show. Try again
                // soon, and count the turn so that the timed syncs keep their rhythm.
                lock_live(&self.live).last_end = Some((self.mono)());
                Decision::Wait(Duration::from_secs(5))
            }
            Err(error) => {
                self.fail(&SyncError::Store(error));
                self.wake_status();
                Decision::Wait(Duration::from_secs(5))
            }
        }
    }

    /// Starts a sync on a new thread, if the rules allow it.
    fn begin(self: &Arc<Self>, origin: Begin) -> Result<Start, StoreError> {
        if self.cancel.is_set() {
            return Ok(Start::Stopped);
        }
        let manual = origin != Begin::Auto;
        let held = lock_live(&self.live)
            .hold
            .is_some_and(|wait| wait.mono > (self.mono)());
        if held {
            // No request goes out before the hold ends. A manual sync waits in the queue.
            if origin == Begin::Manual {
                lock_live(&self.live).queued = true;
                self.ensure_scheduler();
                self.wake_status();
                return Ok(Start::Queued);
            }
            return Ok(Start::Skipped);
        }
        if self
            .running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            if origin != Begin::Manual {
                return Ok(Start::Skipped);
            }
            let queued = {
                let mut live = lock_live(&self.live);
                // A full sync that runs is the answer. Any other sync gets one full sync queued.
                if live.kind == Some(Kind::Full) {
                    false
                } else {
                    live.queued = true;
                    true
                }
            };
            if !queued {
                return Ok(Start::AlreadyRunning);
            }
            self.ensure_scheduler();
            self.wake_status();
            return Ok(Start::Queued);
        }
        let lock = match lock::try_lock(self.store.path()) {
            Ok(Some(lock)) => lock,
            Ok(None) => {
                self.running.store(false, Ordering::SeqCst);
                return Ok(if origin == Begin::Manual {
                    Start::AlreadyRunning
                } else {
                    Start::Skipped
                });
            }
            Err(error) => {
                self.running.store(false, Ordering::SeqCst);
                return Err(error);
            }
        };
        let kind = if manual {
            Kind::Full
        } else {
            let stored = lock_live(&self.live).stored.clone();
            choose(&stored, &self.configured(), (self.clock)())
        };
        let busy = {
            let mut live = lock_live(&self.live);
            live.running = true;
            live.kind = Some(kind);
            live.manual = manual;
            live.progress = Some(Progress::new(0));
            if manual {
                // This sync is the full sync that was asked for.
                live.queued = false;
            }
            manual || kind == Kind::Full
        };
        // A quiet delta sends no status when it starts.
        if busy {
            self.wake_status();
        }
        let engine = self.clone();
        let spawned = std::thread::Builder::new()
            .name("proji-sync".to_owned())
            .spawn(move || {
                let _done = Done {
                    engine: engine.clone(),
                };
                let _held = lock;
                engine.work(Some((kind, manual)));
            });
        match spawned {
            Ok(handle) => {
                // The old handle belongs to a thread that has ended or is ending: let it go.
                *self.worker.lock().unwrap_or_else(|p| p.into_inner()) = Some(handle);
                Ok(Start::Started)
            }
            Err(error) => {
                {
                    let mut live = lock_live(&self.live);
                    live.running = false;
                    live.progress = None;
                    live.kind = None;
                }
                self.running.store(false, Ordering::SeqCst);
                Err(error.into())
            }
        }
    }

    /// The worker: one sync (if `first` is set), then the board step, then the queued full sync if
    /// there is one and no hold is on, or the boards that a person asked for meanwhile.
    fn work(self: &Arc<Self>, first: Option<(Kind, bool)>) {
        let mut next = first;
        loop {
            match next.take() {
                Some((kind, manual)) => {
                    if let Some((ran, context)) = self.run(kind, manual) {
                        self.boards_after_sync(ran, manual, context);
                        // A good sync means a good connection: unclear changes may be checked.
                        self.checks_after_sync();
                    }
                }
                None => self.boards_asked(),
            }
            let (again, asked) = {
                let mut live = lock_live(&self.live);
                let held = live.hold.is_some_and(|wait| wait.mono > (self.mono)());
                let go = !held && !self.cancel.is_set();
                if live.queued && go {
                    live.queued = false;
                    live.kind = Some(Kind::Full);
                    live.manual = true;
                    live.progress = Some(Progress::new(0));
                    (true, false)
                } else {
                    (false, go && self.new_board_asks())
                }
            };
            if again {
                next = Some((Kind::Full, true));
                self.wake_status();
            } else if !asked {
                return;
            }
        }
    }

    /// One sync, start to end. Records the result and sends the wakes.
    fn run(self: &Arc<Self>, kind: Kind, manual: bool) -> Option<(Kind, boards::Context)> {
        match self.run_once(kind) {
            Ok((saved, ran, context)) => {
                {
                    // The state as it was written: nothing is read back after the commit, so
                    // the status cannot be out of date because a read failed.
                    let mut live = lock_live(&self.live);
                    live.stored = saved.state.clone();
                    live.failure = None;
                    live.failures = 0;
                    live.backoff = None;
                    live.last_end = Some((self.mono)());
                    if let Some(removed) = saved.removed {
                        live.removed = removed;
                    }
                    if manual {
                        // A manual sync that works ends a pause.
                        live.paused = None;
                    }
                }
                if saved.changed {
                    let _ = self.wake.send(Wake::Committed(saved.revision));
                }
                Some((ran, context))
            }
            // Quitting is not a failure to show.
            Err(SyncError::Stopped) => None,
            Err(error) => {
                self.fail(&error);
                None
            }
        }
    }

    /// Records a failed sync: the failure, and what the schedule does next.
    fn fail(&self, error: &SyncError) {
        let (now, mono) = ((self.clock)(), (self.mono)());
        let mut found = problem::sync(error);
        if pauses(error) {
            // The person is about to fix the sign-in: never use the old token again.
            self.drop_client();
        }
        let mut live = lock_live(&self.live);
        live.last_end = Some(mono);
        let until = |wait: Duration| Wait {
            mono: mono + wait,
            wall: now + wait,
        };
        let mut again = None;
        match error {
            SyncError::Api(ApiError::RateLimited { wait }, _) => {
                // No request, not even a manual one, before the wait ends.
                // Details and a sync can both be told to wait: the later end counts.
                let new = until(*wait);
                let hold = live.hold.filter(|old| old.mono > new.mono).unwrap_or(new);
                live.hold = Some(hold);
                again = Some(hold.wall);
            }
            // Details were told to wait while this sync ran. The hold that they set stays.
            SyncError::Api(ApiError::Held, _) => again = live.hold.map(|hold| hold.wall),
            _ if pauses(error) => live.paused = Some(found.clone()),
            _ => {
                live.failures += 1;
                let wait = until(schedule::backoff(live.failures));
                live.backoff = Some(wait);
                again = Some(wait.wall);
            }
        }
        if found.code == ProblemCode::RateLimited {
            let time = again.map(|at| readable(at, now, &self.zone));
            found = problem::rate_limited(time.as_deref());
        }
        live.failure = Some((stamp(now), found));
    }

    fn run_once(
        self: &Arc<Self>,
        requested: Kind,
    ) -> Result<(save::Saved, Kind, boards::Context), SyncError> {
        let prepared =
            (self.prepare)().map_err(|failure| SyncError::Setup(Box::new(failure.problem)))?;
        let endpoint = prepared.client.endpoint();
        let wanted = name::file_name(
            &prepared.config.site,
            endpoint.local.then(|| endpoint.base()),
        );
        if wanted != self.db_name {
            return Err(SyncError::SettingsChanged);
        }
        let settings = Settings::of(&prepared.config);
        // The status and the schedule use the settings that this sync really uses.
        self.set_configured(settings.clone());
        self.drop_client_unless(&prepared.client);
        let engine = self.clone();
        let client = prepared
            .client
            .clone()
            .with_retry(self.retry.clone())
            .with_gate(Arc::new(move || engine.hold().is_none()));
        let known = save::known(&self.store)?;
        // A delta needs the settings of the last full sync and a recent last sync. If the settings
        // were changed since the kind was chosen, this sync is a full one.
        let stored = lock_live(&self.live).stored.clone();
        let since = stored.last_started_at.as_deref().and_then(parse_stamp);
        let kind = match (requested, since) {
            (Kind::Delta, Some(_))
                if !needs_full(&stored, &settings)
                    && choose(&stored, &settings, (self.clock)()) == Kind::Delta =>
            {
                Kind::Delta
            }
            _ => Kind::Full,
        };
        if kind != requested {
            let mut live = lock_live(&self.live);
            live.kind = Some(kind);
            drop(live);
            self.wake_status();
        }
        let report = |progress: &Progress| {
            let busy = {
                let mut live = lock_live(&self.live);
                live.progress = Some(progress.clone());
                live.manual || live.kind == Some(Kind::Full)
            };
            if busy {
                self.wake_status();
            }
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| {
                SyncError::Store(StoreError::Io {
                    what: "the sync runtime could not start".to_owned(),
                })
            })?;
        let params = Params {
            client: &client,
            projects: &prepared.config.projects,
            start_field: settings.start_field.as_deref(),
            known: &known,
            clock: &self.clock,
            mono: &self.mono,
            cancel: &self.cancel,
            report: &report,
        };
        let batch = match (kind, since) {
            (Kind::Delta, Some(since)) => runtime.block_on(delta::fetch_delta(&params, since))?,
            _ => runtime.block_on(fetch::fetch(&params))?,
        };
        // The network work is over. The runtime and its connections can go before the save.
        drop(runtime);
        if self.cancel.is_set() {
            return Err(SyncError::Stopped);
        }
        let mut hook = |step: Step| -> Result<(), StoreError> {
            if let Some(hook) = &self.save_hook {
                hook(step)?;
            }
            if self.cancel.is_set() {
                return Err(StoreError::Cancelled);
            }
            Ok(())
        };
        let context = boards::Context {
            client: client.clone(),
            projects: prepared.config.projects.clone(),
            account_id: batch.account.account_id.clone(),
        };
        Ok((save::save(&self.store, &batch, &mut hook)?, kind, context))
    }
}
