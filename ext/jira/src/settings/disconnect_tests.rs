// Tests of Disconnect: the order, every step failing, repeating, links, the lock, other sites, every
// refusal. Every file is made by the test in its own temporary folder. NONE OF THESE TESTS HAS BEEN RUN.

use std::cell::RefCell;
use std::io;
use std::path::Path;

use crate::report::ProblemCode;
use crate::store::name;
use crate::sync::lock;

use super::disconnect::{fingerprint, plan, refusal, run};
use super::tests::{Dirs, SITE, TOKEN, connect, ctx, dirs, names, write};
use super::unsent::Work;

fn db() -> String {
    name::file_name(SITE, None)
}

fn all_files() -> Vec<String> {
    let db = db();
    vec![format!("{db}-wal"), format!("{db}-shm"), db.clone()]
}

fn nothing(_: &Path) -> Work {
    Work::default()
}

/// The person's yes when there is nothing to warn about.
fn yes() -> String {
    fingerprint(&Work::default())
}

fn ok_hook(_: &str) -> io::Result<()> {
    Ok(())
}

/// Other things that must never be removed.
fn extras(d: &Dirs) {
    let other = name::file_name("https://other.atlassian.net", None);
    for file in [
        other.clone(),
        format!("{other}-wal"),
        format!("{other}.lock"),
        "drafts-and-pending.sqlite".to_owned(),
        "notes.txt".to_owned(),
    ] {
        write(&d.data.join(file), b"not ours to remove", 0o600);
    }
    std::fs::create_dir(d.data.join("a-folder")).unwrap();
    write(
        &d.data.join("a-folder").join("inside.txt"),
        b"inside",
        0o600,
    );
}

fn extras_stay(d: &Dirs) {
    let other = name::file_name("https://other.atlassian.net", None);
    let found = names(&d.data);
    for file in [
        other.clone(),
        format!("{other}-wal"),
        format!("{other}.lock"),
        "drafts-and-pending.sqlite".to_owned(),
        "notes.txt".to_owned(),
        "a-folder".to_owned(),
    ] {
        assert!(found.contains(&file), "{file} is gone: {found:?}");
    }
    assert!(d.data.join("a-folder").join("inside.txt").exists());
}

#[test]
fn it_removes_exactly_this_connection_in_the_safe_order_and_nothing_else() {
    let d = dirs();
    connect(&d, "");
    extras(&d);
    let order = RefCell::new(Vec::new());
    let hook = |name: &str| {
        order.borrow_mut().push(name.to_owned());
        Ok(())
    };
    let outcome = run(&ctx(&d, &[]), &yes(), &nothing, &hook);
    assert!(outcome.done && outcome.problem.is_none(), "{outcome:?}");
    let db = db();
    assert_eq!(
        *order.borrow(),
        [
            "credentials.json",
            "config.toml",
            &format!("{db}-wal"),
            &format!("{db}-shm"),
            &db
        ],
        "the token first, the settings second, the -wal before the database; no lock file"
    );
    assert_eq!(outcome.removed.len(), 5);
    assert!(
        d.data.join(format!("{db}.lock")).exists(),
        "the sync lock file is never removed"
    );
    assert!(outcome.removed.iter().all(|line| {
        line.path
            .as_deref()
            .is_some_and(|p| p.starts_with(d.root.path().to_str().unwrap()))
    }));
    assert!(names(&d.config).is_empty());
    extras_stay(&d);
    assert!(outcome.notes.iter().any(|n| n.contains("revoke")));
    assert!(!format!("{outcome:?}").contains(TOKEN));
}

#[test]
fn disconnecting_twice_is_safe_and_the_second_run_removes_nothing() {
    let d = dirs();
    connect(&d, "");
    extras(&d);
    assert!(run(&ctx(&d, &[]), &yes(), &nothing, &ok_hook).done);
    // With no settings the second run cannot read the site: it refuses and changes nothing.
    let again = run(&ctx(&d, &[]), &yes(), &nothing, &ok_hook);
    assert!(!again.done && again.removed.is_empty());
    extras_stay(&d);
}

