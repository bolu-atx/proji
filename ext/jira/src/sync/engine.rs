//! Runs one full sync at a time, on its own thread, and keeps the status.
//!
//! - One sync at a time in this engine (a flag) and for each database across processes (an OS
//!   file lock, see `lock.rs`). A second request gets [`Start::AlreadyRunning`], not a second sync.
//! - The worker is a plain thread with its own small runtime. It never runs on the engine
//!   (UI) thread. It holds only plain data. It sends [`Wake`] values through a channel, and a task
//!   on the engine thread turns them into UI callbacks (see `library.rs`).
//! - [`Engine::stop`] stops a running sync at once, also in the middle of a request, and at the
//!   next step of a save (before the commit). A stopped sync saves nothing.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::check::{Failure, Prepared};
use crate::report::Problem;
use crate::store::read;
use crate::store::save::{self, Step};
use crate::store::{Store, StoreError, name};
use crate::sync::cancel::Cancel;
use crate::sync::clock::{self, Clock, Mono, stamp};
use crate::sync::fetch::{self, Params};
use crate::sync::status::{Live, SyncStatus, build};
use crate::sync::{Progress, SyncError, lock, problem};

/// Builds a client and the settings. Called at the start of each sync, so a new token or a
/// changed setting counts. Blocking.
pub type Prepare = Arc<dyn Fn() -> Result<Prepared, Box<Failure>> + Send + Sync>;

/// Reads the start date field from the CURRENT settings file: no token, no network. Blocking (it
/// reads a file). A settings problem comes back as a problem, never as "no field".
pub type FieldSource = Arc<dyn Fn() -> Result<Option<String>, Problem> + Send + Sync>;

/// Runs after each step of the save. For tests; it may fail or wait.
pub type SaveHook = Arc<dyn Fn(Step) -> Result<(), StoreError> + Send + Sync>;

/// What the worker tells the engine thread. Plain data only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wake {
    /// A sync was committed. The number is the new revision. Issues must be read again.
    Committed(i64),
    /// The status changed: progress, a failure, or the end of a sync.
    Status,
}

/// Settings of an engine that tests change.
#[derive(Default, Clone)]
pub struct Options {
    /// A fixed clock. The real clock if `None`.
    pub clock: Option<Clock>,
    /// A hook that runs after each step of the save.
    pub save_hook: Option<SaveHook>,
    /// A monotonic clock for timing the reads of a project. The real one if `None`.
    pub monotonic: Option<Mono>,
}

/// What [`Engine::start_full_sync`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// A sync runs now.
    Started,
    /// A sync already runs, here or in another process. Nothing started.
    AlreadyRunning,
    /// The engine was stopped.
    Stopped,
}

/// The sync engine of one database.
pub struct Engine {
    store: Arc<Store>,
    prepare: Prepare,
    db_name: String,
    field_source: FieldSource,
    /// The start field of the settings as last read, or as the last sync used it.
    configured: Mutex<Option<String>>,
    live: Mutex<Live>,
    running: AtomicBool,
    cancel: Cancel,
    wake: UnboundedSender<Wake>,
    worker: Mutex<Option<JoinHandle<()>>>,
    clock: Clock,
    mono: Mono,
    save_hook: Option<SaveHook>,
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
        }
        self.engine.running.store(false, Ordering::SeqCst);
        let _ = self.engine.wake.send(Wake::Status);
    }
}

impl Engine {
    /// Makes an engine for `store`. `db_name` is the file name that the settings map to: a sync
    /// refuses to run if the settings point to another file later. `field_source` reads the start
    /// field of the current settings, and `initial_start_field` is what it gave at opening.
    /// Returns the engine and the receiver of its wakes.
    pub fn new(
        store: Arc<Store>,
        prepare: Prepare,
        db_name: String,
        field_source: FieldSource,
        initial_start_field: Option<String>,
        options: Options,
    ) -> Result<(Arc<Self>, UnboundedReceiver<Wake>), StoreError> {
        let stored = read::state(&store)?;
        let (wake, receiver) = unbounded_channel();
        let engine = Arc::new(Self {
            store,
            prepare,
            db_name,
            field_source,
            configured: Mutex::new(initial_start_field),
            live: Mutex::new(Live {
                running: false,
                progress: None,
                stored,
                failure: None,
            }),
            running: AtomicBool::new(false),
            cancel: Cancel::new(),
            wake,
            worker: Mutex::new(None),
            clock: options.clock.unwrap_or_else(clock::system),
            mono: options.monotonic.unwrap_or_else(clock::monotonic),
            save_hook: options.save_hook,
        });
        Ok((engine, receiver))
    }

    /// The store.
    pub fn store(&self) -> &Arc<Store> {
        &self.store
    }

