//! The details of one issue against the fake Jira and temporary databases (story 4.1): what is asked,
//! what is saved, and every way a fetch can fail. NONE OF THESE TESTS HAS BEEN RUN.

mod common;

use jira::detail_view::{BodyState, RefreshOutcome};
use jira::report::ProblemCode;
use jira::store::details::{DETAIL_STEPS, DetailStep};
use jira::store::read;
use jira::sync::engine::Options;
use jira::sync::engine::details::Mode;
use serde_json::{Value, json};
use std::sync::Arc;

use common::batch::dump;
use common::details::*;
use common::fake_jira::*;
use common::world::*;
use common::{EMAIL, FAKE_TOKEN, assert_clean};

fn fail(kind: &str, remaining: u32, status: u16, retry_after: Option<&str>) -> FailRule {
    FailRule {
        kind: kind.to_owned(),
        remaining,
        status,
        retry_after: retry_after.map(str::to_owned),
    }
}

/// A world whose issue 10 has a description and `n` comments in pages of 2.
fn with_comments(options: Options, n: usize) -> (World, jira::sync::open::Opened) {
    let (w, opened) = synced(options);
    describe(&w, "10", doc("The first description"));
    comment_all(
        &w,
        "10",
        (1..=n)
            .map(|i| comment(&format!("{i}"), "Ada", &format!("Comment number {i}")))
            .collect(),
    );
    w.fake.with(|s| {
        s.comment_page = 2;
        s.detail_fields
            .get_mut("10")
            .unwrap()
            .insert("priority".to_owned(), json!({"name": "High"}));
        s.detail_fields
            .get_mut("10")
            .unwrap()
            .insert("reporter".to_owned(), Value::Null);
        s.detail_fields
            .get_mut("10")
            .unwrap()
            .insert("fixVersions".to_owned(), json!([{"name": "1.0"}]));
    });
    (w, opened)
}

#[test]
fn details_and_every_comment_page_are_saved_and_read_back() {
    let (w, opened) = with_comments(options(), 5);
    let engine = &opened.engine;
    let before = dump(engine.store());
    let revision = engine.status().revision;
    let answer = refresh(engine, "10", Mode::Explicit);
    assert_eq!(answer.issue_id, "10");
    assert_eq!(answer.outcome, RefreshOutcome::Updated, "{answer:?}");
    // One issue request, then three pages of 2, 2 and 1 comments.
    assert_eq!(issue_requests(&w), 1);
    assert_eq!(comment_requests(&w), 3);
    let view = answer.details.unwrap();
    assert_eq!(view.comments_title, "5 comments");
    let texts: Vec<&str> = view
        .comments
        .iter()
        .map(|c| c.body.markdown.as_str())
        .collect();
    assert_eq!(
        texts,
        [
            "Comment number 1",
            "Comment number 2",
            "Comment number 3",
            "Comment number 4",
            "Comment number 5"
        ],
        "oldest first, none missing"
    );
    assert_eq!(view.description.state, BodyState::Text);
    assert_eq!(view.description.markdown, "The first description");
    let value = |id: &str| {
        view.properties
            .iter()
            .find(|p| p.id == id)
            .map(|p| (p.value.clone(), p.known))
            .unwrap()
    };
    assert_eq!(value("priority"), ("High".to_owned(), true));
    assert_eq!(
        value("reporter"),
        ("None".to_owned(), true),
        "null is known to be empty"
    );
    assert_eq!(value("versions"), ("1.0".to_owned(), true));
    // Saved: the same view is read back without the network.
    let read = engine.read_details("10").unwrap();
    assert_eq!(read.details.unwrap().comments.len(), 5);
    // The list's data and the sync revision are untouched.
    assert_eq!(dump(engine.store()), before);
    assert_eq!(engine.status().revision, revision);
    assert_eq!(
        read::state(engine.store()).unwrap().revision,
        i64::from(revision)
    );
}

