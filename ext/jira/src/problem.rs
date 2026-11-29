//! The text of every setup problem. Rust writes it so that TSX has no logic.
//!
//! The text names settings and project keys. It never holds a setting's value,
//! a token, command output, a reply body or a header.

use std::path::Path;

use crate::api::ApiError;
use crate::config::{ConfigError, ConfigErrorKind};
use crate::credentials::{self, CredentialsFailure};
use crate::endpoint::{API_BASE_VAR, EndpointError};
use crate::fields::StartFieldCheck;
use crate::folders::{FolderError, Kind};
use crate::report::{Problem, ProblemCode};
use crate::token::command::CommandFailure;
use crate::token::{TOKEN_VAR, TokenError, TokenSource};

fn problem(code: ProblemCode, title: &str, fix: String, setting: Option<&str>) -> Problem {
    Problem {
        code,
        title: title.to_owned(),
        fix,
        setting: setting.map(str::to_owned),
        project: None,
    }
}

/// A problem in the config file.
pub fn config(error: &ConfigError) -> Problem {
    let (code, title) = match error.kind {
        ConfigErrorKind::NotFound => (ProblemCode::ConfigMissing, "No config file"),
        ConfigErrorKind::Unreadable => {
            (ProblemCode::ConfigInvalid, "The config file cannot be read")
        }
        ConfigErrorKind::Invalid => (ProblemCode::ConfigInvalid, "The config file has a problem"),
    };
    problem(code, title, error.fix.clone(), error.setting.as_deref())
}

/// A problem with `JIRA_API_BASE`.
pub fn endpoint(error: EndpointError) -> Problem {
    let fix = match error {
        EndpointError::Empty => {
            "Unset JIRA_API_BASE, or give it an address such as http://127.0.0.1:8080."
        }
        EndpointError::Invalid => {
            "Set JIRA_API_BASE to an address such as http://127.0.0.1:8080, or unset it."
        }
        EndpointError::NotLoopback => {
            "Set JIRA_API_BASE to a loopback address such as http://127.0.0.1:8080, or unset it. \
             It is for tests only."
        }
    };
    problem(
        ProblemCode::ConfigInvalid,
        "JIRA_API_BASE cannot be used",
        fix.to_owned(),
        Some(API_BASE_VAR),
    )
}

/// A problem with the config folder.
pub fn folder(error: &FolderError) -> Problem {
    problem(
        ProblemCode::ConfigInvalid,
        "The config folder cannot be used",
        format!("Fix the config folder. {error}."),
        Some(Kind::Config.var()),
    )
}

fn source_setting(source: TokenSource) -> &'static str {
    match source {
        TokenSource::Env => TOKEN_VAR,
        TokenSource::Command => "token_command",
        TokenSource::File => credentials::FILE_NAME,
    }
}

/// `path` as one word for a shell: in single quotes, and a single quote inside becomes `'\''`.
/// The config folder is usually `.../Application Support/...`, which has a space.
pub fn shell_quote(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "'\\''"))
}

