//! Disconnect: remove this connection's token, settings and saved issues, and nothing else.
//!
//! # What is removed, in this order
//!
//! First `credentials.json` (the token), then `config.toml` (the settings), then `<db>-wal`,
//! `<db>-shm`, `<db>` (the saved issues of this site) and `<db>.lock`. `<db>` is the file that
//! `store/name.rs` makes from the saved site. Nothing else: no wildcard, no folder, no other site's
//! or account's database, no file that proji does not know (so the drafts and pending-changes file of
//! a later version stays until [`unsent_work`] learns about it), and nothing through a link.
//!
//! The token goes first, so that a stop never leaves an old token next to other settings. The
//! settings go second: from then on the app is "not set up" and starts no sync. The `-wal` file goes
//! before the database: a stale `-wal` next to a new database could be replayed into it.
//!
//! # Every stop
//!
//! | Stopped after | On disk | The next start |
//! | --- | --- | --- |
//! | nothing | all | as before |
//! | `credentials.json` | settings and issues | the settings have no token: onboarding asks for one |
//! | `config.toml` | issues only | not set up: onboarding. The same site later finds its issues (the account check protects them) |
//! | `-wal`, `-shm`, `<db>` | a database, or none | not set up: onboarding |
//! | all but the lock | an empty lock file | not set up |
//!
//! A step that fails stops the run and says what was removed and what is left. Running it again
//! removes what is left (a name that is gone is skipped), so repeating is safe.
//!
//! # The lock
//!
//! The caller has stopped this app's sync and requests (`Engine::stop`, `join_all`). Disconnect takes
//! the sync lock of the database (`sync/lock.rs`). If it is held, another copy of the app is
//! syncing the same data: nothing is changed. The lock is held until the end, and its file goes last.
//! The lock only shows a SYNC in another copy: an idle second copy that has the database open is not
//! seen (it will find no files at its next sync). Deleting the lock file while holding it is safe:
//! a copy that starts later makes a new file, and finds no settings.
//!
//! # Refusals before anything is touched
//!
//! No yes; a test run; the settings cannot be read; `token_command` or `JIRA_API_TOKEN` (proji never
//! removes either, and the app would connect again by itself); and unsent work ([`unsent_work`]).

use std::io;
use std::path::{Path, PathBuf};

use crate::config::{self, Config};
use crate::credentials::FILE_NAME as CREDENTIALS;
use crate::onboarding::review::save_problem;
use crate::onboarding::save::{self, Folder};
use crate::report::{Problem, ProblemCode};
use crate::store::name;
use crate::sync::lock;

use super::read::disconnect_blocked;
use super::remove::{Refused, Removed, exists, remove_regular};
use super::view::{DisconnectOutcome, DisconnectPlan, PlanLine};
use super::{Ctx, problem_of};

/// Looks for work that is not on Jira yet. It returns one sentence for each kind that it finds.
/// Disconnect refuses while it returns any.
///
/// **This is the one place for the drafts and pending changes of the Jira-changes work.** That work
/// keeps them in its own database file next to the issue cache. It must read that file here and
/// return a sentence if anything is unsent. Until then it returns nothing, and the plan says that
/// such a file stays.
pub fn unsent_work(_data_dir: &Path) -> Vec<String> {
    Vec::new()
}

/// A check for unsent work. The real one is [`unsent_work`]. A test passes its own.
pub type UnsentCheck<'a> = &'a dyn Fn(&Path) -> Vec<String>;

/// Runs before the removal of each file, with its name. A test makes one fail.
pub type Hook<'a> = &'a dyn Fn(&str) -> io::Result<()>;

#[derive(Debug, Clone)]
struct Target {
    in_data: bool,
    name: String,
    what: &'static str,
}

fn targets(site: &str) -> Vec<Target> {
    let db = name::file_name(site, None);
    let t = |in_data: bool, name: String, what: &'static str| Target {
        in_data,
        name,
        what,
    };
    vec![
        t(
            false,
            CREDENTIALS.to_owned(),
            "The saved token (credentials.json)",
        ),
        t(
            false,
            config::FILE_NAME.to_owned(),
            "The settings (config.toml)",
        ),
        t(
            true,
            format!("{db}-wal"),
            "The write-ahead file of the saved issues",
        ),
        t(
            true,
            format!("{db}-shm"),
            "The shared-memory file of the saved issues",
        ),
        t(true, db.clone(), "The saved issues of this site"),
        t(
            true,
            format!("{db}.lock"),
            "The sync lock file of this site",
        ),
    ]
}

