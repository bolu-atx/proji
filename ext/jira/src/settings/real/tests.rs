//! Settings, "Changes on this Jira site" (story 8.6), on temporary folders. Nothing here makes a
//! request.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use super::*;
use crate::api::Timeouts;
use crate::sync::engine::Options;
use crate::sync::open::{SharedEnv, open_with, prepare_with};

const SITE: &str = "https://proji-test.invalid";

struct World {
    _root: tempfile::TempDir,
    config: PathBuf,
    ctx: Ctx,
    engine: Arc<Engine>,
}

fn env(config: &std::path::Path, data: &std::path::Path, test_server: bool) -> SharedEnv {
    let mut vars: HashMap<&str, OsString> = [
        ("PROJI_CONFIG_DIR", config.as_os_str().to_owned()),
        ("PROJI_DATA_DIR", data.as_os_str().to_owned()),
        ("JIRA_API_TOKEN", OsString::from("not-a-token")),
        ("PROJI_HTTP_TIMEOUT_MS", OsString::from("2000")),
    ]
    .into_iter()
    .collect();
    if test_server {
        vars.insert("JIRA_API_BASE", OsString::from("http://127.0.0.1:9"));
    }
    Arc::new(move |name| vars.get(name).cloned())
}

/// A real site with two synced projects, and `account` as the saved account.
fn world(account: Option<&str>) -> World {
    let root = tempfile::tempdir().unwrap();
    let (config, data) = (root.path().join("config"), root.path().join("data"));
    std::fs::create_dir(&config).unwrap();
    std::fs::write(
        config.join("config.toml"),
        format!("site = \"{SITE}\"\nemail = \"you@example.com\"\nprojects = [\"APP\"]\n"),
    )
    .unwrap();
    let env = env(&config, &data, false);
    let prepare = prepare_with(env.clone(), None);
    let engine = open_with(env.clone(), None, prepare, Options::default())
        .unwrap_or_else(|problem| panic!("{problem:?}"))
        .engine;
    engine
        .store()
        .write(|tx| {
            tx.execute(
                "UPDATE sync_state SET account_id = ?1, account_name = 'Test Person'",
                [account],
            )?;
            for (id, key, name) in [("10", "APP", "App Platform"), ("11", "OPS", "Operations")] {
                tx.execute(
                    "INSERT INTO projects (id, key, name, last_synced_at)
                     VALUES (?1, ?2, ?3, '2027-01-01T00:00:00Z')",
                    [id, key, name],
                )?;
            }
            Ok(())
        })
        .unwrap();
    World {
        _root: root,
        config,
        ctx: Ctx {
            env,
            home: None,
            timeouts: Timeouts::default(),
        },
        engine,
    }
}

fn request(step: RealStep, project: Option<&str>, actions: &[&str]) -> RealRequest {
    RealRequest {
        step,
        project: project.map(str::to_owned),
        actions: actions.iter().map(|word| (*word).to_owned()).collect(),
        fingerprint: None,
    }
}

impl World {
    fn apply(&self, request: &RealRequest) -> RealView {
        apply(&self.ctx, Some(&self.engine), request)
    }

    fn file(&self) -> Option<Permission> {
        file::read(&self.config).unwrap()
    }

    /// Reviews a choice and says yes to exactly what it said.
    fn allow(&self, project: &str, actions: &[&str]) -> RealView {
        let review = self.apply(&request(RealStep::Review, Some(project), actions));
        let mut yes = request(RealStep::Allow, Some(project), actions);
        yes.fingerprint = Some(review.review.unwrap().fingerprint);
        self.apply(&yes)
    }
}

