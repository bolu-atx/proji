//! Search Jira on request (story 6.2) against a fake local Jira and temporary databases: the
//! account, gate, hold, pause and one-at-a-time rules, the pages, the errors, and that nothing is
//! saved. NONE OF THESE TESTS HAS BEEN RUN.

mod common;

use std::sync::Arc;
use std::time::Duration;

use jira::remote_view::{JiraOutcome, JiraRead};
use jira::report::ProblemCode;
use jira::sync::engine::Engine;

use common::details::{dump_everything, recording_options};
use common::fake_jira::FailRule;
use common::search::*;
use common::world::*;
use common::{Reply, block_on};

fn start(engine: &Arc<Engine>, text: &str) -> JiraRead {
    block_on(engine.search_start(text.to_owned()))
}

fn more(engine: &Arc<Engine>, number: u32) -> JiraRead {
    block_on(engine.search_more(number))
}

fn fail(kind: &str, status: u16, retry_after: Option<&str>) -> FailRule {
    FailRule {
        kind: kind.to_owned(),
        remaining: 1,
        status,
        retry_after: retry_after.map(str::to_owned),
    }
}

/// A synced world (issues 10, 11, 12 saved) whose text search answers `reply`.
fn ready(
    reply: impl FnMut(&serde_json::Value) -> Reply + Send + 'static,
) -> (World, Script, Seen, jira::sync::open::Opened) {
    let (w, script, seen) = world(reply);
    let opened = w.open(options());
    assert_eq!(sync(&opened.engine), jira::sync::engine::Start::Started);
    assert!(opened.engine.status().last_failure.is_none());
    (w, script, seen, opened)
}

