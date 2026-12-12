//! Settings, "Changes on this Jira site" (story 8.6): what is allowed now, a review of what would be
//! allowed, allowing it, and turning it off. Rust writes every sentence. It reads and writes files
//! only: no request, no command, no token.
//!
//! A person turns changes on in two steps: choose ONE synced project and the actions, read the
//! review, and say yes to exactly what the review said (its fingerprint). Turning off is one step
//! and always possible.

use std::sync::Arc;

use nsh_core::prelude::*;

use crate::config;
use crate::permission::{ACTIONS, Action, Permission, Project, file};
use crate::store::{name, read};
use crate::sync::engine::Engine;

use super::{Ctx, stopped};

/// What a person does in this section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum RealStep {
    /// Look.
    View,
    /// Say what a choice would allow. Nothing is written.
    Review,
    /// Allow what was reviewed.
    Allow,
    /// Allow nothing.
    Off,
}

/// One request of the section.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct RealRequest {
    /// What to do.
    pub step: RealStep,
    /// For a review and to allow: the chosen project's ID.
    pub project: Option<String>,
    /// For a review and to allow: the chosen actions' words.
    pub actions: Vec<String>,
    /// To allow: the fingerprint of the review that the person saw.
    pub fingerprint: Option<String>,
}

/// A project to choose.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct RealProject {
    /// Jira's project ID.
    pub id: String,
    /// `APP, App Platform`.
    pub text: String,
}

/// An action to choose.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct RealAction {
    /// The word to send back.
    pub word: String,
    /// What it allows.
    pub text: String,
}

/// What a yes would allow.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct RealReview {
    /// The site, the account, the project, the actions and what stays impossible.
    pub lines: Vec<String>,
    /// Sent back with the yes.
    pub fingerprint: String,
}

/// The section, ready to draw.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct RealView {
    /// Whether changes can be allowed here now.
    pub can_allow: bool,
    /// Whether something is allowed now.
    pub on: bool,
    /// What is set, in one sentence.
    pub text: String,
    /// What is allowed now, line by line. Empty when nothing is.
    pub lines: Vec<String>,
    /// The ID of the project that can change now, if it is one of `projects`. Only for the form to start with.
    pub allowed_project: Option<String>,
    /// The words of the actions that are allowed now. Only for the form to start with.
    pub allowed_actions: Vec<String>,
    /// The synced projects.
    pub projects: Vec<RealProject>,
    /// Every action.
    pub actions: Vec<RealAction>,
    /// The review, after a `review`, or after an `allow` of something that changed meanwhile.
    pub review: Option<RealReview>,
    /// What went wrong.
    pub problem: Option<String>,
}

const OFF: &str = "Off. proji changes nothing on this Jira site.";
const NEVER: &str = "Never allowed: reordering, moves to closed sprints, and every other project.";
const MOVE_NOTE: &str = "A move changes the sprint for everyone, and can change the scope of an active sprint. Jira decides where the issues land in the list, and may move their subtasks too.";
const EMAIL_NOTE: &str = "Jira can send email to watchers for each change.";

fn action_text(action: Action) -> &'static str {
    match action {
        Action::Status => "Change the status, also by moving a Sprint card to another column",
        Action::Assignee => "Change the assignee",
        Action::Comment => "Add a comment",
        Action::Labels => "Add and remove labels",
        Action::Parent => "Set, move or clear the parent of an issue",
        Action::Move => "Move issues between sprints and the backlog",
    }
}

/// Where changes would be allowed: the connection as it is saved now.
struct Here {
    site: String,
    account_id: String,
    account_name: Option<String>,
    projects: Vec<(Project, Option<String>)>,
}

