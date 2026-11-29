//! A save of the settings or the token while a search or a details request runs (story 6.3), against
//! the fake Jira. The save happens INSIDE a request, when the server is about to answer it (a closure
//! of the test runs first), so no test depends on timing. The tests check what a person would see.
//! The two tightest interleavings (a reply that is read just before the cancel, a client that is
//! cached just after the save) cannot be forced from outside; the generation checks for them are in
//! `details.rs` and `failure.rs`. Rules: the request ends as `Superseded`;
//! the old token's 401 that comes after pauses nothing; a client that was being made during the save
//! is not kept; the next request makes a new client with the new token. NONE OF THESE TESTS HAS BEEN
//! RUN.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use jira::detail_view::RefreshOutcome;
use jira::remote_view::JiraOutcome;
use jira::sync::engine::details::Mode;
use jira::sync::open::Opened;

use common::fake_jira::FailRule;
use common::search::{page, set, world};
use common::swap::*;
use common::world::*;
use common::{Recorded, Reply, block_on};

fn fail(kind: &str, status: u16) -> FailRule {
    FailRule {
        kind: kind.to_owned(),
        remaining: 1,
        status,
        retry_after: None,
    }
}

fn is_issue_detail(request: &Recorded) -> bool {
    request.path.starts_with("/rest/api/3/issue/10") && !request.path.contains("/comment")
}

fn is_myself(request: &Recorded) -> bool {
    request.path.ends_with("/myself")
}

/// A synced world (issues 10, 11, 12) with the tapped server, and the token slot.
fn synced() -> (World, Tap, Slot, EngineSlot, Opened) {
    let (w, tap) = tapped_world();
    w.fake.with(|s| s.issues = many("APP", 10, 3));
    let token = slot(OLD);
    let engine = engine_slot();
    let opened = open(&w, &token, options(), &engine);
    assert_eq!(sync(&opened.engine), jira::sync::engine::Start::Started);
    assert!(opened.engine.status().last_failure.is_none());
    (w, tap, token, engine, opened)
}

fn details(opened: &Opened) -> jira::detail_view::DetailsRefresh {
    block_on(
        opened
            .engine
            .refresh_details("10".to_owned(), Mode::Explicit),
    )
}

/// Saves the token when the first request that `matches` is about to be answered.
fn save_when(
    tap: &Tap,
    token: &Slot,
    engine: &EngineSlot,
    matches: impl Fn(&Recorded) -> bool + Send + 'static,
) {
    let (token, engine) = (token.clone(), engine.clone());
    let fired = Arc::new(AtomicBool::new(false));
    set_tap(tap, move |request| {
        if matches(request) && !fired.swap(true, Ordering::SeqCst) {
            save_token(&token, &engine);
        }
    });
}

#[test]
fn a_details_request_that_a_save_overtakes_ends_superseded_and_its_401_pauses_nothing() {
    let (w, tap, token, engine, opened) = synced();
    // The save comes while the issue is being fetched, then the 401 of the old token is sent. Here
    // the cancel of the save reaches the request first. (The other order, a reply that is read just
    // before the cancel, cannot be forced from outside: `account_flow` and `fail_at` check the
    // generation for it, and only review covers that.)
    w.fake.with(|s| s.fail_next.push(fail("detail", 401)));
    save_when(&tap, &token, &engine, is_issue_detail);
    let first = details(&opened);
    assert_eq!(first.outcome, RefreshOutcome::Superseded, "{first:?}");
    let status = opened.engine.status();
    assert!(!status.paused, "the old token's 401 pauses nothing");
    assert!(status.last_failure.is_none());
    // The next request makes a new client: it checks the account with the new token and works.
    let before = w.server.requests().len();
    let second = details(&opened);
    assert_eq!(second.outcome, RefreshOutcome::Updated, "{second:?}");
    let sent = since(&w, before);
    assert!(
        sent.iter().any(is_myself),
        "the kept client was dropped, so the account is checked again"
    );
    assert!(
        sent.iter()
            .filter(|r| is_myself(r) || is_issue_detail(r))
            .all(|r| auth_of(r) == auth(NEW)),
        "no request with the old token: {sent:?}"
    );
}

#[test]
fn a_client_that_was_being_made_during_the_save_is_not_kept_with_the_old_token() {
    let (w, tap, token, engine, opened) = synced();
    // The save comes while the account check of the new client is served: the client already has the
    // old token, and its check works.
    save_when(&tap, &token, &engine, is_myself);
    let first = details(&opened);
    assert_eq!(first.outcome, RefreshOutcome::Superseded, "{first:?}");
    assert_eq!(
        w.fake.with(|s| s.detail_requests.len()),
        0,
        "no issue was asked for with the old token"
    );
    let before = w.server.requests().len();
    let second = details(&opened);
    assert_eq!(second.outcome, RefreshOutcome::Updated, "{second:?}");
    let sent = since(&w, before);
    assert!(
        sent.iter().any(is_myself),
        "a new client was made: the old one was not kept"
    );
    assert!(
        sent.iter()
            .filter(|r| is_myself(r) || is_issue_detail(r))
            .all(|r| auth_of(r) == auth(NEW)),
        "{sent:?}"
    );
    assert!(!opened.engine.status().paused);
}

#[test]
fn a_search_that_a_save_overtakes_ends_superseded_and_its_401_pauses_nothing() {
    let (w, script, _seen) = world(|_| page(&["10"], None));
    let token = slot(OLD);
    let engine = engine_slot();
    let opened = open(&w, &token, options(), &engine);
    assert_eq!(sync(&opened.engine), jira::sync::engine::Start::Started);
    {
        let (token, engine) = (token.clone(), engine.clone());
        set(&script, move |_| {
            // The text search is being answered: the settings are saved now, then the old token's
            // 401 is sent.
            save_token(&token, &engine);
            Reply::json(401, "{}")
        });
    }
    let first = block_on(opened.engine.search_start("login".to_owned()));
    assert_eq!(first.outcome, JiraOutcome::Superseded, "{first:?}");
    let status = opened.engine.status();
    assert!(!status.paused, "the old token's 401 pauses nothing");
    assert!(status.last_failure.is_none());
    // The next search uses the new token.
    set(&script, |_| page(&["10"], None));
    let before = w.server.requests().len();
    let second = block_on(opened.engine.search_start("login".to_owned()));
    assert_eq!(second.outcome, JiraOutcome::Loaded, "{second:?}");
    let sent = since(&w, before);
    assert!(
        !sent.is_empty() && sent.iter().all(|r| auth_of(r) == auth(NEW)),
        "{sent:?}"
    );
}

#[test]
fn a_401_with_the_current_token_still_pauses() {
    // The same 401, with no save in between: the rule that a 401 pauses is not weakened.
    let (w, _tap, _token, _engine, opened) = synced();
    w.fake.with(|s| s.fail_next.push(fail("detail", 401)));
    let first = details(&opened);
    assert_ne!(first.outcome, RefreshOutcome::Updated);
    assert!(opened.engine.status().paused, "{first:?}");
}
