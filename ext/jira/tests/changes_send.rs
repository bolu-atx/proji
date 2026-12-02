//! The send protocol of changes to Jira (stories 8.1 to 8.3) with the real client, the real files
//! in temporary folders and a fake local server. NONE OF THESE TESTS HAS BEEN RUN.
//!
//! The only way to send is `WriteClient::for_test_server`. A made-up real site must stop with the
//! words "Changes to Jira are not available yet" before anything is saved or any request is made.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use jira::api::{Client, Timeouts};
use jira::check::Prepared;
use jira::config::Config;
use jira::endpoint::resolve;
use jira::pending::PendingState;
use jira::secret::Secret;
use jira::store::outbox::{Outbox, WriteStep};
use jira::store::{Store, StoreError, name};
use jira::sync::engine::writes_actions::Target;
use jira::sync::engine::{Engine, Options, Prepare};
use jira::sync::kind::Settings;
use jira::token::TokenSource;
use jira::writes::WriteClient;
use jira::writes_view::{AnswerKind, WriteAnswer};

use common::fake_writes::*;
use common::world::*;
use common::{EMAIL, FAKE_TOKEN, block_on};

/// What a real site with no permission answers (story 8.6).
const NOT_ALLOWED: &str = "Changes are not allowed on this site";
const NOT_AVAILABLE: &str = "Changes to Jira are not available yet";

fn db_name(engine: &Engine) -> String {
    engine
        .store()
        .path()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned()
}

fn outbox(w: &World, engine: &Engine) -> Outbox {
    Outbox::open(&w.data_dir(), &db_name(engine), None).unwrap()
}

fn rows(w: &World, engine: &Engine) -> jira::store::outbox::Loaded {
    outbox(w, engine).load(&db_name(engine), "acc-1").unwrap()
}

fn states(w: &World, engine: &Engine) -> Vec<PendingState> {
    rows(w, engine)
        .rows
        .iter()
        .map(|r| r.change.state())
        .collect()
}

/// Reads the allowed changes of an issue and chooses one of them.
fn change(engine: &Arc<Engine>, issue: &str, transition: &str) -> WriteAnswer {
    let list = block_on(engine.allowed_status_changes(issue.to_owned()));
    assert!(
        list.text.is_none(),
        "the list could not be read: {:?}",
        list.text
    );
    settled(
        engine,
        block_on(engine.change_status(issue.to_owned(), list.list, transition.to_owned())),
    )
}

fn failing(step: WriteStep) -> Options {
    Options {
        write_hook: Some(Arc::new(move |at| {
            if at == step {
                Err(StoreError::Injected(format!("{at:?}")))
            } else {
                Ok(())
            }
        })),
        ..options()
    }
}

// ---- a real site: nothing saved, nothing sent -------------------------------------------------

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
            stamp: Some(Arc::new(|| Some("the same".to_owned()))),
            ..Options::default()
        },
    )
    .unwrap();
    engine
}

