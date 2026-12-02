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

/// Posts the draft (it is queued, story 8.10) and waits for its end.
fn posted(engine: &Arc<Engine>, unchecked: bool, repost: bool) -> jira::writes_view::WriteAnswer {
    settled(
        engine,
        block_on(engine.post_comment("10".to_owned(), unchecked, repost)),
    )
}

#[test]
fn posting_sends_the_draft_and_deletes_it_after_done() {
    let (_w, opened, wire) = write_world(options());
    let engine = &opened.engine;
    save(engine, "10", "hello there", 1);
    let answer = posted(engine, false, false);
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
    let queued = block_on(engine.post_comment("10".to_owned(), false, false));
    assert_eq!(queued.kind, AnswerKind::Queued);
    // The request is out (slow) when the draft is edited.
    wait_for("the request", || wire.write_count() == 1);
    assert!(save(&engine, "10", "version two", 2).saved);
    assert_eq!(settled(&engine, queued).kind, AnswerKind::Done);
    let read = block_on(engine.read_draft("10".to_owned()));
    assert_eq!((read.text.as_str(), read.edit_no), ("version two", 2));
}

#[test]
fn a_draft_edited_while_the_queue_reads_the_comments_sends_nothing_and_stays() {
    // The edit comes after the queue's first look at the draft, during the slow read of the
    // comment IDs. The claim looks at the draft again: nothing is sent, and edit 2 stays.
    let (w, opened, wire) = write_world(options());
    let engine = opened.engine.clone();
    save(&engine, "10", "version one", 1);
    w.fake
        .with(|s| s.slow_comments = Some(Duration::from_millis(800)));
    let queued = block_on(engine.post_comment("10".to_owned(), false, false));
    assert_eq!(queued.kind, AnswerKind::Queued);
    wait_for("the read of the comments", || {
        let read = |r: &common::Recorded| r.method == "GET" && r.path.contains("/issue/10/comment");
        w.server.requests().iter().any(read)
    });
    assert!(save(&engine, "10", "version two", 2).saved);
    let ended = settled(&engine, queued);
    assert_eq!(ended.kind, AnswerKind::NotSent, "{ended:?}");
    assert_eq!(ended.title, jira::writes_view::say::draft_changed().title);
    assert_eq!(wire.write_count(), 0);
    let read = block_on(engine.read_draft("10".to_owned()));
    assert_eq!((read.text.as_str(), read.edit_no), ("version two", 2));
}

#[test]
fn a_draft_edited_before_its_queued_post_is_checked_sends_nothing_and_stays() {
    // Story 8.10: the queued comment has the exact text of edit 1. While another process holds
    // the write lock, the person edits the draft. The queue then finds that the saved draft is
    // not the queued one: nothing is sent, and the newer draft stays.
    let (w, opened, wire) = write_world(options());
    let engine = opened.engine.clone();
    save(&engine, "10", "version one", 1);
    let held = jira::sync::lock::try_lock(common::queue::outbox(&engine).path())
        .unwrap()
        .expect("free");
    let queued = block_on(engine.post_comment("10".to_owned(), false, false));
    assert_eq!(queued.kind, AnswerKind::Queued);
    assert!(save(&engine, "10", "version two", 2).saved);
    drop(held);
    let ended = settled(&engine, queued);
    assert_eq!(ended.kind, AnswerKind::NotSent, "{ended:?}");
    assert_eq!(ended.title, jira::writes_view::say::draft_changed().title);
    assert_eq!(wire.write_count(), 0);
    let read = block_on(engine.read_draft("10".to_owned()));
    assert_eq!((read.text.as_str(), read.edit_no), ("version two", 2));
    let _ = w;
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
    // Story 8.10: the queue cannot read the comments, so nothing is sent: "Needs your answer".
    let first = posted(engine, false, false);
    assert_eq!(first.kind, AnswerKind::NotSent, "{first:?}");
    assert_eq!(
        first.title,
        jira::writes_view::say::comment_needs_answer().title
    );
    assert_eq!(wire.write_count(), 0);
    // Posting the same draft again asks the question. The app never answers it.
    let asked = block_on(engine.post_comment("10".to_owned(), false, false));
    assert_eq!(asked.kind, AnswerKind::NeedsConfirmation);
    assert_eq!(
        asked.question,
        Some(jira::writes_view::QuestionKind::Unchecked)
    );
    assert_eq!(wire.write_count(), 0);
    // An old answer is not an answer for a newer draft: edit 2 is checked again, and is not sent.
    save(engine, "10", "careful, edited", 2);
    let old = posted(engine, true, false);
    assert_eq!(old.kind, AnswerKind::NotSent, "{old:?}");
    assert_eq!(
        old.title,
        jira::writes_view::say::comment_needs_answer().title
    );
    assert_eq!(wire.write_count(), 0);
    // The answer to the question of edit 2 posts edit 2, once.
    let asked = block_on(engine.post_comment("10".to_owned(), false, false));
    assert_eq!(asked.kind, AnswerKind::NeedsConfirmation);
    let accepted = posted(engine, true, false);
    assert_eq!(accepted.kind, AnswerKind::Done, "{accepted:?}");
    assert_eq!(wire.write_count(), 1);
}

#[test]
fn the_same_draft_can_be_posted_again_only_after_the_warning() {
    let (_w, opened, wire) = write_world(options());
    let engine = &opened.engine;
    save(engine, "10", "once or twice", 1);
    wire.script(Rule::refuse(503));
    assert_eq!(posted(engine, false, false).kind, AnswerKind::Unclear);
    let blocked = block_on(engine.post_comment("10".to_owned(), false, false));
    assert_eq!(blocked.kind, AnswerKind::NeedsConfirmation);
    assert_eq!(
        blocked.question,
        Some(jira::writes_view::QuestionKind::Repost)
    );
    assert_eq!(wire.write_count(), 1);
    let again = posted(engine, false, true);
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
    let answers: Vec<_> = posts.into_iter().map(|p| p.join().unwrap()).collect();
    let kinds: Vec<_> = answers.iter().map(|a| a.kind).collect();
    // One is queued; the other is refused when it is added, because the same draft waits.
    assert_eq!(
        kinds.iter().filter(|k| **k == AnswerKind::Queued).count(),
        1,
        "{kinds:?}"
    );
    for answer in answers {
        settled(&engine, answer);
    }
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
