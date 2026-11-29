//! One onboarding attempt: the typed site and email, the token (held in Rust), the connection,
//! the project list and the choice.
//!
//! # The token
//!
//! TSX passes the token in once, when the person presses Connect ([`Session::connect`]), and then
//! clears its own signal. The token is kept here as a [`Secret`], so that a second try after an
//! error needs no retyping. Rust never sends it back. It leaves this struct only in the
//! `Authorization` header of a request to the confirmed address, and, at the end, in the bytes of
//! `credentials.json`. [`Session::close`] (also called when the session is dropped) forgets it and
//! stops the requests that run.
//!
//! # Old results
//!
//! Every connect takes a new attempt number. A result that comes back after a newer attempt, or
//! after a close, is marked `stale`: TSX ignores it, and it changes nothing here. A connection is
//! valid only for the address and email that it was made with. If the person changes the site
//! or the email afterwards, every later call says "connect again".

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use nsh_core::prelude::background;

use crate::api::{ApiError, Client, Timeouts};
use crate::config::{self, MAX_PROJECTS, is_valid_email};
use crate::credentials::PLACEHOLDER;
use crate::endpoint::{self, API_BASE_VAR};
use crate::folders::{self, Kind};
use crate::problem;
use crate::report::{Problem, ProblemCode};
use crate::secret::Secret;

use super::projects::{self, Listed, MAX_PAGES, PAGE_SIZE};
use super::save::Inspection;
use super::site::{self, Resolved, SiteError};
use super::view::{ConnectResult, FormCheck, ProjectRow, ProjectsView, SiteView};

/// How the session reads the environment. Tests pass their own.
pub type EnvFn = Arc<dyn Fn(&str) -> Option<OsString> + Send + Sync>;

/// The most rows that a project view returns.
const MAX_ROWS: usize = 200;

pub(super) struct Conn {
    pub(super) address: String,
    pub(super) email: String,
}

/// What `review` found and what `save` will write. The identities in it are what the person
/// agreed to replace.
pub(super) struct Snapshot {
    /// `None` in a test (local) run: no file is looked at.
    pub(super) inspection: Option<Inspection>,
    pub(super) plan: super::review::Plan,
}

pub(super) struct Inner {
    pub(super) attempt: u64,
    pub(super) closed: bool,
    pub(super) held: Option<Secret>,
    pub(super) conn: Option<Conn>,
    pub(super) listed: Option<Listed>,
    pub(super) selected: Vec<String>,
    pub(super) snapshot: Option<Snapshot>,
    pub(super) abort: Option<Box<dyn Fn() + Send>>,
}

/// One onboarding attempt.
pub struct Session {
    pub(super) inner: Mutex<Inner>,
    pub(super) env: EnvFn,
    pub(super) home: Option<PathBuf>,
    pub(super) timeouts: Timeouts,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.close();
    }
}

fn problem_of(code: ProblemCode, title: &str, fix: &str, setting: Option<&str>) -> Problem {
    Problem {
        code,
        title: title.to_owned(),
        fix: fix.to_owned(),
        setting: setting.map(str::to_owned),
        project: None,
    }
}

/// The text for a site that cannot be used. It never repeats what was typed.
pub fn site_error_text(error: SiteError) -> &'static str {
    match error {
        SiteError::Empty => "Enter your Jira site, such as your-company.",
        SiteError::NotHttps => {
            "Only https addresses work. Use your-company, or https://your-company.atlassian.net."
        }
        SiteError::BadName => {
            "Use letters, numbers and hyphens only, such as your-company or your-company.atlassian.net."
        }
        SiteError::BadAddress => {
            "Use only the site, such as https://your-company.atlassian.net: no user name, port, path or IP address."
        }
        SiteError::Reserved => {
            "That is an example address, not a real site. Use the name of your own company."
        }
    }
}

