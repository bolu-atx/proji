//! Settings (story 6.3): look at the connection, change the projects, the start date field and the
//! period of closed issues, replace the token, and disconnect. Rust owns every check, rule, file
//! operation and sentence. TSX draws what comes back and passes input in.
//!
//! The calls are methods of `library::Session` (so a test that replaces `Library.open` replaces
//! them all, and none can reach a real file by accident). Each one is a thin wrapper over a function
//! of this module that takes a [`Ctx`] (the environment, the home folder, the time limits), so a
//! Rust test runs it on temporary folders and a fake server.
//!
//! - [`read`]: what is set now. Reads the files, makes no request.
//! - [`choices`]: the projects and fields of the site (a request, only because a person asked).
//! - [`review`]: checks a change of settings with Jira, and says what will change.
//! - [`save`]: writes the reviewed settings (only `config.toml`) in one safe step, or the reviewed
//!   token (only `credentials.json`).
//! - [`disconnect`]: removes the connection, in an order that is safe at every stop.
//! - [`real`]: the permission for changes on a real site (story 8.6).
//!
//! A held review (and a held token, until it is saved or forgotten) lives in [`hold::Hold`].

pub mod choices;
pub mod disconnect;
pub mod hold;
pub mod read;
pub mod real;
pub mod remove;
pub mod review;
pub mod save;
pub mod session;
pub mod text;
pub mod token;
pub mod unsent;
pub mod view;

#[cfg(test)]
#[path = "settings/disconnect_tests.rs"]
mod disconnect_tests;
#[cfg(test)]
#[path = "settings/tests.rs"]
mod tests;
#[cfg(test)]
#[path = "settings/token_tests.rs"]
mod token_tests;
#[cfg(test)]
#[path = "settings/unsent_tests.rs"]
mod unsent_tests;

use std::path::PathBuf;

use crate::api::Timeouts;
use crate::endpoint::API_BASE_VAR;
use crate::folders::{self, Kind, Located};
use crate::problem;
use crate::report::Problem;
use crate::sync::open::SharedEnv;

/// How a call finds the environment, the home folder and the time limits.
#[derive(Clone)]
pub struct Ctx {
    /// Reads an environment variable.
    pub env: SharedEnv,
    /// The home folder.
    pub home: Option<PathBuf>,
    /// The limits of a request.
    pub timeouts: Timeouts,
}

impl Ctx {
    /// The real environment. In a Rust unit test it refuses to run unless both folders are set by
    /// a variable (a test uses its own temporary folders, never the user's).
    pub fn system() -> Self {
        let env: SharedEnv = std::sync::Arc::new(|name| std::env::var_os(name));
        #[cfg(test)]
        assert!(
            env(folders::CONFIG_VAR).is_some() && env(folders::DATA_VAR).is_some(),
            "a test must set PROJI_CONFIG_DIR and PROJI_DATA_DIR to its own folders"
        );
        let timeouts = Timeouts::from_env(&*env);
        Self {
            env,
            home: std::env::home_dir(),
            timeouts,
        }
    }

    /// True if a test server replaces Jira (`JIRA_API_BASE`).
    pub fn is_local(&self) -> bool {
        (self.env)(API_BASE_VAR).is_some()
    }

    /// The config folder.
    pub fn config_folder(&self) -> Result<Located, Problem> {
        folders::locate(Kind::Config, &*self.env, self.home.as_deref())
            .map_err(|error| problem::folder(&error))
    }

    /// The data folder.
    pub fn data_folder(&self) -> Result<Located, Problem> {
        folders::locate(Kind::Data, &*self.env, self.home.as_deref())
            .map_err(|error| problem::folder(&error))
    }
}

/// A `Problem` with the common fields.
pub(crate) fn problem_of(
    code: crate::report::ProblemCode,
    title: &str,
    fix: impl Into<String>,
    setting: Option<&str>,
) -> Problem {
    Problem {
        code,
        title: title.to_owned(),
        fix: fix.into(),
        setting: setting.map(str::to_owned),
        project: None,
    }
}

/// Loads the settings and the token and builds a client, as every sync does (`check::prepare`).
/// It may run `token_command` or read `credentials.json`: call it only for a check that needs the
/// token. Blocking.
pub(crate) fn prepare(ctx: &Ctx) -> Result<crate::check::Prepared, Problem> {
    crate::check::prepare(&crate::check::Inputs {
        env: &*ctx.env,
        home: ctx.home.as_deref(),
        limits: Default::default(),
        timeouts: ctx.timeouts,
    })
    .map_err(|failure| failure.problem)
}

/// The text of a call that stopped before it finished.
pub(crate) fn stopped<E>(_: E) -> String {
    "the task stopped before it finished".to_owned()
}
