//! How open changes show (stories 8.1 to 8.3): ONE function (`overlay.rs`) that every reader uses.
//! Built from a real store that the real save code filled, a real outbox file and the real readers.
//! NONE OF THESE TESTS HAS BEEN RUN.
//!
//! Readers covered: the list and tree rows (also the status groups, filters and counts, which read
//! the same nodes), `readIssues`, the relationships, the blocked markers. The details pane and the
//! timeline use the same table (`apply_details`, `apply_loaded`): see the engine tests.

mod common;

use std::sync::Arc;

use jira::overlay::{self, Overlay};
use jira::pending::{
    ChangeKind, Owner, PendingChange, StatusChange, mark_done, mark_not_sent, mark_rejected,
    mark_sending, mark_unclear,
};
use jira::store::Store;
use jira::store::outbox::{Extra, Message, Outbox, WriteStep};
use jira::views::{Layout, StatusKind};

use common::blocker_data::*;

const SITE: &str = "site-1";
const ME: &str = "acc-1";
const DB: &str = "jira-_test-x.sqlite";

/// Seconds since 1970 of a stamp like `T1`.
fn secs(stamp: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(stamp)
        .unwrap()
        .timestamp()
}

fn setup(issues: &[B]) -> (tempfile::TempDir, Store, Arc<Outbox>) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), DB).unwrap();
    save_all(&store, issues);
    let outbox = Arc::new(Outbox::open(dir.path(), DB, None).unwrap());
    store.set_overlay(overlay::source(outbox.clone(), SITE.to_owned()));
    (dir, store, outbox)
}

fn status_change(id: &str, account: &str, issue: &str) -> PendingChange {
    PendingChange::new(
        Owner {
            local_id: id,
            site: SITE,
            account,
        },
        ChangeKind::Status(StatusChange {
            issue_id: issue.to_owned(),
            transition_id: "21".to_owned(),
            from_status: "10001".to_owned(),
            to_status: "10002".to_owned(),
        }),
    )
    .unwrap()
}

fn done_name() -> Extra {
    Extra {
        to_name: Some("Done".to_owned()),
        to_category: Some("done".to_owned()),
    }
}

/// Saves a change as `Saved`.
fn saved(outbox: &Outbox, id: &str, account: &str, issue: &str) -> PendingChange {
    let change = status_change(id, account, issue);
    outbox.insert(&change, &done_name(), None, 10).unwrap();
    change
}

fn sending(outbox: &Outbox, change: &PendingChange) -> PendingChange {
    let next = mark_sending(change, 0..1).unwrap();
    outbox
        .save(WriteStep::Sending, &next, None, 11, None)
        .unwrap();
    next
}

#[test]
fn a_pending_done_shows_its_name_and_words_but_keeps_the_synced_category() {
    let (_dir, store, outbox) = setup(&[mk("1", "APP-1", 1).cat("indeterminate")]);
    let before = read(&store, &query(Layout::Tree));
    let kind_before = row(&before, "1").status_kind;
    assert_ne!(kind_before, StatusKind::Done);
    saved(&outbox, "c1", ME, "1");
    let after = read(&store, &query(Layout::Tree));
    let shown = row(&after, "1");
    assert_eq!(shown.status_name, "Done", "the new name shows");
    assert_eq!(shown.status_kind, kind_before, "the category stays synced");
    let warning = shown.warning.clone().unwrap();
    assert!(
        warning.contains("Pending"),
        "words, not only color: {warning}"
    );
    assert!(shown.name.contains("Pending"), "{}", shown.name);
}

#[test]
fn a_pending_or_unclear_done_never_makes_another_issue_look_unblocked() {
    let issues = [
        mk("1", "APP-1", 1).blocked_by("L1", "2", "APP-2", Some("indeterminate")),
        mk("2", "APP-2", 2).cat("indeterminate"),
    ];
    let (_dir, store, outbox) = setup(&issues);
    assert!(
        row(&read(&store, &query(Layout::Tree)), "1")
            .blocked
            .is_some()
    );
    let change = saved(&outbox, "c1", ME, "2");
    for step in 0..2 {
        let read = read(&store, &query(Layout::Tree));
        assert!(
            row(&read, "1").blocked.is_some(),
            "step {step}: issue 1 is still blocked"
        );
        assert_eq!(keys(&read), vec!["APP-1", "APP-2"], "no issue is hidden");
        if step == 0 {
            let now_sending = sending(&outbox, &change);
            let unclear = mark_unclear(&now_sending, 0..1, 20).unwrap();
            outbox
                .save(WriteStep::Result, &unclear, None, 20, None)
                .unwrap();
        }
    }
    let read = read(&store, &query(Layout::Status));
    assert!(row(&read, "1").blocked.is_some());
}

#[test]
fn an_unclear_change_says_unclear_in_words() {
    let (_dir, store, outbox) = setup(&[mk("1", "APP-1", 1).cat("indeterminate")]);
    let change = saved(&outbox, "c1", ME, "1");
    let unclear = mark_unclear(&sending(&outbox, &change), 0..1, 20).unwrap();
    outbox
        .save(WriteStep::Result, &unclear, None, 20, None)
        .unwrap();
    let after = read(&store, &query(Layout::Tree));
    assert!(
        row(&after, "1")
            .warning
            .clone()
            .unwrap()
            .contains("Unclear")
    );
}