#[test]
fn it_is_off_until_a_person_reviews_a_choice_and_says_yes() {
    let world = world(Some("acc-1"));
    let view = world.apply(&request(RealStep::View, None, &[]));
    assert!(view.can_allow && !view.on);
    assert_eq!(view.text, OFF);
    assert_eq!(view.allowed_project, None);
    assert!(view.allowed_actions.is_empty());
    assert_eq!(view.projects.len(), 2);
    assert_eq!(view.actions.len(), 5);
    assert!(world.engine.real_note().is_none());

    let reviewed = world.apply(&request(
        RealStep::Review,
        Some("10"),
        &["comment", "status"],
    ));
    let lines = reviewed.review.unwrap().lines;
    assert_eq!(lines[0], format!("Site: {SITE}"));
    assert_eq!(lines[1], "Account: Test Person (acc-1)");
    assert_eq!(lines[2], "Project: APP, App Platform (ID 10)");
    assert!(
        lines[3].contains("status") && lines[4].contains("comment"),
        "{lines:?}"
    );
    assert!(lines.contains(&NEVER.to_owned()));
    assert_eq!(world.file(), None, "a review writes nothing");

    let allowed = world.allow("10", &["comment", "status"]);
    assert!(allowed.on, "{allowed:?}");
    assert_eq!(allowed.text, "On for project APP.");
    // The form starts with what is allowed.
    assert_eq!(allowed.allowed_project.as_deref(), Some("10"));
    assert_eq!(allowed.allowed_actions, ["status", "comment"]);
    let saved = world.file().unwrap();
    assert_eq!(
        (saved.site.as_str(), saved.account_id.as_str()),
        (SITE, "acc-1")
    );
    assert_eq!(saved.project.key, "APP");
    assert_eq!(saved.actions, [Action::Status, Action::Comment]);
    let note = world.engine.real_note().unwrap();
    assert_eq!(note.badge, "Real changes: APP");
    assert!(note.note.contains(SITE));
    assert!(world.engine.changes_here());
}

#[test]
fn a_yes_to_something_else_than_was_reviewed_allows_nothing() {
    let world = world(Some("acc-1"));
    let review = world.apply(&request(RealStep::Review, Some("10"), &["comment"]));
    let fingerprint = review.review.unwrap().fingerprint;
    for (project, actions, seen) in [
        ("11", &["comment"][..], Some(fingerprint.as_str())),
        ("10", &["comment", "labels"][..], Some(fingerprint.as_str())),
        ("10", &["comment"][..], None),
    ] {
        let mut yes = request(RealStep::Allow, Some(project), actions);
        yes.fingerprint = seen.map(str::to_owned);
        let answer = world.apply(&yes);
        assert!(!answer.on && answer.problem.is_some() && answer.review.is_some());
        assert_eq!(world.file(), None);
    }
}

#[test]
fn moves_are_a_choice_of_their_own_and_the_review_says_what_a_move_does() {
    let world = world(Some("acc-1"));
    let lines = |actions: &[&str]| {
        let view = world.apply(&request(RealStep::Review, Some("10"), actions));
        view.review.unwrap().lines
    };
    let others = ["status", "assignee", "comment", "labels"];
    assert!(!lines(&others).iter().any(|line| line == MOVE_NOTE));
    assert!(lines(&["move"]).iter().any(|line| line == MOVE_NOTE));
    assert!(lines(&["move"]).iter().any(|line| line == NEVER));
    // A permission that allows the rest does not allow moves.
    world.allow("10", &others);
    assert!(!world.file().unwrap().actions.contains(&Action::Move));
    world.allow("10", &["move"]);
    assert_eq!(world.file().unwrap().actions, [Action::Move]);
}

#[test]
fn a_choice_needs_one_synced_project_and_a_known_action() {
    let world = world(Some("acc-1"));
    for (project, actions) in [
        (None, &["comment"][..]),
        (Some("99"), &["comment"][..]),
        (Some("10"), &[][..]),
        (Some("10"), &["sprint"][..]),
        (Some("10"), &["comment", "rank"][..]),
    ] {
        let answer = world.apply(&request(RealStep::Review, project, actions));
        assert!(
            answer.review.is_none() && answer.problem.is_some(),
            "{project:?} {actions:?}"
        );
    }
}

