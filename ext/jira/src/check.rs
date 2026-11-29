//! The setup check: load the settings and the token, then check the account,
//! each project and the start date field against Jira.
//!
//! [`prepare`] does blocking work (files, `token_command`, the keychain) and
//! must run in `blocking(...)`. [`run`] does the network work and runs in
//! `background(...)`. Each problem is data in the [`Report`]. One bad project
//! never hides the result of another.

use std::ffi::OsString;
use std::path::Path;

use nsh_core::prelude::background;

use crate::api::{ApiError, Client, Timeouts};
use crate::config::{self, Config};
use crate::endpoint::{self, API_BASE_VAR};
use crate::fields::check_start_field;
use crate::folders::{self, Kind};
use crate::keychain::{self, Keychain};
use crate::problem::{self, Scope};
use crate::report::{AccountReport, CheckState, Problem, ProjectReport, Report, StartFieldReport};
use crate::token::command::Limits;
use crate::token::{self, TOKEN_VAR, TokenError, TokenSource};

/// The most project requests that run at the same time.
pub const MAX_AT_ONCE: usize = 4;

async fn finish<T, E>(task: Option<T>) -> Result<crate::account::ProjectInfo, ApiError>
where
    T: std::future::Future<Output = Result<Result<crate::account::ProjectInfo, ApiError>, E>>,
{
    match task {
        Some(task) => task.await.unwrap_or(Err(ApiError::ClientBuild)),
        None => Err(ApiError::ClientBuild),
    }
}

/// What [`prepare`] reads. The caller passes the environment in, so tests do
/// not change the process environment.
pub struct Inputs<'a> {
    /// Reads an environment variable.
    pub env: folders::Env<'a>,
    /// The home folder.
    pub home: Option<&'a Path>,
    /// The keychain. Tests pass a fake.
    pub keychain: &'a dyn Keychain,
    /// Limits for `token_command`.
    pub limits: Limits,
    /// Time limits for requests.
    pub timeouts: Timeouts,
}

/// Everything the network check needs.
///
/// `Debug` shows no setting values and no token.
pub struct Prepared {
    /// The checked settings.
    pub config: Config,
    /// A client that holds the token.
    pub client: Client,
    /// Where the token came from.
    pub source: TokenSource,
}

impl std::fmt::Debug for Prepared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Prepared")
            .field("config", &self.config)
            .field("client", &self.client)
            .field("source", &self.source)
            .finish()
    }
}

/// Why the check could not start. The problem is the first one found.
///
/// `Debug` shows the problem and the settings without `token_command`.
pub struct Failure {
    /// The problem.
    pub problem: Problem,
    /// The settings, if they were read.
    pub config: Option<Config>,
}

impl std::fmt::Debug for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Failure")
            .field("problem", &self.problem)
            .field("config", &self.config)
            .finish()
    }
}

fn host_of(site: &str) -> Option<String> {
    reqwest::Url::parse(site)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
}

fn plural(count: usize, word: &str) -> String {
    if count == 1 {
        format!("1 {word}")
    } else {
        format!("{count} {word}s")
    }
}

impl Failure {
    /// The report for a check that could not start. Every project and the
    /// start field are "not checked".
    pub fn into_report(self) -> Report {
        let config = self.config;
        let projects = config
            .iter()
            .flat_map(|config| config.projects.iter())
            .map(|key| not_checked_project(key))
            .collect();
        let start_field = config
            .as_ref()
            .and_then(|config| config.start_date_field.clone())
            .map(|id| StartFieldReport {
                id,
                name: None,
                state: CheckState::NotChecked,
                problem: None,
            });
        Report {
            ok: false,
            summary: format!("Setup is not complete. {}", self.problem.title),
            site: config.as_ref().and_then(|config| host_of(&config.site)),
            email: config.as_ref().map(|config| config.email.clone()),
            token_source: None,
            account: None,
            projects,
            start_field,
            problems: vec![self.problem],
        }
    }
}

fn not_checked_project(key: &str) -> ProjectReport {
    ProjectReport {
        key: key.to_owned(),
        id: None,
        name: None,
        state: CheckState::NotChecked,
        problem: None,
    }
}

fn fail(problem: Problem, config: Option<Config>) -> Box<Failure> {
    Box::new(Failure { problem, config })
}