#[test]
fn the_requests_use_the_issue_id_and_only_the_documented_query_names() {
    let (w, opened) = with_comments(options(), 3);
    refresh(&opened.engine, "10", Mode::Explicit);
    let issue = w.fake.with(|s| s.detail_requests.clone());
    assert_eq!(issue.len(), 1);
    assert!(
        issue[0].starts_with("/rest/api/3/issue/10?fields="),
        "{}",
        issue[0]
    );
    let fields = issue[0].split_once("fields=").unwrap().1;
    for name in [
        "summary",
        "status",
        "issuetype",
        "priority",
        "assignee",
        "reporter",
        "labels",
        "created",
        "updated",
        "duedate",
        "fixVersions",
        "parent",
        "description",
    ] {
        assert!(fields.split(',').any(|f| f == name), "{name} is asked for");
    }
    let pages = w.fake.with(|s| s.comment_requests.clone());
    assert_eq!(
        pages,
        [
            "/rest/api/3/issue/10/comment?startAt=0&maxResults=100&orderBy=created",
            "/rest/api/3/issue/10/comment?startAt=2&maxResults=100&orderBy=created"
        ]
    );
    assert!(w.fake.with(|s| s.unknown_queries.is_empty()));
    assert!(
        w.fake.with(|s| s.bulk_requests.is_empty()),
        "no key and no bulk fetch"
    );
}

#[test]
fn a_start_field_is_asked_for_when_the_settings_have_one() {
    let w = fake_world(&[("1", "APP")], &["APP"], Some(CF1));
    w.fake.with(|s| s.issues = many("APP", 10, 1));
    let opened = w.open(options());
    sync(&opened.engine);
    refresh(&opened.engine, "10", Mode::Explicit);
    let asked = w.fake.with(|s| s.detail_requests[0].clone());
    assert!(asked.contains(CF1), "{asked}");
}

#[test]
fn an_issue_with_no_comments_is_known_to_have_none() {
    let (_w, opened) = synced(options());
    let answer = refresh(&opened.engine, "11", Mode::Explicit);
    let view = answer.details.unwrap();
    assert_eq!(view.comments_title, "No comments");
    assert!(view.comments.is_empty());
    assert_eq!(
        view.description.state,
        BodyState::Unknown,
        "no description field: unknown"
    );
}

#[test]
fn a_reply_for_another_issue_is_refused_and_saves_nothing() {
    let (w, opened) = with_comments(options(), 1);
    w.fake.with(|s| s.detail_wrong_id = Some("11".to_owned()));
    let before = dump_everything(opened.engine.store());
    let answer = refresh(&opened.engine, "10", Mode::Explicit);
    assert_eq!(answer.outcome, RefreshOutcome::Failed);
    assert_eq!(dump_everything(opened.engine.store()), before);
    assert_eq!(comment_requests(&w), 0, "it stopped before the comments");
}

#[test]
fn a_failure_on_comment_page_2_saves_nothing_and_keeps_the_old_details() {
    let (w, opened) = with_comments(options(), 5);
    let engine = &opened.engine;
    assert_eq!(
        refresh(engine, "10", Mode::Explicit).outcome,
        RefreshOutcome::Updated
    );
    let saved = dump_everything(engine.store());
    // New text everywhere, then a failure on the second page.
    describe(&w, "10", doc("A newer description"));
    comment_all(
        &w,
        "10",
        (1..=5)
            .map(|i| comment(&format!("{i}"), "Bob", "Edited"))
            .collect(),
    );
    w.fake.with(|s| s.fail_comment_at = Some((2, 500)));
    let answer = refresh(engine, "10", Mode::Explicit);
    assert_eq!(answer.outcome, RefreshOutcome::Failed, "{answer:?}");
    assert!(answer.text.unwrap().contains("500"));
    assert!(answer.details.is_none());
    assert_eq!(
        dump_everything(engine.store()),
        saved,
        "all of it is as it was"
    );
    // The saved details still read back.
    assert!(
        engine
            .read_details("10")
            .unwrap()
            .details
            .unwrap()
            .description
            .markdown
            .contains("first")
    );
}

#[test]
fn a_network_failure_says_offline_and_keeps_what_is_saved() {
    // Every try times out (4 s each, the sleeper between tries is instant), so this test takes about
    // 12 s. A 5xx is a reply, not a network failure, so it is not "offline".
    let (retry, _log) = recording_retry();
    let (w, opened) = with_comments(
        Options {
            retry: Some(retry),
            ..options()
        },
        1,
    );
    let engine = &opened.engine;
    refresh(engine, "10", Mode::Explicit);
    let saved = dump_everything(engine.store());
    w.fake
        .with(|s| s.slow_detail = Some(std::time::Duration::from_secs(10)));
    let answer = refresh(engine, "10", Mode::Explicit);
    assert!(
        matches!(answer.outcome, RefreshOutcome::Offline),
        "{answer:?}"
    );
    let text = answer.text.unwrap();
    assert!(text.contains("Jira cannot be reached"), "{text}");
    assert!(text.contains("Showing the details saved at"), "{text}");
    assert_eq!(dump_everything(engine.store()), saved);
}

