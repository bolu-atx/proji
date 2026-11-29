//! The full sync end to end in Rust, part 3: one sync at a time, shutdown, restart and secrets. None of these tests has been run.

mod common;

use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use jira::report::ProblemCode;
use jira::store::read;
use jira::store::save::Step;
use jira::sync::engine::{Options, SaveHook, Start};
use jira::sync::status::SyncState;
use serde_json::json;

use common::batch::dump;
use common::fake_jira::*;
use common::world::*;
use common::{EMAIL, FAKE_TOKEN, assert_clean};
// ---- one sync at a time ----------------------------------------------------------------------

#[test]
fn a_second_request_during_a_sync_gets_already_running() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        s.issues = many("APP", 1, 3);
        s.slow_search = Some(Duration::from_millis(700));
    });
    let mut opened = w.open(options());
    assert_eq!(opened.engine.start_full_sync().unwrap(), Start::Started);
    let status = opened.engine.status();
    assert_eq!(status.state, SyncState::Running);
    assert!(status.progress.is_some());
    assert_eq!(
        opened.engine.start_full_sync().unwrap(),
        Start::AlreadyRunning
    );
    assert_eq!(
        opened.engine.start_full_sync().unwrap(),
        Start::AlreadyRunning
    );
    opened.engine.join();
    assert_eq!(w.fake.with(|s| s.searches), 1, "only one sync ran");
    assert_eq!(commits(&drain(&mut opened.wakes)), 1);
    assert_eq!(opened.engine.status().state, SyncState::Idle);
    assert_eq!(
        sync(&opened.engine),
        Start::Started,
        "after it ends, a new one can start"
    );
}

#[test]
fn a_second_engine_on_the_same_file_gets_already_running() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        s.issues = many("APP", 1, 3);
        s.slow_search = Some(Duration::from_millis(700));
    });
    let first = w.open(options());
    let second = w.open(options());
    assert_eq!(first.engine.start_full_sync().unwrap(), Start::Started);
    assert_eq!(
        second.engine.start_full_sync().unwrap(),
        Start::AlreadyRunning
    );
    first.engine.join();
}

#[test]
fn a_sync_in_another_process_gives_already_running_and_the_lock_goes_with_the_process() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| s.issues = many("APP", 1, 3));
    let opened = w.open(options());
    let lock = format!("{}.lock", opened.engine.store().path().display());
    // A Python process takes the same BSD file lock, as another proji process would.
    let script = "import fcntl,sys\nf=open(sys.argv[1],'a')\n\
                  fcntl.flock(f, fcntl.LOCK_EX|fcntl.LOCK_NB)\nprint('locked',flush=True)\nsys.stdin.read()";
    let mut child = std::process::Command::new("python3")
        .args(["-I", "-c", script, &lock])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    std::io::BufRead::read_line(
        &mut std::io::BufReader::new(child.stdout.take().unwrap()),
        &mut line,
    )
    .unwrap();
    assert_eq!(line.trim(), "locked");
    assert_eq!(
        opened.engine.start_full_sync().unwrap(),
        Start::AlreadyRunning
    );
    assert!(
        w.server.requests().is_empty(),
        "no request while another process syncs"
    );
    // The other process ends (we started it, so we stop it by its handle). The lock is free.
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(sync(&opened.engine), Start::Started);
    assert_eq!(saved_ids(&opened.engine).len(), 3);
}

// ---- shutdown --------------------------------------------------------------------------------

#[test]
fn quitting_during_a_request_stops_at_once_and_saves_nothing() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        s.issues = many("APP", 1, 3);
        s.slow_search = Some(Duration::from_secs(10));
    });
    let mut opened = w.open(options());
    let before = dump(opened.engine.store());
    assert_eq!(opened.engine.start_full_sync().unwrap(), Start::Started);
    let end = Instant::now() + Duration::from_secs(5);
    while w.fake.with(|s| s.searches) == 0 {
        assert!(Instant::now() < end, "the search request never arrived");
        std::thread::sleep(Duration::from_millis(10));
    }
    let stopped_at = Instant::now();
    opened.engine.stop();
    opened.engine.join();
    assert!(
        stopped_at.elapsed() < Duration::from_secs(3),
        "stop waited for the request"
    );
    assert_eq!(dump(opened.engine.store()), before);
    assert_eq!(commits(&drain(&mut opened.wakes)), 0);
    assert_eq!(opened.engine.status().state, SyncState::Idle);
    assert_eq!(opened.engine.start_full_sync().unwrap(), Start::Stopped);
}

