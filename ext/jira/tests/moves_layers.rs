//! The layers that keep a move local (story 8.4): a made-up real site stops before anything is
//! saved or requested. NONE OF THESE TESTS HAS BEEN RUN. Every other test serves 127.0.0.1.

mod common;

use common::fake_moves::moved;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use jira::api::{Client, Timeouts};
use jira::check::Prepared;
use jira::config::Config;
use jira::endpoint::resolve;
use jira::moves_view::{IssueMoveRequest, MoveOutcome};
use jira::secret::Secret;
use jira::store::{Store, name};
use jira::sync::engine::{Engine, Options, Prepare};
use jira::sync::kind::Settings;
use jira::token::TokenSource;

use common::{EMAIL, FAKE_TOKEN, block_on};

const NOT_ALLOWED: &str = "Changes are not allowed on this site";
const NOT_AVAILABLE: &str = "Changes to Jira are not available yet";

fn request() -> IssueMoveRequest {
    IssueMoveRequest {
        board: 1,
        issues: vec!["10".to_owned()],
        from_places: vec!["backlog".to_owned()],
        to_place: "sprint-12".to_owned(),
        before: None,
        after: None,
    }
}

fn real_config() -> Config {
    Config {
        site: "https://example.atlassian.net".to_owned(),
        email: EMAIL.to_owned(),
        projects: vec!["APP".to_owned()],
        token_command: None,
        start_date_field: None,
        sync_interval_seconds: None,
        closed_issue_days: None,
    }
}

/// An engine whose client is made for a REAL site. `prepared` counts the calls of `prepare`, and
/// `probe` counts the sends that the client would have been asked about (its gate is asked before
/// every request).
fn real_engine(
    dir: &std::path::Path,
    file: &str,
    prepared: Arc<AtomicUsize>,
    probe: Arc<AtomicUsize>,
) -> Arc<Engine> {
    let store = Arc::new(Store::open(dir, file).unwrap());
    let prepare: Prepare = Arc::new(move || {
        prepared.fetch_add(1, Ordering::SeqCst);
        let probe = probe.clone();
        let endpoint = resolve("https://example.atlassian.net", None).unwrap();
        assert!(!endpoint.local);
        let client = Client::new(
            endpoint,
            EMAIL.to_owned(),
            Secret::new(FAKE_TOKEN.to_owned()),
            Timeouts {
                connect: Duration::from_millis(300),
                total: Duration::from_millis(300),
            },
        )
        .unwrap()
        .with_gate(Arc::new(move || {
            probe.fetch_add(1, Ordering::SeqCst);
            false
        }));
        Ok(Prepared {
            config: real_config(),
            client,
            source: TokenSource::Env,
        })
    });
    let (engine, _wakes) = Engine::new(
        store,
        prepare,
        file.to_owned(),
        Arc::new(|| Ok(Settings::default())),
        Settings::default(),
        Options {
            // A move is queued first (story 8.10): the saved files must be known.
            stamp: Some(Arc::new(|| Some("the same".to_owned()))),
            ..Options::default()
        },
    )
    .unwrap();
    engine
}

fn no_outbox_file(dir: &std::path::Path) -> bool {
    !std::fs::read_dir(dir).unwrap().any(|e| {
        e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("changes-")
    })
}

#[test]
fn a_real_site_name_stops_a_move_before_prepare_the_outbox_or_any_request() {
    let dir = tempfile::tempdir().unwrap();
    let file = name::file_name("https://example.atlassian.net", None);
    assert!(!name::is_test_name(&file));
    let (prepared, probe) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let engine = real_engine(dir.path(), &file, prepared.clone(), probe.clone());
    let answer = moved(&engine, request());
    assert_eq!(answer.outcome, MoveOutcome::NotSent);
    assert!(answer.unavailable);
    assert_eq!(answer.title, NOT_ALLOWED);
    assert!(answer.issues.iter().all(|r| r.title == NOT_ALLOWED));
    let columns = block_on(engine.column_moves("10".to_owned(), vec!["10002".to_owned()]));
    assert!(columns.text.unwrap().starts_with(NOT_ALLOWED));
    assert_eq!(
        prepared.load(Ordering::SeqCst),
        0,
        "no client was even made"
    );
    assert_eq!(probe.load(Ordering::SeqCst), 0, "no request of any kind");
    assert!(no_outbox_file(dir.path()), "nothing was saved");
}

#[test]
fn a_real_endpoint_behind_a_test_file_name_stops_a_move_at_the_endpoint_check() {
    // Layer 2: even if the file name said "test", a client for a real endpoint stops the move.
    let dir = tempfile::tempdir().unwrap();
    let (prepared, probe) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let engine = real_engine(
        dir.path(),
        "jira-_test-fake.sqlite",
        prepared.clone(),
        probe.clone(),
    );
    // It is queued first (story 8.10), so the answer cannot say "unavailable": the saved reason does.
    // Queuing needs the account that saved the issues.
    engine
        .store()
        .write(|tx| {
            tx.execute("UPDATE sync_state SET account_id = 'acc-1'", [])?;
            Ok(())
        })
        .unwrap();
    let answer = moved(&engine, request());
    assert_eq!(answer.outcome, MoveOutcome::NotSent);
    assert_eq!(answer.title, NOT_AVAILABLE);
    assert!(prepared.load(Ordering::SeqCst) >= 1);
    assert_eq!(
        probe.load(Ordering::SeqCst),
        0,
        "no request of any kind, not even /myself"
    );
    // The queued row stays, as not sent (the outcome above), with the reason.
}

#[test]
fn a_bad_request_is_refused_before_any_file_or_request() {
    let dir = tempfile::tempdir().unwrap();
    let file = name::file_name("https://example.atlassian.net", None);
    let (prepared, probe) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let engine = real_engine(dir.path(), &file, prepared.clone(), probe.clone());
    let bad = |edit: &dyn Fn(&mut IssueMoveRequest)| {
        let mut asked = request();
        edit(&mut asked);
        moved(&engine, asked)
    };
    for answer in [
        bad(&|m| m.issues.clear()),
        bad(&|m| m.from_places.clear()),
        bad(&|m| m.to_place = "the moon".to_owned()),
        bad(&|m| m.issues = vec!["APP-1".to_owned()]),
        // The place it goes to is the place it is in, and no anchor: the request asks for nothing.
        bad(&|m| m.from_places = vec!["sprint-12".to_owned()]),
    ] {
        assert_eq!(answer.outcome, MoveOutcome::NotSent);
        assert!(!answer.unavailable, "{answer:?}");
    }
    assert_eq!(prepared.load(Ordering::SeqCst), 0);
    assert_eq!(probe.load(Ordering::SeqCst), 0);
    assert!(no_outbox_file(dir.path()));
}