#[test]
fn a_403_or_404_for_the_issue_says_not_available_pauses_nothing_and_keeps_the_details() {
    for status in [403, 404] {
        let (w, opened) = with_comments(options(), 1);
        let engine = &opened.engine;
        refresh(engine, "10", Mode::Explicit);
        let saved = dump_everything(engine.store());
        w.fake
            .with(|s| s.fail_next.push(fail("detail", 1, status, None)));
        let answer = refresh(engine, "10", Mode::Explicit);
        assert_eq!(answer.outcome, RefreshOutcome::NotAvailable, "{status}");
        assert!(
            answer
                .text
                .unwrap()
                .contains("Showing the details saved at")
        );
        let after = engine.status();
        assert!(!after.paused, "{status}: nothing is paused");
        assert!(after.last_failure.is_none(), "{status}");
        assert_eq!(dump_everything(engine.store()), saved);
        // Another request works at once: there is no hold.
        assert_eq!(
            refresh(engine, "10", Mode::Explicit).outcome,
            RefreshOutcome::Updated
        );
    }
}

#[test]
fn a_403_or_404_on_a_comment_page_is_not_available_too() {
    let (w, opened) = with_comments(options(), 5);
    w.fake.with(|s| s.fail_comment_at = Some((2, 404)));
    let answer = refresh(&opened.engine, "10", Mode::Explicit);
    assert_eq!(answer.outcome, RefreshOutcome::NotAvailable);
    assert!(
        opened.engine.read_details("10").unwrap().details.is_none(),
        "nothing half saved"
    );
    assert!(!opened.engine.status().paused);
}

#[test]
fn a_401_pauses_automatic_syncs_like_a_syncs_401_and_the_client_is_dropped() {
    let (w, opened) = with_comments(options(), 1);
    let engine = &opened.engine;
    refresh(engine, "10", Mode::Explicit);
    let checks = requests_to(&w, "/myself");
    w.fake
        .with(|s| s.fail_next.push(fail("detail", 1, 401, None)));
    let answer = refresh(engine, "10", Mode::Explicit);
    assert_eq!(answer.outcome, RefreshOutcome::Failed);
    assert!(answer.text.unwrap().contains("does not accept the token"));
    let status = engine.status();
    assert!(status.paused, "automatic syncs are paused");
    assert_eq!(
        status.last_failure.unwrap().problem.code,
        ProblemCode::Unauthorized
    );
    // The kept client is gone: the next request checks the account again.
    refresh(engine, "10", Mode::Explicit);
    assert_eq!(requests_to(&w, "/myself"), checks + 1);
    // Only a manual sync that works ends the pause.
    assert!(engine.status().paused);
    sync(engine);
    assert!(!engine.status().paused);
}

#[test]
fn a_401_on_the_account_check_pauses_too() {
    let (w, opened) = with_comments(options(), 1);
    w.fake
        .with(|s| s.fail_next.push(fail("myself", 1, 401, None)));
    let answer = refresh(&opened.engine, "10", Mode::Explicit);
    assert_eq!(answer.outcome, RefreshOutcome::Failed);
    assert!(opened.engine.status().paused);
    assert_eq!(
        issue_requests(&w),
        0,
        "no details request without a checked account"
    );
}

#[test]
fn a_long_retry_after_sets_the_hold_for_everything() {
    let (w, opened) = with_comments(moving_opts().1, 1);
    let engine = &opened.engine;
    w.fake
        .with(|s| s.fail_next.push(fail("detail", 1, 429, Some("120"))));
    let answer = refresh(engine, "10", Mode::Explicit);
    assert_eq!(answer.outcome, RefreshOutcome::Waiting, "{answer:?}");
    assert!(answer.text.unwrap().contains("tries again at"));
    let status = engine.status();
    assert_eq!(
        status.last_failure.unwrap().problem.code,
        ProblemCode::RateLimited
    );
    // A manual sync waits in the queue, and no request goes out.
    let requests = w.server.requests().len();
    assert_eq!(
        engine.start_full_sync().unwrap(),
        jira::sync::engine::Start::Queued
    );
    assert_eq!(w.server.requests().len(), requests);
    // The queue started the schedule thread: stop it, so that the test leaves none behind.
    engine.stop();
    engine.join_all();
}

