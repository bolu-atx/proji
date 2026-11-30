//! Drafts, posting and people (stories 8.2 and 8.3): edit numbers, restart, cache rebuild, edit
//! while posting, an unreadable comment list, a repost after the warning, same names, late answers
//! and leaks. NONE OF THESE TESTS HAS BEEN RUN.

mod common;

use std::sync::Arc;
use std::time::Duration;

use jira::sync::engine::Engine;
use jira::sync::engine::writes_actions::labels;
use jira::writes_view::AnswerKind;

use common::block_on;
use common::fake_writes::*;
use common::world::*;

fn save(engine: &Arc<Engine>, issue: &str, text: &str, edit: u32) -> jira::writes_view::DraftSaved {
    block_on(engine.save_draft(issue.to_owned(), text.to_owned(), edit))
}

#[test]
fn an_older_edit_never_replaces_a_newer_one() {
    let (_w, opened, _wire) = write_world(options());
    let engine = &opened.engine;
    assert!(save(engine, "10", "second", 2).saved);
    let old = save(engine, "10", "first", 1);
    assert!(old.stale && !old.saved);
    assert_eq!(old.edit_no, 2);
    let read = block_on(engine.read_draft("10".to_owned()));
    assert_eq!((read.text.as_str(), read.edit_no), ("second", 2));
}

#[test]
fn a_draft_survives_a_restart_and_a_rebuild_of_the_issue_cache() {
    let (w, opened, _wire) = write_world(options());
    assert!(save(&opened.engine, "10", "keep me", 1).saved);
    drop(opened);
    // The issue cache is deleted (a rebuild). The outbox is another file.
    for entry in std::fs::read_dir(w.data_dir()).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name.starts_with("jira-") {
            std::fs::remove_file(path).unwrap();
        }
    }
    let again = w.open(options());
    assert_eq!(sync(&again.engine), jira::sync::engine::Start::Started);
    assert_eq!(
        block_on(again.engine.read_draft("10".to_owned())).text,
        "keep me"
    );
}

#[test]
fn a_draft_over_the_limit_is_not_saved_and_the_old_text_stays() {
    let (_w, opened, _wire) = write_world(options());
    let engine = &opened.engine;
    assert!(save(engine, "10", "small", 1).saved);
    let long = "x".repeat(jira::writes::MAX_COMMENT_CHARS + 1);
    let result = save(engine, "10", &long, 2);
    assert!(result.too_long && !result.saved);
    assert_eq!(block_on(engine.read_draft("10".to_owned())).text, "small");
}

#[test]
fn posting_sends_the_draft_and_deletes_it_after_done() {
    let (_w, opened, wire) = write_world(options());
    let engine = &opened.engine;
    save(engine, "10", "hello there", 1);
    let answer = block_on(engine.post_comment("10".to_owned(), false, false));
    assert_eq!(answer.kind, AnswerKind::Done, "{answer:?}");
    assert_eq!(
        wire.writes(),
        vec!["POST /rest/api/3/issue/10/comment".to_owned()]
    );
    assert!(block_on(engine.read_draft("10".to_owned())).text.is_empty());
}

#[test]
fn a_draft_edited_while_it_is_posted_keeps_the_newer_text() {
    let (_w, opened, wire) = write_world(options());
    let engine = opened.engine.clone();
    save(&engine, "10", "version one", 1);
    wire.script(Rule::ok().slow(Duration::from_millis(700)));
    let poster = engine.clone();
    let post =
        std::thread::spawn(move || block_on(poster.post_comment("10".to_owned(), false, false)));
    std::thread::sleep(Duration::from_millis(250));
    assert!(save(&engine, "10", "version two", 2).saved);
    assert_eq!(post.join().unwrap().kind, AnswerKind::Done);
    let read = block_on(engine.read_draft("10".to_owned()));
    assert_eq!((read.text.as_str(), read.edit_no), ("version two", 2));
}

#[test]
fn a_comment_list_that_cannot_be_read_asks_for_confirmation_before_anything_is_sent() {
    let options = jira::sync::engine::Options {
        retry: Some(common::details::recording_retry().0),
        ..options()
    };
    let (w, opened, wire) = write_world(options);
    let engine = &opened.engine;
    save(engine, "10", "careful", 1);
    w.fake.with(|s| {
        s.fail_next.push(common::fake_jira::FailRule {
            kind: "comments".to_owned(),
            status: 500,
            remaining: 100,
            retry_after: None,
        })
    });
    let asked = block_on(engine.post_comment("10".to_owned(), false, false));
    assert_eq!(asked.kind, AnswerKind::NeedsConfirmation);
    assert_eq!(wire.write_count(), 0);
    assert!(
        block_on(engine.read_changes(Some("10".to_owned())))
            .changes
            .is_empty()
    );
    let accepted = block_on(engine.post_comment("10".to_owned(), true, false));
    assert_eq!(accepted.kind, AnswerKind::Done, "{accepted:?}");
    assert_eq!(wire.write_count(), 1);
}

