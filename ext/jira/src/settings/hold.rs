//! What Settings holds between two calls: the token that was checked (until it is saved or
//! forgotten), the settings that were reviewed, and the way to stop the request that runs.
//!
//! The token is a [`Secret`]: no `Debug` or `Display` shows it. It never leaves Rust except in the
//! `Authorization` header of a request to the saved site, and in the bytes of `credentials.json`.
//!
//! Every call that makes a request takes a new attempt number first. An answer that comes back after
//! a newer attempt or a [`Hold::reset`] is `stale`: it changes nothing, and TSX ignores it.

use std::sync::{Mutex, MutexGuard};

use crate::config::Config;
use crate::onboarding::save::{Identity, Inspection};
use crate::secret::Secret;

/// A token that Jira accepted, and the files as they were when it was checked.
pub struct CheckedToken {
    /// The token.
    pub secret: Secret,
    /// The site that the token was checked for.
    pub site: String,
    /// The email that the token was checked for.
    pub email: String,
    /// The two files that the person saw. `None` in a test run, which writes nothing.
    pub inspection: Option<Inspection>,
}

/// Settings that Jira accepted, ready to write.
pub struct Reviewed {
    /// The number the review had.
    pub number: u32,
    /// The settings to write.
    pub config: Config,
    /// The text of `config.toml` to write.
    pub bytes: Vec<u8>,
    /// The identity of the `config.toml` that the person saw. `None` if there was none, or in a
    /// test run.
    pub identity: Option<Identity>,
}

#[derive(Default)]
struct Inner {
    attempt: u64,
    review_number: u32,
    token: Option<CheckedToken>,
    review: Option<Reviewed>,
    abort: Option<Box<dyn Fn() + Send>>,
}

/// The held state of Settings.
#[derive(Default)]
pub struct Hold {
    inner: Mutex<Inner>,
}

impl Hold {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Starts an attempt: stops the request that runs and returns the new attempt number.
    pub fn begin(&self) -> u64 {
        let (attempt, abort) = {
            let mut inner = self.lock();
            inner.attempt += 1;
            (inner.attempt, inner.abort.take())
        };
        if let Some(abort) = abort {
            abort();
        }
        attempt
    }

    /// True if `attempt` is still the newest.
    pub fn is_current(&self, attempt: u64) -> bool {
        self.lock().attempt == attempt
    }

    /// Remembers how to stop the request of `attempt`. Does nothing for an old attempt.
    pub fn set_abort(&self, attempt: u64, abort: Box<dyn Fn() + Send>) {
        let mut inner = self.lock();
        if inner.attempt == attempt {
            inner.abort = Some(abort);
        } else {
            drop(inner);
            abort();
        }
    }

    /// The request of `attempt` ended.
    pub fn clear_abort(&self, attempt: u64) {
        let mut inner = self.lock();
        if inner.attempt == attempt {
            inner.abort = None;
        }
    }

    /// Keeps a checked token, unless a newer attempt came. Returns true if it was kept.
    pub fn keep_token(&self, attempt: u64, token: CheckedToken) -> bool {
        let mut inner = self.lock();
        if inner.attempt != attempt {
            return false;
        }
        inner.token = Some(token);
        true
    }

    /// Takes the checked token. A second call gives `None`, so a double press saves once.
    pub fn take_token(&self) -> Option<CheckedToken> {
        self.lock().token.take()
    }

    /// Forgets the checked token only.
    pub fn forget_token(&self) {
        self.lock().token = None;
    }

    /// True if a checked token is held.
    pub fn has_token(&self) -> bool {
        self.lock().token.is_some()
    }

    /// Keeps a review, unless a newer attempt came. Returns its number, or `None` if it was old.
    pub fn keep_review(&self, attempt: u64, make: impl FnOnce(u32) -> Reviewed) -> Option<u32> {
        let mut inner = self.lock();
        if inner.attempt != attempt {
            return None;
        }
        inner.review_number += 1;
        let number = inner.review_number;
        inner.review = Some(make(number));
        Some(number)
    }

    /// Takes the review with this number. A second call, or a wrong number, gives `None`.
    pub fn take_review(&self, number: u32) -> Option<Reviewed> {
        let mut inner = self.lock();
        if inner.review.as_ref().is_some_and(|r| r.number == number) {
            inner.review.take()
        } else {
            None
        }
    }

    /// Forgets the review: the settings that were typed changed.
    pub fn forget_review(&self) {
        self.lock().review = None;
    }

    /// Stops the request that runs, and forgets the token, the review and every old answer. Call it
    /// when the view closes, when the session closes, and after a save.
    pub fn reset(&self) {
        let abort = {
            let mut inner = self.lock();
            inner.attempt += 1;
            inner.token = None;
            inner.review = None;
            inner.abort.take()
        };
        if let Some(abort) = abort {
            abort();
        }
    }
}