#[test]
fn rejected_and_not_sent_show_the_synced_value_with_their_message_until_dismissed() {
    let (_dir, store, outbox) = setup(&[
        mk("1", "APP-1", 1).cat("indeterminate"),
        mk("2", "APP-2", 2).cat("indeterminate"),
    ]);
    let one = sending(&outbox, &saved(&outbox, "c1", ME, "1"));
    let rejected = mark_rejected(&one, 0..1).unwrap();
    let message = Message::plain("Jira said no", "Nothing changed.");
    outbox
        .save(WriteStep::Result, &rejected, Some(&message), 20, None)
        .unwrap();
    let two = sending(&outbox, &saved(&outbox, "c2", ME, "2"));
    let not_sent = mark_not_sent(&two, 0..1).unwrap();
    outbox
        .save(
            WriteStep::NotSent,
            &not_sent,
            Some(&Message::plain("Not sent", "Nothing went out.")),
            20,
            None,
        )
        .unwrap();
    let after = read(&store, &query(Layout::Tree));
    assert_eq!(
        row(&after, "1").status_name,
        "indeterminate",
        "the synced value"
    );
    assert!(
        row(&after, "1")
            .warning
            .clone()
            .unwrap()
            .contains("Jira said no")
    );
    assert!(
        row(&after, "2")
            .warning
            .clone()
            .unwrap()
            .contains("Not sent")
    );
    outbox.dismiss(SITE, ME, "c1").unwrap();
    let after = read(&store, &query(Layout::Tree));
    assert!(row(&after, "1").warning.is_none(), "dismissed");
    assert!(row(&after, "2").warning.is_some(), "the other stays");
}

#[test]
fn done_keeps_its_value_until_a_read_that_started_after_it_is_saved() {
    let (_dir, store, outbox) = setup(&[mk("1", "APP-1", 1).cat("indeterminate")]);
    let ended = secs(T1) + 100;
    let one = sending(&outbox, &saved(&outbox, "c1", ME, "1"));
    let done = mark_done(&one, 0..1, ended).unwrap();
    outbox
        .save(WriteStep::Result, &done, None, ended, None)
        .unwrap();
    // The stored read started at T1, before the change ended: an older read never wins.
    assert_eq!(
        row(&read(&store, &query(Layout::Tree)), "1").status_name,
        "Done"
    );
    // A delta that started after the change replaces the value, and the synced one shows.
    delta(&store, T2, &[mk("1", "APP-1", 1).cat("indeterminate")]);
    let later = read(&store, &query(Layout::Tree));
    assert_eq!(row(&later, "1").status_name, "indeterminate");
    assert!(row(&later, "1").warning.is_none());
}

#[test]
fn rows_of_another_account_never_show() {
    let (_dir, store, outbox) = setup(&[mk("1", "APP-1", 1).cat("indeterminate")]);
    saved(&outbox, "c1", "acc-other", "1");
    let after = read(&store, &query(Layout::Tree));
    assert_eq!(row(&after, "1").status_name, "indeterminate");
    assert!(Overlay::for_store(&store).is_none());
}

#[test]
fn a_store_with_no_source_shows_synced_values_only() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), DB).unwrap();
    save_all(&store, &[mk("1", "APP-1", 1).cat("indeterminate")]);
    assert!(store.overlay().is_none());
    assert_eq!(
        row(&read(&store, &query(Layout::Tree)), "1").status_name,
        "indeterminate"
    );
}

#[test]
fn the_snapshot_and_the_relationships_use_the_same_table() {
    let issues = [
        mk("1", "APP-1", 1).blocked_by("L1", "2", "APP-2", Some("indeterminate")),
        mk("2", "APP-2", 2).cat("indeterminate"),
    ];
    let (_dir, store, outbox) = setup(&issues);
    saved(&outbox, "c1", ME, "2");
    let snapshot = jira::store::read::snapshot(&store).unwrap();
    let two = snapshot.issues.iter().find(|i| i.id == "2").unwrap();
    assert_eq!(two.status_name.as_deref(), Some("Done"));
    assert_eq!(
        two.status_category.as_deref(),
        Some("indeterminate"),
        "a pending done keeps the synced category"
    );
    let relations = jira::relations::view(&store, "2", &shown()).unwrap();
    assert_eq!(relations.subject.status_name, "Done");
}

#[test]
fn a_later_rejected_change_never_hides_a_done_one_that_waits_for_a_sync() {
    let (_dir, store, outbox) = setup(&[mk("1", "APP-1", 1).cat("indeterminate")]);
    let first = sending(&outbox, &saved(&outbox, "c1", ME, "1"));
    let done = mark_done(&first, 0..1, i64::MAX - 10).unwrap();
    outbox
        .save(WriteStep::Result, &done, None, 12, None)
        .unwrap();
    let second = sending(&outbox, &saved(&outbox, "c2", ME, "1"));
    let rejected = mark_rejected(&second, 0..1).unwrap();
    outbox
        .save(WriteStep::Result, &rejected, None, 13, None)
        .unwrap();
    let after = read(&store, &query(Layout::Tree));
    assert_eq!(row(&after, "1").status_name, "Done");
}
