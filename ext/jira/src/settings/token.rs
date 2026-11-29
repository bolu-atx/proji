//! Replaces the token. Two calls: [`check_token`] (Jira says yes, and the files are looked at) and
//! [`save_token`] (the file is replaced).
//!
//! The token is typed in a masked field and passed in once, to [`check_token`]. TSX clears the field
//! at once. Rust holds it as a [`Secret`] until it is saved or forgotten (`Hold::reset`), and never
//! sends it back.
//!
//! The check asks `/myself` at the SAVED site, with the SAVED email: a new token is never sent to
//! another host. The account must be the one of the saved issues (a token of another account is
//! refused: disconnect first). While `JIRA_API_TOKEN` or `token_command` is in use, or in a test run,
//! the token cannot be replaced.
//!
//! The save writes `credentials.json` only (`onboarding::save::write_files` with no `config.toml`),
//! after a new look at both files: if either changed since the check, nothing is written and `Hold`'s
//! copy of the token is gone. It needs the person's yes to "stored as plain text". After the save the
//! engine forgets every request and client made with the old token (`Engine::settings_saved`).
//!
//! Hard links: `credentials.json` must have ONE hard link, both when the token is checked and when it is
//! saved ([`inspect_one_link`]). That is the rule of `credentials::check_file`, the strictest of the
//! two that exist: onboarding replaces a target that is a regular file of this user with any number of
//! links (`onboarding::save::check_target`), and the token that proji READS must have one link. A file
//! with a second name would keep the old token under that name after the replace, so Settings refuses.
//! Onboarding is not changed.
//!
//! Stops: before the rename nothing changed, the old token still works; after it the new token is
//! in place (the site and email in it are those of `config.toml`, so it is read at once).

use std::sync::Arc;

use nsh_core::prelude::{background, blocking};
use rustix::fs::{AtFlags, statat};
use rustix::io::Errno;

use crate::api::Client;
use crate::config::{self, Config};
use crate::credentials::{CredentialsFailure, Facts};
use crate::endpoint::{self, API_BASE_VAR};
use crate::onboarding::review::save_problem;
use crate::onboarding::save::{self, Files, Hook, Inspection, SaveError, Which};
use crate::onboarding::session::{connect_problem, token_problem};
use crate::problem;
use crate::report::{Problem, ProblemCode};
use crate::secret::Secret;
use crate::sync::engine::Engine;

use super::hold::{CheckedToken, Hold};
use super::read::{source_of, token_blocked};
use super::review::other_account;
use super::save::{outcome_failed, test_run};
use super::view::{SaveOutcome, TokenCheck};
use super::{Ctx, problem_of};

/// [`save::inspect`] and the rule that `credentials.json` has one hard link. See the module text.
fn inspect_one_link(folder: &save::Folder) -> Result<Inspection, Problem> {
    let dir = folder.path.clone();
    let inspection = save::inspect(folder).map_err(|error| save_problem(error, &dir))?;
    match statat(
        &folder.fd,
        Which::Credentials.name(),
        AtFlags::SYMLINK_NOFOLLOW,
    ) {
        Ok(stat) if Facts::from_stat(&stat).links != 1 => Err(problem_of(
            ProblemCode::SaveFailed,
            "credentials.json cannot be replaced",
            "credentials.json has more than one hard link, so the other name would keep the old token. Remove the extra link yourself, then try again. Nothing was saved.",
            Some("credentials.json"),
        )),
        Ok(_) | Err(Errno::NOENT) => Ok(inspection),
        Err(_) => Err(save_problem(
            SaveError::Refused(Which::Credentials, CredentialsFailure::Unreadable),
            &dir,
        )),
    }
}

fn stale() -> TokenCheck {
    TokenCheck {
        stale: true,
        ok: false,
        problem: None,
        text: String::new(),
    }
}

fn failed(problem: Problem) -> TokenCheck {
    TokenCheck {
        stale: false,
        ok: false,
        problem: Some(problem),
        text: "The token was not accepted, so nothing was changed.".to_owned(),
    }
}

/// Asks `/myself` at `config.site` with `config.email` and `secret`. The account must be
/// `saved_account`, if there is one. Used by [`check_token`], and by tests with a fake server.
pub async fn verify_token(
    ctx: &Ctx,
    hold: &Hold,
    attempt: u64,
    config: &Config,
    secret: &Secret,
    saved_account: Option<&str>,
) -> Result<Option<String>, Problem> {
    let api_base = (ctx.env)(API_BASE_VAR).map(|value| value.to_string_lossy().into_owned());
    let endpoint =
        endpoint::resolve(&config.site, api_base.as_deref()).map_err(problem::endpoint)?;
    let client = Client::new(endpoint, config.email.clone(), secret.clone(), ctx.timeouts)
        .map_err(|error| connect_problem(error, &config.site))?;
    let handle = background(async move { client.myself().await });
    let abort = handle.abort_handle();
    hold.set_abort(attempt, Box::new(move || abort.abort()));
    let answer = handle.await;
    hold.clear_abort(attempt);
    match answer {
        Ok(Ok(account)) => match saved_account {
            Some(saved) if saved != account.account_id => Err(other_account()),
            _ => Ok(account.display_name),
        },
        Ok(Err(error)) => Err(connect_problem(error, &config.site)),
        // Stopped: a newer call. The caller sees the attempt is old.
        Err(_) => Err(problem_of(
            ProblemCode::Timeout,
            "Stopped",
            "The check was stopped.",
            None,
        )),
    }
}