fn every_write_action(engine: &Arc<Engine>) -> Vec<WriteAnswer> {
    let id = "10".to_owned();
    vec![
        settled(
            engine,
            block_on(engine.change_status(id.clone(), 1, "21".to_owned())),
        ),
        settled(engine, block_on(engine.assign(id.clone(), Target::Me))),
        settled(engine, block_on(engine.assign(id.clone(), Target::Nobody))),
        settled(
            engine,
            block_on(engine.assign(id.clone(), Target::Person("acc-2".to_owned()))),
        ),
        block_on(engine.post_comment(id.clone(), true, true)),
        settled(
            engine,
            block_on(engine.change_label(id.clone(), "new".to_owned(), true)),
        ),
        settled(
            engine,
            block_on(engine.change_label(id.clone(), "old".to_owned(), false)),
        ),
    ]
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
fn a_real_site_name_stops_every_write_before_prepare_the_outbox_or_any_request() {
    let dir = tempfile::tempdir().unwrap();
    let file = name::file_name("https://example.atlassian.net", None);
    assert!(!name::is_test_name(&file));
    let (prepared, probe) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let engine = real_engine(dir.path(), &file, prepared.clone(), probe.clone());
    for answer in every_write_action(&engine) {
        assert_eq!(answer.kind, AnswerKind::NotSent);
        assert!(answer.unavailable);
        assert_eq!(answer.title, NOT_ALLOWED);
    }
    let list = block_on(engine.allowed_status_changes("10".to_owned()));
    assert!(list.text.unwrap().starts_with(NOT_ALLOWED));
    let people = block_on(engine.search_people("10".to_owned(), "a".to_owned(), 0));
    assert!(people.text.unwrap().starts_with(NOT_ALLOWED));
    assert_eq!(
        prepared.load(Ordering::SeqCst),
        0,
        "no client was even made"
    );
    assert_eq!(probe.load(Ordering::SeqCst), 0, "no request of any kind");
    assert!(no_outbox_file(dir.path()), "nothing was saved");
}

#[test]
fn a_real_endpoint_behind_a_test_file_name_stops_at_the_endpoint_check() {
    // Layer 2: even if the file name said "test", a client for a real endpoint stops the write.
    let dir = tempfile::tempdir().unwrap();
    let (prepared, probe) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let engine = real_engine(
        dir.path(),
        "jira-_test-fake.sqlite",
        prepared.clone(),
        probe.clone(),
    );
    // A comment makes its client first. The other changes have no saved account here, so they stop
    // before they are queued. The next test has changes that ARE queued.
    let comment = block_on(engine.post_comment("10".to_owned(), true, true));
    assert!(comment.unavailable);
    assert_eq!(comment.title, NOT_AVAILABLE);
    for answer in every_write_action(&engine) {
        assert_eq!(answer.kind, AnswerKind::NotSent);
    }
    assert!(prepared.load(Ordering::SeqCst) >= 1);
    assert_eq!(
        probe.load(Ordering::SeqCst),
        0,
        "no request of any kind, not even /myself"
    );
    // The file itself can be there: the app opens it at each start. A real site is stricter: with no
    // permission there is no file (the test above).
    let outbox = Outbox::open(dir.path(), "jira-_test-fake.sqlite", None).unwrap();
    let rows: i64 = outbox
        .store()
        .read(|tx| Ok(tx.query_row("SELECT count(*) FROM changes", [], |row| row.get(0))?))
        .unwrap();
    assert_eq!(rows, 0, "no change was saved");
}

#[test]
fn a_queued_change_for_a_real_endpoint_behind_a_test_file_name_is_never_sent() {
    // A status change needs a list that only a server can give, and it uses the same steps.
    let dir = tempfile::tempdir().unwrap();
    let (prepared, probe) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let engine = real_engine(
        dir.path(),
        "jira-_test-fake.sqlite",
        prepared.clone(),
        probe.clone(),
    );
    engine
        .store()
        .write(|tx| {
            tx.execute("UPDATE sync_state SET account_id = 'acc-1'", [])?;
            tx.execute(
                "INSERT INTO issues (id, key, fetched_at)
                 VALUES ('10', 'APP-10', '2027-01-01T00:00:00Z')",
                [],
            )?;
            Ok(())
        })
        .unwrap();
    let id = || "10".to_owned();
    let person = block_on(engine.assign(id(), Target::Me));
    let label = block_on(engine.change_label(id(), "new".to_owned(), true));
    for answer in [person, label] {
        assert_eq!(answer.kind, AnswerKind::Queued, "{answer:?}");
        let ended = settled(&engine, answer);
        assert_eq!(ended.kind, AnswerKind::NotSent);
        assert_eq!(ended.title, NOT_AVAILABLE);
    }
    assert!(prepared.load(Ordering::SeqCst) >= 1);
    assert_eq!(
        probe.load(Ordering::SeqCst),
        0,
        "no request of any kind, not even /myself"
    );
    engine.stop();
    engine.join_all();
}

#[test]
fn the_write_client_exists_only_for_a_local_test_server() {
    let endpoint = resolve("https://example.atlassian.net", None).unwrap();
    let client = Client::new(
        endpoint,
        EMAIL.to_owned(),
        Secret::new(FAKE_TOKEN.to_owned()),
        Timeouts {
            connect: Duration::from_millis(100),
            total: Duration::from_millis(100),
        },
    )
    .unwrap();
    assert!(WriteClient::for_test_server(&client).is_none());
}

// ---- the normal path -------------------------------------------------------------------------

#[test]
fn a_status_change_sends_exactly_one_request_and_ends_done() {
    let (w, opened, wire) = write_world(options());
    let engine = &opened.engine;
    let answer = change(engine, "10", "21");
    assert_eq!(answer.kind, AnswerKind::Done, "{answer:?}");
    assert_eq!(
        wire.writes(),
        vec!["POST /rest/api/3/issue/10/transitions".to_owned()]
    );
    assert_eq!(states(&w, engine), vec![PendingState::Done]);
    let done = &rows(&w, engine).rows[0].change;
    let part = done.parts()[0];
    assert_eq!(part.fresh_from, Some(part.request_ended.unwrap() + 1));
    assert_no_secrets(&w);
}

#[test]
fn old_equals_new_and_a_change_that_needs_fields_send_nothing() {
    let (w, opened, wire) = write_world(options());
    let engine = &opened.engine;
    // Transition 31 leads to 10001, the status the issue is in already.
    let same = change(engine, "10", "31");
    assert_eq!(same.kind, AnswerKind::NotSent);
    for blocked in ["41", "51", "99"] {
        let answer = change(engine, "10", blocked);
        assert_eq!(answer.kind, AnswerKind::NotSent, "{blocked}");
    }
    assert_eq!(wire.write_count(), 0);
    assert!(rows(&w, engine).rows.is_empty(), "nothing was saved");
}

#[test]
fn a_list_that_is_old_or_has_another_number_is_refused() {
    let moving = Moving::default();
    let (_w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    let list = block_on(engine.allowed_status_changes("10".to_owned()));
    let wrong = settled(
        engine,
        block_on(engine.change_status("10".to_owned(), list.list + 7, "21".to_owned())),
    );
    assert_eq!(wrong.kind, AnswerKind::NotSent);
    moving.offset.fetch_add(121, Ordering::SeqCst);
    let old = settled(
        engine,
        block_on(engine.change_status("10".to_owned(), list.list, "21".to_owned())),
    );
    assert_eq!(old.kind, AnswerKind::NotSent);
    assert_eq!(wire.write_count(), 0);
}

#[test]
fn assign_me_a_person_and_nobody_send_the_right_bodies() {
    let (w, opened, wire) = write_world(options());
    let engine = &opened.engine;
    let me = settled(engine, block_on(engine.assign("10".to_owned(), Target::Me)));
    assert_eq!(me.kind, AnswerKind::Done, "{me:?}");
    let people = block_on(engine.search_people("11".to_owned(), String::new(), 0));
    assert!(people.text.is_none());
    let person = settled(
        engine,
        block_on(engine.assign("11".to_owned(), Target::Person("acc-ana1".to_owned()))),
    );
    assert_eq!(person.kind, AnswerKind::Done, "{person:?}");
    let nobody = settled(
        engine,
        block_on(engine.assign("10".to_owned(), Target::Nobody)),
    );
    assert_eq!(nobody.kind, AnswerKind::Done, "{nobody:?}");
    let bodies: Vec<String> = w
        .server
        .requests()
        .into_iter()
        .filter(|r| r.method == "PUT")
        .map(|r| r.body)
        .collect();
    assert_eq!(
        bodies,
        vec![
            "{\"accountId\":\"acc-1\"}".to_owned(),
            "{\"accountId\":\"acc-ana1\"}".to_owned(),
            "{\"accountId\":null}".to_owned()
        ]
    );
    assert_eq!(wire.write_count(), 3);
}

#[test]
fn an_inactive_or_unknown_person_cannot_be_chosen_and_nothing_is_sent() {
    let (_w, opened, wire) = write_world(options());
    let engine = &opened.engine;
    let people = block_on(engine.search_people("10".to_owned(), String::new(), 0));
    let old = people
        .people
        .iter()
        .find(|p| p.account_id == "acc-bob")
        .unwrap();
    assert!(!old.selectable);
    for who in ["acc-bob", "acc-nobody"] {
        let answer = settled(
            engine,
            block_on(engine.assign("10".to_owned(), Target::Person(who.to_owned()))),
        );
        assert_eq!(answer.kind, AnswerKind::NotSent, "{who}");
    }
    assert_eq!(wire.write_count(), 0);
}

// ---- a failure at every step -----------------------------------------------------------------

#[test]
fn a_failed_first_save_sends_nothing_and_leaves_nothing() {
    let (w, opened, wire) = write_world(failing(WriteStep::Queued));
    let answer = change(&opened.engine, "10", "21");
    assert_eq!(answer.kind, AnswerKind::NotSent);
    assert_eq!(wire.write_count(), 0);
    assert!(rows(&w, &opened.engine).rows.is_empty());
}

#[test]
fn a_failed_sending_save_sends_nothing_and_a_restart_makes_the_saved_row_not_sent() {
    let hook: Arc<dyn Fn(WriteStep) -> Result<(), StoreError> + Send + Sync> =
        Arc::new(|step| match step {
            // Both saves fail, so the row stays `Saved` until the queue recovers it. It must not wait
            // for a restart: nobody gets an answer.
            WriteStep::Sending | WriteStep::NotSent => Err(StoreError::Injected("x".to_owned())),
            _ => Ok(()),
        });
    let (w, opened, wire) = write_world(Options {
        write_hook: Some(hook),
        ..options()
    });
    let answer = change(&opened.engine, "10", "21");
    assert_eq!(answer.kind, AnswerKind::NotSent);
    assert_eq!(wire.write_count(), 0, "never sent without a saved Sending");
    assert_eq!(states(&w, &opened.engine), vec![PendingState::NotSent]);
    assert!(!answer.title.is_empty(), "it says why");
    let again = w.open(options());
    assert_eq!(states(&w, &again.engine), vec![PendingState::NotSent]);
    assert_eq!(wire.write_count(), 0);
}

#[test]
fn a_closed_gate_just_before_the_request_sends_nothing() {
    let (w, opened, wire) = write_world(failing(WriteStep::Gate));
    let answer = change(&opened.engine, "10", "21");
    assert_eq!(answer.kind, AnswerKind::NotSent);
    assert_eq!(wire.write_count(), 0);
    assert_eq!(states(&w, &opened.engine), vec![PendingState::NotSent]);
}

#[test]
fn a_failed_result_save_is_unclear_and_nothing_is_ever_sent_again() {
    let (w, opened, wire) = write_world(failing(WriteStep::Result));
    let engine = &opened.engine;
    let answer = change(engine, "10", "21");
    assert_eq!(answer.kind, AnswerKind::Unclear);
    assert_eq!(wire.write_count(), 1);
    assert_eq!(
        states(&w, engine),
        vec![PendingState::Unclear],
        "the queue settles it at once, not at the next start"
    );
    // The SAME transition again: the first one is already the issue's status, so it is refused before any lock is taken. Nothing is sent
    // and the row is never made sendable again (it stays `Sending`, or `Unclear` once something recovers it).
    let same = change(engine, "10", "21");
    assert_eq!(same.kind, AnswerKind::NotSent);
    assert_eq!(wire.write_count(), 1, "the same change is never sent again");
    assert!(matches!(
        states(&w, engine).as_slice(),
        [PendingState::Sending] | [PendingState::Unclear]
    ));
    // The next write recovers the orphan (nobody holds the lock) and is refused: it is unclear. It asks for another transition, so that
    // it reaches the lock and the recovery.
    let second = change(engine, "10", "31");
    assert_eq!(second.kind, AnswerKind::NotSent);
    assert_eq!(wire.write_count(), 1, "never sent again");
    assert_eq!(states(&w, engine), vec![PendingState::Unclear]);
    // A restart changes nothing about that.
    let again = w.open(options());
    assert_eq!(states(&w, &again.engine), vec![PendingState::Unclear]);
    assert_eq!(wire.write_count(), 1);
}

#[test]
fn a_crash_after_sending_was_saved_is_unclear_after_the_restart_and_nothing_is_sent() {
    use jira::pending::{ChangeKind, Owner, PendingChange, StatusChange, mark_sending};
    let (w, opened, wire) = write_world(options());
    let site = db_name(&opened.engine);
    let ob = outbox(&w, &opened.engine);
    let kind = || {
        ChangeKind::Status(StatusChange {
            issue_id: "10".to_owned(),
            transition_id: "21".to_owned(),
            from_status: "10001".to_owned(),
            to_status: "10002".to_owned(),
        })
    };
    let owner = |id: &'static str| Owner {
        local_id: id,
        site: &site,
        account: "acc-1",
    };
    let sending = PendingChange::new(owner("dead-sending"), kind()).unwrap();
    ob.insert(&sending, &Default::default(), None, 1).unwrap();
    let next = mark_sending(&sending, 0..1).unwrap();
    ob.save(WriteStep::Sending, &next, None, 2, None).unwrap();
    let saved = PendingChange::new(owner("dead-saved"), kind()).unwrap();
    ob.insert(&saved, &Default::default(), None, 3).unwrap();
    drop(opened);
    let again = w.open(options());
    let by_id = |id: &str| {
        rows(&w, &again.engine)
            .rows
            .into_iter()
            .find(|r| r.change.local_id() == id)
            .unwrap()
            .change
            .state()
    };
    assert_eq!(by_id("dead-sending"), PendingState::Unclear);
    assert_eq!(by_id("dead-saved"), PendingState::NotSent);
    assert_eq!(wire.write_count(), 0);
}

// ---- one write at a time, across sessions ----------------------------------------------------

#[test]
fn a_live_sender_keeps_others_from_recovering_or_sending() {
    let (w, opened, wire) = write_world(options());
    let engine = &opened.engine;
    let ob = outbox(&w, engine);
    let list = block_on(engine.allowed_status_changes("10".to_owned()));
    let held = jira::sync::lock::try_lock(ob.path())
        .unwrap()
        .expect("free");
    let answer = block_on(engine.change_status("10".to_owned(), list.list, "21".to_owned()));
    assert_eq!(answer.kind, AnswerKind::Queued, "{answer:?}");
    // It is not refused. It waits, for as long as the other process holds the lock.
    std::thread::sleep(Duration::from_millis(800));
    assert_eq!(states(&w, engine), vec![PendingState::Queued]);
    assert_eq!(wire.write_count(), 0);
    drop(held);
    assert_eq!(settled(engine, answer).kind, AnswerKind::Done);
    assert_eq!(wire.write_count(), 1);
}

#[test]
fn two_sessions_never_send_the_same_change_twice() {
    let (w, first, wire) = write_world(options());
    let second = w.open(options());
    let (a, b) = (first.engine.clone(), second.engine.clone());
    let la = block_on(a.allowed_status_changes("10".to_owned()));
    let lb = block_on(b.allowed_status_changes("10".to_owned()));
    // The first request is slow, so the second session tries while the first still holds the lock.
    wire.script(Rule::ok().slow(Duration::from_millis(800)));
    let results = std::thread::scope(|scope| {
        let one = scope.spawn(|| {
            settled(
                &a,
                block_on(a.change_status("10".to_owned(), la.list, "21".to_owned())),
            )
        });
        std::thread::sleep(Duration::from_millis(250));
        let two = scope.spawn(|| {
            settled(
                &b,
                block_on(b.change_status("10".to_owned(), lb.list, "21".to_owned())),
            )
        });
        (one.join().unwrap(), two.join().unwrap())
    });
    assert_eq!(results.0.kind, AnswerKind::Done);
    assert_eq!(results.1.kind, AnswerKind::NotSent, "{:?}", results.1);
    assert_eq!(wire.write_count(), 1);
}

// ---- what Jira answers ------------------------------------------------------------------------

#[test]
fn a_429_with_retry_after_sets_the_shared_hold_and_the_change_is_unclear() {
    let (w, opened, wire) = write_world(options());
    let engine = &opened.engine;
    wire.script(Rule::refuse(429).retry_after("120"));
    let answer = change(engine, "10", "21");
    assert_eq!(answer.kind, AnswerKind::Unclear);
    assert_eq!(wire.write_count(), 1);
    // The hold is shared: the next write, and a sync, send nothing.
    // A queued change waits for the end of the hold.
    let next = block_on(engine.assign("11".to_owned(), Target::Me));
    assert_eq!(next.kind, AnswerKind::Queued);
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(wire.write_count(), 1);
    assert_eq!(
        states(&w, engine),
        vec![PendingState::Unclear, PendingState::Queued]
    );
    assert!(
        engine.status().last_failure.is_some(),
        "the sidebar shows it"
    );
}

#[test]
fn a_503_a_redirect_and_a_timeout_are_each_one_request_and_unclear() {
    let (_w, opened, wire) = write_world(options());
    let engine = &opened.engine;
    wire.script(Rule::refuse(503));
    assert_eq!(change(engine, "10", "21").kind, AnswerKind::Unclear);
    wire.script(Rule::redirect("/rest/api/3/elsewhere"));
    assert_eq!(change(engine, "11", "21").kind, AnswerKind::Unclear);
    // The test timeout is 4 s: a reply after 6 s is "no reply".
    wire.script(Rule::ok().slow(Duration::from_secs(6)));
    assert_eq!(change(engine, "12", "21").kind, AnswerKind::Unclear);
    assert_eq!(wire.write_count(), 3, "one request each, never a second");
}

#[test]
fn a_401_is_a_rejection_that_pauses_like_a_sync() {
    let (_w, opened, wire) = write_world(options());
    let engine = &opened.engine;
    wire.script(Rule::refuse(401));
    assert_eq!(change(engine, "10", "21").kind, AnswerKind::Rejected);
    assert_eq!(wire.write_count(), 1);
    assert!(engine.status().last_failure.is_some());
}

#[test]
fn a_rejection_keeps_its_message_until_it_is_dismissed() {
    let (_w, opened, wire) = write_world(options());
    let engine = &opened.engine;
    wire.script(Rule::refuse(400));
    let answer = change(engine, "10", "21");
    assert_eq!(answer.kind, AnswerKind::Rejected);
    let read = block_on(engine.read_changes(Some("10".to_owned())));
    assert_eq!(read.changes.len(), 1);
    let id = read.changes[0].local_id.clone();
    assert!(read.changes[0].message.is_some());
    assert!(block_on(engine.dismiss_message(id)));
    assert!(
        block_on(engine.read_changes(Some("10".to_owned())))
            .changes
            .is_empty()
    );
}

#[test]
fn rows_of_another_account_never_block_and_are_never_shown() {
    use jira::pending::{AssigneeChange, ChangeKind, Owner, PendingChange};
    let (w, opened, wire) = write_world(options());
    let engine = &opened.engine;
    let site = db_name(engine);
    let foreign = PendingChange::new(
        Owner {
            local_id: "foreign",
            site: &site,
            account: "acc-other",
        },
        ChangeKind::Assignee(AssigneeChange {
            issue_id: "10".to_owned(),
            from: None,
            to: Some("acc-2".to_owned()),
        }),
    )
    .unwrap();
    outbox(&w, engine)
        .insert(&foreign, &Default::default(), None, 1)
        .unwrap();
    assert_eq!(
        settled(engine, block_on(engine.assign("10".to_owned(), Target::Me))).kind,
        AnswerKind::Done
    );
    assert_eq!(wire.write_count(), 1);
    let read = block_on(engine.read_changes(None));
    assert!(read.changes.iter().all(|c| c.local_id != "foreign"));
}

// ---- an outbox that cannot be used never blocks the issues -----------------------------------

#[test]
fn an_unusable_outbox_never_blocks_reading_issues_and_is_never_replaced() {
    let fake = common::fake_jira::FakeJira::new(&[("1", "APP")]);
    fake.with(|s| s.issues = many("APP", 10, 3));
    let wire = Arc::new(Wire::default());
    let server = Arc::new(common::Server::start(handler(wire.clone(), &fake)));
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("config")).unwrap();
    let w = World { root, fake, server };
    w.config(common::SITE, &["APP"], None);
    // The first open finds out the file name, then the outbox is replaced by a foreign file.
    let probe = w.open(options());
    let path = outbox(&w, &probe.engine).path().to_path_buf();
    drop(probe);
    std::fs::write(&path, "this is not a database").unwrap();
    let opened = w.open(options());
    assert_eq!(sync(&opened.engine), jira::sync::engine::Start::Started);
    assert_eq!(saved_ids(&opened.engine).len(), 3, "the issues read fine");
    let answer = block_on(
        opened
            .engine
            .change_status("10".to_owned(), 1, "21".to_owned()),
    );
    assert!(answer.unavailable, "{answer:?}");
    assert_eq!(answer.kind, AnswerKind::NotSent);
    assert_eq!(wire.write_count(), 0);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "this is not a database"
    );
}