#[test]
fn the_same_draft_can_be_posted_again_only_after_the_warning() {
    let (_w, opened, wire) = write_world(options());
    let engine = &opened.engine;
    save(engine, "10", "once or twice", 1);
    wire.script(Rule::refuse(503));
    assert_eq!(
        block_on(engine.post_comment("10".to_owned(), false, false)).kind,
        AnswerKind::Unclear
    );
    let blocked = block_on(engine.post_comment("10".to_owned(), false, false));
    assert_eq!(blocked.kind, AnswerKind::NeedsConfirmation);
    assert_eq!(wire.write_count(), 1);
    let again = block_on(engine.post_comment("10".to_owned(), false, true));
    assert_eq!(again.kind, AnswerKind::Done);
    assert_eq!(wire.write_count(), 2, "a new change, one request");
}

#[test]
fn two_posts_of_one_draft_at_the_same_time_send_it_once() {
    // The second one finds the lock busy, or finds under the lock that the draft is gone.
    let (_w, opened, wire) = write_world(options());
    let engine = opened.engine.clone();
    save(&engine, "10", "only once", 1);
    let posts: Vec<_> = (0..2)
        .map(|_| {
            let poster = engine.clone();
            std::thread::spawn(move || block_on(poster.post_comment("10".to_owned(), false, false)))
        })
        .collect();
    let kinds: Vec<_> = posts.into_iter().map(|p| p.join().unwrap().kind).collect();
    assert_eq!(wire.write_count(), 1, "{kinds:?}");
}

#[test]
fn an_empty_draft_is_not_posted() {
    let (_w, opened, wire) = write_world(options());
    let engine = &opened.engine;
    save(engine, "10", "   ", 1);
    assert_eq!(
        block_on(engine.post_comment("10".to_owned(), false, false)).kind,
        AnswerKind::NotSent
    );
    assert_eq!(wire.write_count(), 0);
}

#[test]
fn people_with_the_same_name_get_different_labels_and_inactive_people_cannot_be_chosen() {
    let people = vec![
        ("acc-aaa1111".to_owned(), Some("Ana Ruiz".to_owned()), true),
        ("acc-bbb1111".to_owned(), Some("ana ruiz".to_owned()), true),
        ("acc-ccc".to_owned(), Some("Bob".to_owned()), false),
    ];
    let marks = labels(&people);
    assert_ne!(marks[0].0, marks[1].0, "{marks:?}");
    assert!(marks[0].1 && marks[1].1, "both say they share a name");
    assert!(marks[2].0.contains("not active") && !marks[2].1);
    assert!(
        !marks.iter().any(|(label, _)| label.contains('@')),
        "no email"
    );
    // The shortest ending that tells them apart is used, never fewer than needed.
    let close = vec![
        ("xx-1234abcd".to_owned(), Some("Same".to_owned()), true),
        ("yy-9999abcd".to_owned(), Some("Same".to_owned()), true),
    ];
    let marks = labels(&close);
    assert_ne!(marks[0].0, marks[1].0);
}

#[test]
fn a_late_answer_of_the_people_search_is_dropped() {
    let (_w, opened, wire) = write_world(options());
    let engine = opened.engine.clone();
    wire.people_delays
        .lock()
        .unwrap()
        .push_back(Duration::from_millis(700));
    let slow_engine = engine.clone();
    let slow = std::thread::spawn(move || {
        block_on(slow_engine.search_people("10".to_owned(), "a".to_owned(), 0))
    });
    std::thread::sleep(Duration::from_millis(250));
    let fast = block_on(engine.search_people("10".to_owned(), "an".to_owned(), 0));
    assert!(!fast.stale);
    assert!(!fast.people.is_empty());
    let late = slow.join().unwrap();
    assert!(late.stale && late.people.is_empty());
}

#[test]
fn no_comment_text_token_or_email_is_in_debug_output_answers_or_events() {
    let (w, mut opened, _wire) = write_world(options());
    let engine = &opened.engine;
    let secret = "very private sentence";
    save(engine, "10", secret, 1);
    let answer = block_on(engine.post_comment("10".to_owned(), false, false));
    let read = block_on(engine.read_changes(Some("10".to_owned())));
    let mut everything = format!("{answer:?} {read:?}");
    while let Ok(wake) = opened.wakes.try_recv() {
        everything.push_str(&format!("{wake:?}"));
    }
    assert!(!everything.contains(secret), "comment text leaked");
    assert!(!everything.contains(common::EMAIL));
    common::assert_clean(&everything);
    assert_no_secrets(&w);
}