/// The connection, or why nothing can be allowed.
fn here(ctx: &Ctx, engine: Option<&Engine>) -> Result<Here, String> {
    if ctx.is_local() {
        return Err(
            "A test server replaces Jira. Changes go there, and there is nothing to allow."
                .to_owned(),
        );
    }
    let engine = engine.ok_or("The saved issues are not open.")?;
    let folder = ctx.config_folder().map_err(|problem| problem.fix)?;
    let config = config::load(&folder.path, false).map_err(|_| "The settings cannot be read.")?;
    if name::file_name(&config.site, None) != engine.db_name() {
        return Err("The site in the settings changed. Quit proji and open it again.".to_owned());
    }
    let state = read::state(engine.store()).map_err(|_| "The saved issues cannot be read.")?;
    let account_id = state
        .account_id
        .ok_or("Sync once first, so that proji knows your account and projects.")?;
    let projects = engine
        .store()
        .read(|tx| {
            let mut read = tx.prepare("SELECT id, key, name FROM projects ORDER BY key")?;
            let rows = read.query_map([], |row| {
                Ok((
                    Project {
                        id: row.get(0)?,
                        key: row.get(1)?,
                    },
                    row.get(2)?,
                ))
            })?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
        .map_err(|_| "The saved projects cannot be read.")?;
    if projects.is_empty() {
        return Err("Sync once first, so that proji knows your projects.".to_owned());
    }
    Ok(Here {
        site: config.site,
        account_id,
        account_name: state.account_name,
        projects,
    })
}

impl Here {
    fn project_text((project, name): &(Project, Option<String>)) -> String {
        match name {
            Some(name) => format!("{}, {name}", project.key),
            None => project.key.clone(),
        }
    }

    /// The permission that a choice would save, and the words that say it.
    fn choice(&self, request: &RealRequest) -> Result<(Permission, RealReview), String> {
        let chosen = request
            .project
            .as_deref()
            .and_then(|id| self.projects.iter().find(|(project, _)| project.id == id))
            .ok_or("Choose one project.")?;
        let key = &chosen.0.key;
        if self
            .projects
            .iter()
            .filter(|(one, _)| one.key == *key)
            .count()
            > 1
        {
            return Err(format!(
                "Two saved projects have the key {key}, so proji cannot tell which one Jira means. Nothing can be allowed for it."
            ));
        }
        let words: Vec<Action> = request
            .actions
            .iter()
            .map(|word| Action::from_word(word))
            .collect::<Option<_>>()
            .ok_or("Choose the changes to allow.")?;
        let actions: Vec<Action> = ACTIONS.into_iter().filter(|a| words.contains(a)).collect();
        if actions.is_empty() {
            return Err("Choose at least one change to allow.".to_owned());
        }
        let permission = Permission {
            site: self.site.clone(),
            account_id: self.account_id.clone(),
            project: chosen.0.clone(),
            actions,
        };
        if !permission.is_well_formed() {
            return Err("proji cannot allow changes with these settings.".to_owned());
        }
        let lines = self.lines(&permission, Self::project_text(chosen));
        let fingerprint = format!("{:016x}", name::fnv1a(lines.join("\n").as_bytes()));
        Ok((permission, RealReview { lines, fingerprint }))
    }

    fn lines(&self, permission: &Permission, project: String) -> Vec<String> {
        let account = self.account_name.as_deref().unwrap_or("Name not known");
        let mut lines = vec![
            format!("Site: {}", permission.site),
            format!("Account: {account} ({})", permission.account_id),
            format!("Project: {project} (ID {})", permission.project.id),
        ];
        lines.extend(
            permission
                .actions
                .iter()
                .map(|&action| format!("Allowed: {}", action_text(action))),
        );
        if permission.actions.contains(&Action::Move) {
            lines.push(MOVE_NOTE.to_owned());
        }
        lines.push(NEVER.to_owned());
        lines.push(EMAIL_NOTE.to_owned());
        lines
    }
}

/// Does one step. Blocking.
pub fn apply(ctx: &Ctx, engine: Option<&Engine>, request: &RealRequest) -> RealView {
    let mut problem = None;
    let mut review = None;
    // Turning off needs only the config folder.
    if request.step == RealStep::Off {
        let removed = ctx
            .config_folder()
            .map_err(|problem| problem.fix)
            .and_then(|folder| {
                file::clear(&folder).map_err(|_| {
                    "The permission file could not be removed. Remove real-changes.toml yourself.".to_owned()
                })
            });
        match removed {
            Ok(()) => {
                if let Some(engine) = engine {
                    engine.remember_permission(None);
                    engine.permission_saved();
                }
            }
            Err(text) => problem = Some(text),
        }
    }
    let here = here(ctx, engine);
    if let (Ok(here), RealStep::Review | RealStep::Allow) = (&here, request.step) {
        match here.choice(request) {
            Err(text) => problem = Some(text),
            Ok((permission, said)) => {
                if request.step == RealStep::Review {
                    review = Some(said);
                } else if request.fingerprint.as_deref() != Some(said.fingerprint.as_str()) {
                    problem = Some("What you reviewed changed. Read it again.".to_owned());
                    review = Some(said);
                } else {
                    let saved =
                        ctx.config_folder()
                            .map_err(|problem| problem.fix)
                            .and_then(|folder| {
                                file::write(&folder, &permission).map_err(|_| {
                                    "The permission could not be saved. Nothing was allowed."
                                        .to_owned()
                                })
                            });
                    match saved {
                        Ok(()) => {
                            if let Some(engine) = engine {
                                engine.remember_permission(Some(permission));
                                engine.permission_saved();
                            }
                        }
                        Err(text) => problem = Some(text),
                    }
                }
            }
        }
    }
    let actions = ACTIONS
        .into_iter()
        .map(|action| RealAction {
            word: action.word().to_owned(),
            text: action_text(action).to_owned(),
        })
        .collect();
    let here = match here {
        Ok(here) => here,
        Err(why) => {
            return RealView {
                can_allow: false,
                on: false,
                text: why,
                lines: Vec::new(),
                allowed_project: None,
                allowed_actions: Vec::new(),
                projects: Vec::new(),
                actions,
                review: None,
                problem,
            };
        }
    };
    let saved = ctx
        .config_folder()
        .ok()
        .map(|folder| file::read(&folder.path));
    let mut allowed_project = None;
    let mut allowed_actions = Vec::new();
    let (on, text, lines) = match saved {
        Some(Ok(Some(permission)))
            if permission.site == here.site && permission.account_id == here.account_id =>
        {
            let project = here
                .projects
                .iter()
                .find(|(project, _)| *project == permission.project)
                .map_or_else(|| permission.project.key.clone(), Here::project_text);
            allowed_project = here
                .projects
                .iter()
                .any(|(project, _)| *project == permission.project)
                .then(|| permission.project.id.clone());
            allowed_actions = permission
                .actions
                .iter()
                .map(|action| action.word().to_owned())
                .collect();
            let text = format!("On for project {}.", permission.project.key);
            (true, text, here.lines(&permission, project))
        }
        Some(Ok(Some(_))) => (
            false,
            "Off. A saved permission is for another site or account. It allows nothing here.".to_owned(),
            Vec::new(),
        ),
        Some(Ok(None)) => (false, OFF.to_owned(), Vec::new()),
        _ => (
            false,
            "Off. The saved permission cannot be read, so nothing is allowed. Turn it off, then allow changes again.".to_owned(),
            Vec::new(),
        ),
    };
    RealView {
        can_allow: true,
        on,
        text,
        lines,
        allowed_project,
        allowed_actions,
        projects: here
            .projects
            .iter()
            .map(|one| RealProject {
                id: one.0.id.clone(),
                text: Here::project_text(one),
            })
            .collect(),
        actions,
        review,
        problem,
    }
}

/// The body of `Session.realChanges`.
pub async fn run(engine: Option<Arc<Engine>>, request: RealRequest) -> Result<RealView, String> {
    blocking(move || apply(&Ctx::system(), engine.as_deref(), &request))
        .await
        .map_err(stopped)
}

#[cfg(test)]
mod tests;