#[test]
fn quitting_during_the_save_rolls_it_back() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| s.issues = many("APP", 1, 5));
    let (entered_tx, entered_rx) = mpsc::channel::<()>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let entered_tx = Mutex::new(entered_tx);
    let release_rx = Mutex::new(release_rx);
    let hook: SaveHook = Arc::new(move |step| {
        if step == Step::Issues {
            entered_tx.lock().unwrap().send(()).unwrap();
            release_rx
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(10))
                .unwrap();
        }
        Ok(())
    });
    let mut opened = w.open(Options {
        clock: Some(Arc::new(now)),
        save_hook: Some(hook),
    });
    let before = dump(opened.engine.store());
    assert_eq!(opened.engine.start_full_sync().unwrap(), Start::Started);
    entered_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("the save started");
    // The writer is inside its transaction. The app quits.
    opened.engine.stop();
    release_tx.send(()).unwrap();
    opened.engine.join();
    assert_eq!(
        dump(opened.engine.store()),
        before,
        "the open transaction was rolled back"
    );
    assert_eq!(commits(&drain(&mut opened.wakes)), 0);
}

// ---- reading, restart, secrets ---------------------------------------------------------------

#[test]
fn the_same_issues_are_read_after_a_restart_with_no_server_and_no_token() {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP"], Some(CF1));
    w.fake.with(|s| {
        let mut child = FakeIssue::new("1", "APP-1", "APP");
        child.parent = Some("300".to_owned());
        child.due = Some(json!("2027-03-01"));
        child.start.insert(CF1.to_owned(), json!("2027-02-01"));
        s.issues = vec![child, FakeIssue::new("300", "OPS-300", "OPS")];
        s.issues.extend(many("APP", 10, 20));
        s.links.push(FakeLink {
            id: "L1".into(),
            type_name: "Blocks".into(),
            from: "1".into(),
            to: "10".into(),
        });
    });
    let opened = w.open(options());
    sync(&opened.engine);
    let before = read::snapshot(opened.engine.store()).unwrap();
    let dump_before = dump(opened.engine.store());
    drop(opened);
    // The server is stopped for the restart: only the saved file and the settings are used. The
    // environment has no token at all.
    let env = w.env_for(&w.server.base(), false);
    let World { root, server, .. } = w;
    drop(server);
    let _folders = root;
    let prepare =
        jira::sync::open::prepare_with(env.clone(), None, Arc::new(common::FakeKeychain::empty()));
    let again = jira::sync::open::open_with(env, None, prepare, options())
        .unwrap_or_else(|p| panic!("{p:?}"));
    assert_eq!(read::snapshot(again.engine.store()).unwrap(), before);
    assert_eq!(dump(again.engine.store()), dump_before);
    assert!(!again.engine.needs_full_sync());
    assert_eq!(before.links.len(), 1);
}

#[test]
fn no_token_or_email_is_in_any_file_status_event_or_error() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        s.issues = many("APP", 1, 30);
        s.issues[0].assignee = Some(("acc-5".into(), "Pat".into()));
    });
    let mut opened = w.open(options());
    sync(&opened.engine);
    w.fake.with(|s| s.fail_page = Some(("APP".to_owned(), 0)));
    sync(&opened.engine);
    let status = opened.engine.status();
    for text in [
        format!("{status:?}"),
        format!("{:?}", drain(&mut opened.wakes)),
        format!("{:?}", read::snapshot(opened.engine.store()).unwrap()),
    ] {
        assert_clean(&text);
        assert!(!text.contains(EMAIL) && !text.contains(FAKE_TOKEN));
    }
    assert_files_clean(&w.data_dir());
}

#[test]
fn a_problem_with_the_settings_is_a_failure_with_text_and_no_request() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    let opened = w.open(options());
    std::fs::write(w.config_dir().join("config.toml"), "this is = not [valid").unwrap();
    sync(&opened.engine);
    assert_eq!(code(&opened.engine), ProblemCode::ConfigInvalid);
    assert!(w.server.requests().is_empty());
}