/// What the site field shows for what was typed. No request is made.
pub fn site_view(input: &str) -> SiteView {
    match site::resolve(input) {
        Ok(found) => SiteView {
            ok: true,
            text: format!("proji will use {}", found.address),
            notice: (!found.is_atlassian()).then(|| {
                "This is not an atlassian.net address. Go on only if your Jira Cloud site is really there."
                    .to_owned()
            }),
            address: Some(found.address),
        },
        Err(error) => SiteView {
            ok: false,
            address: None,
            text: site_error_text(error).to_owned(),
            notice: None,
        },
    }
}

fn email_error(email: &str) -> Option<&'static str> {
    let email = email.trim();
    if email.is_empty() {
        Some("Enter the email address of your Atlassian account.")
    } else if !is_valid_email(email) {
        Some("That does not look like an email address.")
    } else {
        None
    }
}

/// A token that is fit to send: no line break, not the example text, not empty.
pub(crate) fn token_problem(token: &str) -> Option<Problem> {
    let token = token.trim();
    let fix = if token.is_empty() {
        "Paste your API token."
    } else if token.chars().any(char::is_control) {
        "The token has a line break or another control character. Copy it again."
    } else if token.eq_ignore_ascii_case(PLACEHOLDER) {
        "That is the example text, not a token. Paste the token you created."
    } else {
        return None;
    };
    Some(problem_of(
        ProblemCode::TokenInvalid,
        "The token cannot be used",
        fix,
        Some("token"),
    ))
}

/// The problem for a failed sign-in.
pub fn connect_problem(error: ApiError, address: &str) -> Problem {
    use ApiError::*;
    match error {
        Unauthorized => problem_of(
            ProblemCode::Unauthorized,
            "Jira did not accept the email and token",
            "Check the email and the token. The token must come from “Create API token”, not “Create API token with scopes”: proji does not support those yet. A token also stops working when it expires. If you are not sure, create a new one and paste it again.",
            Some("token"),
        ),
        Forbidden => problem_of(
            ProblemCode::Forbidden,
            "Jira refused this account",
            "Ask a Jira admin to allow this account to use the API.",
            Some("email"),
        ),
        NotFound | Status(300..=399 | 404 | 410) => problem_of(
            ProblemCode::SiteNotFound,
            &format!("No Jira Cloud site answered at {address}"),
            "Check the site name. A Jira Cloud site looks like your-company.atlassian.net.",
            Some("site"),
        ),
        Timeout => problem_of(
            ProblemCode::Timeout,
            "Jira did not answer in time",
            "Check your network connection, then try again.",
            None,
        ),
        Network => problem_of(
            ProblemCode::NoNetwork,
            "Jira cannot be reached",
            "Check your network connection and the site name, then try again. A site name that does not exist looks like this too.",
            Some("site"),
        ),
        Status(_) | BadReply | ClientBuild | RateLimited { .. } | Held => problem_of(
            ProblemCode::UnexpectedReply,
            "Jira gave an unexpected answer",
            "Check that the site is a Jira Cloud address, then try again.",
            Some("site"),
        ),
    }
}

impl Session {
    /// Starts an attempt. `env` and `home` are how the session finds the config folder and checks
    /// for a test server.
    pub fn new(env: EnvFn, home: Option<PathBuf>, timeouts: Timeouts) -> Self {
        Self {
            inner: Mutex::new(Inner {
                attempt: 0,
                closed: false,
                held: None,
                conn: None,
                listed: None,
                selected: Vec::new(),
                snapshot: None,
                abort: None,
            }),
            env,
            home,
            timeouts,
        }
    }

    pub(super) fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The value of `JIRA_API_BASE`, if it is set: a test server replaces Jira.
    pub(super) fn api_base(&self) -> Option<String> {
        (self.env)(API_BASE_VAR).map(|value| value.to_string_lossy().into_owned())
    }

    /// True if a test server replaces Jira.
    pub fn is_local(&self) -> bool {
        (self.env)(API_BASE_VAR).is_some()
    }

    /// True if the session holds a token.
    pub fn token_held(&self) -> bool {
        self.lock().held.is_some()
    }