/// A problem with `credentials.json`. `dir` is the config folder. The text shows our own file
/// name and the folder path, as the config errors do, never anything from the file.
pub fn credentials_problem(failure: CredentialsFailure, dir: &Path) -> Problem {
    let file = dir.join(credentials::FILE_NAME);
    let (path, folder) = (shell_quote(&file), shell_quote(dir));
    let (title, fix) = match failure {
        CredentialsFailure::Unreadable => (
            "credentials.json cannot be read",
            format!("Make {path} a file that you can read, and check the disk."),
        ),
        CredentialsFailure::Symlink => (
            "credentials.json is a symbolic link",
            format!(
                "Replace the link {path} with a real file. proji does not follow a link to a token file."
            ),
        ),
        CredentialsFailure::NotRegular => (
            "credentials.json is not a regular file",
            format!("Remove {path} and create a regular file with that name."),
        ),
        CredentialsFailure::WrongOwner => (
            "credentials.json belongs to another user",
            format!("Remove {path} and create it again as the user who runs proji."),
        ),
        CredentialsFailure::Links => (
            "credentials.json has more than one hard link",
            format!(
                "Remove {path}. Run `touch {path}`, then `chmod 600 {path}`, and only then put \
                 your site, email and token in it."
            ),
        ),
        CredentialsFailure::Permissions => (
            "credentials.json is not private",
            format!(
                "Run `chmod 600 {path}` so that only you can read it. If other people use this \
                 Mac, also replace the token in Jira."
            ),
        ),
        CredentialsFailure::TooLarge => (
            "credentials.json is too large",
            format!(
                "Keep only site, email and token in {path}. It may be at most {} KiB.",
                credentials::MAX_FILE_BYTES / 1024
            ),
        ),
        CredentialsFailure::FolderLink => (
            "The config folder is a link",
            format!("Make {folder} a real folder. proji does not follow a link to it."),
        ),
        CredentialsFailure::FolderOwner => (
            "The config folder belongs to another user",
            format!(
                "Use a config folder that you own, or move credentials.json into one: {folder}."
            ),
        ),
        CredentialsFailure::FolderWritable => (
            "Other users can change the config folder",
            format!("Run `chmod go-w {folder}` so that only you can change it."),
        ),
        CredentialsFailure::Format => (
            "credentials.json has a problem",
            format!(
                "Make {path} one JSON object with exactly three text fields, site, email and token. \
                 No other, repeated or missing key, and nothing after the object."
            ),
        ),
        CredentialsFailure::Placeholder => (
            "credentials.json holds the example token",
            format!("Replace the example text in `token` in {path} with your Jira API token."),
        ),
        CredentialsFailure::SiteDiffers => (
            "credentials.json is for another site",
            format!(
                "First check that `site` in config.toml is your Jira site. If it is, put the token \
                 for that site and the same `site` in {path}. proji never sends this token to \
                 another site."
            ),
        ),
        CredentialsFailure::EmailDiffers => (
            "credentials.json is for another email",
            format!(
                "Make `email` in {path} exactly the same as `email` in config.toml, with the same \
                 letters."
            ),
        ),
    };
    problem(
        ProblemCode::TokenSourceFailed,
        title,
        fix,
        Some(credentials::FILE_NAME),
    )
}

/// The text for "no token", with the other ways to give one. `dir` is the config folder.
fn no_token_fix(dir: &Path) -> String {
    let path = shell_quote(&dir.join(credentials::FILE_NAME));
    format!(
        "Set JIRA_API_TOKEN, add `token_command` to config.toml, or use credentials.json. To use \
         the file, run `touch {path}`, then `chmod 600 {path}`. Only then put your token in it, \
         with the same site and email as config.toml, as in \
         {{\"site\": \"https://example.atlassian.net\", \"email\": \"you@example.com\", \
         \"token\": \"{}\"}}. The token is stored as plain text.",
        credentials::PLACEHOLDER
    )
}

/// A problem finding the token. `dir` is the config folder.
pub fn token(error: TokenError, dir: &Path) -> Problem {
    match error {
        TokenError::NoToken { local_only: true } => problem(
            ProblemCode::NoToken,
            "No token",
            "Set JIRA_API_TOKEN. A test server is in use, so no other token source is read."
                .to_owned(),
            Some(TOKEN_VAR),
        ),
        TokenError::NoToken { local_only: false } => problem(
            ProblemCode::NoToken,
            "No token",
            no_token_fix(dir),
            Some("token"),
        ),
        TokenError::Empty(source) => problem(
            ProblemCode::TokenSourceFailed,
            "The token is empty",
            match source {
                TokenSource::Env => "Set JIRA_API_TOKEN to your token, or unset it.",
                TokenSource::Command => "Fix `token_command`: it printed no token.",
                TokenSource::File => "Put your token in `token` in credentials.json.",
            }
            .to_owned(),
            Some(source_setting(source)),
        ),
        TokenError::Invalid(source) => problem(
            ProblemCode::TokenSourceFailed,
            "The token has a line break or control character",
            match source {
                TokenSource::Env => {
                    "Set JIRA_API_TOKEN to the token alone, with no line break inside."
                }
                TokenSource::Command => "Make `token_command` print only the token.",
                TokenSource::File => {
                    "Put the token alone in `token` in credentials.json, with no line break inside."
                }
            }
            .to_owned(),
            Some(source_setting(source)),
        ),
        TokenError::Command(failure) => problem(
            ProblemCode::TokenSourceFailed,
            "`token_command` failed",
            match failure {
                CommandFailure::Start => {
                    "Check that the program in `token_command` exists and can run."
                }
                CommandFailure::Timeout => {
                    "Make `token_command` finish faster. It was stopped at its time limit."
                }
                CommandFailure::TooMuchOutput => {
                    "Make `token_command` print only the token. It printed too much."
                }
                CommandFailure::Exit => "Fix `token_command`: it ended with an error.",
                CommandFailure::NotText => "Make `token_command` print the token as plain text.",
            }
            .to_owned(),
            Some("token_command"),
        ),
        TokenError::File(failure) => credentials_problem(failure, dir),
    }
}

