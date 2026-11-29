//! Opening the store when something is wrong: the problem is ready to show, and no file is
//! changed or replaced. None of these tests has been run.

mod common;

use std::sync::Arc;

use jira::report::ProblemCode;
use jira::store::name;
use jira::sync::engine::Options;
use jira::sync::open::{open_with, prepare_with};

use common::fake_jira::FakeJira;
use common::world::World;
use common::{FakeKeychain, assert_clean};

const SITE: &str = "https://example.atlassian.net";

fn world() -> World {
    let w = World::new(FakeJira::new(&[("1", "APP")]));
    w.config(SITE, &["APP"], None);
    w
}

fn try_open(env: jira::sync::open::SharedEnv) -> Result<(), jira::report::Problem> {
    let prepare = prepare_with(env.clone(), None, Arc::new(FakeKeychain::empty()));
    open_with(env, None, prepare, Options::default()).map(|_| ())
}

#[test]
fn a_file_that_is_not_ours_gives_a_problem_and_stays_as_it_is() {
    let w = world();
    std::fs::create_dir_all(w.data_dir()).unwrap();
    let path = w
        .data_dir()
        .join(name::file_name(SITE, Some(&w.server.base())));
    std::fs::write(&path, b"not a database, just a note").unwrap();
    let problem = try_open(w.env(false)).unwrap_err();
    assert_eq!(problem.code, ProblemCode::StoreNotOurs);
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"not a database, just a note"
    );
    assert!(!problem.fix.is_empty() && !problem.title.is_empty());
    assert_clean(&format!("{problem:?}"));
}

#[test]
fn a_newer_database_gives_a_problem_and_stays_as_it_is() {
    let w = world();
    drop(w.open(Options::default()));
    let path = w
        .data_dir()
        .join(name::file_name(SITE, Some(&w.server.base())));
    rusqlite::Connection::open(&path)
        .unwrap()
        .pragma_update(None, "user_version", 42)
        .unwrap();
    let before = std::fs::read(&path).unwrap();
    let problem = try_open(w.env(false)).unwrap_err();
    assert_eq!(problem.code, ProblemCode::StoreNewer);
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn a_bad_settings_file_or_data_folder_is_a_problem_and_never_another_folder() {
    let w = world();
    // No config file.
    std::fs::remove_file(w.config_dir().join("config.toml")).unwrap();
    assert_eq!(
        try_open(w.env(false)).unwrap_err().code,
        ProblemCode::ConfigMissing
    );
    w.config(SITE, &["APP"], None);
    // A data folder that is a file.
    let file = w.root.path().join("a-file");
    std::fs::write(&file, b"x").unwrap();
    let vars: Vec<(&str, String)> = vec![
        (
            "PROJI_CONFIG_DIR",
            w.config_dir().to_str().unwrap().to_owned(),
        ),
        ("PROJI_DATA_DIR", file.to_str().unwrap().to_owned()),
        ("JIRA_API_BASE", w.server.base()),
    ];
    let map: std::collections::HashMap<String, std::ffi::OsString> = vars
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.into()))
        .collect();
    let env: jira::sync::open::SharedEnv = Arc::new(move |name| map.get(name).cloned());
    assert_eq!(try_open(env).unwrap_err().code, ProblemCode::StoreFolder);
}
