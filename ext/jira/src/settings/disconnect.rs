//! Disconnect: remove this connection's token, settings and saved issues, and nothing else.
//!
//! # What is removed, in this order
//!
//! First `real-changes.toml` (the permission for changes, if there is one), then `credentials.json`
//! (the token), then `config.toml` (the settings), then `<db>-wal`,
//! `<db>-shm` and `<db>` (the saved issues of this site). `<db>` is the file that `store/name.rs`
//! makes from the saved site. Nothing else: no wildcard, no folder, no other site's or account's
//! database, no file that proji does not know, and nothing through a link.
//!
//! # What is never removed
//!
//! - **Both lock files** (`<db>.lock` and `changes-<site>.sqlite.lock`). A lock belongs to an open
//!   file. If a lock file were deleted while a process holds it, another process could make a new file
//!   with the same name and lock it: two processes would then both hold "the lock". An empty lock
//!   file that stays is harmless.
//! - **The unsent work** (`changes-<site>.sqlite`, its `-wal` and `-shm` files and its lock file):
//!   the changes to Jira and the comment drafts of every account of this site. The person is WARNED
//!   (`unsent.rs` makes the sentences), not refused: the work stays on this Mac and shows again if the
//!   same site and the same account are connected again.
//!
//! The token goes first, so that a stop never leaves an old token next to other settings. The
//! settings go second: from then on the app is "not set up" and starts no sync. The `-wal` file goes
//! before the database: a stale `-wal` next to a new database could be replayed into it.
//!
//! # Every stop (what a crash or a failed step leaves)
//!
//! | Stopped after | On disk | The next start |
//! | --- | --- | --- |
//! | nothing | all | as before |
//! | `credentials.json` | settings, issues, unsent work | the settings have no token: onboarding asks for one |
//! | `config.toml` | issues, unsent work | not set up: onboarding. The same site later finds its issues and its unsent work (the account check protects them) |
//! | `-wal`, `-shm`, `<db>` | maybe a database, unsent work | not set up: onboarding |
//! | all of them | the lock files, unsent work | not set up |
//!
//! A step that fails stops the run and says what was removed and what is left. Running it again
//! removes what is left (a name that is gone is skipped), so repeating is safe. The locks are released
//! by the system when the process ends, so a crash never leaves one held.
//!
//! # The two locks
//!
//! There are two locks, both `flock` on a file (`sync/lock.rs`), and no taker blocks on either: each
//! one uses `try_lock`. A person's comment, move or check tries the write lock again for at most 30
//! seconds while this app has queued changes, and it holds no other lock then. The order is always: the sync lock of `<db>`, then the write lock of
//! the changes file. (The sync worker holds the sync lock and, in its checks of unclear changes,
//! takes the write lock in the same order. A change that is being sent holds only the write lock.)
//! Nothing waits for one lock while it holds another, so there is no deadlock, whatever the order.
//!
//! - The **sync lock** shows a sync of this database in another copy of the app. This app's own sync
//!   holds it too: [`refusal`] is told that (`own_sync`), so that our own sync is never reported as
//!   another copy. After the caller stopped the engine, [`run`] takes it for real.
//! - The **write lock** is held while a change is being sent. If it is held, Disconnect refuses with
//!   words, BEFORE anything is stopped or removed. If the changes file does not exist, nothing is
//!   locked, and neither the file nor its lock file is made.
//!
//! [`run`] holds both to the end. It checks the person's yes AGAIN under the locks: the yes is for
//! the warnings that the panel showed (`fingerprint`). If they differ, nothing is removed and the new
//! plan comes back. The one difference that is fine then is that this app's queued changes are gone:
//! the warning said that Disconnect cancels them.
//!
//! # Refusals before anything is touched
//!
//! No yes; a yes for other warnings; a test run; the settings cannot be read; `token_command` or
//! `JIRA_API_TOKEN` (proji never removes either, and the app would connect again by itself); a sync in
//! another copy; a change that is being sent.
//!
//! # A refusal after the stop
//!
//! `Session::disconnect` stops this app's engine after the refusals above and before [`run`]. If
//! [`run`] then refuses (a race: another copy started a sync, a change began to be sent), this app
//! has no engine. The words say so: pressing Disconnect again works (it needs no engine), and if the
//! person does not disconnect, a restart brings the sync back. Nothing restarts the engine by itself.

use std::io;
use std::path::{Path, PathBuf};

