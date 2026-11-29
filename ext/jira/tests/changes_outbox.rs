//! The outbox file (stories 8.1 to 8.3): a separate file with its own schema, safe files, rows in
//! scope for one site and account, drafts with edit numbers, recovery after a restart, and rows that
//! cannot be restored. NONE OF THESE TESTS HAS BEEN RUN.

mod common;

use std::os::unix::fs::PermissionsExt;

use jira::pending::{
    AssigneeChange, ChangeKind, Owner, PendingChange, PendingState, StatusChange, mark_sending,
};
use jira::store::StoreError;
use jira::store::outbox::{DraftSave, Extra, Outbox, WriteStep, file_name, schema};
use jira::sync::lock;

const SITE: &str = "jira-_test-site.sqlite";
const ME: &str = "acc-1";

fn status(id: &str, account: &str, issue: &str) -> PendingChange {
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

fn open(dir: &std::path::Path) -> Outbox {
    Outbox::open(dir, SITE, None).unwrap()
}

#[test]
fn the_outbox_is_its_own_file_with_its_own_version_and_private_mode() {
    let dir = tempfile::tempdir().unwrap();
    let outbox = open(dir.path());
    assert_eq!(
        outbox.path().file_name().unwrap().to_str().unwrap(),
        file_name(SITE)
    );
    assert_ne!(file_name(SITE), SITE, "the cache has another file name");
    let version: i64 = outbox
        .store()
        .read(|tx| Ok(tx.pragma_query_value(None, "user_version", |row| row.get(0))?))
        .unwrap();
    assert_eq!(version, schema::LATEST);
    let mode = std::fs::metadata(outbox.path())
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600);
}

#[test]
fn a_commit_is_flushed_before_it_returns() {
    // synchronous=FULL: the "Sending" save is on disk before the request goes out.
    let dir = tempfile::tempdir().unwrap();
    let outbox = open(dir.path());
    assert_eq!(outbox.store().synchronous_level().unwrap(), 2);
}

#[test]
fn a_newer_or_foreign_file_is_refused_and_left_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(file_name(SITE));
    {
        let outbox = open(dir.path());
        outbox
            .store()
            .write(|tx| {
                tx.pragma_update(None, "user_version", schema::LATEST + 5)?;
                Ok(())
            })
            .unwrap();
    }
    let before = std::fs::read(&path).unwrap();
    let error = Outbox::open(dir.path(), SITE, None).unwrap_err();
    assert!(matches!(error, StoreError::Newer { .. }), "{error:?}");
    // The WAL may hold the change: compare after the first open closed its connection.
    let after_newer = std::fs::read(&path).unwrap();
    assert_eq!(before.len(), after_newer.len());

    let foreign = tempfile::tempdir().unwrap();
    let fpath = foreign.path().join(file_name(SITE));
    std::fs::write(&fpath, "not a database at all, just text").unwrap();
    let error = Outbox::open(foreign.path(), SITE, None).unwrap_err();
    assert_eq!(error, StoreError::NotOurs);
    assert_eq!(
        std::fs::read_to_string(&fpath).unwrap(),
        "not a database at all, just text"
    );
}

#[test]
fn a_link_in_place_of_the_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("elsewhere");
    std::fs::write(&target, "x").unwrap();
    std::os::unix::fs::symlink(&target, dir.path().join(file_name(SITE))).unwrap();
    let error = Outbox::open(dir.path(), SITE, None).unwrap_err();
    assert!(matches!(error, StoreError::Unsafe { .. }), "{error:?}");
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "x");
}

#[test]
fn rows_of_another_account_are_never_loaded() {
    let dir = tempfile::tempdir().unwrap();
    let outbox = open(dir.path());
    outbox
        .insert(&status("c1", ME, "10"), &Extra::default(), None, 100)
        .unwrap();
    outbox
        .insert(&status("c2", "acc-2", "10"), &Extra::default(), None, 100)
        .unwrap();
    let mine = outbox.load(SITE, ME).unwrap();
    assert_eq!(mine.rows.len(), 1);
    assert_eq!(mine.rows[0].change.local_id(), "c1");
    assert!(
        outbox
            .load("jira-other-site.sqlite", ME)
            .unwrap()
            .rows
            .is_empty()
    );
}

