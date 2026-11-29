//! One interruptible writer thread per probe session. Joining happens off the engine thread.
use crate::{
    changes,
    fixture::IssueRow,
    store::{self, ListSnapshot, Store, StoredIssue},
};
use rusqlite::Connection;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use tokio::sync::{mpsc as events, oneshot};

type Result<T> = std::result::Result<T, String>;
pub type Reader = Arc<Mutex<Option<Connection>>>;

pub struct Event {
    pub revision: u32,
    pub committed: Instant,
    pub save_ms: f64,
    /// Time to read the rows and prepare the batch, before the transaction.
    pub prepare_ms: f64,
    /// Why this batch was not saved, or nothing. The store is unchanged then.
    pub error: Option<String>,
}

/// Where a batch comes from: the worker's seed, a prepared batch, or the user's edits.
enum Source {
    Batch(Option<changes::Batch>),
    Edits(Vec<IssueRow>),
}

enum Command {
    Batch(Option<changes::Batch>, oneshot::Sender<Result<u32>>),
    Edits(Vec<IssueRow>, oneshot::Sender<Result<u32>>),
    Pause(oneshot::Sender<()>),
    Stop,
    #[cfg(test)]
    HeldWrite(mpsc::Sender<()>, mpsc::Receiver<()>, mpsc::Sender<u32>),
}

pub struct Worker {
    tx: mpsc::Sender<Command>,
    join: Mutex<Option<JoinHandle<Result<()>>>>,
    pub reader: Reader,
    pub path: String,
    pub writes: Arc<crate::read_control::ReadControl>,
    /// Makes the next save fail and roll back, for tests of the error path.
    pub fail_next: Arc<AtomicBool>,
}

impl Worker {
    pub fn start(
        seed: u32,
        size: usize,
        interval: u64,
    ) -> Result<(Arc<Self>, events::UnboundedReceiver<Event>)> {
        let store = Store::new(seed)?;
        let reader = store.reader.clone();
        let path = store.folder.path().to_string_lossy().into_owned();
        let (tx, rx) = mpsc::channel();
        let (events, receive) = events::unbounded_channel();
        let writes = Arc::new(crate::read_control::ReadControl::default());
        let write_gate = writes.clone();
        let fail_next = Arc::new(AtomicBool::new(false));
        let fail = fail_next.clone();
        let join = thread::Builder::new()
            .name("proji-probe-writer".into())
            .spawn(move || {
                let mut store = store;
                let mut round = 0;
                let mut paused = false;
                let result: Result<()> = {
                    loop {
                        let command = if interval == 0 || paused {
                            rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected)
                        } else {
                            rx.recv_timeout(Duration::from_millis(interval))
                        };
                        #[cfg(test)]
                        if let Ok(Command::HeldWrite(ref entered, ref release, ref committed)) =
                            command
                        {
                            let revision = store.save_with(&[], &[], false, || {
                                entered.send(()).unwrap();
                                release.recv().unwrap();
                            })?;
                            committed.send(revision).map_err(|e| e.to_string())?;
                            continue;
                        }
                        if let Ok(Command::Pause(answer)) = command {
                            paused = true;
                            let _ = answer.send(());
                            continue;
                        }
                        let (source, answer) = match command {
                            Ok(Command::Pause(_)) => unreachable!(),
                            Ok(Command::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                            #[cfg(test)]
                            Ok(Command::HeldWrite(..)) => unreachable!(),
                            Ok(Command::Batch(batch, answer)) => {
                                (Source::Batch(batch), Some(answer))
                            }
                            Ok(Command::Edits(edits, answer)) => {
                                (Source::Edits(edits), Some(answer))
                            }
                            Err(mpsc::RecvTimeoutError::Timeout) => (Source::Batch(None), None),
                        };
                        round += 1;
                        let mut prepare_ms = 0.0;
                        let mut save_ms = 0.0;
                        // Prepare from the writer's own connection, before the transaction starts.
                        // A failure at any step leaves the data and revision as they were.
                        let saved = (|| -> Result<u32> {
                            let preparing = Instant::now();
                            let batch = match source {
                                Source::Batch(Some(batch)) => batch,
                                Source::Batch(None) => {
                                    changes::prepare(&store.current_rows()?, seed, round, size)
                                }
                                Source::Edits(edits) => {
                                    changes::edits(&store.current_rows()?, &edits)
                                }
                            };
                            prepare_ms = preparing.elapsed().as_secs_f64() * 1000.0;
                            // The save timer covers the transaction only, not the preparation.
                            let saving = Instant::now();
                            let revision = store.save_with(
                                &batch.changed,
                                &batch.removed,
                                fail.swap(false, Ordering::SeqCst),
                                || {
                                    write_gate.before_read().expect("write barrier poisoned");
                                },
                            )?;
                            save_ms = saving.elapsed().as_secs_f64() * 1000.0;
                            Ok(revision)
                        })();
                        // Always tell the engine thread, as plain data: a revision, or why not.
                        let _ = events.send(match &saved {
                            Ok(revision) => Event {
                                revision: *revision,
                                committed: Instant::now(),
                                save_ms,
                                prepare_ms,
                                error: None,
                            },
                            Err(error) => Event {
                                revision: store.revision().unwrap_or(0),
                                committed: Instant::now(),
                                save_ms: 0.0,
                                prepare_ms,
                                error: Some(error.clone()),
                            },
                        });
                        if let Some(answer) = answer {
                            let _ = answer.send(saved);
                        }
                    }
                    Ok(())
                };
                // Wait for any in-progress read, then close both connections before deleting WAL files.
                store.reader.lock().map_err(|e| e.to_string())?.take();
                let Store {
                    writer,
                    reader,
                    folder,
                } = store;
                drop(writer);
                drop(reader);
                folder.close().map_err(|e| e.to_string())?;
                result
            })
            .map_err(|e| e.to_string())?;
        Ok((
            Arc::new(Self {
                tx,
                join: Mutex::new(Some(join)),
                reader,
                path,
                writes,
                fail_next,
            }),
            receive,
        ))
    }