    /// The status, ready to draw. Never touches the disk or the network.
    pub fn status(&self) -> SyncStatus {
        build(&lock_live(&self.live), self.configured().as_deref())
    }

    fn configured(&self) -> Option<String> {
        self.configured
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn set_configured(&self, field: Option<String>) {
        *self
            .configured
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = field;
    }

    /// True if no sync finished yet, or the start field changed since, by the field as last read
    /// (see [`Engine::needs_full_sync_now`]) or as the last sync used it.
    pub fn needs_full_sync(&self) -> bool {
        self.status().needs_full_sync
    }

    /// Reads the start field of the CURRENT settings (no token, no network) and says whether a
    /// full sync is due. Blocking: it reads a file, so call it inside `blocking(...)`. A problem
    /// with the settings is an error and never "not needed".
    pub fn needs_full_sync_now(&self) -> Result<bool, Problem> {
        let field = (self.field_source)()?;
        self.set_configured(field);
        Ok(self.needs_full_sync())
    }

    /// Starts a full sync on a new thread, unless one runs. Takes the file lock first, so a sync
    /// in another process also gives [`Start::AlreadyRunning`]. Blocking for a moment (a file
    /// lock): call it inside `blocking(...)`.
    pub fn start_full_sync(self: &Arc<Self>) -> Result<Start, StoreError> {
        if self.cancel.is_set() {
            return Ok(Start::Stopped);
        }
        if self
            .running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Ok(Start::AlreadyRunning);
        }
        let held = match lock::try_lock(self.store.path()) {
            Ok(Some(held)) => held,
            Ok(None) => {
                self.running.store(false, Ordering::SeqCst);
                return Ok(Start::AlreadyRunning);
            }
            Err(error) => {
                self.running.store(false, Ordering::SeqCst);
                return Err(error);
            }
        };
        {
            let mut live = lock_live(&self.live);
            live.running = true;
            live.progress = Some(Progress::new(0));
        }
        let _ = self.wake.send(Wake::Status);
        let engine = self.clone();
        let spawned = std::thread::Builder::new()
            .name("proji-sync".to_owned())
            .spawn(move || {
                let _done = Done {
                    engine: engine.clone(),
                };
                let _held = held;
                engine.run();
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
                }
                self.running.store(false, Ordering::SeqCst);
                Err(error.into())
            }
        }
    }

    /// Asks a running sync to stop, and stops new ones. Returns at once.
    pub fn stop(&self) {
        self.cancel.cancel();
    }

    /// Waits for the worker to end. Never call it on the engine thread.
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

    /// One sync, start to end. Records the result and sends the wakes.
    fn run(self: &Arc<Self>) {
        match self.run_once() {
            Ok(saved) => {
                {
                    // The state as it was written: nothing is read back after the commit, so
                    // the status cannot be out of date because a read failed.
                    let mut live = lock_live(&self.live);
                    live.stored = saved.state.clone();
                    live.failure = None;
                }
                let _ = self.wake.send(Wake::Committed(saved.revision));
            }
            // Quitting is not a failure to show.
            Err(SyncError::Stopped) => {}
            Err(error) => {
                let at = stamp((self.clock)());
                lock_live(&self.live).failure = Some((at, problem::sync(&error)));
            }
        }
    }

    fn run_once(self: &Arc<Self>) -> Result<save::Saved, SyncError> {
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
        let start_field = prepared.config.start_date_field.clone();
        // The status uses the field that this sync really uses.
        self.set_configured(start_field.clone());
        let known = save::known(&self.store)?;
        // After a start field change (also when none was set before), every saved issue that this
        // sync does not return needs its date looked up. Not on the very first sync.
        let date_ids: Vec<String> =
            if start_field.is_some() && known.synced_before && known.start_field != start_field {
                let mut all: Vec<String> = known.normal.iter().cloned().collect();
                all.extend(known.context.iter().cloned());
                all.sort();
                all
            } else {
                Vec::new()
            };
        let report = |progress: &Progress| {
            lock_live(&self.live).progress = Some(progress.clone());
            let _ = self.wake.send(Wake::Status);
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| {
                SyncError::Store(StoreError::Io {
                    what: "the sync runtime could not start".to_owned(),
                })
            })?;
        let batch = runtime.block_on(fetch::fetch(&Params {
            client: &prepared.client,
            projects: &prepared.config.projects,
            start_field: start_field.as_deref(),
            known: &known,
            date_ids: &date_ids,
            clock: &self.clock,
            mono: &self.mono,
            cancel: &self.cancel,
            report: &report,
        }))?;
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
        Ok(save::save(&self.store, &batch, &mut hook)?)
    }
}
