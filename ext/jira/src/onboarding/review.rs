//! The last two steps: show what will be written, and write it.
//!
//! In a test run (`JIRA_API_BASE` is set) neither file is opened, looked at or written, the config
//! folder is not created, and the result says so. See [`super::save`] for how the real save works
//! and why every point where it stops is safe.

use std::path::Path;
use std::sync::Arc;

use crate::config::Config;
use crate::folders::{self, Kind, Located};
use crate::problem;
use crate::report::{Problem, ProblemCode};
use crate::secret::Secret;
use crate::token::TOKEN_VAR;

use super::save::{
    self, CONFIG_NAME, CREDENTIALS_NAME, Content, Files, Found, Hook, Inspection, SaveError, Step,
    Which,
};
use super::session::{Session, Snapshot};
use super::view::{FileLine, ReviewState, SaveResult};

/// What will be written.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Plan {
    /// The settings to write. Its `token_command`, `start_date_field` and `sync_interval_seconds` are kept from a valid
    /// old `config.toml`.
    pub(super) config: Config,
    /// True if `config.toml` already says the same, so it is left alone.
    pub(super) config_unchanged: bool,
    /// The sentences to show.
    pub(super) notes: Vec<String>,
    /// True if a real file would be replaced.
    pub(super) needs_confirmation: bool,
    /// The folder.
    pub(super) located: Option<Located>,
}

fn problem_of(code: ProblemCode, title: &str, fix: String, setting: Option<&str>) -> Problem {
    Problem {
        code,
        title: title.to_owned(),
        fix,
        setting: setting.map(str::to_owned),
        project: None,
    }
}

/// The problem for a failed inspection or save. `dir` is the config folder.
pub fn save_problem(error: SaveError, dir: &Path) -> Problem {
    use crate::credentials::CredentialsFailure as F;
    let quoted = problem::shell_quote(dir);
    match error {
        SaveError::Folder(F::Unreadable) => problem_of(
            ProblemCode::SaveFailed,
            "The config folder cannot be opened",
            format!("Make the folder {quoted} one that you can open. Nothing was saved."),
            Some("PROJI_CONFIG_DIR"),
        ),
        SaveError::Folder(failure) => problem::credentials_problem(failure, dir),
        SaveError::CreateFolder => problem_of(
            ProblemCode::SaveFailed,
            "The config folder cannot be created",
            format!(
                "Make the folder above {quoted} writable, or set PROJI_CONFIG_DIR to another folder. Nothing was saved."
            ),
            Some("PROJI_CONFIG_DIR"),
        ),
        SaveError::Refused(which, failure) => {
            let name = which.name();
            let why = match failure {
                F::Symlink => "is a symbolic link. proji never writes through a link.",
                F::NotRegular => "is not a regular file.",
                F::WrongOwner => "belongs to another user.",
                _ => "cannot be read.",
            };
            problem_of(
                ProblemCode::SaveFailed,
                &format!("{name} cannot be replaced"),
                format!("{name} {why} Remove it yourself, then start again. Nothing was saved."),
                Some(name),
            )
        }
        SaveError::Changed(which) => problem_of(
            ProblemCode::FileChanged,
            &format!("{} changed after you agreed", which.name()),
            match which {
                Which::Credentials => "credentials.json changed after you agreed to replace it. Nothing was saved. Go back, and review the files again.".to_owned(),
                Which::Config => "config.toml changed after you agreed to replace it, so it was not written. credentials.json was already replaced: until the two files name the same site and email, proji will not use the token, and it will not send it anywhere. Start setup again.".to_owned(),
            },
            Some(which.name()),
        ),
        SaveError::Failed(which, step) => {
            let kept = match (which, step) {
                (Which::Credentials, Step::SyncFolder) => " credentials.json was saved, but the folder could not be flushed to disk.",
                (Which::Credentials, _) => " Nothing was changed.",
                (Which::Config, Step::SyncFolder) => " Both files were saved, but the folder could not be flushed to disk.",
                (Which::Config, _) => " credentials.json was saved and config.toml was not. proji will not use the token until the two files name the same site and email, and it never sends it to another site. Start setup again.",
            };
            problem_of(
                ProblemCode::SaveFailed,
                &format!("{} could not be saved", which.name()),
                format!("Check the disk and the folder {quoted}, then try again.{kept}"),
                Some(which.name()),
            )
        }
        SaveError::ReadBack => problem_of(
            ProblemCode::SaveFailed,
            "The saved files did not read back as expected",
            "proji left the files in place. Run the setup check, or start setup again.".to_owned(),
            None,
        ),
    }
}