fn moving_opts() -> (Moving, Options) {
    let moving = Moving::default();
    let options = moving_options(&moving);
    (moving, options)
}

#[test]
fn a_hold_from_a_sync_blocks_automatic_and_explicit_details_requests() {
    let (moving, options) = moving_opts();
    let (w, opened) = with_comments(options, 1);
    let engine = &opened.engine;
    w.fake
        .with(|s| s.fail_next.push(fail("search", 1, 429, Some("120"))));
    sync(engine);
    assert_eq!(
        engine.status().last_failure.unwrap().problem.code,
        ProblemCode::RateLimited
    );
    let requests = w.server.requests().len();
    for mode in [Mode::Explicit, Mode::Auto] {
        let answer = refresh(engine, "10", mode);
        assert_eq!(answer.outcome, RefreshOutcome::Waiting, "{mode:?}");
        assert!(answer.text.unwrap().contains("tries again at"));
    }
    assert_eq!(
        w.server.requests().len(),
        requests,
        "no request during the hold"
    );
    advance(&moving, &w.fake, 121);
    assert_eq!(
        refresh(engine, "10", Mode::Explicit).outcome,
        RefreshOutcome::Updated
    );
}

#[test]
fn a_pause_stops_automatic_details_requests_but_not_an_explicit_refresh() {
    let (w, opened) = with_comments(options(), 1);
    let engine = &opened.engine;
    w.fake
        .with(|s| s.fail_next.push(fail("myself", 1, 401, None)));
    sync(engine);
    assert!(engine.status().paused);
    let requests = w.server.requests().len();
    let answer = refresh(engine, "10", Mode::Auto);
    assert_eq!(answer.outcome, RefreshOutcome::Paused, "{answer:?}");
    assert!(answer.text.unwrap().contains("paused"));
    assert_eq!(
        w.server.requests().len(),
        requests,
        "no automatic request while paused"
    );
    // An explicit refresh may try (the 401 was a one-off in the fake).
    assert_eq!(
        refresh(engine, "10", Mode::Explicit).outcome,
        RefreshOutcome::Updated
    );
    assert!(
        engine.status().paused,
        "a details refresh does not end the pause"
    );
}

#[test]
fn the_wrong_account_saves_nothing_pauses_and_sends_no_details_request() {
    let (w, opened) = with_comments(options(), 1);
    let engine = &opened.engine;
    let before = dump_everything(engine.store());
    w.fake.with(|s| s.account_id = "someone-else".to_owned());
    let answer = refresh(engine, "10", Mode::Explicit);
    assert_eq!(answer.outcome, RefreshOutcome::Failed);
    assert!(answer.text.unwrap().contains("another Jira account"));
    assert_eq!(issue_requests(&w), 0);
    assert_eq!(comment_requests(&w), 0);
    assert!(engine.status().paused);
    assert_eq!(dump_everything(engine.store()), before);
}

#[test]
fn a_save_for_another_account_is_refused_inside_the_transaction() {
    let (_w, opened) = with_comments(options(), 1);
    let engine = &opened.engine;
    let before = dump_everything(engine.store());
    // The account check passed, then the file turns out to hold another account.
    let store = engine.store().clone();
    let detail = jira::detail::IssueDetail {
        id: "10".to_owned(),
        key: "APP-10".to_owned(),
        updated: None,
        props: serde_json::Map::new(),
        description: jira::detail::Doc::None,
        comments: Vec::new(),
        pull_requests: jira::pull_requests::PullRequests::NotRead,
        pull_summary: jira::pull_summary::PullField::Absent,
    };
    let error = jira::store::details::save(
        &store,
        "not-the-saved-account",
        "2027-01-15T10:00:00Z",
        &detail,
        &mut |_| Ok(()),
    )
    .unwrap_err();
    assert_eq!(error, jira::store::StoreError::AccountMismatch);
    assert_eq!(dump_everything(&store), before);
}

#[test]
fn with_no_saved_account_nothing_is_fetched() {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| s.issues = many("APP", 10, 1));
    let opened = w.open(options());
    for mode in [Mode::Auto, Mode::Explicit] {
        let answer = refresh(&opened.engine, "10", mode);
        assert_eq!(answer.outcome, RefreshOutcome::NoAccount);
    }
    assert!(w.server.requests().is_empty(), "no request at all");
}