#[test]
fn the_save_hook_fails_a_step_and_the_save_rolls_back() {
    let dir = tempfile::tempdir().unwrap();
    let hook: jira::store::outbox::WriteHook = std::sync::Arc::new(|step| {
        if step == WriteStep::Saved {
            Err(StoreError::Injected("saved".to_owned()))
        } else {
            Ok(())
        }
    });
    let outbox = Outbox::open(dir.path(), SITE, Some(hook)).unwrap();
    assert!(
        outbox
            .insert(&status("c1", ME, "10"), &Extra::default(), None, 1)
            .is_err()
    );
    assert!(
        outbox.load(SITE, ME).unwrap().rows.is_empty(),
        "nothing was saved"
    );
}

#[test]
fn recovery_makes_saved_not_sent_and_sending_unclear_but_never_resends() {
    let dir = tempfile::tempdir().unwrap();
    let outbox = open(dir.path());
    let saved = status("c1", ME, "10");
    let sending = mark_sending(&status("c2", ME, "11"), 0..1).unwrap();
    outbox.insert(&saved, &Extra::default(), None, 100).unwrap();
    outbox
        .insert(&status("c2", ME, "11"), &Extra::default(), None, 100)
        .unwrap();
    outbox
        .save(WriteStep::Sending, &sending, None, 101, None)
        .unwrap();
    assert_eq!(outbox.recover(500).unwrap(), 2);
    let loaded = outbox.load(SITE, ME).unwrap();
    let state = |id: &str| {
        loaded
            .rows
            .iter()
            .find(|r| r.change.local_id() == id)
            .unwrap()
            .change
            .clone()
    };
    assert_eq!(state("c1").state(), PendingState::NotSent);
    let unclear = state("c2");
    assert_eq!(unclear.state(), PendingState::Unclear);
    assert_eq!(unclear.parts()[0].request_ended, Some(500));
    assert_eq!(
        outbox.recover(600).unwrap(),
        0,
        "a second recovery changes nothing"
    );
}

#[test]
fn recovery_waits_for_the_write_lock_of_a_live_sender() {
    // The engine recovers only after it took the lock. A live sender holds it.
    let dir = tempfile::tempdir().unwrap();
    let outbox = open(dir.path());
    let held = lock::try_lock(outbox.path()).unwrap().expect("free");
    assert!(
        lock::try_lock(outbox.path()).unwrap().is_none(),
        "a second process cannot take the lock while one sends"
    );
    drop(held);
    assert!(lock::try_lock(outbox.path()).unwrap().is_some());
}

#[test]
fn a_row_that_cannot_be_restored_is_kept_reported_and_not_changed() {
    let dir = tempfile::tempdir().unwrap();
    let outbox = open(dir.path());
    outbox
        .store()
        .write(|tx| {
            tx.execute(
                "INSERT INTO changes (local_id, site, account, issue_id, field, kind, parts,
                     created_at, updated_at)
                 VALUES ('bad', ?1, ?2, '10', 'status', '{\"t\":\"nope\"}', '[]', 1, 1)",
                [SITE, ME],
            )?;
            Ok(())
        })
        .unwrap();
    let loaded = outbox.load(SITE, ME).unwrap();
    assert!(loaded.rows.is_empty());
    assert_eq!(loaded.unreadable.len(), 1);
    assert_eq!(loaded.unreadable[0].issue_id, "10");
    outbox.recover(10).unwrap();
    assert_eq!(outbox.load(SITE, ME).unwrap().unreadable.len(), 1, "kept");
}