#[test]
fn a_step_that_fails_says_what_was_removed_and_what_is_left_and_a_rerun_finishes() {
    let db = db();
    let order = [
        "credentials.json".to_owned(),
        "config.toml".to_owned(),
        format!("{db}-wal"),
        format!("{db}-shm"),
        db.clone(),
    ];
    for (index, failing) in order.iter().enumerate() {
        let d = dirs();
        connect(&d, "");
        extras(&d);
        let hook = |name: &str| {
            if name == failing {
                Err(io::Error::other("a test failure"))
            } else {
                Ok(())
            }
        };
        let outcome = run(&ctx(&d, &[]), &yes(), &nothing, &hook);
        assert!(!outcome.done, "{failing}");
        assert_eq!(
            outcome.removed.len(),
            index,
            "{failing}: removed {:?}",
            outcome.removed
        );
        assert_eq!(
            outcome.left.len(),
            order.len() - index,
            "{failing}: left {:?}",
            outcome.left
        );
        assert!(outcome.problem.is_some());
        extras_stay(&d);
        // The state on disk is what the outcome says.
        for name in &order[..index] {
            assert!(
                !d.config.join(name).exists() && !d.data.join(name).exists(),
                "{name}"
            );
        }
        // Once the settings are gone, a rerun cannot read the site: that is the "not set up" state.
        if index >= 2 {
            assert!(!d.config.join("config.toml").exists());
        } else {
            let again = run(&ctx(&d, &[]), &yes(), &nothing, &ok_hook);
            assert!(again.done, "{failing}: {again:?}");
        }
    }
}

#[test]
fn a_held_lock_means_another_copy_syncs_and_nothing_is_removed() {
    let d = dirs();
    connect(&d, "");
    let held = lock::try_lock(&d.data.join(db())).unwrap().unwrap();
    let outcome = run(&ctx(&d, &[]), &yes(), &nothing, &ok_hook);
    assert!(!outcome.done && outcome.removed.is_empty());
    assert!(outcome.problem.unwrap().fix.contains("Another copy"));
    assert!(d.config.join("config.toml").exists() && d.config.join("credentials.json").exists());
    for file in all_files() {
        assert!(d.data.join(file).exists());
    }
    drop(held);
    assert!(run(&ctx(&d, &[]), &yes(), &nothing, &ok_hook).done);
}