fn line(which: Which, dir: &Path, action: &str, note: &str) -> FileLine {
    FileLine {
        name: which.name().to_owned(),
        path: dir.join(which.name()).display().to_string(),
        action: action.to_owned(),
        note: note.to_owned(),
    }
}

fn describe(which: Which, found: &Found, unchanged: bool, dir: &Path) -> FileLine {
    if unchanged {
        return line(
            which,
            dir,
            "unchanged",
            "Already says the same, so it is left alone.",
        );
    }
    match found.content {
        Content::Absent => line(which, dir, "new", "A new file."),
        Content::Empty => line(which, dir, "new", "The file is empty, so nothing is lost."),
        Content::Example => line(
            which,
            dir,
            "replace",
            "Has the example values. They are replaced.",
        ),
        Content::Real => line(
            which,
            dir,
            "replace",
            "Has your own content. It is replaced, and the old content is lost.",
        ),
    }
}

impl Session {
    /// Keeps a review, unless a newer connection or a close came while it read the files.
    fn keep(&self, mine: u64, snapshot: Snapshot) -> bool {
        let mut inner = self.lock();
        let current = !inner.closed && inner.attempt == mine;
        if current {
            inner.snapshot = Some(snapshot);
        }
        current
    }

    fn located(&self) -> Result<Located, Problem> {
        folders::locate(Kind::Config, &*self.env, self.home.as_deref())
            .map_err(|error| problem::folder(&error))
    }