#[test]
fn an_issue_that_is_not_saved_is_not_fetched() {
    let (w, opened) = synced(options());
    let requests = w.server.requests().len();
    let answer = refresh(&opened.engine, "999", Mode::Explicit);
    assert_eq!(answer.outcome, RefreshOutcome::NotSaved);
    assert_eq!(w.server.requests().len(), requests);
    // A key, a path or an empty text is never sent.
    for bad in ["APP-10", "10/comment", "", "../10"] {
        let answer = refresh(&opened.engine, bad, Mode::Explicit);
        assert_eq!(answer.outcome, RefreshOutcome::NotAvailable, "{bad:?}");
    }
    assert_eq!(w.server.requests().len(), requests);
}

#[test]
fn the_checked_client_is_kept_for_five_minutes_and_dropped_when_the_settings_change() {
    let (moving, options) = moving_opts();
    let (w, opened) = with_comments(options, 1);
    let engine = &opened.engine;
    let base = requests_to(&w, "/myself"); // the sync's check
    refresh(engine, "10", Mode::Explicit);
    refresh(engine, "10", Mode::Explicit);
    assert_eq!(
        requests_to(&w, "/myself"),
        base + 1,
        "one check for two refreshes"
    );
    advance(&moving, &w.fake, 299);
    refresh(engine, "10", Mode::Explicit);
    assert_eq!(
        requests_to(&w, "/myself"),
        base + 1,
        "still kept after 299 s"
    );
    advance(&moving, &w.fake, 2);
    refresh(engine, "10", Mode::Explicit);
    assert_eq!(
        requests_to(&w, "/myself"),
        base + 2,
        "checked again after 5 minutes"
    );
    // A change in the settings (the start field) drops the kept client at once.
    w.config(SITE, &["APP"], Some(CF2));
    refresh(engine, "10", Mode::Explicit);
    assert_eq!(
        requests_to(&w, "/myself"),
        base + 3,
        "checked again after a settings change"
    );
    let asked = w.fake.with(|s| s.detail_requests.last().cloned().unwrap());
    assert!(asked.contains(CF2), "the new field is used: {asked}");
}

#[test]
fn a_save_that_fails_at_any_step_changes_nothing() {
    for step in DETAIL_STEPS {
        let hook: jira::sync::engine::details::DetailsHook = Arc::new(move |at| {
            if at == step {
                Err(jira::store::StoreError::Injected(format!("{at:?}")))
            } else {
                Ok(())
            }
        });
        let (w, opened) = with_comments(
            Options {
                details_hook: Some(hook),
                ..options()
            },
            3,
        );
        let before = dump_everything(opened.engine.store());
        let answer = refresh(&opened.engine, "10", Mode::Explicit);
        assert_eq!(answer.outcome, RefreshOutcome::Failed, "{step:?}");
        assert_eq!(dump_everything(opened.engine.store()), before, "{step:?}");
        assert!(
            opened.engine.read_details("10").unwrap().details.is_none(),
            "{step:?}"
        );
        drop(w);
    }
}

#[test]
fn a_save_that_fails_at_a_step_keeps_the_details_that_were_saved_before() {
    let fail_at = Arc::new(std::sync::Mutex::new(None::<DetailStep>));
    let seen = fail_at.clone();
    let hook: jira::sync::engine::details::DetailsHook = Arc::new(move |at| {
        if *seen.lock().unwrap() == Some(at) {
            Err(jira::store::StoreError::Injected("x".to_owned()))
        } else {
            Ok(())
        }
    });
    let (w, opened) = with_comments(
        Options {
            details_hook: Some(hook),
            ..options()
        },
        3,
    );
    let engine = &opened.engine;
    assert_eq!(
        refresh(engine, "10", Mode::Explicit).outcome,
        RefreshOutcome::Updated
    );
    let saved = dump_everything(engine.store());
    describe(&w, "10", doc("Changed"));
    for step in DETAIL_STEPS {
        *fail_at.lock().unwrap() = Some(step);
        assert_eq!(
            refresh(engine, "10", Mode::Explicit).outcome,
            RefreshOutcome::Failed,
            "{step:?}"
        );
        assert_eq!(dump_everything(engine.store()), saved, "{step:?}");
    }
}