    pub fn request_stop(&self) {
        let _ = self.tx.send(Command::Stop);
    }

    pub fn join(&self) -> Result<()> {
        self.request_stop();
        // The lock is held through joining: a second stop waits for cleanup too.
        let mut guard = self.join.lock().map_err(|e| e.to_string())?;
        if let Some(join) = guard.take() {
            join.join().map_err(|_| "worker panicked".to_string())??;
        }
        Ok(())
    }

    pub async fn batch(
        &self,
        changed: Option<Vec<StoredIssue>>,
        removed: Vec<String>,
    ) -> Result<u32> {
        let (tx, rx) = oneshot::channel();
        self.tx
            .send(Command::Batch(
                changed.map(|changed| changes::Batch { changed, removed }),
                tx,
            ))
            .map_err(|_| "worker stopped".to_string())?;
        rx.await.map_err(|_| "worker stopped".to_string())?
    }

    /// One change of the writer's current rows, made inside the writer thread.
    pub async fn edits(&self, edits: Vec<IssueRow>) -> Result<u32> {
        let (tx, rx) = oneshot::channel();
        self.tx
            .send(Command::Edits(edits, tx))
            .map_err(|_| "worker stopped".to_string())?;
        rx.await.map_err(|_| "worker stopped".to_string())?
    }

    pub async fn pause(&self) -> Result<()> {
        let (tx, rx) = oneshot::channel();
        self.tx
            .send(Command::Pause(tx))
            .map_err(|_| "worker stopped".to_string())?;
        rx.await.map_err(|_| "worker stopped".to_string())
    }

    pub fn read(&self, since: Option<u32>) -> Result<ListSnapshot> {
        store::read(&self.reader, since)
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.request_stop();
    }
}

#[cfg(test)]
#[path = "worker_test.rs"]
mod tests;