    /// Checks the first screen. It never sends anything.
    pub fn check_form(&self, site: &str, email: &str, token_entered: bool) -> FormCheck {
        let site_view = site_view(site);
        let email_error = email_error(email).map(str::to_owned);
        let token_error =
            (!token_entered && !self.token_held()).then(|| "Paste your API token.".to_owned());
        let blocked = if !site_view.ok {
            Some(site_view.text.clone())
        } else {
            email_error.clone().or_else(|| token_error.clone())
        };
        let ok = blocked.is_none();
        let confirm = match (&site_view.address, ok) {
            (Some(address), true) => Some(format!(
                "Your email and token will be sent to {address}, and to nowhere else."
            )),
            _ => None,
        };
        FormCheck {
            ok,
            site: site_view,
            email_error,
            token_error,
            blocked,
            confirm,
        }
    }

    /// Forgets the token and the connection, and stops the requests that run. Calling it again
    /// does nothing. Closing before the save changes no file.
    pub fn close(&self) {
        let abort = {
            let mut inner = self.lock();
            inner.closed = true;
            inner.attempt += 1;
            inner.held = None;
            inner.conn = None;
            inner.listed = None;
            inner.selected.clear();
            inner.snapshot = None;
            inner.abort.take()
        };
        if let Some(abort) = abort {
            abort();
        }
    }

    /// The endpoint for an address: the address itself, or the test server.
    fn endpoint_for(&self, address: &str) -> Result<endpoint::Endpoint, Problem> {
        endpoint::resolve(address, self.api_base().as_deref()).map_err(problem::endpoint)
    }

    /// Signs in with `/myself`. `token` is the typed token, or `None` to use the one that is held.
    pub async fn connect(
        self: &Arc<Self>,
        site: &str,
        email: &str,
        token: Option<String>,
    ) -> ConnectResult {
        let fail = |problem: Problem| ConnectResult {
            stale: false,
            ok: false,
            problem: Some(problem),
            welcome: None,
        };
        let resolved: Resolved = match site::resolve(site) {
            Ok(found) => found,
            Err(error) => {
                return fail(problem_of(
                    ProblemCode::SiteInvalid,
                    "The site cannot be used",
                    site_error_text(error),
                    Some("site"),
                ));
            }
        };
        let email = email.trim().to_owned();
        if let Some(text) = email_error(&email) {
            return fail(problem_of(
                ProblemCode::EmailInvalid,
                "The email cannot be used",
                text,
                Some("email"),
            ));
        }
        let endpoint = match self.endpoint_for(&resolved.address) {
            Ok(endpoint) => endpoint,
            Err(problem) => return fail(problem),
        };
        let (mine, secret) = {
            let mut inner = self.lock();
            if inner.closed {
                return ConnectResult {
                    stale: true,
                    ok: false,
                    problem: None,
                    welcome: None,
                };
            }
            match token.as_deref() {
                Some(text) => {
                    if let Some(problem) = token_problem(text) {
                        return fail(problem);
                    }
                    inner.held = Some(Secret::new(text.trim().to_owned()));
                }
                None if inner.held.is_none() => {
                    return fail(token_problem("").unwrap_or_else(|| {
                        problem_of(
                            ProblemCode::TokenInvalid,
                            "No token",
                            "Paste your API token.",
                            None,
                        )
                    }));
                }
                None => {}
            }
            inner.attempt += 1;
            inner.conn = None;
            inner.listed = None;
            inner.selected.clear();
            inner.snapshot = None;
            if let Some(abort) = inner.abort.take() {
                abort();
            }
            (inner.attempt, inner.held.clone())
        };
        let Some(secret) = secret else {
            return fail(problem_of(
                ProblemCode::TokenInvalid,
                "No token",
                "Paste your API token.",
                None,
            ));
        };
        let client = match Client::new(endpoint, email.clone(), secret, self.timeouts) {
            Ok(client) => client,
            Err(error) => return fail(connect_problem(error, &resolved.address)),
        };
        let handle = background(async move { client.myself().await });
        let abort = handle.abort_handle();
        self.lock().abort = Some(Box::new(move || abort.abort()));
        let answer = handle.await;
        let mut inner = self.lock();
        if inner.closed || inner.attempt != mine {
            return ConnectResult {
                stale: true,
                ok: false,
                problem: None,
                welcome: None,
            };
        }
        inner.abort = None;
        match answer {
            Ok(Ok(account)) => {
                inner.conn = Some(Conn {
                    address: resolved.address,
                    email,
                });
                let name = account.display_name.filter(|name| !name.is_empty());
                ConnectResult {
                    stale: false,
                    ok: true,
                    problem: None,
                    welcome: Some(match name {
                        Some(name) => format!("Signed in as {name}."),
                        None => "Signed in.".to_owned(),
                    }),
                }
            }
            Ok(Err(error)) => fail(connect_problem(error, &resolved.address)),
            // The task was stopped: a close or a newer attempt.
            Err(_) => ConnectResult {
                stale: true,
                ok: false,
                problem: None,
                welcome: None,
            },
        }
    }

