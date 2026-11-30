//! A test world for the sync: a temporary config and data folder, a local fake Jira, and an
//! engine that uses them. No test changes the process environment.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use jira::store::read;
use jira::sync::engine::{Engine, Options, Start, Wake};
use jira::sync::open::{Opened, SharedEnv, open_with, prepare_with};
use tokio::sync::mpsc::UnboundedReceiver;

use jira::report::ProblemCode;

use super::fake_jira::{FakeIssue, FakeJira, days_ago, now};
use super::{EMAIL, FAKE_TOKEN, Server};

/// The folders, the fake and its server.
pub struct World {
    pub root: tempfile::TempDir,
    pub fake: FakeJira,
    pub server: Arc<Server>,
}

impl World {
    pub fn new(fake: FakeJira) -> Self {
        let server = Arc::new(Server::start(fake.handler()));
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("config")).unwrap();
        Self { root, fake, server }
    }

    pub fn config_dir(&self) -> PathBuf {
        self.root.path().join("config")
    }

    pub fn data_dir(&self) -> PathBuf {
        self.root.path().join("data")
    }

    /// Writes `config.toml`.
    pub fn config(&self, site: &str, projects: &[&str], start_field: Option<&str>) {
        let list: Vec<String> = projects.iter().map(|k| format!("\"{k}\"")).collect();
        let mut text = format!(
            "site = \"{site}\"\nemail = \"{EMAIL}\"\nprojects = [{}]\n",
            list.join(", ")
        );
        if let Some(field) = start_field {
            text.push_str(&format!("start_date_field = \"{field}\"\n"));
        }
        std::fs::write(self.config_dir().join("config.toml"), text).unwrap();
    }

    /// The environment of a run: these folders, this server and the fake token.
    pub fn env(&self, with_token: bool) -> SharedEnv {
        self.env_for(&self.server.base(), with_token)
    }

    pub fn env_for(&self, base: &str, with_token: bool) -> SharedEnv {
        let config = self.config_dir().to_str().unwrap().to_owned();
        let data = self.data_dir().to_str().unwrap().to_owned();
        let mut vars: Vec<(&str, String)> = vec![
            ("PROJI_CONFIG_DIR", config),
            ("PROJI_DATA_DIR", data),
            ("JIRA_API_BASE", base.to_owned()),
            ("PROJI_HTTP_TIMEOUT_MS", "4000".to_owned()),
        ];
        if with_token {
            vars.push(("JIRA_API_TOKEN", FAKE_TOKEN.to_owned()));
        }
        let map: std::collections::HashMap<String, std::ffi::OsString> = vars
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v.into()))
            .collect();
        Arc::new(move |name| map.get(name).cloned())
    }

    /// Opens the store and the engine.
    pub fn open(&self, options: Options) -> Opened {
        let env = self.env(true);
        let prepare = prepare_with(env.clone(), None);
        open_with(env, None, prepare, options)
            .unwrap_or_else(|problem| panic!("open failed: {problem:?}"))
    }

    /// The files in the data folder.
    pub fn data_files(&self) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = std::fs::read_dir(self.data_dir())
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        files.sort();
        files
    }
}

/// Starts a full sync and waits until the worker ends.
pub fn sync(engine: &Arc<Engine>) -> Start {
    let started = engine.start_full_sync().unwrap();
    engine.join();
    started
}

/// Waits for a result that another thread brings, then returns. Never a fixed sleep.
pub fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !done() {
        assert!(std::time::Instant::now() < end, "timed out: {what}");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// Everything that waits in the channel.
pub fn drain(wakes: &mut UnboundedReceiver<Wake>) -> Vec<Wake> {
    let mut out = Vec::new();
    while let Ok(wake) = wakes.try_recv() {
        out.push(wake);
    }
    out
}

/// How many `Committed` wakes there are.
pub fn commits(wakes: &[Wake]) -> usize {
    wakes
        .iter()
        .filter(|w| matches!(w, Wake::Committed(_)))
        .count()
}

/// The saved IDs, sorted, with `*` after a context issue.
pub fn saved_ids(engine: &Engine) -> Vec<String> {
    let mut list: Vec<String> = read::snapshot(engine.store())
        .unwrap()
        .issues
        .iter()
        .map(|r| format!("{}{}", r.id, if r.is_context { "*" } else { "" }))
        .collect();
    list.sort();
    list
}

/// Fails if any file in `dir` holds the fake token (in any form) or the account email.
pub fn assert_files_clean(dir: &Path) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if !path.is_file() {
            continue;
        }
        let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
        super::assert_clean(&text);
        assert!(
            !text.contains(EMAIL),
            "the email is in {:?}",
            path.file_name()
        );
        assert!(
            !text.contains("FAKE-proji"),
            "part of the token is in {:?}",
            path.file_name()
        );
    }
}

