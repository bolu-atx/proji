//! The details tables (story 4.1): the migration, the cleanup when an issue leaves the store, the
//! rule that a delta removes nothing, and how a details save and a sync save share the writer.
//! NONE OF THESE TESTS HAS BEEN RUN.

mod common;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use jira::detail::{Doc, IssueDetail};
use jira::store::details::{self, DetailStep, SavedDetail};
use jira::store::schema;
use jira::store::{Store, StoreError};
use jira::sync::engine::Options;
use jira::sync::engine::details::Mode;
use serde_json::Map;

use common::batch::dump;
use common::details::*;
use common::fake_jira::*;
use common::world::*;

fn count(store: &Store, table: &str) -> i64 {
    store
        .read(|tx| Ok(tx.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))?))
        .unwrap()
}

fn saved(engine: &jira::sync::engine::Engine, id: &str) -> Option<SavedDetail> {
    details::read(engine.store(), id).unwrap()
}

fn plain_detail(id: &str) -> IssueDetail {
    IssueDetail {
        id: id.to_owned(),
        key: format!("APP-{id}"),
        updated: None,
        props: Map::new(),
        description: Doc::None,
        comments: Vec::new(),
        pull_requests: jira::pull_requests::PullRequests::NotRead,
        pull_summary: jira::pull_summary::PullField::Absent,
    }
}

#[test]
fn the_migration_keeps_the_data_of_an_older_file_and_adds_empty_tables() {
    let dir = tempfile::tempdir().unwrap();
    let old = Store::open_with(
        dir.path(),
        "old.sqlite",
        // Version 3: the file that migration 4 (the details tables) upgrades.
        &schema::MIGRATIONS[..3],
        &mut |_| {},
    )
    .unwrap();
    old.write(|tx| {
        tx.execute(
            "INSERT INTO issues (id, key, fetched_at) VALUES ('1', 'APP-1', '2027-01-01T00:00:00Z')",
            [],
        )?;
        tx.execute("UPDATE sync_state SET revision = 4", [])?;
        Ok(())
    })
    .unwrap();
    drop(old);
    let migrated = Store::open(dir.path(), "old.sqlite").unwrap();
    assert_eq!(count(&migrated, "issues"), 1);
    assert_eq!(count(&migrated, "details"), 0);
    assert_eq!(count(&migrated, "comments"), 0);
    assert_eq!(jira::store::read::state(&migrated).unwrap().revision, 4);
}

#[test]
fn comments_go_with_their_details() {
    let (w, opened) = synced(options());
    comment_all(
        &w,
        "10",
        vec![comment("1", "Ada", "One"), comment("2", "Ada", "Two")],
    );
    refresh(&opened.engine, "10", Mode::Explicit);
    let store = opened.engine.store();
    assert_eq!(count(store, "comments"), 2);
    store
        .write(|tx| {
            tx.execute("DELETE FROM details WHERE issue_id = '10'", [])?;
            Ok(())
        })
        .unwrap();
    assert_eq!(
        count(store, "comments"),
        0,
        "ON DELETE CASCADE, foreign keys are on"
    );
}

#[test]
fn a_second_save_replaces_the_first_and_its_comments() {
    let (w, opened) = synced(options());
    comment_all(
        &w,
        "10",
        (1..=4)
            .map(|i| comment(&format!("{i}"), "Ada", "Old"))
            .collect(),
    );
    refresh(&opened.engine, "10", Mode::Explicit);
    comment_all(&w, "10", vec![comment("9", "Bob", "New")]);
    refresh(&opened.engine, "10", Mode::Explicit);
    let found = saved(&opened.engine, "10").unwrap();
    assert_eq!(found.comments.len(), 1);
    assert_eq!(found.comments[0].id, "9");
    assert_eq!(count(opened.engine.store(), "details"), 1);
}

#[test]
fn a_save_for_an_issue_that_is_gone_writes_nothing() {
    let (_w, opened) = synced(options());
    let store = opened.engine.store();
    let before = dump_everything(store);
    let result = details::save(
        store,
        "acc-1",
        "2027-01-15T10:00:00Z",
        &plain_detail("777"),
        &mut |_| Ok(()),
    )
    .unwrap();
    assert_eq!(result, details::Saved::IssueGone);
    assert_eq!(dump_everything(store), before);
}

#[test]
fn a_save_never_changes_issue_rows_links_or_the_revision() {
    let (w, opened) = synced(options());
    w.fake.with(|s| {
        s.links.push(FakeLink {
            id: "L1".to_owned(),
            type_name: "Blocks".to_owned(),
            from: "11".to_owned(),
            to: "10".to_owned(),
        });
    });
    sync(&opened.engine);
    let store = opened.engine.store();
    let before = dump(store);
    for id in ["10", "11", "12"] {
        refresh(&opened.engine, id, Mode::Explicit);
    }
    assert_eq!(
        dump(store),
        before,
        "sync_state, issues, links and the rest are the same"
    );
    assert_eq!(count(store, "details"), 3);
}

/// Removes an issue from the fake so that a full sync finds it is no longer available.
fn remove_in_jira(w: &World, id: &str) {
    w.fake.with(|s| {
        s.issues.retain(|i| i.id != id);
        s.bulk_not_found.insert(id.to_owned());
    });
}