    /// The connection, if it was made for exactly this site and email.
    pub(super) fn connection_for(
        &self,
        site: &str,
        email: &str,
    ) -> Result<(String, String, u64), Problem> {
        let not_connected = || {
            problem_of(
                ProblemCode::NotConnected,
                "Connect again",
                "The site or the email changed after proji signed in, or the sign-in is not done. Go back and press Connect.",
                None,
            )
        };
        let inner = self.lock();
        let (Some(conn), Ok(resolved)) = (&inner.conn, site::resolve(site)) else {
            return Err(not_connected());
        };
        if conn.address != resolved.address || conn.email != email.trim() {
            return Err(not_connected());
        }
        Ok((conn.address.clone(), conn.email.clone(), inner.attempt))
    }

    /// Reads the project list, and returns it with `filter` applied.
    pub async fn load_projects(
        self: &Arc<Self>,
        site: &str,
        email: &str,
        filter: &str,
    ) -> ProjectsView {
        let (address, email, mine) = match self.connection_for(site, email) {
            Ok(found) => found,
            Err(problem) => return failed_view(problem),
        };
        let (endpoint, secret) = match (self.endpoint_for(&address), self.lock().held.clone()) {
            (Ok(endpoint), Some(secret)) => (endpoint, secret),
            (Err(problem), _) => return failed_view(problem),
            (_, None) => return stale_view(),
        };
        let client = match Client::new(endpoint, email, secret, self.timeouts) {
            Ok(client) => client,
            Err(error) => return failed_view(connect_problem(error, &address)),
        };
        let handle = background(async move { projects::list(&client).await });
        let abort = handle.abort_handle();
        self.lock().abort = Some(Box::new(move || abort.abort()));
        let answer = handle.await;
        let preselect = self.configured_projects(&address);
        {
            let mut inner = self.lock();
            if inner.closed || inner.attempt != mine {
                return stale_view();
            }
            inner.abort = None;
            match answer {
                Ok(Ok(listed)) => {
                    inner.selected = preselect
                        .into_iter()
                        .filter(|key| listed.projects.iter().any(|project| &project.key == key))
                        .take(MAX_PROJECTS)
                        .collect();
                    inner.listed = Some(listed);
                }
                Ok(Err(error)) => return failed_view(connect_problem(error, &address)),
                Err(_) => return stale_view(),
            }
        }
        self.projects_view(filter)
    }

    /// The projects of a real `config.toml` for the same site, to select from the start. It is
    /// read in a test run too (it holds no secret), and ignored if it is not valid.
    fn configured_projects(&self, address: &str) -> Vec<String> {
        let Ok(located) = folders::locate(Kind::Config, &*self.env, self.home.as_deref()) else {
            return Vec::new();
        };
        match config::load(&located.path, self.is_local()) {
            Ok(found) if found.site == address => found.projects,
            _ => Vec::new(),
        }
    }

