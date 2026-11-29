//! The bodies of the Session methods that start a sync.
//! A `#[class]` can have only one `impl` block, so the methods themselves, with their docs, are in `library.rs`.

use nsh_core::prelude::*;

use super::{Session, StartOutcome, StartResult, stopped};
use crate::sync::engine::Start;
use crate::sync::problem as sync_problem;

impl Session {
    /// The body of `start_sync_if_needed` in `library.rs`.
    pub(super) async fn start_sync_if_needed_now(
        this: Instance<Self>,
    ) -> Result<StartResult, String> {
        let engine = this.with(|s| s.engine.clone());
        let Some(engine) = engine else {
            return Self::start_sync(this).await;
        };
        let checked = {
            let engine = engine.clone();
            blocking(move || engine.needs_full_sync_now())
                .await
                .map_err(stopped)?
        };
        match checked {
            Ok(true) => Self::start_sync(this).await,
            Ok(false) => Ok(this.with(|s| StartResult {
                outcome: StartOutcome::NotNeeded,
                problem: None,
                status: s.current_status(),
            })),
            Err(problem) => Ok(this.with(|s| StartResult {
                outcome: StartOutcome::Failed,
                problem: Some(problem),
                status: s.current_status(),
            })),
        }
    }

    /// The body of `start_sync` in `library.rs`.
    pub(super) async fn start_sync_now(this: Instance<Self>) -> Result<StartResult, String> {
        let engine = this.with(|s| s.engine.clone());
        let Some(engine) = engine else {
            return Ok(this.with(|s| StartResult {
                outcome: StartOutcome::Failed,
                problem: s.problem.clone(),
                status: s.current_status(),
            }));
        };
        let started = {
            let engine = engine.clone();
            blocking(move || engine.start_full_sync())
                .await
                .map_err(stopped)?
        };
        let (outcome, problem) = match started {
            Ok(Start::Started) => (StartOutcome::Started, None),
            Ok(Start::AlreadyRunning | Start::Skipped) => (
                StartOutcome::AlreadyRunning,
                Some(sync_problem::already_running()),
            ),
            Ok(Start::Queued) => (StartOutcome::Queued, None),
            Ok(Start::Stopped) => (
                StartOutcome::Failed,
                Some(sync_problem::sync(&crate::sync::SyncError::Stopped)),
            ),
            Err(error) => (StartOutcome::Failed, Some(sync_problem::store(&error))),
        };
        Ok(this.with(|s| StartResult {
            outcome,
            problem,
            status: s.current_status(),
        }))
    }
}