pub const SITE: &str = "https://example.atlassian.net";
pub const CF1: &str = "customfield_10015";
pub const CF2: &str = "customfield_10099";

pub fn many(project: &str, first: u32, count: u32) -> Vec<FakeIssue> {
    (first..first + count)
        .map(|n| {
            let mut issue = FakeIssue::new(&n.to_string(), &format!("{project}-{n}"), project);
            issue.created = days_ago(200) + u64::from(n) * 60;
            issue.updated = issue.created;
            issue
        })
        .collect()
}

pub fn fake_world(projects: &[(&str, &str)], configured: &[&str], start: Option<&str>) -> World {
    let world = World::new(FakeJira::new(projects));
    world.config(SITE, configured, start);
    world
}

pub fn options() -> Options {
    Options {
        clock: Some(Arc::new(now)),
        save_hook: None,
        ..Default::default()
    }
}

pub fn code(engine: &jira::sync::engine::Engine) -> ProblemCode {
    engine
        .status()
        .last_failure
        .expect("the sync should have failed")
        .problem
        .code
}

/// A clock that tests move: seconds after the fixed "now". It gives a wall clock and a monotonic
/// clock that always agree, and the fake's own time is moved with it by [`Moving::hook`].
#[derive(Clone, Default)]
pub struct Moving {
    pub offset: Arc<std::sync::atomic::AtomicU64>,
}

impl Moving {
    /// Options for an engine that uses this clock for both kinds of time.
    pub fn options(&self) -> Options {
        let (wall, mono) = (self.offset.clone(), self.offset.clone());
        Options {
            clock: Some(Arc::new(move || {
                super::fake_jira::now()
                    + std::time::Duration::from_secs(wall.load(std::sync::atomic::Ordering::SeqCst))
            })),
            monotonic: Some(Arc::new(move || {
                std::time::Duration::from_secs(mono.load(std::sync::atomic::Ordering::SeqCst))
            })),
            ..Options::default()
        }
    }

    /// A hook for the fake: after each of the first `pages` pages, time moves on by `seconds`,
    /// for the engine and the fake alike.
    pub fn hook(&self, seconds: u64, pages: usize) -> super::fake_jira::PageHook {
        let offset = self.offset.clone();
        Arc::new(move |state, _, page| {
            if page < pages {
                let now = offset.fetch_add(seconds, std::sync::atomic::Ordering::SeqCst) + seconds;
                state.now_secs = super::fake_jira::NOW_SECS + now;
            }
        })
    }
}

/// Starts one automatic sync, as the schedule does when one is due, and waits until it ends.
pub fn auto(engine: &Arc<Engine>) -> Start {
    let started = engine.start_auto_sync().unwrap();
    engine.join();
    started
}

/// Moves the clock of an engine and the fake's own clock on by `seconds`.
pub fn advance(moving: &Moving, fake: &FakeJira, seconds: u64) {
    let offset = moving
        .offset
        .fetch_add(seconds, std::sync::atomic::Ordering::SeqCst)
        + seconds;
    fake.with(|s| s.now_secs = super::fake_jira::NOW_SECS + offset);
}

/// The JQL texts of the searches so far that are a delta's.
pub fn delta_jqls(fake: &FakeJira) -> Vec<String> {
    fake.with(|s| {
        s.jqls
            .iter()
            .filter(|jql| jql.contains(" AND updated >= "))
            .cloned()
            .collect()
    })
}

/// How many requests of this kind reached the server: `myself`, `project/` or `search`.
pub fn requests_to(world: &World, what: &str) -> usize {
    world
        .server
        .requests()
        .iter()
        .filter(|r| r.path.contains(what))
        .count()
}

/// Engine options with a clock that tests move and a zone that is the same on every Mac.
pub fn moving_options(moving: &Moving) -> Options {
    Options {
        zone: Some(jira::sync::clock::fixed_zone(0)),
        ..moving.options()
    }
}
