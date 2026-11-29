//! Writes the reviewed settings. One safe step: `config.toml` only, one temporary file and one
//! rename (`onboarding::save::write_config_only`). `credentials.json` is not touched.
//!
//! Every stop is safe:
//!
//! - before the rename (the folder, the temporary file, the write, the sync, the last check): the
//!   old `config.toml` is untouched and the temporary file is removed. The working settings stay,
//!   byte for byte;
//! - after the rename, before the read-back or the folder sync: the new file is complete. A crash
//!   leaves the new settings. The next start reads them, and the saved scope differs from them, so
//!   the next sync is a full one (`sync/kind.rs`);
//! - the engine is told after the file is in place (`Engine::settings_saved`). If the app dies
//!   before that, the next start reads the file anyway.
//!
//! If `config.toml` changed after the review (another program, or another copy of the app), nothing
//! is written, and the person is told to check again. A double press saves once: the review is
//! taken when it is used.

use std::sync::Arc;

use nsh_core::prelude::blocking;

use crate::onboarding::review::save_problem;
use crate::onboarding::save::{self, Hook, SaveError, Which};
use crate::report::{Problem, ProblemCode};
use crate::sync::engine::Engine;

use super::hold::Hold;
use super::view::SaveOutcome;
use super::{Ctx, problem_of};

pub(super) fn outcome_failed(problem: Problem) -> SaveOutcome {
    SaveOutcome {
        stale: false,
        ok: false,
        problem: Some(problem),
        text: "Nothing was saved.".to_owned(),
    }
}

/// The refusal in a test run.
pub(super) fn test_run() -> Problem {
    problem_of(
        ProblemCode::SaveFailed,
        "This is a test",
        "JIRA_API_BASE is set, so proji reads and writes no file. Nothing was saved.",
        None,
    )
}

fn check_again() -> Problem {
    problem_of(
        ProblemCode::NotConnected,
        "Check the settings first",
        "The settings were not checked, or they changed after the check. Press Check, then save.",
        None,
    )
}

/// Saves the reviewed settings with number `review_id`. Blocking: call it inside `blocking(...)`.
/// `engine` is told after the file is in place. `hook` runs before each step of the write (tests
/// make one fail).
pub fn save_change(
    ctx: &Ctx,
    hold: &Hold,
    engine: Option<&Arc<Engine>>,
    review_id: u32,
    hook: Hook<'_>,
) -> SaveOutcome {
    if ctx.is_local() {
        return outcome_failed(test_run());
    }
    let Some(reviewed) = hold.take_review(review_id) else {
        return outcome_failed(check_again());
    };
    let located = match ctx.config_folder() {
        Ok(located) => located,
        Err(problem) => return outcome_failed(problem),
    };
    let dir = located.path.clone();
    let folder = match save::open_folder(&located, false) {
        Ok(Some(folder)) => folder,
        Ok(None) => {
            return outcome_failed(save_problem(
                SaveError::Failed(Which::Config, save::Step::Create),
                &dir,
            ));
        }
        Err(error) => return outcome_failed(save_problem(error, &dir)),
    };
    // The file must still be the one that was reviewed.
    match save::inspect_file(&folder, Which::Config) {
        Ok(found) if found.identity == reviewed.identity => {}
        Ok(_) => return outcome_failed(save_problem(SaveError::Changed(Which::Config), &dir)),
        Err(error) => return outcome_failed(save_problem(error, &dir)),
    }
    if let Err(error) = save::write_config_only(
        &folder,
        &reviewed.bytes,
        reviewed.identity,
        &reviewed.config,
        hook,
    ) {
        return outcome_failed(save_problem(error, &dir));
    }
    let told = engine.map(|engine| engine.settings_saved());
    let text = match told {
        Some(Err(problem)) => format!(
            "Saved. The settings file is saved but cannot be used yet: {}",
            problem.fix
        ),
        _ => "Saved. The next sync is a full one if the projects, the start date field or the period changed.".to_owned(),
    };
    SaveOutcome {
        stale: false,
        ok: true,
        problem: None,
        text,
    }
}

/// [`save_change`] off the engine thread, for the real session.
pub async fn save_change_async(
    ctx: Ctx,
    hold: Arc<Hold>,
    engine: Option<Arc<Engine>>,
    review_id: u32,
) -> Result<SaveOutcome, String> {
    blocking(move || save_change(&ctx, &hold, engine.as_ref(), review_id, &|_| Ok(())))
        .await
        .map_err(super::stopped)
}