fn path_of(target: &Target, config_dir: &Path, data_dir: &Path) -> PathBuf {
    if target.in_data { data_dir } else { config_dir }.join(&target.name)
}

fn line(target: &Target, config_dir: &Path, data_dir: &Path) -> PlanLine {
    PlanLine {
        what: target.what.to_owned(),
        path: Some(path_of(target, config_dir, data_dir).display().to_string()),
    }
}

fn text_line(what: &str) -> PlanLine {
    PlanLine {
        what: what.to_owned(),
        path: None,
    }
}

/// What stays. It is the same in the plan and after the run.
fn stays(data_dir: &Path) -> Vec<PlanLine> {
    vec![
        text_line(&format!(
            "The saved issues of other sites and accounts, and any other file in {}.",
            data_dir.display()
        )),
        text_line(
            "Files that proji does not know, such as the drafts and pending changes of a later version. They are never removed here.",
        ),
        text_line("Your own environment variables and commands. proji never changes them."),
        text_line(
            "The view choices of this app (the last view, the sidebar, the hint bar). They hold no site data.",
        ),
        text_line("The token at Atlassian. It keeps working until you revoke it there."),
    ]
}

fn blocked_problem(why: &str) -> Problem {
    problem_of(
        ProblemCode::SaveFailed,
        "Disconnect is not possible now",
        why,
        None,
    )
}

fn read_config(ctx: &Ctx) -> Result<(Config, PathBuf, PathBuf), Problem> {
    let config_dir = ctx.config_folder()?.path;
    let data_dir = ctx.data_folder()?.path;
    let config =
        config::load(&config_dir, false).map_err(|error| crate::problem::config(&error))?;
    Ok((config, config_dir, data_dir))
}

/// Why nothing can be removed now, before anything is touched. `confirmed` is the person's yes.
pub fn refusal(ctx: &Ctx, confirmed: bool, unsent: UnsentCheck<'_>) -> Option<Problem> {
    if ctx.is_local() {
        return Some(blocked_problem(
            "This is a test: JIRA_API_BASE is set, so proji removes no file.",
        ));
    }
    let (config, _, data_dir) = match read_config(ctx) {
        Ok(found) => found,
        Err(problem) => return Some(problem),
    };
    if let Some(why) = disconnect_blocked(ctx, &config) {
        return Some(blocked_problem(&why));
    }
    let pending = unsent(&data_dir);
    if !pending.is_empty() {
        return Some(blocked_problem(&format!(
            "There is work that is not on Jira yet: {} Send or discard it first. Nothing was removed.",
            pending.join(" ")
        )));
    }
    if !confirmed {
        return Some(problem_of(
            ProblemCode::ConfirmNeeded,
            "Disconnect needs your yes",
            "Confirm that you want to disconnect, or cancel. Nothing was removed.",
            None,
        ));
    }
    None
}

/// What Disconnect would remove and what stays. It changes nothing, and runs nothing. Blocking.
pub fn plan(ctx: &Ctx, unsent: UnsentCheck<'_>) -> DisconnectPlan {
    let nothing = |why: String| DisconnectPlan {
        blocked: Some(why),
        removes: Vec::new(),
        stays: Vec::new(),
    };
    if let Some(problem) = refusal(ctx, true, unsent) {
        return nothing(problem.fix);
    }
    let (config, config_dir, data_dir) = match read_config(ctx) {
        Ok(found) => found,
        Err(problem) => return nothing(problem.fix),
    };
    let removes = targets(&config.site)
        .iter()
        .filter(|target| std::fs::symlink_metadata(path_of(target, &config_dir, &data_dir)).is_ok())
        .map(|target| line(target, &config_dir, &data_dir))
        .collect();
    DisconnectPlan {
        blocked: None,
        removes,
        stays: stays(&data_dir),
    }
}

fn outcome(
    done: bool,
    problem: Option<Problem>,
    removed: Vec<PlanLine>,
    left: Vec<PlanLine>,
    text: String,
    data_dir: &Path,
) -> DisconnectOutcome {
    DisconnectOutcome {
        done,
        problem,
        removed,
        left,
        text,
        notes: stays(data_dir).into_iter().map(|l| l.what).collect(),
    }
}

