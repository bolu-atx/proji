//! Finding the Jira token.
//!
//! The order is fixed: `JIRA_API_TOKEN`, then `token_command`, then
//! `credentials.json` in the config folder. A source that is set but fails gives
//! its error. The code does not try the next source. The one exception is
//! `credentials.json`, which is last: a missing file means "no token". An empty
//! token is always an error. proji does not use the macOS keychain (user's
//! decision, 2026-11-29, "for now").
//!
//! While `JIRA_API_BASE` is set (a local test server), only `JIRA_API_TOKEN`
//! may be used. The command is not run and `credentials.json` is not opened,
//! not even to check that it exists, so a test run cannot read the user's
//! token file or run a real command.

pub mod command;

use std::path::Path;

use crate::credentials::{self, CredentialsFailure};
use crate::secret::Secret;
use command::{CommandFailure, Limits};

/// The variable that holds the token.
pub const TOKEN_VAR: &str = "JIRA_API_TOKEN";

/// Where a token came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenSource {
    /// `JIRA_API_TOKEN`.
    Env,
    /// `token_command`.
    Command,
    /// `credentials.json` in the config folder.
    File,
}

impl TokenSource {
    /// A short stable name: `env`, `command` or `file`.
    pub fn name(self) -> &'static str {
        match self {
            TokenSource::Env => "env",
            TokenSource::Command => "command",
            TokenSource::File => "file",
        }
    }
}

/// A token and its source.
#[derive(Debug, Clone)]
pub struct Token {
    /// The token. It hides its value in `Debug` and `Display`.
    pub secret: Secret,
    /// Where it came from.
    pub source: TokenSource,
}

/// Why there is no token. No variant holds a token, command output or text
/// from the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenError {
    /// No source has a token.
    NoToken {
        /// True if a local test server is in use, so only `JIRA_API_TOKEN`
        /// counts.
        local_only: bool,
    },
    /// A source gave an empty token.
    Empty(TokenSource),
    /// A source gave a token with a line break or other control character.
    Invalid(TokenSource),
    /// `token_command` failed.
    Command(CommandFailure),
    /// `credentials.json` has a problem.
    File(CredentialsFailure),
}

/// What [`resolve`] reads. Nothing here reads the process environment: the
/// caller passes the values in.
pub struct Sources<'a> {
    /// The value of `JIRA_API_TOKEN`, if it is set.
    pub env_token: Option<&'a str>,
    /// True if `JIRA_API_BASE` is set: only `env_token` may be used.
    pub local_only: bool,
    /// `token_command` from the config.
    pub command: Option<&'a [String]>,
    /// Limits for the command.
    pub limits: Limits,
    /// The config folder, where `credentials.json` is.
    pub credentials_dir: &'a Path,
    /// `site` from `config.toml`, as checked. `credentials.json` must hold the same.
    pub site: &'a str,
    /// `email` from `config.toml`. `credentials.json` must hold exactly the same.
    pub email: &'a str,
}

/// Finds the token. Blocking: run it in `blocking(...)`.
pub fn resolve(sources: &Sources<'_>) -> Result<Token, TokenError> {
    if let Some(value) = sources.env_token {
        return accept(value, TokenSource::Env);
    }
    if sources.local_only {
        return Err(TokenError::NoToken { local_only: true });
    }
    if let Some(args) = sources.command {
        let output = command::run(args, sources.limits).map_err(TokenError::Command)?;
        return accept(&output, TokenSource::Command);
    }
    match credentials::read(sources.credentials_dir, sources.site, sources.email) {
        Ok(Some(secret)) => accept(secret.expose(), TokenSource::File),
        Ok(None) => Err(TokenError::NoToken { local_only: false }),
        Err(error) => Err(TokenError::File(error)),
    }
}

/// True if `raw` can be sent as a token: not empty, and no control character inside.
pub fn usable(raw: &str) -> bool {
    let value = raw.trim();
    !value.is_empty() && !value.chars().any(char::is_control)
}

fn accept(raw: &str, source: TokenSource) -> Result<Token, TokenError> {
    let value = raw.trim();
    if value.is_empty() {
        return Err(TokenError::Empty(source));
    }
    if !usable(value) {
        return Err(TokenError::Invalid(source));
    }
    Ok(Token {
        secret: Secret::new(value.to_owned()),
        source,
    })
}