#[test]
fn a_link_in_place_of_a_file_is_never_followed_or_removed() {
    let d = dirs();
    connect(&d, "");
    let target = d.root.path().join("precious.txt");
    write(&target, b"precious", 0o600);
    std::fs::remove_file(d.config.join("credentials.json")).unwrap();
    std::os::unix::fs::symlink(&target, d.config.join("credentials.json")).unwrap();
    let outcome = run(&ctx(&d, &[]), &yes(), &nothing, &ok_hook);
    assert!(!outcome.done && outcome.removed.is_empty(), "{outcome:?}");
    assert_eq!(std::fs::read(&target).unwrap(), b"precious");
    assert!(
        std::fs::symlink_metadata(d.config.join("credentials.json"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(
        d.config.join("config.toml").exists(),
        "the settings stay: the token step stopped first"
    );
}

#[test]
fn a_database_with_a_second_hard_link_is_refused_after_the_earlier_steps() {
    let d = dirs();
    connect(&d, "");
    let elsewhere = d.root.path().join("second-name.sqlite");
    std::fs::hard_link(d.data.join(db()), &elsewhere).unwrap();
    let outcome = run(&ctx(&d, &[]), &yes(), &nothing, &ok_hook);
    assert!(!outcome.done);
    assert!(outcome.problem.unwrap().fix.contains("hard link"));
    assert!(d.data.join(db()).exists() && elsewhere.exists());
    assert!(
        !d.config.join("credentials.json").exists(),
        "the earlier steps were done and are reported"
    );
    assert_eq!(outcome.removed.len(), 4);
}

#[test]
fn a_folder_with_a_database_name_is_never_removed() {
    let d = dirs();
    connect(&d, "");
    std::fs::remove_file(d.data.join(db())).unwrap();
    std::fs::create_dir(d.data.join(db())).unwrap();
    let outcome = run(&ctx(&d, &[]), &yes(), &nothing, &ok_hook);
    assert!(!outcome.done);
    assert!(d.data.join(db()).is_dir());
}

#[test]
fn the_refusals_change_nothing() {
    let d = dirs();
    connect(&d, "");
    type Case<'a> = (&'a str, String, Vec<(&'a str, &'a str)>);
    let cases: Vec<Case<'_>> = vec![
        ("no yes", String::new(), vec![]),
        (
            "test run",
            yes(),
            vec![("JIRA_API_BASE", "http://127.0.0.1:9")],
        ),
        ("env token", yes(), vec![("JIRA_API_TOKEN", "FAKE-env")]),
    ];
    for (name, confirmed, extra) in cases {
        let outcome = run(&ctx(&d, &extra), &confirmed, &nothing, &ok_hook);
        assert!(!outcome.done && outcome.removed.is_empty(), "{name}");
        assert_eq!(
            names(&d.config),
            ["config.toml", "credentials.json"],
            "{name}"
        );
        assert_eq!(names(&d.data).len(), 4, "{name}");
    }
    connect(&d, "token_command = [\"/bin/echo\", \"MARKERARG\"]\n");
    let outcome = run(&ctx(&d, &[]), &yes(), &nothing, &ok_hook);
    assert!(!outcome.done && outcome.problem.unwrap().fix.contains("token_command"));
    assert_eq!(names(&d.config).len(), 2);
    assert!(
        !format!("{:?}", refusal(&ctx(&d, &[]), &yes(), false, &nothing)).contains("MARKERARG")
    );
}

#[test]
fn the_plan_lists_real_paths_and_what_stays_and_changes_nothing() {
    let d = dirs();
    connect(&d, "");
    extras(&d);
    let before = (names(&d.config), names(&d.data));
    let plan = plan(&ctx(&d, &[]), false, &nothing);
    assert!(plan.blocked.is_none());
    assert_eq!(plan.removes.len(), 5, "no lock file is ever listed");
    assert!(plan.warnings.is_empty());
    assert!(
        plan.removes[0]
            .path
            .as_deref()
            .unwrap()
            .ends_with("/config/credentials.json")
    );
    assert!(
        plan.removes[1]
            .path
            .as_deref()
            .unwrap()
            .ends_with("/config/config.toml")
    );
    let stays: String = plan
        .stays
        .iter()
        .map(|l| l.what.clone())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        stays.contains("other sites")
            && stays.contains("revoke")
            && stays.contains("sync lock file")
            && stays.contains("unsent changes and comment drafts"),
        "{stays}"
    );
    assert_eq!(before, (names(&d.config), names(&d.data)));
    assert_eq!(ProblemCode::SaveFailed, ProblemCode::SaveFailed);
}

#[test]
fn the_plan_of_a_blocked_disconnect_says_why() {
    let d = dirs();
    connect(&d, "");
    let plan = plan(&ctx(&d, &[("JIRA_API_TOKEN", "FAKE-env")]), false, &nothing);
    assert!(plan.blocked.unwrap().contains("JIRA_API_TOKEN"));
    assert!(plan.removes.is_empty());
}

#[test]
fn a_missing_data_folder_is_fine_and_the_token_and_settings_still_go() {
    let d = dirs();
    connect(&d, "");
    std::fs::remove_dir_all(&d.data).unwrap();
    let outcome = run(&ctx(&d, &[]), &yes(), &nothing, &ok_hook);
    assert!(outcome.done, "{outcome:?}");
    assert!(names(&d.config).is_empty());
}
