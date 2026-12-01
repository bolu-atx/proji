//! The read of older done work after a full sync (story 7.9), end to end against the fake Jira.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use jira::sync::engine::Engine;
use jira::sync::open::Opened;
use serde_json::json;

use common::board_data::n;
use common::board_world::{board_count, open, read_now, want};
use common::fake_boards::FakeBoard;
use common::fake_jira::{FakeIssue, days_ago};
use common::world::*;

fn issue(id: &str, parent: Option<&str>) -> FakeIssue {
    let mut one = FakeIssue::new(id, &format!("APP-{id}"), "APP").created_days_ago(400);
    one.parent = parent.map(str::to_owned);
    one
}

/// Epic 5001 has the open issues 1 and 2 on board 1. Older done work: 3 and 4 below the epic, the
/// subtask 7001 below 3 and the subtask 7002 below 1. Not older: 6. Not below the epic: 8. In
/// another project: 9. Board 3 is empty.
fn scene() -> (World, Moving) {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP"], None);
    w.fake.with(|s| {
        let epic = Some("5001");
        let mut other = issue("9", epic).closed_days_ago(200);
        other.project = "OPS".to_owned();
        s.issues = vec![
            issue("5001", None),
            issue("1", epic),
            issue("2", epic),
            issue("3", epic).closed_days_ago(200),
            issue("4", epic).closed_days_ago(300),
            issue("7001", Some("3")).closed_days_ago(200),
            issue("7002", Some("1")).closed_days_ago(200),
            issue("6", epic).closed_days_ago(10),
            issue("8", None).closed_days_ago(200),
            other,
        ];
        s.boards.boards = vec![
            FakeBoard::scrum(1, "APP").with_backlog(&["1", "2"]),
            FakeBoard::scrum(3, "APP"),
        ];
    });
    (w, Moving::default())
}

/// The scene with board 1 wanted and read. No older search was sent yet.
fn ready() -> (World, Moving, Opened) {
    let (w, moving) = scene();
    let opened = open(&w, &moving);
    sync(&opened.engine);
    want(&opened.engine, 1);
    read_now(&opened.engine, 1);
    assert_eq!(asked(&w), 0, "no board was wanted at the full sync");
    (w, moving, opened)
}

fn asked(w: &World) -> usize {
    w.fake.with(|s| s.boards.older.jqls.len())
}

/// The saved older issues of board 1, as `ID<parent`.
fn saved(engine: &Engine) -> Vec<String> {
    let read = |tx: &rusqlite::Transaction<'_>| {
        let mut rows = tx.prepare(
            "SELECT issue_id || '<' || parent_id FROM board_older_done WHERE board_id = 1
             ORDER BY CAST(issue_id AS INTEGER)",
        )?;
        let found = rows.query_map([], |row| row.get(0))?;
        Ok(found.collect::<rusqlite::Result<Vec<String>>>()?)
    };
    engine.store().read(read).unwrap()
}

fn covered(engine: &Engine) -> i64 {
    let sql = "SELECT count(*) FROM board_older_parents
               WHERE board_id = 1 AND issue_id = '5001' AND epic = 1";
    n(engine.store(), sql)
}

fn finish(engine: &Arc<Engine>) {
    engine.stop();
    engine.join_all();
}

const ALL: [&str; 4] = ["3<5001", "4<5001", "7001<3", "7002<1"];

