//! The quick find index against real databases (story 6.1): one index for each revision, shared,
//! built without context issues, and nothing written. NONE OF THESE TESTS HAS BEEN RUN.

mod common;

use std::sync::Arc;

use jira::finder::{self, FindRead};
use jira::store::read;

use common::batch::dump;
use common::fake_jira::FakeIssue;
use common::search::add_issue;
use common::world::*;

fn text(engine: &jira::sync::engine::Engine, text: &str) -> FindRead {
    finder::read(engine.find_service(), engine.store(), text).unwrap()
}

#[test]
fn one_index_is_built_for_a_revision_and_shared_by_every_search() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| s.issues = many("APP", 10, 3));
    let opened = w.open(options());
    sync(&opened.engine);
    let engine = &opened.engine;
    let one = engine.find_service().index(engine.store()).unwrap();
    for typed in ["i", "is", "iss", "issu", "issue"] {
        assert_eq!(text(engine, typed).rows.len(), 3);
    }
    let two = engine.find_service().index(engine.store()).unwrap();
    assert!(Arc::ptr_eq(&one, &two));
    assert_eq!(engine.find_service().builds(), 1, "no index for each key");
}

#[test]
fn a_new_revision_builds_a_new_index_and_the_answer_names_it() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| s.issues = many("APP", 10, 3));
    let opened = w.open(options());
    sync(&opened.engine);
    let engine = &opened.engine;
    let first = text(engine, "issue");
    add_issue(&w, "99");
    sync(engine);
    let second = text(engine, "issue");
    assert!(second.revision > first.revision);
    assert_eq!((first.rows.len(), second.rows.len()), (3, 4));
    assert_eq!(engine.find_service().builds(), 2);
}

#[test]
fn two_searches_at_once_wait_for_one_build() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| s.issues = many("APP", 10, 3));
    let opened = w.open(options());
    sync(&opened.engine);
    let engine = opened.engine.clone();
    let threads: Vec<_> = (0..4)
        .map(|_| {
            let engine = engine.clone();
            std::thread::spawn(move || text(&engine, "issue").rows.len())
        })
        .collect();
    for thread in threads {
        assert_eq!(thread.join().unwrap(), 3);
    }
    assert_eq!(engine.find_service().builds(), 1);
}

#[test]
fn context_issues_are_left_out_of_the_index() {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP"], None);
    w.fake.with(|s| {
        let mut child = FakeIssue::new("1", "APP-1", "APP");
        child.parent = Some("2".to_owned());
        s.issues = vec![child, FakeIssue::new("2", "OPS-2", "OPS")];
    });
    let opened = w.open(options());
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine), ["1", "2*"]);
    let found = text(&opened.engine, "OPS-2");
    assert!(found.rows.is_empty(), "a context issue is never found");
    let child = text(&opened.engine, "APP-1");
    assert_eq!(child.rows[0].parent_key.as_deref(), Some("OPS-2"));
}

#[test]
fn five_thousand_saved_issues_give_fifty_rows_and_the_count_not_shown() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        s.page_size = 100;
        s.issues = many("APP", 10, 5000);
    });
    let opened = w.open(options());
    sync(&opened.engine);
    let found = text(&opened.engine, "issue");
    assert_eq!((found.rows.len(), found.total), (50, 5000));
    assert_eq!(
        found.cut_text.as_deref(),
        Some("Showing 50 of 5000. 4950 not shown.")
    );
}

#[test]
fn finding_writes_nothing() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| s.issues = many("APP", 10, 3));
    let opened = w.open(options());
    sync(&opened.engine);
    let before = dump(opened.engine.store());
    let revision = read::state(opened.engine.store()).unwrap().revision;
    text(&opened.engine, "issue");
    text(&opened.engine, "");
    assert_eq!(dump(opened.engine.store()), before);
    assert_eq!(
        read::state(opened.engine.store()).unwrap().revision,
        revision
    );
}

#[test]
fn before_the_first_sync_nothing_is_saved_and_the_answer_says_so() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    let opened = w.open(options());
    let found = text(&opened.engine, "issue");
    assert!(found.no_saved);
    assert!(found.empty_text.is_some());
}