#[test]
fn the_details_of_an_issue_that_leaves_the_store_go_in_the_same_save() {
    let (w, opened) = synced(options());
    comment_all(&w, "12", vec![comment("1", "Ada", "Bye")]);
    refresh(&opened.engine, "12", Mode::Explicit);
    refresh(&opened.engine, "11", Mode::Explicit);
    assert_eq!(count(opened.engine.store(), "details"), 2);
    remove_in_jira(&w, "12");
    sync(&opened.engine);
    let ids = saved_ids(&opened.engine);
    assert!(!ids.iter().any(|id| id.starts_with("12")), "{ids:?}");
    assert!(
        saved(&opened.engine, "12").is_none(),
        "its details went with it"
    );
    assert_eq!(
        count(opened.engine.store(), "comments"),
        0,
        "and its comments"
    );
    assert!(
        saved(&opened.engine, "11").is_some(),
        "another issue keeps its details"
    );
}

#[test]
fn an_issue_that_is_still_an_end_of_a_saved_link_keeps_its_details() {
    let (w, opened) = synced(options());
    w.fake.with(|s| {
        s.links.push(FakeLink {
            id: "L1".to_owned(),
            type_name: "Blocks".to_owned(),
            from: "11".to_owned(),
            to: "10".to_owned(),
        });
    });
    sync(&opened.engine);
    refresh(&opened.engine, "10", Mode::Explicit);
    remove_in_jira(&w, "10");
    sync(&opened.engine);
    let ids = saved_ids(&opened.engine);
    assert!(
        !ids.iter().any(|id| id.starts_with("10")),
        "the issue itself is gone: {ids:?}"
    );
    assert!(
        saved(&opened.engine, "10").is_some(),
        "the link to 11 still names it, so its details stay"
    );
}

#[test]
fn a_delta_removes_no_details_and_a_full_sync_does() {
    let (_w, opened) = synced(options());
    let store = opened.engine.store();
    // Details of an issue that is not a row any more (as after a removal that a delta cannot make).
    store
        .write(|tx| {
            tx.execute(
                "INSERT INTO details (issue_id, key, fetched_at, props, description_kind)
                 VALUES ('555', 'APP-555', '2027-01-01T00:00:00Z', '{}', 'none')",
                [],
            )?;
            Ok(())
        })
        .unwrap();
    assert_eq!(auto(&opened.engine), jira::sync::engine::Start::Started);
    assert_eq!(count(store, "details"), 1, "a delta removes none");
    sync(&opened.engine);
    assert_eq!(count(store, "details"), 0, "a full sync cleans up");
}

#[test]
fn a_write_that_must_not_wait_gives_up_while_another_write_holds_the_connection() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(dir.path(), "busy.sqlite").unwrap());
    let (entered_tx, entered_rx) = std::sync::mpsc::channel::<()>();
    let holder = {
        let store = store.clone();
        std::thread::spawn(move || {
            store
                .write(|_tx| {
                    entered_tx.send(()).unwrap();
                    std::thread::sleep(Duration::from_millis(800));
                    Ok(())
                })
                .unwrap();
        })
    };
    entered_rx.recv().unwrap();
    let started = Instant::now();
    let result = store.write_quick(Duration::from_millis(100), |_tx| Ok(()));
    assert!(matches!(result, Err(StoreError::Io { .. })), "{result:?}");
    assert!(
        started.elapsed() < Duration::from_millis(600),
        "it did not wait for the other write"
    );
    holder.join().unwrap();
    assert!(
        store
            .write_quick(Duration::from_millis(100), |_tx| Ok(()))
            .is_ok()
    );
}

#[test]
fn a_details_save_and_a_sync_save_do_not_break_each_other() {
    let (entered_tx, entered_rx) = std::sync::mpsc::channel::<()>();
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    let entered_tx = Mutex::new(entered_tx);
    let release_rx = Mutex::new(release_rx);
    let hook: jira::sync::engine::details::DetailsHook = Arc::new(move |step| {
        if step == DetailStep::Details {
            let _ = entered_tx.lock().unwrap().send(());
            let _ = release_rx
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(5));
        }
        Ok(())
    });
    let (w, opened) = synced(Options {
        details_hook: Some(hook),
        ..options()
    });
    let engine = opened.engine.clone();
    let revision = engine.status().revision;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let running = rt.spawn({
        let engine = engine.clone();
        async move {
            engine
                .refresh_details("10".to_owned(), Mode::Explicit)
                .await
        }
    });
    entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    // A change in Jira, and a sync that runs while the details save holds the writer.
    w.fake.with(|s| {
        s.issues.iter_mut().find(|i| i.id == "11").unwrap().summary = "Changed".to_owned()
    });
    assert_eq!(
        engine.start_full_sync().unwrap(),
        jira::sync::engine::Start::Started
    );
    std::thread::sleep(Duration::from_millis(100));
    release_tx.send(()).unwrap();
    engine.join();
    let answer = rt.block_on(running).unwrap();
    assert_eq!(
        answer.outcome,
        jira::detail_view::RefreshOutcome::Updated,
        "{answer:?}"
    );
    assert!(
        engine.status().last_failure.is_none(),
        "the sync did not fail"
    );
    assert!(
        engine.status().revision > revision,
        "the sync saved its change"
    );
    assert!(saved(&engine, "10").is_some(), "the details are saved too");
    engine.stop();
    engine.join_all();
}