    /// What will be written, and what needs a yes. It reads the two files (not in a test run).
    /// Blocking.
    pub fn review(self: &Arc<Self>, site: &str, email: &str) -> ReviewState {
        let fail = |problem: Problem| ReviewState {
            ok: false,
            problem: Some(problem),
            files: Vec::new(),
            needs_confirmation: false,
            confirm_text: None,
            yes_needed: None,
            notes: Vec::new(),
            local_test: false,
        };
        let (address, email, mine) = match self.connection_for(site, email) {
            Ok(found) => found,
            Err(problem) => return fail(problem),
        };
        let (projects, token_held) = {
            let inner = self.lock();
            let Some(listed) = &inner.listed else {
                return fail(not_chosen());
            };
            let chosen: Vec<String> = listed
                .projects
                .iter()
                .filter(|project| inner.selected.contains(&project.key))
                .map(|project| project.key.clone())
                .collect();
            (chosen, inner.held.is_some())
        };
        if projects.is_empty() || !token_held {
            return fail(not_chosen());
        }
        let mut config = Config {
            site: address,
            email,
            projects,
            token_command: None,
            start_date_field: None,
            sync_interval_seconds: None,
            closed_issue_days: None,
        };
        let mut notes = Vec::new();
        if (self.env)(TOKEN_VAR).is_some() {
            notes.push("JIRA_API_TOKEN is set, so proji keeps using that token, not the one you entered. Remove that variable to use the new token.".to_owned());
        }
        if self.is_local() {
            let dir = self
                .located()
                .map(|located| located.path)
                .unwrap_or_default();
            let files = [Which::Credentials, Which::Config].map(|which| {
                line(
                    which,
                    &dir,
                    "not touched",
                    "This is a test. proji does not read or write it.",
                )
            });
            if !self.keep(
                mine,
                Snapshot {
                    inspection: None,
                    plan: Plan {
                        config,
                        config_unchanged: false,
                        notes: Vec::new(),
                        needs_confirmation: false,
                        located: None,
                    },
                },
            ) {
                return fail(not_reviewed());
            }
            return ReviewState {
                ok: true,
                problem: None,
                files: files.to_vec(),
                needs_confirmation: false,
                confirm_text: None,
                yes_needed: None,
                notes: vec!["This is a test: JIRA_API_BASE is set. proji will not read, create or write any file, and nothing will be saved.".to_owned()],
                local_test: true,
            };
        }
        let located = match self.located() {
            Ok(located) => located,
            Err(problem) => return fail(problem),
        };
        let dir = located.path.clone();
        let inspection = match save::open_folder(&located, false) {
            Ok(None) => Inspection {
                credentials: Found::absent(),
                config: Found::absent(),
            },
            Ok(Some(folder)) => match save::inspect(&folder) {
                Ok(found) => found,
                Err(error) => return fail(save_problem(error, &dir)),
            },
            Err(error) => return fail(save_problem(error, &dir)),
        };
        // Keep the valid settings that onboarding does not ask for.
        let mut unchanged = false;
        match (&inspection.config.content, &inspection.config.config) {
            (Content::Real, Some(old)) => {
                config.token_command = old.token_command.clone();
                config.start_date_field = old.start_date_field.clone();
                config.sync_interval_seconds = old.sync_interval_seconds;
                config.closed_issue_days = old.closed_issue_days;
                let same_projects = old.projects.len() == config.projects.len()
                    && old.projects.iter().all(|key| config.projects.contains(key));
                unchanged = old.site == config.site && old.email == config.email && same_projects;
                if unchanged {
                    config = old.clone();
                }
                let mut kept = Vec::new();
                if old.token_command.is_some() {
                    kept.push("token_command");
                }
                if old.start_date_field.is_some() {
                    kept.push("start_date_field");
                }
                if old.sync_interval_seconds.is_some() {
                    kept.push("sync_interval_seconds");
                }
                if old.closed_issue_days.is_some() {
                    kept.push("closed_issue_days");
                }
                if !kept.is_empty() {
                    notes.push(format!(
                        "proji keeps {} from your old config.toml.",
                        kept.join(" and ")
                    ));
                }
                if old.token_command.is_some() {
                    notes.push("token_command comes before credentials.json, so proji will not use the new token until you remove token_command from config.toml.".to_owned());
                }
            }
            (Content::Real, None) => notes.push(
                "The old config.toml could not be read, so none of its settings are kept."
                    .to_owned(),
            ),
            _ => {}
        }
        let needs_confirmation = inspection.credentials.content == Content::Real
            || (inspection.config.content == Content::Real && !unchanged);
        let files = vec![
            describe(Which::Credentials, &inspection.credentials, false, &dir),
            describe(Which::Config, &inspection.config, unchanged, &dir),
        ];
        let replaced: Vec<&str> = [
            (
                inspection.credentials.content == Content::Real,
                CREDENTIALS_NAME,
            ),
            (
                inspection.config.content == Content::Real && !unchanged,
                CONFIG_NAME,
            ),
        ]
        .into_iter()
        .filter_map(|(real, name)| real.then_some(name))
        .collect();
        let confirm_text = needs_confirmation.then(|| {
            format!(
                "Replace {} with the new settings? The old content is lost. proji shows which file it is, never what is in it.",
                replaced.join(" and ")
            )
        });
        if !self.keep(
            mine,
            Snapshot {
                inspection: Some(inspection),
                plan: Plan {
                    config,
                    config_unchanged: unchanged,
                    notes: notes.clone(),
                    needs_confirmation,
                    located: Some(located),
                },
            },
        ) {
            return fail(not_reviewed());
        }
        ReviewState {
            ok: true,
            problem: None,
            files,
            needs_confirmation,
            yes_needed: needs_confirmation
                .then(|| "Tick the box to replace the files, or go back.".to_owned()),
            confirm_text,
            notes,
            local_test: false,
        }
    }

    /// Writes the files the review showed. `confirmed` is the person's yes to replacing real
    /// files. The token is forgotten when the save succeeds. Blocking.
    pub fn save(self: &Arc<Self>, site: &str, email: &str, confirmed: bool) -> SaveResult {
        self.save_with(site, email, confirmed, &|_| Ok(()))
    }

