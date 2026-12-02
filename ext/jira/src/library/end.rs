//! The status of a session, also of one that is closed, and what happens when it is dropped.

use super::Session;
use crate::sync::problem as sync_problem;
use crate::sync::status::{self, SyncStatus};

impl Session {
    pub(super) fn current_status(&self) -> SyncStatus {
        match (&self.engine, &self.problem) {
            (Some(engine), _) => engine.status(),
            (None, Some(problem)) => status::closed(problem.clone()),
            (None, None) => status::closed(sync_problem::store(&crate::store::StoreError::Io {
                what: "closed".to_owned(),
            })),
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(engine) = self.engine.take() {
            engine.stop();
            // Never join on the engine thread.
            std::thread::spawn(move || engine.join_all());
        }
    }
}
