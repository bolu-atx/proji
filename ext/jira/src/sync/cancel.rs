//! A stop signal for the sync worker.
//!
//! [`Cancel::guard`] races a request against the signal, so the app can quit during a request
//! without waiting for the request time limit.

use std::future::Future;
use std::pin::pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::Poll;

use tokio::sync::Notify;

/// The sync was stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stopped;

/// A stop signal. Set it once with [`Cancel::cancel`].
#[derive(Debug, Default)]
pub struct Cancel {
    flag: AtomicBool,
    notify: Notify,
    /// The settings generation that was current when the request began (`Engine::settings_saved`
    /// counts it). 0 for a signal that is not tied to a request.
    generation: u64,
}

impl Cancel {
    /// A signal that is not set.
    pub fn new() -> Self {
        Self::default()
    }

    /// A signal for a request that begins when the settings generation is `generation`.
    pub fn at(generation: u64) -> Self {
        Self {
            generation,
            ..Self::default()
        }
    }

    /// The settings generation at the start of the request. See [`Cancel::at`].
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Sets the signal. It stays set. Safe to call from any thread, any number of times.
    pub fn cancel(&self) {
        self.flag.store(true, Ordering::SeqCst);
        // `notify_one` keeps a permit if nobody waits yet, so the signal is never lost.
        self.notify.notify_one();
    }

    /// True once [`Cancel::cancel`] was called.
    pub fn is_set(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }

    /// Runs `future` unless the signal is set first. The future is dropped when the signal wins.
    pub async fn guard<T>(&self, future: impl Future<Output = T>) -> Result<T, Stopped> {
        if self.is_set() {
            return Err(Stopped);
        }
        let mut future = pin!(future);
        let mut wait = pin!(self.notify.notified());
        std::future::poll_fn(|cx| {
            if let Poll::Ready(value) = future.as_mut().poll(cx) {
                return Poll::Ready(Ok(value));
            }
            if self.is_set() || wait.as_mut().poll(cx).is_ready() {
                // If the poll took the one wake, tokio does not pass it on. The flag stays set, so
                // one wake too many does no harm.
                self.notify.notify_one();
                return Poll::Ready(Err(Stopped));
            }
            Poll::Pending
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    }

    #[test]
    fn a_future_that_finishes_gives_its_value() {
        let cancel = Cancel::new();
        let value = runtime().block_on(cancel.guard(async { 7 }));
        assert_eq!(value, Ok(7));
    }

    #[test]
    fn a_signal_that_is_already_set_stops_before_the_future_runs() {
        let cancel = Cancel::new();
        cancel.cancel();
        let value = runtime().block_on(cancel.guard(async { 7 }));
        assert_eq!(value, Err(Stopped));
    }

    #[test]
    fn one_signal_wakes_every_guard_that_waits() {
        // The sync, a details refresh and the queue can all wait at the same time.
        let cancel = std::sync::Arc::new(Cancel::new());
        let (done, ended) = std::sync::mpsc::channel();
        for _ in 0..3 {
            let (cancel, done) = (cancel.clone(), done.clone());
            std::thread::spawn(move || {
                let value = runtime().block_on(cancel.guard(std::future::pending::<()>()));
                let _ = done.send(value);
            });
        }
        std::thread::sleep(Duration::from_millis(100));
        cancel.cancel();
        for n in 0..3 {
            let value = ended.recv_timeout(Duration::from_secs(5));
            assert_eq!(value, Ok(Err(Stopped)), "guard {n} must wake");
        }
    }

    #[test]
    fn a_signal_at_any_moment_of_the_start_of_a_guard_is_never_lost() {
        for _ in 0..500 {
            let cancel = std::sync::Arc::new(Cancel::new());
            let (other, gate) = (
                cancel.clone(),
                std::sync::Arc::new(std::sync::Barrier::new(2)),
            );
            let begin = gate.clone();
            let (done, ended) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let runtime = runtime();
                begin.wait();
                let value = runtime.block_on(other.guard(std::future::pending::<()>()));
                let _ = done.send(value);
            });
            gate.wait();
            cancel.cancel();
            let value = ended.recv_timeout(Duration::from_secs(5));
            assert_eq!(value, Ok(Err(Stopped)));
        }
    }

    #[test]
    fn a_signal_set_while_the_future_waits_wakes_the_guard() {
        let cancel = Cancel::new();
        let value = std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(50));
                cancel.cancel();
            });
            runtime().block_on(cancel.guard(std::future::pending::<()>()))
        });
        assert_eq!(value, Err(Stopped));
        assert!(cancel.is_set());
    }
}