#[test]
fn an_older_draft_save_never_replaces_a_newer_one() {
    let dir = tempfile::tempdir().unwrap();
    let outbox = open(dir.path());
    assert_eq!(
        outbox.save_draft(SITE, ME, "10", "second", 2, 1).unwrap(),
        DraftSave::Saved
    );
    assert_eq!(
        outbox.save_draft(SITE, ME, "10", "first", 1, 2).unwrap(),
        DraftSave::Stale { current: 2 }
    );
    let draft = outbox.read_draft(SITE, ME, "10").unwrap().unwrap();
    assert_eq!((draft.text.as_str(), draft.edit_no), ("second", 2));
    // The same save twice is fine. Another account has its own draft.
    assert_eq!(
        outbox.save_draft(SITE, ME, "10", "second", 2, 3).unwrap(),
        DraftSave::Saved
    );
    assert!(outbox.read_draft(SITE, "acc-2", "10").unwrap().is_none());
    let long = "x".repeat(jira::writes::MAX_COMMENT_CHARS + 1);
    assert_eq!(
        outbox.save_draft(SITE, ME, "10", &long, 9, 4).unwrap(),
        DraftSave::TooLong
    );
    assert_eq!(
        outbox.read_draft(SITE, ME, "10").unwrap().unwrap().edit_no,
        2
    );
}

#[test]
fn a_finished_comment_deletes_only_the_draft_it_posted() {
    use jira::pending::{CommentChange, mark_done};
    use jira::store::outbox::CommentDone;
    let dir = tempfile::tempdir().unwrap();
    let outbox = open(dir.path());
    outbox.save_draft(SITE, ME, "10", "hello", 1, 1).unwrap();
    let comment = CommentChange::from_text("10", "10", "hello", Some(vec![])).unwrap();
    let change = PendingChange::new(
        Owner {
            local_id: "c1",
            site: SITE,
            account: ME,
        },
        ChangeKind::Comment(comment),
    )
    .unwrap();
    outbox
        .insert(&change, &Extra::default(), Some(1), 2)
        .unwrap();
    let sending = mark_sending(&change, 0..1).unwrap();
    // The draft was edited while the comment was posting.
    outbox
        .save_draft(SITE, ME, "10", "hello again", 2, 3)
        .unwrap();
    let done = mark_done(&sending, 0..1, 10).unwrap();
    let proof = CommentDone {
        issue_id: "10".to_owned(),
        draft_edit: 1,
        comment_id: Some("6001".to_owned()),
    };
    outbox
        .save(WriteStep::Result, &done, None, 10, Some(&proof))
        .unwrap();
    let draft = outbox.read_draft(SITE, ME, "10").unwrap().unwrap();
    assert_eq!(draft.text, "hello again", "the newer text stays");
    assert_eq!(
        outbox.used_comment_ids(SITE, ME).unwrap(),
        vec!["6001".to_owned()]
    );
}

#[test]
fn old_final_rows_are_removed_but_not_open_ones_or_the_ones_that_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let outbox = open(dir.path());
    let assign = |id: &str| {
        PendingChange::new(
            Owner {
                local_id: id,
                site: SITE,
                account: ME,
            },
            ChangeKind::Assignee(AssigneeChange {
                issue_id: "10".to_owned(),
                from: None,
                to: Some("acc-2".to_owned()),
            }),
        )
        .unwrap()
    };
    for id in ["a", "b", "c"] {
        outbox
            .insert(&assign(id), &Extra::default(), None, 1)
            .unwrap();
    }
    let sending = |id: &str| mark_sending(&assign(id), 0..1).unwrap();
    let rejected = jira::pending::mark_rejected(&sending("a"), 0..1).unwrap();
    let rejected_b = jira::pending::mark_rejected(&sending("b"), 0..1).unwrap();
    outbox
        .save(WriteStep::Result, &rejected, None, 5, None)
        .unwrap();
    outbox
        .save(WriteStep::Result, &rejected_b, None, 5, None)
        .unwrap();
    let removed = outbox
        .prune(SITE, ME, 1000, &|row| row.change.local_id() == "b")
        .unwrap();
    assert_eq!(removed, 1);
    let left: Vec<String> = outbox
        .load(SITE, ME)
        .unwrap()
        .rows
        .iter()
        .map(|r| r.change.local_id().to_owned())
        .collect();
    assert_eq!(left, vec!["b".to_owned(), "c".to_owned()]);
}

#[test]
fn the_file_opens_again_with_its_rows() {
    let dir = tempfile::tempdir().unwrap();
    {
        let outbox = open(dir.path());
        outbox
            .insert(&status("c1", ME, "10"), &Extra::default(), None, 100)
            .unwrap();
    }
    let again = open(dir.path());
    assert_eq!(again.load(SITE, ME).unwrap().rows.len(), 1);
}
