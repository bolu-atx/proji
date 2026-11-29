//! Time for a sync. The clock is a function, so tests control it.

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use chrono::{DateTime, Utc};

/// Returns "now".
pub type Clock = Arc<dyn Fn() -> SystemTime + Send + Sync>;

/// A clock that cannot go backwards: the time since it was made. Unlike [`Clock`], a change of the
/// system time (a user, NTP, sleep) does not move it. The sync times its reads with it.
pub type Mono = Arc<dyn Fn() -> Duration + Send + Sync>;

/// The real monotonic clock, built on `Instant`.
pub fn monotonic() -> Mono {
    let base = Instant::now();
    Arc::new(move || base.elapsed())
}

/// The real clock.
pub fn system() -> Clock {
    Arc::new(SystemTime::now)
}

/// UTC, as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn stamp(at: SystemTime) -> String {
    DateTime::<Utc>::from(at)
        .format("%Y-%m-%dT%H:%M:%SZ")
        .to_string()
}