/// Checks a typed token. `saved_account` is the account of the saved issues, if any.
pub async fn check_token(
    ctx: &Ctx,
    hold: &Hold,
    saved_account: Option<String>,
    typed: String,
) -> Result<TokenCheck, String> {
    let attempt = hold.begin();
    hold.forget_token();
    if let Some(problem) = token_problem(&typed) {
        return Ok(failed(problem));
    }
    let for_read = ctx.clone();
    let read = blocking(move || -> Result<(Config, Option<Inspection>), Problem> {
        let located = for_read.config_folder()?;
        let config = config::load(&located.path, for_read.is_local())
            .map_err(|error| problem::config(&error))?;
        if let Some(why) = token_blocked(source_of(&for_read, &config, &located.path)) {
            return Err(problem_of(
                ProblemCode::SaveFailed,
                "The token cannot be replaced here",
                why,
                None,
            ));
        }
        let dir = located.path.clone();
        let inspection = match save::open_folder(&located, false) {
            Ok(Some(folder)) => Some(inspect_one_link(&folder)?),
            Ok(None) => None,
            Err(error) => return Err(save_problem(error, &dir)),
        };
        Ok((config, inspection))
    })
    .await
    .map_err(super::stopped)?;
    let (config, inspection) = match read {
        Ok(found) => found,
        Err(problem) => {
            return Ok(if hold.is_current(attempt) {
                failed(problem)
            } else {
                stale()
            });
        }
    };
    let secret = Secret::new(typed.trim().to_owned());
    let result = verify_token(
        ctx,
        hold,
        attempt,
        &config,
        &secret,
        saved_account.as_deref(),
    )
    .await;
    if !hold.is_current(attempt) {
        return Ok(stale());
    }
    match result {
        Err(problem) => Ok(failed(problem)),
        Ok(name) => {
            let kept = hold.keep_token(
                attempt,
                CheckedToken {
                    secret,
                    site: config.site.clone(),
                    email: config.email.clone(),
                    inspection,
                },
            );
            if !kept {
                return Ok(stale());
            }
            Ok(TokenCheck {
                stale: false,
                ok: true,
                problem: None,
                text: match name {
                    Some(name) => {
                        format!("Jira accepted the token for {name}. It is not saved yet.")
                    }
                    None => "Jira accepted the token. It is not saved yet.".to_owned(),
                },
            })
        }
    }
}

/// The answer when the saved issues cannot be opened: the account cannot be compared.
pub fn unverifiable() -> TokenCheck {
    failed(problem_of(
        ProblemCode::SaveFailed,
        "The token cannot be checked now",
        "The saved issues are not open, so proji cannot check that the token is for the same account. Fix that first, or disconnect. Nothing was changed.",
        None,
    ))
}

fn expired() -> Problem {
    problem_of(
        ProblemCode::NotConnected,
        "Check the token first",
        "The token was not checked, or it was forgotten. Paste it and press Check, then save.",
        None,
    )
}

/// Saves the token that was checked. `confirmed` is the person's yes to plain text. Blocking.
pub fn save_token(
    ctx: &Ctx,
    hold: &Hold,
    engine: Option<&Arc<Engine>>,
    confirmed: bool,
    hook: Hook<'_>,
) -> SaveOutcome {
    if ctx.is_local() {
        hold.forget_token();
        return outcome_failed(test_run());
    }
    if !confirmed {
        return outcome_failed(problem_of(
            ProblemCode::ConfirmNeeded,
            "Saving the token needs your yes",
            "Tick the box that says the token is stored as plain text, or cancel. Nothing was saved.",
            None,
        ));
    }
    // Taken here: a second press finds nothing, so the token is saved once.
    let Some(checked) = hold.take_token() else {
        return outcome_failed(expired());
    };
    let Some(agreed) = checked.inspection.clone() else {
        return outcome_failed(expired());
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
    // Both files must be the ones that were looked at, and the token must still be replaceable.
    let now = match inspect_one_link(&folder) {
        Ok(now) => now,
        Err(problem) => return outcome_failed(problem),
    };
    if now.credentials.identity != agreed.credentials.identity {
        return outcome_failed(save_problem(SaveError::Changed(Which::Credentials), &dir));
    }
    if now.config.identity != agreed.config.identity {
        return outcome_failed(save_problem(SaveError::Changed(Which::Config), &dir));
    }
    let Some(config) = now.config.config.clone() else {
        return outcome_failed(save_problem(SaveError::Changed(Which::Config), &dir));
    };
    if config.site != checked.site || config.email != checked.email {
        return outcome_failed(save_problem(SaveError::Changed(Which::Config), &dir));
    }
    if let Some(why) = token_blocked(source_of(ctx, &config, &dir)) {
        return outcome_failed(problem_of(
            ProblemCode::SaveFailed,
            "The token cannot be replaced here",
            why,
            None,
        ));
    }
    let bytes = save::credentials_bytes(&checked.site, &checked.email, &checked.secret);
    let files = Files {
        credentials: &bytes,
        config: None,
        site: &checked.site,
        email: &checked.email,
        token: &checked.secret,
        expect: &config,
    };
    if let Err(error) = save::write_files(&folder, &files, &now, hook) {
        return outcome_failed(save_problem(error, &dir));
    }
    if let Some(engine) = engine {
        let _ = engine.settings_saved();
    }
    SaveOutcome {
        stale: false,
        ok: true,
        problem: None,
        text: "The new token is saved. proji uses it for the next request.".to_owned(),
    }
}

/// [`save_token`] off the engine thread, for the real session.
pub async fn save_token_async(
    ctx: Ctx,
    hold: Arc<Hold>,
    engine: Option<Arc<Engine>>,
    confirmed: bool,
) -> Result<SaveOutcome, String> {
    blocking(move || save_token(&ctx, &hold, engine.as_ref(), confirmed, &|_| Ok(())))
        .await
        .map_err(super::stopped)
}