#[test]
fn a_key_that_two_saved_projects_have_cannot_be_allowed() {
    // A project was deleted and another one got its key: which one is meant is not known.
    let world = world(Some("acc-1"));
    let reviewed = world.apply(&request(RealStep::Review, Some("10"), &["comment"]));
    let fingerprint = reviewed.review.unwrap().fingerprint;
    world
        .engine
        .store()
        .write(|tx| {
            tx.execute(
                "INSERT INTO projects (id, key, name, last_synced_at)
                 VALUES ('12', 'APP', 'App Platform', '2027-01-01T00:00:00Z')",
                [],
            )?;
            Ok(())
        })
        .unwrap();
    for id in ["10", "12"] {
        let mut yes = request(RealStep::Allow, Some(id), &["comment"]);
        yes.fingerprint = Some(fingerprint.clone());
        let answer = world.apply(&yes);
        assert!(!answer.on && answer.review.is_none(), "{answer:?}");
        assert!(answer.problem.unwrap().contains("Two saved projects"));
        assert_eq!(world.file(), None);
    }
    let other = world.apply(&request(RealStep::Review, Some("11"), &["comment"]));
    assert!(other.review.is_some());
}

#[test]
fn turning_it_off_removes_the_file_at_once() {
    let world = world(Some("acc-1"));
    assert!(world.allow("10", &["labels"]).on);
    let off = world.apply(&request(RealStep::Off, None, &[]));
    assert!(!off.on);
    assert_eq!(world.file(), None);
    assert!(world.engine.real_note().is_none() && !world.engine.changes_here());
    // And a file that cannot be read can be turned off too.
    std::fs::write(world.config.join(file::FILE_NAME), "broken").unwrap();
    let view = world.apply(&request(RealStep::View, None, &[]));
    assert!(!view.on && view.text.contains("cannot be read"), "{view:?}");
    assert_eq!(world.apply(&request(RealStep::Off, None, &[])).text, OFF);
}

#[test]
fn nothing_can_be_allowed_with_a_test_server_or_before_the_first_sync() {
    let mut local = world(Some("acc-1"));
    local.ctx.env = env(&local.config, &local.config, true);
    let answer = local.apply(&request(RealStep::Review, Some("10"), &["comment"]));
    assert!(!answer.can_allow && answer.review.is_none());
    let mut yes = request(RealStep::Allow, Some("10"), &["comment"]);
    yes.fingerprint = Some("0".repeat(16));
    local.apply(&yes);
    assert_eq!(local.file(), None);

    let unsynced = world(None);
    let answer = unsynced.apply(&request(RealStep::Review, Some("10"), &["comment"]));
    assert!(!answer.can_allow && answer.text.contains("Sync once first"));
}

#[test]
fn disconnect_removes_the_permission_first() {
    use crate::settings::disconnect;
    use crate::settings::unsent::unsent_work;
    let mut world = world(Some("acc-1"));
    assert!(world.allow("10", &["comment"]).on);
    // Disconnect refuses while a variable holds the token: only the folders are set.
    let folders: HashMap<&str, OsString> = [
        ("PROJI_CONFIG_DIR", world.config.clone().into_os_string()),
        (
            "PROJI_DATA_DIR",
            world.config.with_file_name("data").into_os_string(),
        ),
    ]
    .into_iter()
    .collect();
    world.ctx.env = Arc::new(move |name| folders.get(name).cloned());
    let names = |line: &crate::settings::view::PlanLine| {
        let path = line.path.as_deref();
        path.is_some_and(|path| path.ends_with(file::FILE_NAME))
    };
    let plan = disconnect::plan(&world.ctx, false, &unsent_work);
    assert!(names(&plan.removes[0]), "{:?}", plan.removes);
    world.engine.stop();
    world.engine.join_all();
    let done = disconnect::run(&world.ctx, &plan.fingerprint, &unsent_work, &|_| Ok(()));
    assert!(names(&done.removed[0]), "{done:?}");
    assert!(!world.config.join(file::FILE_NAME).exists());
}