    /// The list as it shows now: the rows that match `filter` (Rust filters), the selection, and
    /// every line of text.
    pub fn projects_view(&self, filter: &str) -> ProjectsView {
        let inner = self.lock();
        let Some(listed) = &inner.listed else {
            return stale_view();
        };
        let needle = filter.trim().to_lowercase();
        let matching: Vec<&projects::Project> = listed
            .projects
            .iter()
            .filter(|project| {
                needle.is_empty()
                    || project.key.to_lowercase().contains(&needle)
                    || project.name.to_lowercase().contains(&needle)
            })
            .collect();
        let rows: Vec<ProjectRow> = matching
            .iter()
            .take(MAX_ROWS)
            .map(|project| ProjectRow {
                key: project.key.clone(),
                name: project.name.clone(),
                title: if project.name.is_empty() {
                    project.key.clone()
                } else {
                    format!("{} ({})", project.name, project.key)
                },
                selected: inner.selected.contains(&project.key),
            })
            .collect();
        let total = listed.projects.len();
        let mut summary = if needle.is_empty() {
            plural(total, "project")
        } else {
            format!("{} of {} match", matching.len(), plural(total, "project"))
        };
        if matching.len() > MAX_ROWS {
            summary.push_str(&format!(
                ". Showing the first {MAX_ROWS}: type to narrow the list"
            ));
        }
        if listed.truncated {
            summary.push_str(&format!(
                ". The list was cut off after {} projects, so some are missing",
                MAX_PAGES * PAGE_SIZE
            ));
        }
        if listed.skipped > 0 {
            summary.push_str(&format!(
                ". {} left out because proji cannot use their keys",
                plural(listed.skipped, "project")
            ));
        }
        summary.push('.');
        let count = inner.selected.len();
        let selected_text = match count {
            0 => "No project selected".to_owned(),
            n if n >= MAX_PROJECTS => format!("{n} selected, the most proji allows"),
            n => format!("{n} selected"),
        };
        let empty = if total == 0 {
            Some("This account can see no projects. Ask a Jira admin to add you to a project, then start again.".to_owned())
        } else if rows.is_empty() {
            Some("No project matches the filter.".to_owned())
        } else {
            None
        };
        ProjectsView {
            stale: false,
            ok: true,
            problem: None,
            rows,
            summary,
            selected_text,
            selected_count: u32::try_from(count).unwrap_or(u32::MAX),
            can_continue: count > 0,
            empty,
            blocked: (count == 0).then(|| "Select at least one project.".to_owned()),
        }
    }

    /// Selects or deselects a project, and returns the list. At most [`MAX_PROJECTS`].
    pub fn toggle_project(&self, key: &str, filter: &str) -> ProjectsView {
        {
            let mut inner = self.lock();
            let known = inner
                .listed
                .as_ref()
                .is_some_and(|listed| listed.projects.iter().any(|project| project.key == key));
            if known {
                if let Some(at) = inner.selected.iter().position(|chosen| chosen == key) {
                    inner.selected.remove(at);
                } else if inner.selected.len() < MAX_PROJECTS {
                    inner.selected.push(key.to_owned());
                }
                // The review is out of date once the choice changed.
                inner.snapshot = None;
            }
        }
        self.projects_view(filter)
    }
}

fn plural(count: usize, word: &str) -> String {
    if count == 1 {
        format!("1 {word}")
    } else {
        format!("{count} {word}s")
    }
}

fn empty_view() -> ProjectsView {
    ProjectsView {
        stale: false,
        ok: false,
        problem: None,
        rows: Vec::new(),
        summary: String::new(),
        selected_text: String::new(),
        selected_count: 0,
        can_continue: false,
        empty: None,
        blocked: None,
    }
}

fn stale_view() -> ProjectsView {
    ProjectsView {
        stale: true,
        ..empty_view()
    }
}

fn failed_view(problem: Problem) -> ProjectsView {
    ProjectsView {
        problem: Some(problem),
        ..empty_view()
    }
}
