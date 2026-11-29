//! What is set now. Reads `config.toml` and looks at which token source applies. It makes no
//! request, never runs `token_command` and never reads the token.

use std::path::Path;

use crate::config::{
    self, CLOSED_DAYS_RANGE, Config, ConfigErrorKind, DEFAULT_CLOSED_DAYS, MAX_PROJECTS,
};
use crate::credentials::{self, FILE_NAME as CREDENTIALS};
use crate::problem;
use crate::report::Problem;
use crate::token::TOKEN_VAR;

use super::Ctx;
use super::view::SettingsView;

/// The usual periods, in days. A person may also choose any number between the limits.
pub const CLOSED_CHOICES: [u32; 5] = [30, 60, 90, 180, 365];

/// Where the token comes from now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// A test server replaces Jira.
    Test,
    /// `JIRA_API_TOKEN`.
    Env,
    /// `token_command`.
    Command,
    /// A real `credentials.json`.
    File,
    /// Nothing.
    None,
}

/// Which source applies, in the order of `token.rs`. It runs nothing.
pub fn source_of(ctx: &Ctx, config: &Config, dir: &Path) -> Source {
    if (ctx.env)(TOKEN_VAR).is_some() {
        return Source::Env;
    }
    if ctx.is_local() {
        return Source::Test;
    }
    if config.token_command.is_some() {
        return Source::Command;
    }
    match credentials::read_raw(dir) {
        Ok(Some(_)) => Source::File,
        _ => Source::None,
    }
}

fn source_text(source: Source) -> &'static str {
    match source {
        Source::Test => "A test server replaces Jira. No token is used.",
        Source::Env => "The environment variable JIRA_API_TOKEN. proji never shows or changes it.",
        Source::Command => "The command in token_command in config.toml. proji never runs it here.",
        Source::File => "The file credentials.json, as plain text that only you can read.",
        Source::None => "No token is saved.",
    }
}

/// Why the token cannot be replaced for `source`, or `None`.
pub fn token_blocked(source: Source) -> Option<String> {
    match source {
        Source::Env => Some("The token comes from the environment variable JIRA_API_TOKEN. proji does not change environment variables. Change or remove the variable yourself, then restart proji.".to_owned()),
        Source::Command => Some("The token comes from the command in token_command in config.toml. proji does not change or run your command here. Change the command yourself.".to_owned()),
        Source::Test => Some("This is a test: JIRA_API_BASE is set. proji does not read or write any token file.".to_owned()),
        Source::File | Source::None => None,
    }
}

/// The problem for a settings file that cannot be read.
pub fn config_problem(error: &config::ConfigError) -> Problem {
    problem::config(error)
}

/// Reads the settings. `account` is the saved account's name, if the saved issues have one.
/// Blocking: it reads files.
pub fn read(ctx: &Ctx, account: Option<String>) -> SettingsView {
    let empty = |problem: Option<Problem>, blocked: Option<String>| SettingsView {
        problem,
        local_test: ctx.is_local(),
        site: String::new(),
        email: String::new(),
        account: None,
        token_source: String::new(),
        token_blocked: None,
        projects: Vec::new(),
        start_field: None,
        closed_days: DEFAULT_CLOSED_DAYS,
        closed_choices: CLOSED_CHOICES.to_vec(),
        closed_min: *CLOSED_DAYS_RANGE.start(),
        closed_max: *CLOSED_DAYS_RANGE.end(),
        closed_default: DEFAULT_CLOSED_DAYS,
        config_path: String::new(),
        credentials_path: String::new(),
        data_path: String::new(),
        blocked: blocked.clone(),
        disconnect_blocked: blocked,
    };
    let located = match ctx.config_folder() {
        Ok(located) => located,
        Err(problem) => {
            return empty(
                Some(problem),
                Some("The config folder cannot be used.".to_owned()),
            );
        }
    };
    let config = match config::load(&located.path, ctx.is_local()) {
        Ok(config) => config,
        Err(error) if error.kind == ConfigErrorKind::NotFound => {
            return empty(
                Some(config_problem(&error)),
                Some("proji is not set up. Set up first.".to_owned()),
            );
        }
        Err(error) => {
            return empty(
                Some(config_problem(&error)),
                Some("config.toml cannot be used. Fix it, or set up again.".to_owned()),
            );
        }
    };
    let source = source_of(ctx, &config, &located.path);
    let data_path = ctx
        .data_folder()
        .map(|located| located.path.display().to_string())
        .unwrap_or_default();
    let blocked = ctx.is_local().then(|| {
        "This is a test: JIRA_API_BASE is set. proji does not write any file, so nothing can be saved or removed."
            .to_owned()
    });
    let disconnect_blocked = disconnect_blocked(ctx, &config).or_else(|| blocked.clone());
    SettingsView {
        problem: None,
        local_test: ctx.is_local(),
        site: config.site.clone(),
        email: config.email.clone(),
        account,
        token_source: source_text(source).to_owned(),
        token_blocked: token_blocked(source),
        projects: config.projects.clone(),
        start_field: config.start_date_field.clone(),
        closed_days: config.closed_days(),
        closed_choices: CLOSED_CHOICES.to_vec(),
        closed_min: *CLOSED_DAYS_RANGE.start(),
        closed_max: *CLOSED_DAYS_RANGE.end(),
        closed_default: DEFAULT_CLOSED_DAYS,
        config_path: located.path.join(config::FILE_NAME).display().to_string(),
        credentials_path: located.path.join(CREDENTIALS).display().to_string(),
        data_path,
        blocked,
        disconnect_blocked,
    }
}

/// Why Disconnect cannot be used for `config`, or `None`. A token from the environment or from
/// `token_command` cannot be removed by proji, and `config.toml` holds the command: removing the
/// settings would remove the user's command, and keeping them would reconnect by itself.
pub fn disconnect_blocked(ctx: &Ctx, config: &Config) -> Option<String> {
    if config.token_command.is_some() {
        return Some("config.toml has token_command, which proji never removes. Remove that line yourself, then disconnect. Until then the app would connect again by itself.".to_owned());
    }
    if (ctx.env)(TOKEN_VAR).is_some() {
        return Some("The environment variable JIRA_API_TOKEN is set. proji does not change environment variables. Remove the variable and restart proji, then disconnect: with the variable set, the app could connect again by itself.".to_owned());
    }
    None
}

/// The most projects that a change may hold.
pub const PROJECT_LIMIT: usize = MAX_PROJECTS;