#[test]
fn a_full_sync_reads_both_levels_with_one_request_each_and_three_fields() {
    let (w, moving, opened) = ready();
    let engine = &opened.engine;
    sync(engine);
    assert_eq!(saved(engine), ALL);
    assert_eq!(covered(engine), 1);
    let (jqls, fields) = w.fake.with(|s| {
        let older = &s.boards.older;
        (older.jqls.clone(), older.fields.clone())
    });
    // 90 days less the day that both searches cover.
    let end = "statusCategory = Done AND statusCategoryChangedDate < \"-128160m\" \
               ORDER BY created ASC, key ASC";
    assert_eq!(
        jqls,
        [
            format!("project in (\"APP\") AND parent in (5001) AND {end}"),
            format!("project in (\"APP\") AND parent in (1, 2, 3, 4, 6) AND {end}"),
        ]
    );
    let three = json!(["parent", "issuetype", "status"]);
    assert!(fields.iter().all(|one| *one == three), "{fields:?}");
    // Every parent that was asked about is saved, and only the epic is one.
    let sql = "SELECT count(*) FROM board_older_parents WHERE board_id = 1
               AND (issue_id || epic) IN ('50011', '10', '20', '30', '40', '60')";
    assert_eq!(n(engine.store(), sql), 6);
    assert_eq!(
        n(engine.store(), "SELECT count(*) FROM board_older_parents"),
        6
    );
    // They are in no other table, and a delta never asks.
    let sql = "SELECT count(*) FROM issues WHERE id IN ('3', '4', '7001', '7002')";
    assert_eq!(n(engine.store(), sql), 0);
    // The board is due, so its step runs after the delta.
    let reads = board_count(&w, "/board/1/configuration");
    advance(&moving, &w.fake, 600);
    engine.enable_schedule();
    engine.tick();
    engine.join();
    assert!(!delta_jqls(&w.fake).is_empty(), "a delta ran");
    let now = board_count(&w, "/board/1/configuration");
    assert_eq!(now, reads + 1, "the board was read after the delta");
    assert_eq!(asked(&w), 2);
    assert!(w.fake.with(|s| s.unknown_jql.is_empty()));
    finish(engine);
}

#[test]
fn an_issue_that_is_gone_moved_or_reopened_leaves_at_the_next_full_sync() {
    let (w, _moving, opened) = ready();
    let engine = &opened.engine;
    sync(engine);
    w.fake.with(|s| {
        s.issues.retain(|one| one.id != "4");
        for one in &mut s.issues {
            match one.id.as_str() {
                "3" => {
                    one.category = "new".to_owned();
                    one.changed = days_ago(0);
                }
                "7002" => one.parent = Some("8".to_owned()),
                _ => {}
            }
        }
    });
    sync(engine);
    // 3 is saved normally now, and its subtask is still older done work.
    assert_eq!(saved(engine), ["7001<3"]);
    finish(engine);
}

#[test]
fn more_than_a_hundred_parents_and_more_pages_are_all_read() {
    let (w, _moving, opened) = ready();
    let engine = &opened.engine;
    w.fake.with(|s| {
        for id in 1000..1150 {
            s.issues.push(issue(&id.to_string(), Some("5001")));
        }
        // A subtask below the last of them, so that it is in the second request.
        let sub = issue("7999", Some("1149")).closed_days_ago(200);
        s.issues.push(sub);
        s.boards.older.page_size = 1;
    });
    sync(engine);
    let found = saved(engine);
    assert_eq!(found.len(), 5);
    assert!(found.contains(&"7999<1149".to_owned()), "{found:?}");
    // Level 1 has two pages. Level 2 asks for 155 parents in two requests, and one has two pages.
    let jqls = w.fake.with(|s| s.boards.older.jqls.clone());
    let sizes: Vec<usize> = jqls
        .iter()
        .map(|jql| {
            let inside = jql.split("parent in (").nth(1).unwrap();
            inside.split(')').next().unwrap().split(", ").count()
        })
        .collect();
    assert!(sizes.iter().all(|size| *size <= 100), "{sizes:?}");
    let distinct: std::collections::BTreeSet<&String> = jqls.iter().collect();
    assert_eq!(distinct.len(), 3, "one for level 1, two for level 2");
    finish(engine);
}

#[test]
fn a_failure_at_any_request_keeps_the_whole_old_set_and_the_sync() {
    for status in [400, 403, 500] {
        for at in 0..2 {
            let (w, _moving, opened) = ready();
            let engine = &opened.engine;
            sync(engine);
            w.fake.with(|s| {
                s.issues.retain(|one| one.id != "4");
                let next = s.boards.older.jqls.len() + at;
                s.boards.older.fail = Some((next, status));
            });
            sync(engine);
            let now = engine.status();
            assert!(now.last_failure.is_none() && !now.paused, "{status} {at}");
            assert_eq!(saved(engine), ALL, "{status} {at}");
            assert_eq!(covered(engine), 1, "{status} {at}");
            finish(engine);
        }
    }
}

#[test]
fn a_429_holds_and_a_401_pauses_as_for_every_request() {
    for (status, paused) in [(429, false), (401, true)] {
        let (w, _moving, opened) = ready();
        let engine = &opened.engine;
        w.fake.with(|s| s.boards.older.fail = Some((0, status)));
        sync(engine);
        assert_eq!(asked(&w), 1, "{status}: nothing is asked after it");
        assert_eq!(covered(engine), 0, "{status}");
        assert_eq!(engine.status().paused, paused, "{status}");
        finish(engine);
    }
}