use crate::config::{self, Config};
use crate::credentials::FILE_NAME as CREDENTIALS;
use crate::onboarding::review::save_problem;
use crate::onboarding::save::{self, Folder};
use crate::report::{Problem, ProblemCode};
use crate::store::{name, outbox};
use crate::sync::lock;

use super::read::disconnect_blocked;
use super::remove::{Refused, Removed, exists, remove_regular};
use super::unsent::{Work, lasting};
use super::view::{DisconnectOutcome, DisconnectPlan, PlanLine};
use super::{Ctx, problem_of};

/// Looks for work that is not on Jira yet in the changes file at the given path. It returns one
/// sentence for each thing that it finds, and nothing if there is none. It only warns.
/// [`super::unsent::unsent_work`] is the real one. A test passes its own.
pub type UnsentCheck<'a> = &'a dyn Fn(&Path) -> Work;

/// Runs before the removal of each file, with its name. A test makes one fail.
pub type Hook<'a> = &'a dyn Fn(&str) -> io::Result<()>;

#[derive(Debug, Clone)]
struct Target {
    in_data: bool,
    name: String,
    what: &'static str,
}

/// The files of this connection, in the order they are removed. The permission for changes is
/// one of them only where there is such a file.
fn targets(site: &str, config_dir: &Path) -> Vec<Target> {
    let db = name::file_name(site, None);
    let t = |in_data: bool, name: String, what: &'static str| Target {
        in_data,
        name,
        what,
    };
    // The permission goes first: whatever stops later, nothing can be changed any more.
    let permission = there(&config_dir.join(crate::permission::file::FILE_NAME)).then(|| {
        t(
            false,
            crate::permission::file::FILE_NAME.to_owned(),
            "The permission for changes on this site (real-changes.toml)",
        )
    });
    let mut list = vec![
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
        t(true, db, "The saved issues of this site"),
    ];
    if let Some(permission) = permission {
        list.insert(0, permission);
    }
    list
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
fn stays(data_dir: &Path, db: &str) -> Vec<PlanLine> {
    let changes = outbox::file_name(db);
    vec![
        text_line(&format!(
            "The saved issues of other sites and accounts, and any other file in {}.",
            data_dir.display()
        )),
        text_line(&format!(
            "The unsent changes and comment drafts of this site: {changes}, its -wal and -shm files and {changes}.lock. They are never removed here."
        )),
        text_line(&format!(
            "The sync lock file {db}.lock. It is empty. It stays so that two copies of proji can never hold a lock on two different files with one name."
        )),
        text_line("Files that proji does not know. They are never removed here."),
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

/// What the person must do after a refusal. After the stop, this app has no engine.
fn after(stopped: bool) -> &'static str {
    if stopped {
        "This copy of proji has already stopped its own sync. Press Disconnect again when you can. If you do not disconnect, restart proji to sync again. Nothing was removed."
    } else {
        "Nothing was stopped or removed."
    }
}

fn other_copy(stopped: bool) -> Problem {
    blocked_problem(&format!(
        "Another copy of proji is syncing these saved issues. Close it, then try again. {}",
        after(stopped)
    ))
}

fn sending(stopped: bool) -> Problem {
    blocked_problem(&format!(
        "A change to Jira is being sent now, here or in another copy of proji. Wait until it ends, then try again. {}",
        after(stopped)
    ))
}

fn lock_unusable(what: &str) -> Problem {
    blocked_problem(&format!(
        "The {what} lock cannot be used, so proji cannot be sure that nothing else runs. Nothing was removed."
    ))
}

fn read_config(ctx: &Ctx) -> Result<(Config, PathBuf, PathBuf), Problem> {
    let config_dir = ctx.config_folder()?.path;
    let data_dir = ctx.data_folder()?.path;
    let config =
        config::load(&config_dir, false).map_err(|error| crate::problem::config(&error))?;
    Ok((config, config_dir, data_dir))
}

/// True if a name exists (a link counts), looked at without following a link.
fn there(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// What a call needs after the checks: the settings, the folders and the two paths.
struct Ready {
    config: Config,
    config_dir: PathBuf,
    data_dir: PathBuf,
    db: String,
    db_path: PathBuf,
    changes_path: PathBuf,
}

/// The short fingerprint of the warnings that the panel shows. The call sends it back as the yes.
/// With no warnings it is still a fixed text, so that "no warnings" can be confirmed too.
///
/// One part is for all the warnings, and one for those that last after this app's queue was
/// cancelled (`unsent::lasting`). Before the engine is stopped, the whole yes must fit. After it,
/// the queued changes are gone because of this very yes, so only the second part must still fit.
///
/// A third part says which queued changes have gone out (`Work::went_out`). The warning says that what
/// waits is not sent. If one is sent after the yes, here or by another copy, and whatever Jira
/// answers, this part changes and the yes does not fit any more.
pub fn fingerprint(work: &Work) -> String {
    let part = |list: &[String]| format!("{:016x}", name::fnv1a(list.join("\n").as_bytes()));
    let (all, stays) = (part(&work.warnings), part(&lasting(&work.warnings)));
    format!("{all}-{stays}-{:016x}", work.went_out)
}

/// How the yes fits what is there now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fit {
    Yes,
    /// The warnings are others.
    Warnings,
    /// A change left the queue after the yes: it can have been sent.
    WentOut,
}

/// Whether the yes `shown` still fits. See [`fingerprint`].
fn fit(shown: &str, work: &Work, stopped: bool) -> Fit {
    let now = fingerprint(work);
    let parts = |text: &str| -> Option<[String; 3]> {
        let parts: Vec<String> = text.split('-').map(str::to_owned).collect();
        parts.try_into().ok()
    };
    let (Some(shown), Some(now)) = (parts(shown), parts(&now)) else {
        return Fit::Warnings;
    };
    if shown[2] != now[2] {
        Fit::WentOut
    } else if shown[1] != now[1] || (!stopped && shown[0] != now[0]) {
        Fit::Warnings
    } else {
        Fit::Yes
    }
}

/// The checks that need no yes. They probe the two locks and let them go at once (see the module
/// text). `own_sync` says that this app's own sync may hold the sync lock: that is not "another
/// copy". `stopped` says that the engine was already stopped (it changes the words).
fn check(ctx: &Ctx, own_sync: bool, stopped: bool) -> Result<Ready, Problem> {
    if ctx.is_local() {
        return Err(blocked_problem(
            "This is a test: JIRA_API_BASE is set, so proji removes no file.",
        ));
    }
    let (config, config_dir, data_dir) = read_config(ctx)?;
    if let Some(why) = disconnect_blocked(ctx, &config) {
        return Err(blocked_problem(&why));
    }
    let db = name::file_name(&config.site, None);
    let db_path = data_dir.join(&db);
    let changes_path = data_dir.join(outbox::file_name(&db));
    // The sync lock first, then the write lock. Only a file that is there is locked: a lock must
    // never make a file (or a lock file) that the connection did not have.
    if there(&db_path) {
        match lock::try_lock(&db_path) {
            Ok(Some(_released)) => {}
            Ok(None) if own_sync => {}
            Ok(None) => return Err(other_copy(stopped)),
            Err(_) => return Err(lock_unusable("sync")),
        }
    }
    if there(&changes_path) {
        match lock::try_lock(&changes_path) {
            Ok(Some(_released)) => {}
            Ok(None) => return Err(sending(stopped)),
            Err(_) => return Err(lock_unusable("write")),
        }
    }
    Ok(Ready {
        config,
        config_dir,
        data_dir,
        db,
        db_path,
        changes_path,
    })
}

fn plan_of(ready: &Ready, work: Work) -> DisconnectPlan {
    let removes = targets(&ready.config.site, &ready.config_dir)
        .iter()
        .filter(|target| {
            std::fs::symlink_metadata(path_of(target, &ready.config_dir, &ready.data_dir)).is_ok()
        })
        .map(|target| line(target, &ready.config_dir, &ready.data_dir))
        .collect();
    DisconnectPlan {
        blocked: None,
        fingerprint: fingerprint(&work),
        warnings: work.warnings,
        removes,
        stays: stays(&ready.data_dir, &ready.db),
    }
}

fn changed_problem(fits: Fit, stopped: bool) -> Problem {
    let (title, what) = if fits == Fit::WentOut {
        (
            "A change may have been sent",
            "After the panel opened, a waiting change left the queue, so Jira may have made it. Look at the issue in Jira. Read the new warnings, if there are any, then confirm again.",
        )
    } else {
        (
            "The warnings changed",
            "What stays on this Mac is not what the panel showed. Read the new warnings, then confirm again.",
        )
    };
    problem_of(
        ProblemCode::ConfirmNeeded,
        title,
        format!("{what} {}", after(stopped)),
        None,
    )
}

/// Every check, the yes included. `Err` is the answer that refuses (boxed: it is big).
fn gate(
    ctx: &Ctx,
    shown: &str,
    own_sync: bool,
    stopped: bool,
    unsent: UnsentCheck<'_>,
) -> Result<Ready, Box<DisconnectOutcome>> {
    let ready = check(ctx, own_sync, stopped).map_err(|p| Box::new(refused(p)))?;
    let work = unsent(&ready.changes_path);
    if shown.is_empty() {
        return Err(Box::new(refused(problem_of(
            ProblemCode::ConfirmNeeded,
            "Disconnect needs your yes",
            "Confirm that you want to disconnect, or cancel. Nothing was removed.",
            None,
        ))));
    }
    let fits = fit(shown, &work, stopped);
    if fits != Fit::Yes {
        let mut answer = refused(changed_problem(fits, stopped));
        answer.plan = Some(plan_of(&ready, work));
        return Err(Box::new(answer));
    }
    Ok(ready)
}

/// Why nothing can be removed now, before anything is touched, as a ready answer. `shown` is the
/// person's yes: the fingerprint of the warnings that the panel showed (empty is no yes).
/// `own_sync` says that this app's own sync may hold the sync lock.
pub fn refusal(
    ctx: &Ctx,
    shown: &str,
    own_sync: bool,
    unsent: UnsentCheck<'_>,
) -> Option<DisconnectOutcome> {
    gate(ctx, shown, own_sync, false, unsent).err().map(|b| *b)
}

/// What Disconnect would remove, what stays and what it warns about. It changes nothing, and runs
/// nothing. Blocking.
pub fn plan(ctx: &Ctx, own_sync: bool, unsent: UnsentCheck<'_>) -> DisconnectPlan {
    match check(ctx, own_sync, false) {
        Err(problem) => DisconnectPlan {
            blocked: Some(problem.fix),
            fingerprint: String::new(),
            warnings: Vec::new(),
            removes: Vec::new(),
            stays: Vec::new(),
        },
        Ok(ready) => {
            let work = unsent(&ready.changes_path);
            plan_of(&ready, work)
        }
    }
}

fn outcome(
    done: bool,
    problem: Option<Problem>,
    removed: Vec<PlanLine>,
    left: Vec<PlanLine>,
    text: String,
    ready: &Ready,
) -> DisconnectOutcome {
    DisconnectOutcome {
        done,
        problem,
        removed,
        left,
        text,
        notes: stays(&ready.data_dir, &ready.db)
            .into_iter()
            .map(|l| l.what)
            .collect(),
        plan: None,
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
        plan: None,
    }
}

/// Removes the connection. The caller has stopped this app's sync and requests. Blocking. See the
/// module text for the order, the two locks and every stop.
pub fn run(ctx: &Ctx, shown: &str, unsent: UnsentCheck<'_>, hook: Hook<'_>) -> DisconnectOutcome {
    // The engine is stopped: its own sync is gone, so a held sync lock is another copy.
    let ready = match gate(ctx, shown, false, true, unsent) {
        Ok(found) => found,
        Err(answer) => return *answer,
    };
    let list = targets(&ready.config.site, &ready.config_dir);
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
        Err(error) => return refused(save_problem(error, &ready.config_dir)),
    };
    let data_folder = match save::open_folder(&data_located, false) {
        Ok(folder) => folder,
        Err(error) => return refused(save_problem(error, &ready.data_dir)),
    };
    // The two locks, held until the end, never waited for, and never removed.
    let _sync = if data_folder.is_some() {
        match lock::try_lock(&ready.db_path) {
            Ok(Some(held)) => Some(held),
            Ok(None) => return refused(other_copy(true)),
            Err(_) => return refused(lock_unusable("sync")),
        }
    } else {
        None
    };
    let _write = if data_folder.is_some() && there(&ready.changes_path) {
        match lock::try_lock(&ready.changes_path) {
            Ok(Some(held)) => Some(held),
            Ok(None) => return refused(sending(true)),
            Err(_) => return refused(lock_unusable("write")),
        }
    } else {
        None
    };
    // The yes was for the warnings that the panel showed. Nobody can write the changes file now, so
    // this look is the last one.
    let work = unsent(&ready.changes_path);
    let fits = fit(shown, &work, true);
    if fits != Fit::Yes {
        let mut answer = refused(changed_problem(fits, true));
        answer.plan = Some(plan_of(&ready, work));
        return answer;
    }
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
            Ok(Removed::Yes) => {
                removed.push(line(target, &ready.config_dir, &ready.data_dir));
            }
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
                    .map(|t| line(t, &ready.config_dir, &ready.data_dir))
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
                    &ready,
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
    outcome(true, None, removed, Vec::new(), text, &ready)
}
