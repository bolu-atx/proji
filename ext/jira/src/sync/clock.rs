//! Time for a sync. The clock is a function, so tests control it.

use std::sync::Arc;
use std::time::SystemTime;

use chrono::{DateTime, Utc};

/// Returns "now".
pub type Clock = Arc<dyn Fn() -> SystemTime + Send + Sync>;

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
