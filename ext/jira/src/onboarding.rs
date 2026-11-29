//! First-run onboarding: **built, but not connected to the app yet.**
//!
//! `Onboarding.status()` says whether to show it. `Onboarding.open()` returns an
//! [`OnboardingSession`] that holds one attempt. The TSX screen (`src/onboarding/`) draws what
//! this module returns and passes the person's input in. Every check, every text and every
//! link is here. See `docs/architecture.md`, "Onboarding".

pub mod projects;
pub mod review;
pub mod save;
pub mod session;
pub mod site;
pub mod status;
pub mod text;
pub mod view;

use std::sync::Arc;

#[cfg(test)]
#[path = "onboarding/save_steps_tests.rs"]
mod save_steps_tests;
#[cfg(test)]
#[path = "onboarding/save_tests.rs"]
mod save_tests;
#[cfg(test)]
#[path = "onboarding/test_session.rs"]
mod test_session;

use nsh_core::prelude::*;

use crate::api::Timeouts;
use session::Session;
use view::{
    ConnectResult, FormCheck, OnboardingCopy, ProjectsView, ReviewState, SaveResult, SiteView,
    Status,
};

/// First-run onboarding.
#[module]
pub struct Onboarding;

fn stopped<E>(_: E) -> String {
    "onboarding stopped before it finished".to_owned()
}

#[module]
impl Onboarding {
    /// Says whether to show onboarding, and why. It reads the settings and uses no network. It
    /// does not run `token_command`. It opens `credentials.json` only when no higher token source
    /// is set and no test server is in use.
    pub async fn status() -> Result<Status, String> {
        blocking(|| {
            let home = std::env::home_dir();
            status::decide(&|name| std::env::var_os(name), home.as_deref())
        })
        .await
        .map_err(stopped)
    }

    /// The fixed texts of the screens, and the two links that the screen may open.
    pub fn copy() -> OnboardingCopy {
        text::copy()
    }

    /// Starts one attempt. Close it, or let it go, to forget the token and stop its requests.
    pub fn open() -> OnboardingSession {
        let env: session::EnvFn = Arc::new(|name| std::env::var_os(name));
        let timeouts = Timeouts::from_env(&|name| std::env::var_os(name));
        OnboardingSession {
            core: Arc::new(Session::new(env, std::env::home_dir(), timeouts)),
        }
    }
}

/// One onboarding attempt. It holds the token that was typed, in Rust only.
#[class]
pub struct OnboardingSession {
    core: Arc<Session>,
}

impl Drop for OnboardingSession {
    fn drop(&mut self) {
        self.core.close();
    }
}

#[class]
impl OnboardingSession {
    /// What the site field shows for what was typed: the address proji will use, or what is wrong.
    pub fn preview_site(&self, site: String) -> SiteView {
        session::site_view(&site)
    }

    /// Checks the first screen. Nothing is sent.
    pub fn check_form(&self, site: String, email: String, token_entered: bool) -> FormCheck {
        self.core.check_form(&site, &email, token_entered)
    }

    /// True if a token is held. Then the token field may stay empty.
    pub fn token_held(&self) -> bool {
        self.core.token_held()
    }

    /// Signs in with the confirmed address. `token` is the typed token, passed in once: leave it
    /// out to use the token that is held. A result with `stale` true is out of date.
    pub async fn connect(
        this: Instance<Self>,
        site: String,
        email: String,
        token: Option<String>,
    ) -> Result<ConnectResult, String> {
        let core = this.with(|me| me.core.clone());
        Ok(core.connect(&site, &email, token).await)
    }

    /// Reads the projects that the account can see, and returns them with `filter` applied.
    pub async fn load_projects(
        this: Instance<Self>,
        site: String,
        email: String,
        filter: String,
    ) -> Result<ProjectsView, String> {
        let core = this.with(|me| me.core.clone());
        Ok(core.load_projects(&site, &email, &filter).await)
    }

    /// The project list with `filter` applied.
    pub fn projects_view(&self, filter: String) -> ProjectsView {
        self.core.projects_view(&filter)
    }

    /// Selects or deselects a project. Returns the list.
    pub fn toggle_project(&self, key: String, filter: String) -> ProjectsView {
        self.core.toggle_project(&key, &filter)
    }

    /// Shows what will be written. It reads the two files (not in a test run).
    pub async fn review(
        this: Instance<Self>,
        site: String,
        email: String,
    ) -> Result<ReviewState, String> {
        let core = this.with(|me| me.core.clone());
        blocking(move || core.review(&site, &email))
            .await
            .map_err(stopped)
    }

    /// Writes the files. `confirmed` is the yes to replacing real files. When the save works, the
    /// token is forgotten.
    pub async fn save(
        this: Instance<Self>,
        site: String,
        email: String,
        confirmed: bool,
    ) -> Result<SaveResult, String> {
        let core = this.with(|me| me.core.clone());
        blocking(move || core.save(&site, &email, confirmed))
            .await
            .map_err(stopped)
    }

    /// Forgets the token and stops the requests. Closing before the save changes no file.
    pub fn close(&self) {
        self.core.close();
    }
}
