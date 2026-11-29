//! Checks a change of settings with Jira, and says what will change. Nothing is written here.
//!
//! The steps: (1) the new settings are built from the saved ones and the change, and run through the
//! same strict reader as the file (`config::parse`), so a new value gets the checks of every other;
//! (2) Jira is asked, with the token of the saved settings and the normal check (`check::run`: the
//! account, each project, the start date field); (3) the account must be the one of the saved issues;
//! (4) the sentences about what will change are made; (5) the result is held (the settings, their
//! text, and the identity of the `config.toml` that was seen) for [`super::save`].
//!
//! In a test run (`JIRA_API_BASE`) the check works on the fake server, but no file is looked at, and
//! save refuses.

use std::path::Path;
use std::sync::Arc;

use nsh_core::prelude::{background, blocking};

use crate::check;
use crate::config::{self, Config, DEFAULT_CLOSED_DAYS};
use crate::onboarding::review::save_problem;
use crate::onboarding::save::{self, Which};
use crate::problem;
use crate::report::{Problem, ProblemCode};
use crate::store::{Store, StoreError};

use super::hold::{Hold, Reviewed};
use super::view::{ChangeReview, SettingsChange};
use super::{Ctx, prepare, problem_of};

/// What the saved issues say, for the checks and the sentences.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Saved {
    /// The account whose data the file holds.
    pub account_id: Option<String>,
    /// The saved normal issues of each project key asked for.
    pub per_project: Vec<(String, u32)>,
}

/// Reads the saved facts. Blocking.
pub fn saved_facts(store: &Store, keys: &[String]) -> Result<Saved, StoreError> {
    store.read(|tx| {
        let account_id: Option<String> = tx.query_row(
            "SELECT account_id FROM sync_state WHERE id = 1",
            [],
            |row| row.get(0),
        )?;
        let mut per_project = Vec::new();
        for key in keys {
            let count: i64 = tx.query_row(
                "SELECT count(*) FROM issues WHERE is_context = 0 AND project_key = ?1 COLLATE NOCASE",
                [key],
                |row| row.get(0),
            )?;
            per_project.push((key.clone(), u32::try_from(count).unwrap_or(u32::MAX)));
        }
        Ok(Saved {
            account_id,
            per_project,
        })
    })
}

fn stale() -> ChangeReview {
    ChangeReview {
        stale: true,
        ok: false,
        problem: None,
        changed: false,
        lines: Vec::new(),
        full_sync: false,
        removal: None,
        rewrite: String::new(),
        review_id: 0,
    }
}

fn failed(problem: Problem) -> ChangeReview {
    ChangeReview {
        stale: false,
        problem: Some(problem),
        ..stale()
    }
}

/// The settings with `change` applied, checked by the reader of the file. The period of 90 days
/// is written as "not set", so the file stays as an old one.
pub fn candidate(ctx: &Ctx, current: &Config, change: &SettingsChange) -> Result<Config, Problem> {
    let mut next = current.clone();
    next.projects = change
        .projects
        .iter()
        .map(|key| key.trim().to_owned())
        .collect();
    next.start_date_field = change
        .start_field
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_owned);
    next.closed_issue_days =
        (change.closed_days != DEFAULT_CLOSED_DAYS).then_some(change.closed_days);
    // The strict reader checks every value, as it does for a file.
    let bytes = save::config_bytes(&next);
    let text = String::from_utf8(bytes).unwrap_or_default();
    config::parse(&text, Path::new(config::FILE_NAME), ctx.is_local())
        .map_err(|error| problem::config(&error))
}

/// The sentences about what a change does, and whether the next sync is a full one.
pub fn describe(
    old: &Config,
    new: &Config,
    saved: Option<&Saved>,
) -> (Vec<String>, bool, Option<String>) {
    let mut lines = Vec::new();
    let mut removal: Vec<String> = Vec::new();
    let lower = |keys: &[String]| keys.iter().map(|k| k.to_lowercase()).collect::<Vec<_>>();
    let (old_keys, new_keys) = (lower(&old.projects), lower(&new.projects));
    let added: Vec<&str> = new
        .projects
        .iter()
        .filter(|k| !old_keys.contains(&k.to_lowercase()))
        .map(String::as_str)
        .collect();
    let removed: Vec<&str> = old
        .projects
        .iter()
        .filter(|k| !new_keys.contains(&k.to_lowercase()))
        .map(String::as_str)
        .collect();
    if !added.is_empty() {
        lines.push(format!("Projects added: {}.", added.join(", ")));
    }
    if !removed.is_empty() {
        lines.push(format!("Projects removed: {}.", removed.join(", ")));
        match saved {
            Some(saved) => {
                let total: u32 = removed
                    .iter()
                    .map(|key| {
                        saved
                            .per_project
                            .iter()
                            .find(|(name, _)| name.eq_ignore_ascii_case(key))
                            .map_or(0, |(_, count)| *count)
                    })
                    .sum();
                removal.push(format!(
                    "At most {total} saved {} of the removed projects can go. A full sync removes an issue only after Jira confirms that it is out of scope.",
                    if total == 1 { "issue" } else { "issues" }
                ));
            }
            None => removal.push(
                "The saved issues of the removed projects can go. A full sync removes an issue only after Jira confirms that it is out of scope.".to_owned(),
            ),
        }
    }
    let field = |config: &Config| {
        config
            .start_date_field
            .clone()
            .unwrap_or_else(|| "none".to_owned())
    };
    let field_changed = old.start_date_field != new.start_date_field;
    if field_changed {
        lines.push(format!(
            "The start date field changes from {} to {}.",
            field(old),
            field(new)
        ));
    }
    let (was, now) = (old.closed_days(), new.closed_days());
    if was != now {
        lines.push(format!("Closed issues are kept for {now} days, not {was}."));
        if now < was {
            removal.push(format!(
                "Closed issues that became done more than {now} days ago can go. How many depends on Jira, so no number is shown."
            ));
        }
    }
    let full = !added.is_empty() || !removed.is_empty() || field_changed || was != now;
    if full {
        lines.push(
            "The next sync is a full one. A sync that fails or does not finish removes nothing."
                .to_owned(),
        );
    }
    let removal = (!removal.is_empty()).then(|| removal.join(" "));
    (lines, full, removal)
}