pub fn refused(problem: Problem) -> DisconnectOutcome {
    DisconnectOutcome {
        done: false,
        text: "Nothing was removed.".to_owned(),
        problem: Some(problem),
        removed: Vec::new(),
        left: Vec::new(),
        notes: Vec::new(),
    }
}

/// Removes the connection. The caller has stopped this app's sync and requests. Blocking. See the
/// module text for the order, the lock and every stop.
pub fn run(
    ctx: &Ctx,
    confirmed: bool,
    unsent: UnsentCheck<'_>,
    hook: Hook<'_>,
) -> DisconnectOutcome {
    if let Some(problem) = refusal(ctx, confirmed, unsent) {
        return refused(problem);
    }
    let (config, config_dir, data_dir) = match read_config(ctx) {
        Ok(found) => found,
        Err(problem) => return refused(problem),
    };
    let list = targets(&config.site);
    // The folders, opened once. A folder that is not there holds nothing of ours.
    let config_located = match ctx.config_folder() {
        Ok(located) => located,
        Err(problem) => return refused(problem),
    };
    let data_located = match ctx.data_folder() {
        Ok(located) => located,
        Err(problem) => return refused(problem),
    };
    let config_folder = match save::open_folder(&config_located, false) {
        Ok(folder) => folder,
        Err(error) => return refused(save_problem(error, &config_dir)),
    };
    let data_folder = match save::open_folder(&data_located, false) {
        Ok(folder) => folder,
        Err(error) => return refused(save_problem(error, &data_dir)),
    };
    // The lock of the database: held until the end.
    let db_path = data_dir.join(name::file_name(&config.site, None));
    let _held = if data_folder.is_some() {
        match lock::try_lock(&db_path) {
            Ok(Some(held)) => Some(held),
            Ok(None) => {
                return refused(blocked_problem(
                    "Another copy of proji is syncing these saved issues. Close it, then restart proji and try again. Nothing was removed.",
                ));
            }
            Err(_) => {
                return refused(blocked_problem(
                    "The sync lock of the saved issues cannot be used. Nothing was removed.",
                ));
            }
        }
    } else {
        None
    };
    let mut removed: Vec<PlanLine> = Vec::new();
    for (index, target) in list.iter().enumerate() {
        let folder: Option<&Folder> = if target.in_data {
            data_folder.as_ref()
        } else {
            config_folder.as_ref()
        };
        let Some(folder) = folder else {
            continue; // no folder: nothing of ours is in it
        };
        let result = hook(&target.name)
            .map_err(|_| Refused::Failed)
            .and_then(|()| remove_regular(folder, &target.name));
        match result {
            Ok(Removed::Yes) => removed.push(line(target, &config_dir, &data_dir)),
            Ok(Removed::Absent) => {}
            Err(why) => {
                let left: Vec<PlanLine> = list[index..]
                    .iter()
                    .filter(|t| {
                        let folder = if t.in_data {
                            data_folder.as_ref()
                        } else {
                            config_folder.as_ref()
                        };
                        folder.is_some_and(|f| exists(f, &t.name))
                    })
                    .map(|t| line(t, &config_dir, &data_dir))
                    .collect();
                let reason = match why {
                    Refused::NotRegular => {
                        "is not a regular file (proji never removes a link or a folder)"
                    }
                    Refused::WrongOwner => "belongs to another user",
                    Refused::Linked => "has more than one hard link",
                    Refused::Failed => "could not be removed",
                };
                let problem = problem_of(
                    ProblemCode::SaveFailed,
                    "Disconnect stopped part way",
                    format!(
                        "{} {reason}. The files above were removed. The files below are left. Fix the cause, then disconnect again: it removes only what is left.",
                        target.name
                    ),
                    Some(target.name.as_str()),
                );
                return outcome(
                    false,
                    Some(problem),
                    removed,
                    left,
                    "Disconnect did not finish.".to_owned(),
                    &data_dir,
                );
            }
        }
    }
    let text = if removed.is_empty() {
        "There was nothing to remove. This connection is gone.".to_owned()
    } else {
        "The connection is removed. The token still works at Atlassian until you revoke it there."
            .to_owned()
    };
    outcome(true, None, removed, Vec::new(), text, &data_dir)
}