    /// [`Session::save`] with a hook that runs before each step. Tests use it to make one fail.
    pub fn save_with(
        self: &Arc<Self>,
        site: &str,
        email: &str,
        confirmed: bool,
        hook: Hook<'_>,
    ) -> SaveResult {
        let failed = |problem: Problem| SaveResult {
            ok: false,
            problem: Some(problem),
            saved: false,
            local_test: false,
            // A failed save can have replaced credentials.json: the problem says which files changed.
            title: "The settings could not be saved".to_owned(),
            summary: String::new(),
            files: Vec::new(),
            notes: Vec::new(),
        };
        let (address, email, _) = match self.connection_for(site, email) {
            Ok(found) => found,
            Err(problem) => return failed(problem),
        };
        let (plan, inspection, secret): (Plan, Option<Inspection>, Option<Secret>) = {
            let inner = self.lock();
            match &inner.snapshot {
                Some(snapshot) => (
                    snapshot.plan.clone(),
                    snapshot.inspection.clone(),
                    inner.held.clone(),
                ),
                None => return failed(not_reviewed()),
            }
        };
        if plan.config.site != address || plan.config.email != email {
            return failed(not_reviewed());
        }
        // Test mode changed since the review: what it showed is no longer what a save would do.
        if inspection.is_none() != self.is_local() {
            return failed(not_reviewed());
        }
        if plan.needs_confirmation && !confirmed {
            return failed(problem_of(
                ProblemCode::ConfirmNeeded,
                "Replacing files needs your yes",
                "Tick the box to replace the files, or go back. Nothing was saved.".to_owned(),
                None,
            ));
        }
        let Some(secret) = secret else {
            return failed(not_chosen());
        };
        let (Some(inspection), Some(located)) = (inspection, plan.located.clone()) else {
            // A test run: nothing is read or written.
            self.close();
            let dir = self
                .located()
                .map(|located| located.path)
                .unwrap_or_default();
            return SaveResult {
                ok: true,
                problem: None,
                saved: false,
                local_test: true,
                title: "Nothing was saved".to_owned(),
                summary:
                    "This is a test: JIRA_API_BASE is set, so no file was read, created or written."
                        .to_owned(),
                files: [Which::Credentials, Which::Config]
                    .map(|which| {
                        line(
                            which,
                            &dir,
                            "not touched",
                            "Not touched, because this is a test.",
                        )
                    })
                    .to_vec(),
                notes: Vec::new(),
            };
        };
        let dir = located.path.clone();
        let folder = match save::open_folder(&located, true) {
            Ok(Some(folder)) => folder,
            Ok(None) => return failed(save_problem(SaveError::CreateFolder, &dir)),
            Err(error) => return failed(save_problem(error, &dir)),
        };
        let credentials = save::credentials_bytes(&plan.config.site, &plan.config.email, &secret);
        let config_text = save::config_bytes(&plan.config);
        let files = Files {
            credentials: &credentials,
            config: (!plan.config_unchanged).then_some(config_text.as_slice()),
            site: &plan.config.site,
            email: &plan.config.email,
            token: &secret,
            expect: &plan.config,
        };
        if let Err(error) = save::write_files(&folder, &files, &inspection, hook) {
            return failed(save_problem(error, &dir));
        }
        let lines = vec![
            line(
                Which::Credentials,
                &dir,
                "saved",
                "Your token, as plain text, readable only by you.",
            ),
            if plan.config_unchanged {
                line(Which::Config, &dir, "unchanged", "Already said the same.")
            } else {
                line(
                    Which::Config,
                    &dir,
                    "saved",
                    "Your site, email and projects.",
                )
            },
        ];
        // The token is forgotten once it is on disk.
        self.close();
        SaveResult {
            ok: true,
            problem: None,
            saved: true,
            local_test: false,
            title: "You're ready".to_owned(),
            summary: format!(
                "proji saved your settings and your token, and will connect to {}.",
                plan.config.site
            ),
            files: lines,
            notes: plan.notes,
        }
    }
}

fn not_chosen() -> Problem {
    problem_of(
        ProblemCode::NotConnected,
        "Choose a project first",
        "Go back and select at least one project.".to_owned(),
        None,
    )
}

fn not_reviewed() -> Problem {
    problem_of(
        ProblemCode::NotConnected,
        "Review the files first",
        "The choice changed, or the review was not done. Go back one step and continue again."
            .to_owned(),
        None,
    )
}