/// Checks `change`. A newer call, or a reset, makes the answer stale. `store` is the saved data, if
/// it opened.
pub async fn check_change(
    ctx: &Ctx,
    hold: &Hold,
    store: Option<Arc<Store>>,
    change: SettingsChange,
) -> Result<ChangeReview, String> {
    let attempt = hold.begin();
    hold.forget_review();
    let rewrite = super::text::copy().rewrite_note;
    // 1. The saved settings, and the identity of the file that is seen.
    let for_read = ctx.clone();
    let for_change = change.clone();
    let loaded = blocking(
        move || -> Result<(Config, Option<save::Identity>, Config), Problem> {
            let located = for_read.config_folder()?;
            let (current, identity) = if for_read.is_local() {
                let config = config::load(&located.path, true).map_err(|e| problem::config(&e))?;
                (config, None)
            } else {
                let dir = located.path.clone();
                let folder = match save::open_folder(&located, false) {
                    Ok(Some(folder)) => folder,
                    Ok(None) => return Err(missing_config(&dir)),
                    Err(error) => return Err(save_problem(error, &dir)),
                };
                let found = save::inspect_file(&folder, Which::Config)
                    .map_err(|error| save_problem(error, &dir))?;
                let Some(config) = found.config else {
                    return Err(missing_config(&dir));
                };
                (config, found.identity)
            };
            let next = candidate(&for_read, &current, &for_change)?;
            Ok((current, identity, next))
        },
    )
    .await
    .map_err(super::stopped)?;
    let (current, identity, next) = match loaded {
        Ok(found) => found,
        Err(problem) => {
            return Ok(if hold.is_current(attempt) {
                failed(problem)
            } else {
                stale()
            });
        }
    };
    // 2. Nothing changed: no request.
    if next == current {
        let number = hold.keep_review(attempt, |number| Reviewed {
            number,
            config: next.clone(),
            bytes: save::config_bytes(&next),
            identity,
        });
        return Ok(match number {
            None => stale(),
            Some(review_id) => ChangeReview {
                stale: false,
                ok: true,
                problem: None,
                changed: false,
                lines: vec!["Nothing changed.".to_owned()],
                full_sync: false,
                removal: None,
                rewrite,
                review_id,
            },
        });
    }
    // 3. The saved facts, then Jira.
    let removed: Vec<String> = current
        .projects
        .iter()
        .filter(|k| !next.projects.iter().any(|n| n.eq_ignore_ascii_case(k)))
        .cloned()
        .collect();
    let saved = match store {
        Some(store) => {
            let keys = removed.clone();
            blocking(move || saved_facts(&store, &keys))
                .await
                .map_err(super::stopped)?
                .ok()
        }
        None => None,
    };
    let for_prepare = ctx.clone();
    let mut prepared = match blocking(move || prepare(&for_prepare))
        .await
        .map_err(super::stopped)?
    {
        Ok(prepared) => prepared,
        Err(problem) => {
            return Ok(if hold.is_current(attempt) {
                failed(problem)
            } else {
                stale()
            });
        }
    };
    prepared.config = next.clone();
    let handle = background(check::run(prepared));
    let abort = handle.abort_handle();
    hold.set_abort(attempt, Box::new(move || abort.abort()));
    let answer = handle.await;
    if !hold.is_current(attempt) {
        return Ok(stale());
    }
    hold.clear_abort(attempt);
    let Ok(report) = answer else {
        return Ok(stale());
    };
    if let Some(first) = report.problems.first() {
        return Ok(failed(first.clone()));
    }
    // 4. The account must be the one of the saved issues.
    let jira_account = report.account.as_ref().map(|a| a.account_id.clone());
    if let (Some(saved_id), Some(jira_id)) = (
        saved.as_ref().and_then(|s| s.account_id.clone()),
        jira_account,
    ) && saved_id != jira_id
    {
        return Ok(failed(other_account()));
    }
    // 5. What will change, and the hold.
    let (lines, full_sync, removal) = describe(&current, &next, saved.as_ref());
    let number = hold.keep_review(attempt, |number| Reviewed {
        number,
        config: next.clone(),
        bytes: save::config_bytes(&next),
        identity,
    });
    Ok(match number {
        None => stale(),
        Some(review_id) => ChangeReview {
            stale: false,
            ok: true,
            problem: None,
            changed: true,
            lines,
            full_sync,
            removal,
            rewrite,
            review_id,
        },
    })
}

/// The problem for a token of another account.
pub fn other_account() -> Problem {
    problem_of(
        ProblemCode::Forbidden,
        "This token belongs to another account",
        "The saved issues belong to a different Atlassian account. To connect another account, disconnect first, then set up again. Nothing was changed.",
        Some("email"),
    )
}

fn missing_config(dir: &Path) -> Problem {
    problem_of(
        ProblemCode::ConfigMissing,
        "config.toml cannot be used",
        format!(
            "Fix or set up {} first.",
            problem::shell_quote(&dir.join(config::FILE_NAME))
        ),
        None,
    )
}