/// Loads the settings and the token and builds the client. Blocking: it reads
/// a file, and may run `token_command` or read the keychain.
pub fn prepare(inputs: &Inputs<'_>) -> Result<Prepared, Box<Failure>> {
    let api_base = match (inputs.env)(API_BASE_VAR) {
        None => None,
        Some(value) => match value.to_str() {
            Some(text) => Some(text.to_owned()),
            None => {
                return Err(fail(
                    problem::endpoint(endpoint::EndpointError::Invalid),
                    None,
                ));
            }
        },
    };
    let located = folders::locate(Kind::Config, inputs.env, inputs.home)
        .map_err(|error| fail(problem::folder(&error), None))?;
    let config = config::load(&located.path, api_base.is_some())
        .map_err(|error| fail(problem::config(&error), None))?;
    let endpoint = endpoint::resolve(&config.site, api_base.as_deref())
        .map_err(|error| fail(problem::endpoint(error), Some(config.clone())))?;
    let env_token: Option<OsString> = (inputs.env)(TOKEN_VAR);
    let env_text = match &env_token {
        None => None,
        Some(value) => match value.to_str() {
            Some(text) => Some(text),
            None => {
                return Err(fail(
                    problem::token(TokenError::Invalid(TokenSource::Env)),
                    Some(config),
                ));
            }
        },
    };
    let host = host_of(&config.site).unwrap_or_default();
    let account = keychain::account_name(&host, &config.email);
    let found = token::resolve(&token::Sources {
        env_token: env_text,
        local_only: endpoint.local,
        command: config.token_command.as_deref(),
        limits: inputs.limits,
        keychain: inputs.keychain,
        account: &account,
    })
    .map_err(|error| fail(problem::token(error), Some(config.clone())))?;
    let client = Client::new(
        endpoint,
        config.email.clone(),
        found.secret,
        inputs.timeouts,
    )
    .map_err(|error| fail(problem::api(error, Scope::Account), Some(config.clone())))?;
    Ok(Prepared {
        config,
        client,
        source: found.source,
    })
}

/// Checks the account, each project and the start date field. The network
/// work of the projects runs at the same time.
pub async fn run(prepared: Prepared) -> Report {
    let Prepared {
        config,
        client,
        source,
    } = prepared;
    let site = host_of(&config.site);
    let email = Some(config.email.clone());
    let token_source = Some(source.name().to_owned());
    let mut problems: Vec<Problem> = Vec::new();

    let account = match client.myself().await {
        Ok(account) => account,
        Err(error) => {
            let found = problem::api(error, Scope::Account);
            problems.push(found);
            return Report {
                ok: false,
                summary: format!("Jira check failed. {}", problems[0].title),
                site,
                email,
                token_source,
                account: None,
                projects: config
                    .projects
                    .iter()
                    .map(|key| not_checked_project(key))
                    .collect(),
                start_field: config.start_date_field.map(|id| StartFieldReport {
                    id,
                    name: None,
                    state: CheckState::NotChecked,
                    problem: None,
                }),
                problems,
            };
        }
    };

    // At most MAX_AT_ONCE requests at a time. The oldest is awaited before the next
    // starts, so the results stay in config order.
    let mut results = Vec::with_capacity(config.projects.len());
    let mut running = std::collections::VecDeque::new();
    for key in &config.projects {
        if running.len() >= MAX_AT_ONCE {
            results.push(finish(running.pop_front()).await);
        }
        let client = client.clone();
        let key = key.clone();
        running.push_back(background(async move { client.project(&key).await }));
    }
    while !running.is_empty() {
        results.push(finish(running.pop_front()).await);
    }
    let mut projects = Vec::new();
    for (key, result) in config.projects.iter().cloned().zip(results) {
        projects.push(match result {
            Ok(info) => ProjectReport {
                key,
                id: Some(info.id),
                name: info.name,
                state: CheckState::Passed,
                problem: None,
            },
            Err(error) => {
                let found = problem::api(error, Scope::Project(&key));
                problems.push(found.clone());
                ProjectReport {
                    key,
                    id: None,
                    name: None,
                    state: CheckState::Failed,
                    problem: Some(found),
                }
            }
        });
    }

    let start_field = match config.start_date_field {
        None => None,
        Some(id) => Some(match client.fields().await {
            Ok(fields) => {
                let check = check_start_field(&fields, &id);
                let found = problem::start_field(&check);
                if let Some(found) = &found {
                    problems.push(found.clone());
                }
                let name = match &check {
                    crate::fields::StartFieldCheck::Ok { name }
                    | crate::fields::StartFieldCheck::WrongType { name } => Some(name.clone()),
                    crate::fields::StartFieldCheck::Missing => None,
                };
                StartFieldReport {
                    id,
                    name,
                    state: if found.is_none() {
                        CheckState::Passed
                    } else {
                        CheckState::Failed
                    },
                    problem: found,
                }
            }
            Err(error) => {
                let found = problem::api(error, Scope::StartField);
                problems.push(found.clone());
                StartFieldReport {
                    id,
                    name: None,
                    state: CheckState::Failed,
                    problem: Some(found),
                }
            }
        }),
    };

    let ok = problems.is_empty();
    let summary = if ok {
        format!(
            "Connected to {} as {}. {} checked.",
            site.as_deref().unwrap_or("Jira"),
            account.display_name.as_deref().unwrap_or("your account"),
            plural(projects.len(), "project"),
        )
    } else {
        format!("{} found.", plural(problems.len(), "problem"))
    };
    Report {
        ok,
        summary,
        site,
        email,
        token_source,
        account: Some(AccountReport {
            account_id: account.account_id,
            display_name: account.display_name,
        }),
        projects,
        start_field,
        problems,
    }
}
