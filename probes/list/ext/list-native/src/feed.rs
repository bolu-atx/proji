//! Engine-thread listener bridge. The writer sends revisions, never callbacks or row data.
use crate::{
    fixture::IssueRow,
    store::{ListSnapshot, StoredIssue},
    worker::Worker,
};
use nsh_core::prelude::*;
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
};

static LISTENERS: AtomicU32 = AtomicU32::new(0);

type Result<T> = std::result::Result<T, String>;

/// A coalesced revision notification. Issues are read separately from SQLite.
#[derive(Clone, JsObject)]
pub struct RevisionEvent {
    /// Latest committed revision.
    pub revision: u32,
    /// Waiting events combined into this delivery.
    pub combined: u32,
    /// Commit to engine delivery in milliseconds, excluding the subsequent JS callback turn.
    pub milliseconds: f64,
    /// Last batch transaction duration, excluding preparation, queueing and JS delivery.
    pub save_ms: f64,
    /// Time to read the rows and prepare the last batch, before its transaction.
    pub prepare_ms: f64,
    /// Why the last batch was not saved, or nothing. A later successful save clears it.
    pub error: Option<String>,
    /// How many saves failed in the events combined into this one, even if the newest succeeded.
    pub failures: u32,
    /// The message of the last of those failures.
    pub last_error: Option<String>,
}

/// A temporary background-update session, owned by the probe screen.
#[class]
pub struct Feed {
    worker: Arc<Worker>,
    listener: Rc<RefCell<Option<Callback<RevisionEvent>>>>,
    reads: Arc<crate::read_control::ReadControl>,
    delivery: Rc<RefCell<Option<tokio::sync::oneshot::Receiver<()>>>>,
    resume: Rc<RefCell<Option<tokio::sync::oneshot::Sender<()>>>>,
}

#[class]
impl Feed {
    /// Subscribes on the engine thread. Removing the owner stops and joins its writer off-thread.
    pub fn on_revision(&mut self, listener: Callback<RevisionEvent>) -> Stop {
        if self.listener.borrow().is_none() {
            LISTENERS.fetch_add(1, Ordering::SeqCst);
        }
        *self.listener.borrow_mut() = Some(listener);
        let slot = self.listener.clone();
        let worker = self.worker.clone();
        let reads = self.reads.clone();
        let resume = self.resume.clone();
        Stop::new(move || {
            if slot.borrow_mut().take().is_some() {
                LISTENERS.fetch_sub(1, Ordering::SeqCst);
            }
            reads.release();
            worker.writes.release();
            resume.borrow_mut().take();
            worker.request_stop();
            // A synchronous Stop is outside NSH's reactive call context. std's joiner thread
            // survives engine-owner cancellation and performs no UI work.
            std::thread::spawn(move || {
                if let Err(error) = worker.join() {
                    eprintln!("probe shutdown: {error}");
                }
            });
        })
    }

    /// Reads a full list snapshot, off the engine thread.
    pub async fn list(this: Instance<Self>) -> Result<ListSnapshot> {
        let worker = this.with(|s| s.worker.clone());
        let worker_read = this.with(|s| s.reads.clone());
        blocking(move || {
            let snapshot = worker.read(None)?;
            worker_read.before_read()?;
            Ok(snapshot)
        })
        .await
        .map_err(|e| e.to_string())?
    }

    /// Reads current changes and removed IDs in one snapshot, off the engine thread.
    pub async fn changes(this: Instance<Self>, since: u32) -> Result<ListSnapshot> {
        let worker = this.with(|s| s.worker.clone());
        let worker_read = this.with(|s| s.reads.clone());
        blocking(move || {
            let snapshot = worker.read(Some(since))?;
            worker_read.before_read()?;
            Ok(snapshot)
        })
        .await
        .map_err(|e| e.to_string())?
    }

    /// Reads a single issue in a consistent snapshot, off the engine thread.
    pub async fn issue(this: Instance<Self>, id: String) -> Result<Option<StoredIssue>> {
        let worker = this.with(|s| s.worker.clone());
        blocking(move || crate::store::issue(&worker.reader, &id))
            .await
            .map_err(|e| e.to_string())?
    }

    /// Stops twice safely, finishing any transaction and joining without blocking the UI.
    pub async fn stop(this: Instance<Self>) -> Result<()> {
        let worker = this.with(|s| {
            if s.listener.borrow_mut().take().is_some() {
                LISTENERS.fetch_sub(1, Ordering::SeqCst);
            }
            s.reads.release();
            s.worker.writes.release();
            s.resume.borrow_mut().take();
            s.worker.clone()
        });
        blocking(move || worker.join())
            .await
            .map_err(|e| e.to_string())?
    }

    /// Drives exactly one deterministic batch; interval zero disables automatic batches for tests.
    pub async fn step(this: Instance<Self>) -> Result<u32> {
        let worker = this.with(|s| s.worker.clone());
        worker.batch(None, vec![]).await
    }

