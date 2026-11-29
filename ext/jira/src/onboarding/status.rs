//! Whether to show onboarding. Reads the settings, never uses the network and never runs
//! `token_command`.
//!
//! | `config.toml` | token source | answer |
//! | --- | --- | --- |
//! | missing, or the example values | any | **not set up**: show onboarding |
//! | broken | any | **broken config**: do not show it; say what is wrong. proji never replaces it unless the person starts setup again and agrees |
//! | valid | `JIRA_API_TOKEN` or `token_command`, or a test server | **ready**: `credentials.json` is not opened |
//! | valid | none; `credentials.json` missing or the example | **needs token**: show onboarding with the site and email filled in |
//! | valid | none; `credentials.json` real and for the same site and email | **ready** |
//! | valid | none; `credentials.json` broken or for another site or email | **broken token**: do not show it; say what is wrong |
//!
//! Only one part missing: the missing token is the only thing asked for in spirit, but the whole
//! flow runs with the site, email and projects filled in from `config.toml`. If the person does
//! not change them, `config.toml` is not rewritten. A real `credentials.json` with no valid
//! `config.toml` is not looked at: onboarding then asks for everything, and replacing that file
//! needs a yes.

use std::path::Path;

use crate::config::{self, ConfigErrorKind};
use crate::credentials::{self, PLACEHOLDER};
use crate::endpoint::API_BASE_VAR;
use crate::folders::{self, Env, Kind};
use crate::problem;
use crate::token::{TOKEN_VAR, usable};

use super::view::{Status, StatusReason};

/// The site of the example `config.toml`. It is a reserved name that no real site has.
pub const EXAMPLE_SITE: &str = "https://your-company.invalid";

/// True for the example settings.
pub fn is_example_config(config: &config::Config) -> bool {
    config.site == EXAMPLE_SITE
}

fn status(
    needed: bool,
    reason: StatusReason,
    title: &str,
    message: String,
    local_test: bool,
    can_start_over: bool,
) -> Status {
    Status {
        needed,
        reason,
        title: title.to_owned(),
        message,
        local_test,
        can_start_over,
        site: None,
        email: None,
    }
}

/// Decides. `env` and `home` are passed in, as `folders.rs` does.
pub fn decide(env: Env<'_>, home: Option<&Path>) -> Status {
    let local = env(API_BASE_VAR).is_some();
    let located = match folders::locate(Kind::Config, env, home) {
        Ok(located) => located,
        Err(error) => {
            return status(
                false,
                StatusReason::BrokenConfig,
                "The config folder cannot be used",
                format!(
                    "{} proji did not change anything.",
                    problem::folder(&error).fix
                ),
                local,
                false,
            );
        }
    };
    let dir = &located.path;
    let config = match config::load(dir, local) {
        Ok(config) => config,
        Err(error) if error.kind == ConfigErrorKind::NotFound => {
            return status(
                true,
                StatusReason::NotSetUp,
                "Connect proji to Jira",
                "proji has no Jira settings yet.".to_owned(),
                local,
                false,
            );
        }
        Err(error) => {
            return status(
                false,
                StatusReason::BrokenConfig,
                "config.toml has a problem",
                format!(
                    "{} proji did not change the file. Fix it, or start setup again to replace it (proji asks first).",
                    error.fix
                ),
                local,
                true,
            );
        }
    };
    if is_example_config(&config) {
        return status(
            true,
            StatusReason::NotSetUp,
            "Connect proji to Jira",
            "config.toml still has the example values.".to_owned(),
            local,
            false,
        );
    }
    let mut found = |needed, reason, title: &str, message: String, over| {
        let mut one = status(needed, reason, title, message, local, over);
        one.site = Some(config.site.clone());
        one.email = Some(config.email.clone());
        one
    };
    let higher = if env(TOKEN_VAR).is_some() {
        Some("JIRA_API_TOKEN")
    } else if config.token_command.is_some() {
        Some("token_command")
    } else {
        None
    };
    if local {
        return found(
            false,
            StatusReason::Ready,
            "Jira is set up",
            "A test server is in use: only JIRA_API_TOKEN counts.".to_owned(),
            true,
        );
    }
    if let Some(source) = higher {
        return found(
            false,
            StatusReason::Ready,
            "Jira is set up",
            format!("The token comes from {source}."),
            true,
        );
    }
    // No higher source: look at credentials.json.
    match credentials::read_raw(dir) {
        Ok(None) => found(
            true,
            StatusReason::NeedsToken,
            "proji needs your Jira token",
            "Your settings are there, but there is no token yet.".to_owned(),
            false,
        ),
        Ok(Some(bytes)) => match credentials::fields(&bytes) {
            Ok((_, _, token)) if token.trim().eq_ignore_ascii_case(PLACEHOLDER) => found(
                true,
                StatusReason::NeedsToken,
                "proji needs your Jira token",
                "credentials.json still has the example token.".to_owned(),
                true,
            ),
            Ok((_, _, token)) if !usable(&token) => found(
                false,
                StatusReason::BrokenToken,
                "credentials.json has a problem",
                "The token is empty, or has a line break or another control character. proji did not change the file. Fix it, or start setup again to replace it (proji asks first).".to_owned(),
                true,
            ),
            Ok((site, email, _)) if site == config.site && email == config.email => found(
                false,
                StatusReason::Ready,
                "Jira is set up",
                "The token comes from credentials.json.".to_owned(),
                true,
            ),
            Ok((site, _, _)) => {
                let failure = if site != config.site {
                    credentials::CredentialsFailure::SiteDiffers
                } else {
                    credentials::CredentialsFailure::EmailDiffers
                };
                broken_token(failure, dir, &mut found)
            }
            Err(failure) => broken_token(failure, dir, &mut found),
        },
        Err(failure) => broken_token(failure, dir, &mut found),
    }
}

fn broken_token(
    failure: credentials::CredentialsFailure,
    dir: &Path,
    found: &mut dyn FnMut(bool, StatusReason, &str, String, bool) -> Status,
) -> Status {
    let problem = problem::credentials_problem(failure, dir);
    found(
        false,
        StatusReason::BrokenToken,
        "credentials.json has a problem",
        format!(
            "{} proji did not change the file. Fix it, or start setup again to replace it (proji asks first).",
            problem.fix
        ),
        true,
    )
}