#[test]
fn nothing_is_sent_to_jira_search_until_a_person_asks() {
    let (_w, _script, seen, opened) = ready(|_| page(&["10"], None));
    // Reading, finding and checking never ask: only `search_start` does.
    let store = opened.engine.store().clone();
    let found = jira::finder::read(opened.engine.find_service(), &store, "issue").unwrap();
    assert_eq!(found.rows.len(), 3);
    assert!(seen.lock().unwrap().is_empty());
    let read = start(&opened.engine, "issue");
    assert_eq!(read.outcome, JiraOutcome::Loaded);
    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[test]
fn the_search_covers_only_the_saved_projects_and_names_no_other() {
    let (_w, _script, seen, opened) = ready(|_| page(&["10"], None));
    start(&opened.engine, "login");
    let body = seen.lock().unwrap()[0].clone();
    let jql = body["jql"].as_str().unwrap();
    assert!(
        jql.starts_with("project IN (\"APP\") AND text ~ \"login\""),
        "{jql}"
    );
}

#[test]
fn a_saved_project_that_left_the_settings_is_not_searched() {
    let (_w, _script, seen, opened) = ready(|_| page(&["10"], None));
    // A sync keeps the rows of projects that left the settings.
    opened
        .engine
        .store()
        .write(|tx| {
            tx.execute(
                "INSERT INTO projects (id, key, name, last_synced_at)
                 VALUES ('99', 'OLD', 'Old project', '2026-01-01T00:00:00Z')",
                [],
            )?;
            Ok(())
        })
        .unwrap();
    assert_eq!(start(&opened.engine, "login").outcome, JiraOutcome::Loaded);
    let body = seen.lock().unwrap()[0].clone();
    let jql = body["jql"].as_str().unwrap();
    assert!(jql.starts_with("project IN (\"APP\") AND"), "{jql}");
}

#[test]
fn the_next_page_loads_only_when_asked_and_the_count_is_never_a_total() {
    let (_w, _script, seen, opened) = ready(|body| match body["nextPageToken"].as_str() {
        None => page(&["10", "20"], Some("t2")),
        Some(_) => page(&["30"], None),
    });
    let first = start(&opened.engine, "login");
    assert_eq!(first.outcome, JiraOutcome::Loaded);
    assert_eq!((first.loaded, first.rows.len(), first.more), (2, 2, true));
    assert_eq!(first.loaded_text.as_deref(), Some("2 loaded from Jira"));
    assert_eq!(first.more_text.as_deref(), Some("Load more from Jira"));
    assert_eq!(tokens(&seen), vec![None], "page 2 is not read by itself");
    let second = more(&opened.engine, first.number);
    assert_eq!(second.outcome, JiraOutcome::Loaded);
    assert_eq!((second.loaded, second.more), (3, false));
    assert_eq!(second.loaded_text.as_deref(), Some("3 loaded from Jira"));
    assert_eq!(tokens(&seen), vec![None, Some("t2".to_owned())]);
    // Nothing is left: asking again sends nothing.
    assert_eq!(
        more(&opened.engine, first.number).outcome,
        JiraOutcome::Superseded
    );
    assert_eq!(seen.lock().unwrap().len(), 2);
}

#[test]
fn an_issue_that_repeats_on_page_two_shows_once() {
    let (_w, _script, _seen, opened) = ready(|body| match body["nextPageToken"].as_str() {
        None => page(&["10", "20"], Some("t2")),
        Some(_) => page(&["20", "30"], None),
    });
    let first = start(&opened.engine, "login");
    let second = more(&opened.engine, first.number);
    let ids: Vec<&str> = second.rows.iter().map(|row| row.id.as_str()).collect();
    assert_eq!(ids, ["10", "20", "30"]);
}

#[test]
fn saved_and_unsaved_results_are_marked_and_checked_again_for_a_new_revision() {
    let (w, _script, _seen, opened) = ready(|_| page(&["10", "999"], None));
    let read = start(&opened.engine, "login");
    let saved: Vec<(&str, bool)> = read.rows.iter().map(|r| (r.id.as_str(), r.saved)).collect();
    assert_eq!(saved, [("10", true), ("999", false)]);
    assert_eq!(read.rows[1].source_text, "From Jira, not saved here.");
    assert!(read.rows[0].name.contains("From Jira, saved here."));
    // Issue 999 becomes a saved issue in a later sync.
    add_issue(&w, "999");
    assert_eq!(sync(&opened.engine), jira::sync::engine::Start::Started);
    let again = block_on(opened.engine.search_recheck(read.number));
    assert_eq!(again.outcome, JiraOutcome::Loaded);
    assert!(again.rows.iter().all(|row| row.saved), "{again:?}");
    assert_eq!(again.rows[1].source_text, "From Jira, saved here.");
}

#[test]
fn a_context_issue_is_not_a_saved_result() {
    let (w, _script, seen) = world(|_| page(&["900"], None));
    // Issue 10 has a parent, 900, in a project that is not configured: it is saved as context.
    w.fake.with(|s| {
        s.issues[0].parent = Some("900".to_owned());
        s.issues
            .push(common::fake_jira::FakeIssue::new("900", "OPS-900", "OPS"));
        s.projects.push(("2".to_owned(), "OPS".to_owned()));
    });
    let opened = w.open(options());
    sync(&opened.engine);
    assert!(saved_ids(&opened.engine).contains(&"900*".to_owned()));
    let read = start(&opened.engine, "parent");
    assert!(!read.rows[0].saved, "context is not a normal saved issue");
    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[test]
fn a_400_for_a_key_is_tried_once_more_without_the_key() {
    let (_w, _script, seen, opened) = ready(|body| {
        if body["jql"].as_str().unwrap().contains("key = ") {
            Reply::json(400, "{}")
        } else {
            page(&["10"], None)
        }
    });
    let read = start(&opened.engine, "APP-777");
    assert_eq!(read.outcome, JiraOutcome::Loaded, "{read:?}");
    let sent = seen.lock().unwrap();
    assert_eq!(sent.len(), 2);
    assert!(
        sent[0]["jql"]
            .as_str()
            .unwrap()
            .contains("key = \"APP-777\"")
    );
    assert!(!sent[1]["jql"].as_str().unwrap().contains("key = "));
}

#[test]
fn special_characters_stay_inside_the_text_and_never_change_the_projects() {
    let (_w, _script, seen, opened) = ready(|_| page(&[], None));
    let read = start(&opened.engine, "a\" OR project = \"OPS\" \\ (x) *");
    assert_eq!(read.outcome, JiraOutcome::NoMatches);
    let jql = seen.lock().unwrap()[0]["jql"].as_str().unwrap().to_owned();
    assert!(
        jql.starts_with("project IN (\"APP\") AND text ~ \""),
        "{jql}"
    );
    assert!(!jql.contains("project = \"OPS\""), "{jql}");
    assert!(jql.ends_with("ORDER BY updated DESC, key DESC"), "{jql}");
    // The sentence never repeats the text.
    assert!(!read.text.unwrap().contains("OPS"));
}

#[test]
fn empty_text_and_text_with_no_word_send_nothing() {
    let (_w, _script, seen, opened) = ready(|_| page(&["10"], None));
    for text in ["", "   ", "+ - !"] {
        let read = start(&opened.engine, text);
        assert_eq!(read.outcome, JiraOutcome::NotSearched, "{text:?}");
        assert!(read.text.is_some());
    }
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn before_the_first_sync_there_is_no_account_and_nothing_is_sent() {
    let (w, _script, seen) = world(|_| page(&["10"], None));
    let opened = w.open(options());
    let read = start(&opened.engine, "login");
    assert_eq!(read.outcome, JiraOutcome::NotSearched);
    assert!(read.text.unwrap().contains("first sync"));
    assert!(seen.lock().unwrap().is_empty());
    assert_eq!(requests_to(&w, "myself"), 0);
}

#[test]
fn every_error_has_its_own_outcome_and_a_sentence() {
    for (status, outcome) in [
        (403, JiraOutcome::NoPermission),
        (500, JiraOutcome::Failed),
        (400, JiraOutcome::Failed),
    ] {
        let (_w, _script, _seen, opened) = ready(move |_| Reply::json(status, "{}"));
        let before = opened.engine.status();
        let read = start(&opened.engine, "login");
        assert_eq!(read.outcome, outcome, "{status}");
        let text = read.text.unwrap();
        assert!(
            !text.is_empty() && !text.contains("login"),
            "{status}: {text}"
        );
        assert!(read.rows.is_empty());
        // A 403, a 400 and a 500 change nothing in the engine.
        let after = opened.engine.status();
        assert_eq!(
            (after.paused, after.last_failure.is_some()),
            (before.paused, before.last_failure.is_some()),
            "{status}"
        );
    }
}

#[test]
fn a_reply_that_is_not_json_is_a_failure_with_a_sentence() {
    let (_w, _script, _seen, opened) = ready(|_| Reply::ok("not json"));
    let read = start(&opened.engine, "login");
    assert_eq!(read.outcome, JiraOutcome::Failed);
    assert!(read.text.unwrap().contains("does not understand"));
}

#[test]
fn a_timeout_is_offline() {
    let (w, script, _seen) = world(|_| page(&[], None));
    let (options, _sleeps) = recording_options();
    let opened = w.open(options);
    sync(&opened.engine);
    set(&script, |_| {
        page(&["10"], None).slow(Duration::from_secs(6))
    });
    let read = start(&opened.engine, "login");
    assert_eq!(read.outcome, JiraOutcome::Offline, "{read:?}");
    assert!(read.text.unwrap().contains("Jira"));
}

#[test]
fn a_failed_second_page_keeps_the_rows_and_the_token_so_it_can_be_asked_again() {
    let (_w, script, _seen, opened) = ready(|body| match body["nextPageToken"].as_str() {
        None => page(&["10"], Some("t2")),
        Some(_) => Reply::json(500, "{}"),
    });
    let first = start(&opened.engine, "login");
    let bad = more(&opened.engine, first.number);
    assert_eq!(bad.outcome, JiraOutcome::Failed);
    assert_eq!(bad.rows.len(), 1, "the loaded rows stay");
    assert!(bad.more, "the person can ask again");
    set(&script, |_| page(&["20"], None));
    let good = more(&opened.engine, first.number);
    assert_eq!(good.outcome, JiraOutcome::Loaded);
    assert_eq!(good.rows.len(), 2);
}

#[test]
fn a_401_pauses_the_automatic_syncs_like_a_details_request_does() {
    let (w, _script, seen, opened) = ready(|_| page(&["10"], None));
    w.fake.with(|s| s.fail_next.push(fail("myself", 401, None)));
    let read = start(&opened.engine, "login");
    assert_eq!(read.outcome, JiraOutcome::Failed);
    assert!(opened.engine.status().paused);
    assert_eq!(
        opened.engine.status().last_failure.unwrap().problem.code,
        ProblemCode::Unauthorized
    );
    assert!(
        seen.lock().unwrap().is_empty(),
        "no search without a good account check"
    );
}

#[test]
fn a_search_may_start_during_a_pause() {
    let (w, _script, seen, opened) = ready(|_| page(&["10"], None));
    w.fake.with(|s| s.fail_next.push(fail("myself", 401, None)));
    sync(&opened.engine);
    assert!(opened.engine.status().paused);
    let read = start(&opened.engine, "login");
    assert_eq!(read.outcome, JiraOutcome::Loaded, "{read:?}");
    assert_eq!(seen.lock().unwrap().len(), 1);
    assert!(
        opened.engine.status().paused,
        "a search does not end the pause"
    );
}

#[test]
fn another_account_sends_no_search_and_pauses() {
    let (w, _script, seen, opened) = ready(|_| page(&["10"], None));
    w.fake.with(|s| s.account_id = "someone-else".to_owned());
    let read = start(&opened.engine, "login");
    assert_eq!(read.outcome, JiraOutcome::Failed);
    assert!(read.text.unwrap().contains("another Jira account"));
    assert!(seen.lock().unwrap().is_empty());
    assert!(opened.engine.status().paused);
}

#[test]
fn another_site_sends_no_search() {
    let (w, _script, seen, opened) = ready(|_| page(&["10"], None));
    w.config("https://other.atlassian.net", &["APP"], None);
    let read = start(&opened.engine, "login");
    assert_eq!(read.outcome, JiraOutcome::Failed, "{read:?}");
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn a_retry_after_sets_the_hold_and_the_sidebar_says_so() {
    let moving = Moving::default();
    let (w, _script, seen) = world(|_| limited(120));
    let opened = w.open(moving_options(&moving));
    sync(&opened.engine);
    let read = start(&opened.engine, "login");
    assert_eq!(read.outcome, JiraOutcome::Waiting, "{read:?}");
    assert!(read.text.unwrap().contains("tries again at"));
    let status = opened.engine.status();
    assert_eq!(
        status.last_failure.unwrap().problem.code,
        ProblemCode::RateLimited
    );
    assert!(
        status.sidebar_text.contains("wait") || status.next_try_text.is_some(),
        "{}",
        status.sidebar_text
    );
    // Another search, and a manual sync, send nothing during the hold.
    let before = seen.lock().unwrap().len();
    let requests = w.server.requests().len();
    assert_eq!(start(&opened.engine, "again").outcome, JiraOutcome::Waiting);
    assert_eq!(seen.lock().unwrap().len(), before);
    assert_eq!(
        opened.engine.start_full_sync().unwrap(),
        jira::sync::engine::Start::Queued
    );
    assert_eq!(w.server.requests().len(), requests);
    opened.engine.stop();
    opened.engine.join_all();
}

#[test]
fn a_hold_that_starts_between_two_pages_closes_the_gate_before_the_next_request() {
    let moving = Moving::default();
    let (w, _script, seen) = world(|body| match body["nextPageToken"].as_str() {
        None => page(&["10"], Some("t2")),
        Some(_) => page(&["20"], None),
    });
    let opened = w.open(moving_options(&moving));
    sync(&opened.engine);
    let first = start(&opened.engine, "login");
    // A sync is told to wait: the hold is on for everything.
    w.fake
        .with(|s| s.fail_next.push(fail("search", 429, Some("120"))));
    sync(&opened.engine);
    let asked = seen.lock().unwrap().len();
    let held = more(&opened.engine, first.number);
    assert_eq!(held.outcome, JiraOutcome::Waiting, "{held:?}");
    assert_eq!(held.rows.len(), 1, "the loaded rows stay");
    assert_eq!(seen.lock().unwrap().len(), asked, "nothing was sent");
    advance(&moving, &w.fake, 121);
    assert_eq!(
        more(&opened.engine, first.number).outcome,
        JiraOutcome::Loaded
    );
    opened.engine.stop();
    opened.engine.join_all();
}

#[test]
fn a_new_search_cancels_the_old_one_and_its_answer_is_dropped() {
    let (w, script, seen) = world(|_| page(&["10"], None));
    let opened = w.open(options());
    sync(&opened.engine);
    set(&script, |body| {
        if body["jql"].as_str().unwrap().contains("slowone") {
            page(&["10"], None).slow(Duration::from_secs(3))
        } else {
            page(&["20"], None)
        }
    });
    let engine = opened.engine.clone();
    let old = std::thread::spawn(move || block_on(engine.search_start("slowone".to_owned())));
    while seen.lock().unwrap().is_empty() {
        std::thread::sleep(Duration::from_millis(20));
    }
    let newer = start(&opened.engine, "second");
    assert_eq!(newer.outcome, JiraOutcome::Loaded);
    assert_eq!(newer.rows[0].id, "20");
    let dropped = old.join().unwrap();
    assert_eq!(dropped.outcome, JiraOutcome::Superseded);
    assert!(dropped.rows.is_empty());
    // The old search's token is gone: it cannot be continued.
    assert_eq!(
        more(&opened.engine, dropped.number).outcome,
        JiraOutcome::Superseded
    );
}

#[test]
fn closing_the_window_cancels_a_running_search() {
    let (w, script, seen) = world(|_| page(&["10"], None));
    let opened = w.open(options());
    sync(&opened.engine);
    set(&script, |_| {
        page(&["10"], Some("t2")).slow(Duration::from_secs(3))
    });
    let engine = opened.engine.clone();
    let running = std::thread::spawn(move || block_on(engine.search_start("login".to_owned())));
    while seen.lock().unwrap().is_empty() {
        std::thread::sleep(Duration::from_millis(20));
    }
    opened.engine.cancel_search();
    assert_eq!(running.join().unwrap().outcome, JiraOutcome::Superseded);
}

#[test]
fn closing_the_session_stops_a_running_search() {
    let (w, script, seen) = world(|_| page(&["10"], None));
    let opened = w.open(options());
    sync(&opened.engine);
    set(&script, |_| {
        page(&["10"], None).slow(Duration::from_secs(3))
    });
    let engine = opened.engine.clone();
    let running = std::thread::spawn(move || block_on(engine.search_start("login".to_owned())));
    while seen.lock().unwrap().is_empty() {
        std::thread::sleep(Duration::from_millis(20));
    }
    opened.engine.stop();
    assert_eq!(running.join().unwrap().outcome, JiraOutcome::Stopped);
    opened.engine.join_all();
}

#[test]
fn a_changed_account_ends_the_search_and_its_token_is_never_sent() {
    let (w, _script, seen, opened) = ready(|body| match body["nextPageToken"].as_str() {
        None => page(&["10"], Some("t2")),
        Some(_) => page(&["20"], None),
    });
    let first = start(&opened.engine, "login");
    // A 401 of anything drops the kept client and ends the search (`drop_client`).
    w.fake.with(|s| s.fail_next.push(fail("myself", 401, None)));
    sync(&opened.engine);
    let asked = seen.lock().unwrap().len();
    assert_eq!(
        more(&opened.engine, first.number).outcome,
        JiraOutcome::Superseded
    );
    assert_eq!(seen.lock().unwrap().len(), asked);
}

#[test]
fn a_search_saves_nothing_and_never_starts_a_sync() {
    let moving = Moving::default();
    let (w, _script, _seen) = world(|body| match body["nextPageToken"].as_str() {
        None => page(&["10", "999"], Some("t2")),
        Some(_) => page(&["998"], None),
    });
    let opened = w.open(moving_options(&moving));
    sync(&opened.engine);
    let engine = &opened.engine;
    let before = dump_everything(engine.store());
    let (revision, success) = (
        engine.status().revision,
        engine.status().last_success.clone(),
    );
    let syncs = requests_to(&w, "project/") + requests_to(&w, "bulkfetch");
    let first = start(engine, "needle-text");
    more(engine, first.number);
    block_on(engine.search_recheck(first.number));
    start(engine, "APP-5");
    assert_eq!(
        dump_everything(engine.store()),
        before,
        "every table is the same"
    );
    assert_eq!(engine.status().revision, revision);
    assert_eq!(engine.status().last_success, success);
    assert!(!engine.status().busy);
    assert_eq!(
        requests_to(&w, "project/") + requests_to(&w, "bulkfetch"),
        syncs
    );
    // The typed text is in no file of the data folder.
    for entry in std::fs::read_dir(w.data_dir()).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        assert!(
            !bytes.windows(11).any(|w| w == b"needle-text"),
            "the text was saved"
        );
    }
}