#[test]
fn a_reply_with_a_parent_that_was_not_asked_for_saves_nothing() {
    for parent in [
        json!(null),
        json!({"key": "APP-1"}),
        json!({"id": "77", "key": "APP-77"}),
    ] {
        let (w, _moving, opened) = ready();
        let engine = &opened.engine;
        w.fake
            .with(|s| s.boards.older.parent = Some(parent.clone()));
        sync(engine);
        assert_eq!(covered(engine), 0, "{parent}");
        assert!(saved(engine).is_empty(), "{parent}");
        assert!(engine.status().last_failure.is_none(), "{parent}");
        finish(engine);
    }
}

#[test]
fn a_save_of_the_settings_during_the_read_saves_nothing_of_it() {
    let (w, _moving, opened) = ready();
    let engine = opened.engine.clone();
    // The settings are saved during the last request of the read. Every answer of that read is
    // good, so only the check of the settings at the save can refuse it. The read of the full
    // sync that follows fails, so it saves nothing either.
    let (saving, calls) = (engine.clone(), AtomicUsize::new(0));
    let hook = Arc::new(move || {
        if calls.fetch_add(1, Ordering::SeqCst) == 1 {
            saving.settings_saved().ok().unwrap();
        }
    });
    w.fake.with(|s| {
        s.boards.older.hook = Some(hook);
        s.boards.older.fail = Some((2, 400));
    });
    sync(&engine);
    assert!(asked(&w) >= 2, "the whole first read was answered");
    assert_eq!(covered(&engine), 0);
    assert!(saved(&engine).is_empty());
    finish(&engine);
}

/// A board that hangs uses up the time before the next sync (two timeouts of 30 seconds, and the
/// gate closes after 60). So the older work comes first: then no board can stop it.
#[test]
fn the_older_work_is_read_before_the_boards() {
    let (w, _moving, opened) = ready();
    let engine = &opened.engine;
    let before = w.server.requests().len();
    sync(engine);
    let after: Vec<_> = w.server.requests().split_off(before);
    let older = after
        .iter()
        .rposition(|one| one.body.contains("parent in ("));
    let board = after
        .iter()
        .position(|one| one.path.contains("/board/1/configuration"));
    assert!(older.unwrap() < board.unwrap(), "{older:?} {board:?}");
    assert_eq!(covered(engine), 1);
    finish(engine);
}

#[test]
fn a_board_whose_older_search_times_out_does_not_stay_first() {
    let (w, _moving, opened) = ready();
    let engine = &opened.engine;
    w.fake.with(|s| {
        s.issues.push(issue("5002", None));
        s.issues.push(issue("10", Some("5002")));
        let three = s.boards.boards.iter_mut().find(|one| one.id == 3).unwrap();
        *three = FakeBoard::scrum(3, "APP").with_backlog(&["10"]);
        s.boards.older.late = Some("parent in (5001)".to_owned());
    });
    sync(engine); // board 1 was tried first, and it timed out
    assert_eq!(covered(engine), 0);
    want(engine, 3);
    read_now(engine, 3);
    let seen = asked(&w);
    w.fake.with(|s| s.boards.older.late = None);
    sync(engine);
    let first = w.fake.with(|s| s.boards.older.jqls[seen].clone());
    assert!(first.contains("parent in (5002)"), "{first}");
    assert_eq!(covered(engine), 1, "board 1 had its turn too");
    // Both have a set now, and board 3 was tried the longest ago. Board 1 fails again, after it.
    w.fake
        .with(|s| s.boards.older.late = Some("parent in (5001)".to_owned()));
    let seen = asked(&w);
    sync(engine);
    let first = w.fake.with(|s| s.boards.older.jqls[seen].clone());
    assert!(first.contains("parent in (5002)"), "{first}");
    // Board 1 has the older set now. It was still tried after board 3, so board 3 is first again.
    w.fake.with(|s| s.boards.older.late = None);
    let seen = asked(&w);
    sync(engine);
    let first = w.fake.with(|s| s.boards.older.jqls[seen].clone());
    assert!(first.contains("parent in (5002)"), "{first}");
    finish(engine);
}