    /// Applies a prepared fake batch through the real writer; deterministic probe checks use this.
    pub async fn apply(
        this: Instance<Self>,
        rows: Vec<StoredIssue>,
        removed: Vec<String>,
    ) -> Result<u32> {
        let worker = this.with(|s| s.worker.clone());
        worker.batch(Some(rows), removed).await
    }

    /// The user's "Update 100": changes the title, status and status category of the listed issues
    /// that still exist, inside the writer thread, from the rows it holds now.
    pub async fn apply_edits(this: Instance<Self>, rows: Vec<IssueRow>) -> Result<u32> {
        let worker = this.with(|s| s.worker.clone());
        worker.edits(rows).await
    }

    /// Makes the next save fail and roll back, to check the error path.
    pub fn fail_write(&self) {
        self.worker.fail_next.store(true, Ordering::SeqCst);
    }

    /// Stops automatic batches after finishing the current write, leaving the store readable.
    pub async fn pause(this: Instance<Self>) -> Result<()> {
        let worker = this.with(|s| s.worker.clone());
        worker.pause().await
    }
    /// Holds a transaction before commit for a concurrent-read measurement.
    pub fn hold_write(&self) {
        self.worker.writes.hold();
    }
    /// Waits until the writer has an open transaction at the measurement barrier.
    pub async fn write_entered(this: Instance<Self>) {
        let gate = this.with(|s| s.worker.writes.clone());
        gate.entered().await;
    }
    /// Allows a held transaction to commit.
    pub fn release_write(&self) {
        self.worker.writes.release();
    }

    /// Holds the next read at a barrier, after capturing its SQLite snapshot.
    pub fn hold_read(&self) {
        self.reads.hold();
    }
    /// Waits until a held read has entered its blocking task.
    pub async fn read_entered(this: Instance<Self>) {
        let reads = this.with(|s| s.reads.clone());
        reads.entered().await;
    }
    /// Releases a held read without blocking the engine thread.
    pub fn release_read(&self) {
        self.reads.release();
        self.worker.writes.release();
    }
    /// Fails the next read before opening its snapshot, to check stale-row error handling.
    pub fn fail_read(&self) {
        self.reads.fail();
    }
    /// Holds event delivery so waiting committed revisions can be combined deterministically.
    pub fn hold_events(&mut self) {
        let (tx, rx) = tokio::sync::oneshot::channel();
        *self.delivery.borrow_mut() = Some(rx);
        *self.resume.borrow_mut() = Some(tx);
    }
    /// Releases held notifications. It does not move data through the event channel.
    pub fn release_events(&self) {
        self.resume.borrow_mut().take();
    }

    /// Temporary folder for probe cleanup diagnostics; contains fake issues only.
    #[getter]
    pub fn path(&self) -> String {
        self.worker.path.clone()
    }
}

/// Starts independent temporary sessions. No session exists while background updates are off.
#[module]
pub struct Background;

#[module]
impl Background {
    /// Number of live probe listeners, across windows, for close/reopen checks.
    pub fn listeners() -> u32 {
        LISTENERS.load(Ordering::SeqCst)
    }
    /// Whether a stopped session left its temporary folder behind.
    pub async fn folder_exists(path: String) -> Result<bool> {
        blocking(move || std::path::Path::new(&path).try_exists())
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())
    }

    /// Creates and seeds the WAL store off-thread, then starts the engine-thread delivery task.
    pub async fn open(seed: u32, size: u32, interval: u32) -> Result<Feed> {
        let (worker, mut events) =
            blocking(move || Worker::start(seed, size as usize, u64::from(interval)))
                .await
                .map_err(|e| e.to_string())??;
        let listener: Rc<RefCell<Option<Callback<RevisionEvent>>>> = Rc::new(RefCell::new(None));
        let slot = listener.clone();
        let delivery = Rc::new(RefCell::new(None::<tokio::sync::oneshot::Receiver<()>>));
        let held = delivery.clone();
        spawn(async move {
            while let Some(first) = events.recv().await {
                let gate = held.borrow_mut().take();
                if let Some(gate) = gate {
                    let _ = gate.await;
                }
                let mut waiting = vec![first];
                while let Ok(next) = events.try_recv() {
                    waiting.push(next);
                }
                if let Some(listener) = slot.borrow().as_ref() {
                    listener.post(crate::combine::combine(&waiting));
                }
            }
        });
        Ok(Feed {
            worker,
            listener,
            reads: Arc::new(crate::read_control::ReadControl::default()),
            delivery,
            resume: Rc::new(RefCell::new(None)),
        })
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        if self.listener.borrow_mut().take().is_some() {
            LISTENERS.fetch_sub(1, Ordering::SeqCst);
        }
        self.reads.release();
        self.worker.writes.release();
        self.resume.borrow_mut().take();
        let worker = self.worker.clone();
        worker.request_stop();
        std::thread::spawn(move || {
            if let Err(error) = worker.join() {
                eprintln!("probe shutdown: {error}");
            }
        });
    }
}