#[test]
fn a_document_past_the_size_limit_is_marked_too_large_and_not_saved() {
    let (w, opened) = with_comments(options(), 1);
    let big = "x".repeat(1_100_000);
    describe(&w, "10", doc(&big));
    comment_all(
        &w,
        "10",
        vec![comment("1", "Ada", &big), comment("2", "Ada", "small")],
    );
    let answer = refresh(&opened.engine, "10", Mode::Explicit);
    let view = answer.details.unwrap();
    assert_eq!(view.description.state, BodyState::Large);
    assert!(view.description.markdown.is_empty());
    assert!(view.description.note.unwrap().contains("too large"));
    assert_eq!(view.comments[0].body.state, BodyState::Large);
    assert_eq!(view.comments[1].body.markdown, "small");
    let dump = dump_details(opened.engine.store());
    assert!(dump.len() < 100_000, "the big document is not in the file");
}

#[test]
fn missing_and_unreadable_parts_are_unknown_and_never_shown_as_empty() {
    let (w, opened) = synced(options());
    // No priority, no reporter and no versions in the reply; a comment without author or date.
    comment_all(&w, "10", vec![json!({"id": "7", "body": null})]);
    let view = refresh(&opened.engine, "10", Mode::Explicit)
        .details
        .unwrap();
    let prop = |id: &str| view.properties.iter().find(|p| p.id == id).unwrap().clone();
    assert!(!prop("priority").known);
    assert_eq!(prop("priority").value, "Unknown");
    assert!(prop("type").known);
    assert_eq!(view.comments[0].author, "Unknown person");
    assert_eq!(view.comments[0].date_text, "Date unknown");
    assert_eq!(view.comments[0].body.state, BodyState::Empty);
}

#[test]
fn no_token_and_no_email_are_in_the_database_the_results_or_the_errors() {
    let (w, opened) = with_comments(options(), 3);
    let engine = &opened.engine;
    let mut texts = vec![];
    texts.push(format!("{:?}", refresh(engine, "10", Mode::Explicit)));
    w.fake
        .with(|s| s.fail_next.push(fail("detail", 1, 500, None)));
    texts.push(format!("{:?}", refresh(engine, "10", Mode::Explicit)));
    w.fake
        .with(|s| s.fail_next.push(fail("detail", 1, 401, None)));
    texts.push(format!("{:?}", refresh(engine, "10", Mode::Explicit)));
    texts.push(format!("{:?}", engine.read_details("10").unwrap()));
    texts.push(format!("{:?}", engine.status()));
    for text in &texts {
        assert_clean(text);
        assert!(!text.contains(EMAIL), "the email is in a result");
        assert!(
            !text.contains("someone@example.org"),
            "an author's email is in a result"
        );
        assert!(!text.contains(FAKE_TOKEN));
    }
    let dumped = dump_everything(engine.store());
    assert!(!dumped.contains("example.org") && !dumped.contains(EMAIL));
    engine.stop();
    engine.join_all();
    assert_files_clean(&w.data_dir());
}

#[test]
fn every_text_is_written_in_rust_for_the_states_a_person_sees() {
    let (_w, opened) = with_comments(options(), 1);
    let engine = &opened.engine;
    let read = engine.read_details("10").unwrap();
    assert!(read.details.is_none());
    assert_eq!(
        read.text.as_deref(),
        Some("The details of this issue are not saved yet.")
    );
    let view = refresh(engine, "10", Mode::Explicit).details.unwrap();
    assert!(
        view.updated_text.starts_with("Updated at "),
        "{}",
        view.updated_text
    );
    assert_eq!(view.comments[0].author, "Ada");
    assert!(
        view.comments[0].date_text.contains(':'),
        "a readable local time"
    );
}

#[test]
fn a_pause_drops_the_kept_client_so_the_old_token_is_never_used_again() {
    let (w, opened) = with_comments(options(), 1);
    let engine = &opened.engine;
    let checks = || {
        let all = w.server.requests();
        all.iter().filter(|r| r.path.ends_with("/myself")).count()
    };
    assert_eq!(
        refresh(engine, "10", Mode::Explicit).outcome,
        RefreshOutcome::Updated
    );
    w.fake
        .with(|s| s.fail_next.push(fail("myself", 1, 401, None)));
    sync(engine);
    assert!(engine.status().paused);
    let before = checks();
    assert_eq!(
        refresh(engine, "10", Mode::Explicit).outcome,
        RefreshOutcome::Updated
    );
    assert_eq!(
        checks(),
        before + 1,
        "a new client, whose account is checked"
    );
}