/// What a failed request was about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope<'a> {
    /// The account check (`/myself`).
    Account,
    /// One project.
    Project(&'a str),
    /// The field list for the start date field.
    StartField,
}

/// A problem from a failed request.
pub fn api(error: ApiError, scope: Scope<'_>) -> Problem {
    let wrong_site = |scope: Scope<'_>| match scope {
        Scope::StartField => "start_date_field",
        _ => "site",
    };
    let mut found = match error {
        ApiError::Unauthorized => problem(
            ProblemCode::Unauthorized,
            "Jira does not accept the token",
            "Check `email` in the config file, and make a new token for that account.".to_owned(),
            Some("token"),
        ),
        ApiError::Forbidden => match scope {
            Scope::Project(_) => problem(
                ProblemCode::Forbidden,
                "No access to the project",
                "Ask a Jira admin to give this account the Browse Projects permission for it."
                    .to_owned(),
                Some("projects"),
            ),
            _ => problem(
                ProblemCode::Forbidden,
                "Jira refuses this account",
                "Ask a Jira admin to allow this account to use the API.".to_owned(),
                Some(if scope == Scope::StartField {
                    "start_date_field"
                } else {
                    "email"
                }),
            ),
        },
        ApiError::NotFound => match scope {
            Scope::Project(key) => problem(
                ProblemCode::ProjectNotFound,
                "Project not found",
                format!(
                    "Check the key {key} in `projects`, and that this account can see the project."
                ),
                Some("projects"),
            ),
            _ => problem(
                ProblemCode::UnexpectedReply,
                "Jira gave an unexpected answer",
                "Check that `site` is your Jira Cloud address.".to_owned(),
                Some(wrong_site(scope)),
            ),
        },
        ApiError::RateLimited { .. } | ApiError::Held | ApiError::Status(429) => {
            crate::sync::problem::rate_limited(None)
        }
        ApiError::Status(status) => problem(
            ProblemCode::UnexpectedReply,
            "Jira gave an unexpected answer",
            format!(
                "Jira answered with status {status}. Check that `site` is your Jira Cloud address, then try again."
            ),
            Some(wrong_site(scope)),
        ),
        ApiError::Timeout => problem(
            ProblemCode::Timeout,
            "Jira did not answer in time",
            "Check your network and `site`, then check again.".to_owned(),
            Some("site"),
        ),
        ApiError::Network => problem(
            ProblemCode::NoNetwork,
            "Jira cannot be reached",
            "Check your network connection and `site`, then check again.".to_owned(),
            Some("site"),
        ),
        ApiError::BadReply => problem(
            ProblemCode::UnexpectedReply,
            "Jira sent an answer that proji does not understand",
            "Check that `site` is your Jira Cloud address. If it is, report this as a bug."
                .to_owned(),
            Some(wrong_site(scope)),
        ),
        ApiError::ClientBuild => problem(
            ProblemCode::UnexpectedReply,
            "The network client could not start",
            "Restart proji. If this stays, report it as a bug.".to_owned(),
            None,
        ),
    };
    if let Scope::Project(key) = scope {
        found.project = Some(key.to_owned());
    }
    found
}

/// A problem with the start date field, from the field list.
pub fn start_field(check: &StartFieldCheck) -> Option<Problem> {
    match check {
        StartFieldCheck::Ok { .. } => None,
        StartFieldCheck::Missing => Some(problem(
            ProblemCode::StartFieldMissing,
            "Start date field not found",
            "Jira has no field with that ID. Set `start_date_field` to the ID of a date field, or \
             remove it."
                .to_owned(),
            Some("start_date_field"),
        )),
        StartFieldCheck::WrongType { .. } => Some(problem(
            ProblemCode::StartFieldWrongType,
            "Start date field is not a date",
            "Choose a field that holds a date with no time, or remove `start_date_field`."
                .to_owned(),
            Some("start_date_field"),
        )),
    }
}
