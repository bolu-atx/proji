// Tests of the unsent work in Disconnect: what is counted (all accounts), what is never changed
// (the changes file is read without any change), the warnings and the yes that belongs to them, the
// write lock, and the lock files that are never removed. Every file is made by the test in its own
// temporary folder, with made-up text. NONE OF THESE TESTS HAS BEEN RUN.

use std::cell::Cell;
use std::path::{Path, PathBuf};

use crate::pending::{
    ChangeKind, Owner, PendingChange, StatusChange, mark_done, mark_sending, mark_unclear,
};
use crate::store::name;
use crate::store::outbox::{self, Extra, Outbox};
use crate::sync::lock;

use super::disconnect::{Hook, UnsentCheck, fingerprint, plan, refusal, run};
use super::tests::{Dirs, SITE, bytes, connect, ctx, dirs, names, write};
use super::unsent::{Work, unsent_work};

const DRAFT_TEXT: &str = "SECRET-DRAFT-TEXT-91c4";

fn db() -> String {
    name::file_name(SITE, None)
}

fn changes_path(d: &Dirs) -> PathBuf {
    d.data.join(outbox::file_name(&db()))
}

fn nothing(_: &Path) -> Work {
    Work::default()
}

fn ok_hook(_: &str) -> std::io::Result<()> {
    Ok(())
}

fn status(id: &str, account: &str, issue: &str) -> PendingChange {
    PendingChange::new(
        Owner {
            local_id: id,
            site: &db(),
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

/// Opens the outbox of the test site, lets `fill` write to it, and closes it again, so that the file
/// is whole on disk (no `-wal` file is left).
fn make_outbox(d: &Dirs, fill: impl FnOnce(&Outbox)) {
    let outbox = Outbox::open(&d.data, &db(), None).unwrap();
    fill(&outbox);
}

fn insert(outbox: &Outbox, change: &PendingChange) {
    outbox.insert(change, &Extra::default(), None, 100).unwrap();
}

/// The real check, as `Session` passes it.
fn real() -> UnsentCheck<'static> {
    &unsent_work
}

fn all(warnings: &[String]) -> String {
    warnings.join(" ")
}

fn yes_for(d: &Dirs) -> String {
    fingerprint(&unsent_work(&changes_path(d)))
}

// ---- what is counted ----------------------------------------------------------------------------

#[test]
fn with_no_file_there_is_no_warning_and_no_file_or_lock_file_is_made() {
    let d = dirs();
    connect(&d, "");
    assert!(unsent_work(&changes_path(&d)).warnings.is_empty());
    let shown = plan(&ctx(&d, &[]), false, real());
    assert!(shown.blocked.is_none() && shown.warnings.is_empty());
    assert!(run(&ctx(&d, &[]), &shown.fingerprint, real(), &ok_hook).done);
    let found = names(&d.data);
    assert!(
        found.iter().all(|file| !file.starts_with("changes-")),
        "no changes file or lock file was made: {found:?}"
    );
}

#[test]
fn drafts_are_counted_for_all_accounts_and_their_text_is_never_shown() {
    let d = dirs();
    make_outbox(&d, |outbox| {
        outbox
            .save_draft(&db(), "acc-1", "10001", DRAFT_TEXT, 1, 100)
            .unwrap();
        outbox
            .save_draft(&db(), "acc-2", "10002", DRAFT_TEXT, 1, 100)
            .unwrap();
    });
    let found = unsent_work(&changes_path(&d)).warnings;
    let text = all(&found);
    assert!(text.contains("2 comment drafts"), "{text}");
    assert!(!text.contains("changes to Jira"), "{text}");
    assert!(
        !text.contains(DRAFT_TEXT),
        "the text of a draft is never shown"
    );
    assert!(
        text.contains(&changes_path(&d).display().to_string()),
        "the path of the file: {text}"
    );
    assert!(
        text.contains("stays on this Mac")
            && text.contains("does not show it while it is disconnected")
            && text.contains("same site and the same account"),
        "{text}"
    );
    assert!(!format!("{found:?}").contains(DRAFT_TEXT));
}

#[test]
fn empty_drafts_are_not_unsent_work() {
    let d = dirs();
    make_outbox(&d, |outbox| {
        outbox
            .save_draft(&db(), "acc-1", "10001", "", 1, 100)
            .unwrap();
        outbox
            .save_draft(&db(), "acc-1", "10002", " \n\t ", 1, 100)
            .unwrap();
    });
    assert!(unsent_work(&changes_path(&d)).warnings.is_empty());
}

#[test]
fn open_and_unclear_changes_of_two_accounts_are_counted_and_final_ones_are_not() {
    let d = dirs();
    make_outbox(&d, |outbox| {
        // Account 1: one saved, one unclear, one done.
        insert(outbox, &status("c1", "acc-1", "1"));
        let unclear = mark_sending(&status("c2", "acc-1", "2"), 0..1).unwrap();
        insert(
            outbox,
            &mark_unclear(&unclear, unclear.all_parts(), 90).unwrap(),
        );
        let done = mark_sending(&status("c3", "acc-1", "3"), 0..1).unwrap();
        insert(outbox, &mark_done(&done, done.all_parts(), 90).unwrap());
        // Account 2: one unclear.
        let other = mark_sending(&status("c4", "acc-2", "4"), 0..1).unwrap();
        insert(
            outbox,
            &mark_unclear(&other, other.all_parts(), 90).unwrap(),
        );
        outbox
            .save_draft(&db(), "acc-2", "5", DRAFT_TEXT, 1, 100)
            .unwrap();
    });
    let text = all(&unsent_work(&changes_path(&d)).warnings);
    assert!(
        text.contains("1 comment draft that you have not sent"),
        "{text}"
    );
    assert!(text.contains("3 changes to Jira are still open"), "{text}");
    assert!(
        text.contains("2 of them are unclear: proji does not know whether Jira got them"),
        "{text}"
    );
}

// ---- the file is never changed ------------------------------------------------------------------

fn cannot_tell(found: &[String]) {
    let text = all(found);
    assert_eq!(found.len(), 1, "{text}");
    assert!(
        text.contains("cannot tell whether there is unsent work")
            && text.contains("The file stays on this Mac"),
        "{text}"
    );
}

#[test]
fn a_damaged_file_gives_a_warning_that_blocks_nothing_and_is_not_changed() {
    let d = dirs();
    connect(&d, "");
    write(&changes_path(&d), b"this is not a database at all", 0o600);
    let before = std::fs::read(changes_path(&d)).unwrap();
    cannot_tell(&unsent_work(&changes_path(&d)).warnings);
    let shown = plan(&ctx(&d, &[]), false, real());
    assert!(shown.blocked.is_none());
    cannot_tell(&shown.warnings);
    let outcome = run(&ctx(&d, &[]), &shown.fingerprint, real(), &ok_hook);
    assert!(outcome.done, "{outcome:?}");
    assert_eq!(std::fs::read(changes_path(&d)).unwrap(), before);
}

#[test]
fn a_newer_file_gives_a_warning_that_blocks_nothing_and_is_not_changed() {
    let d = dirs();
    connect(&d, "");
    make_outbox(&d, |outbox| {
        outbox
            .save_draft(&db(), "acc-1", "1", DRAFT_TEXT, 1, 100)
            .unwrap();
        outbox
            .store()
            .write(|tx| {
                tx.pragma_update(None, "user_version", outbox::schema::LATEST + 5)?;
                Ok(())
            })
            .unwrap();
    });
    let before = std::fs::read(changes_path(&d)).unwrap();
    cannot_tell(&unsent_work(&changes_path(&d)).warnings);
    let shown = plan(&ctx(&d, &[]), false, real());
    assert!(shown.blocked.is_none());
    let outcome = run(&ctx(&d, &[]), &shown.fingerprint, real(), &ok_hook);
    assert!(outcome.done, "{outcome:?}");
    assert_eq!(
        std::fs::read(changes_path(&d)).unwrap(),
        before,
        "byte for byte the same: no migration, no recovery, no pruning"
    );
}

#[test]
fn a_valid_file_is_read_without_a_change_to_it() {
    let d = dirs();
    make_outbox(&d, |outbox| {
        outbox
            .save_draft(&db(), "acc-1", "1", DRAFT_TEXT, 1, 100)
            .unwrap();
        insert(outbox, &status("c1", "acc-1", "1"));
    });
    let before = std::fs::read(changes_path(&d)).unwrap();
    assert!(!unsent_work(&changes_path(&d)).warnings.is_empty());
    assert_eq!(std::fs::read(changes_path(&d)).unwrap(), before);
}

#[test]
fn a_link_in_place_of_the_changes_file_is_never_followed() {
    let d = dirs();
    connect(&d, "");
    let target = d.root.path().join("elsewhere.sqlite");
    {
        let outbox = Outbox::open(&d.data, &db(), None).unwrap();
        outbox
            .save_draft(&db(), "acc-1", "1", DRAFT_TEXT, 1, 100)
            .unwrap();
    }
    std::fs::rename(changes_path(&d), &target).unwrap();
    std::os::unix::fs::symlink(&target, changes_path(&d)).unwrap();
    let before = std::fs::read(&target).unwrap();
    cannot_tell(&unsent_work(&changes_path(&d)).warnings);
    let shown = plan(&ctx(&d, &[]), false, real());
    let outcome = run(&ctx(&d, &[]), &shown.fingerprint, real(), &ok_hook);
    assert!(outcome.done, "{outcome:?}");
    assert_eq!(std::fs::read(&target).unwrap(), before);
    assert!(
        std::fs::symlink_metadata(changes_path(&d))
            .unwrap()
            .file_type()
            .is_symlink(),
        "the link stays"
    );
}

// ---- the yes belongs to the warnings --------------------------------------------------------------

#[test]
fn warnings_that_change_between_the_plan_and_the_yes_remove_nothing_and_show_the_new_ones() {
    let d = dirs();
    connect(&d, "");
    make_outbox(&d, |outbox| {
        outbox
            .save_draft(&db(), "acc-1", "1", DRAFT_TEXT, 1, 100)
            .unwrap();
    });
    let shown = plan(&ctx(&d, &[]), false, real());
    assert_eq!(shown.warnings.len(), 2, "{:?}", shown.warnings);
    assert!(!shown.fingerprint.is_empty());
    // Another draft is saved after the panel was drawn.
    make_outbox(&d, |outbox| {
        outbox
            .save_draft(&db(), "acc-1", "2", DRAFT_TEXT, 1, 100)
            .unwrap();
    });
    let before = (names(&d.config), names(&d.data));
    let before_bytes: Vec<(String, Vec<u8>)> = before
        .1
        .iter()
        .map(|name| (name.clone(), bytes(&d.data.join(name))))
        .collect();
    let before_unsent = unsent_work(&changes_path(&d)).warnings;
    let outcome = run(&ctx(&d, &[]), &shown.fingerprint, real(), &ok_hook);
    assert!(!outcome.done && outcome.removed.is_empty(), "{outcome:?}");
    let problem = outcome.problem.clone().unwrap();
    assert!(problem.title.contains("warnings changed"), "{problem:?}");
    // A refused disconnect removes nothing. SQLite's own -shm and -wal
    // files are not data: opening the file, even only to read, can make
    // them, and closing the last connection removes them. So the names may
    // gain those, but every file a person has stays byte for byte, and the
    // drafts and changes in the file are the same.
    let plain = |found: &[String]| {
        found
            .iter()
            .filter(|name| !name.ends_with("-shm") && !name.ends_with("-wal"))
            .cloned()
            .collect::<Vec<_>>()
    };
    let after = (names(&d.config), names(&d.data));
    assert_eq!(
        (plain(&before.0), plain(&before.1)),
        (plain(&after.0), plain(&after.1)),
        "only SQLite's own files may differ"
    );
    for name in after.1.iter().filter(|name| name.ends_with("-wal")) {
        if !before.1.contains(name) {
            let new = bytes(&d.data.join(name));
            assert!(new.is_empty(), "{name} is new, so nothing may be written");
        }
    }
    for (name, body) in &before_bytes {
        assert_eq!(&bytes(&d.data.join(name)), body, "{name} changed");
    }
    assert_eq!(
        unsent_work(&changes_path(&d)).warnings,
        before_unsent,
        "the drafts and changes are the same"
    );
    let new = outcome.plan.clone().expect("the new plan comes back");
    assert!(all(&new.warnings).contains("2 comment drafts"));
    assert_ne!(new.fingerprint, shown.fingerprint);
    // The same refusal comes before the stop.
    let early = refusal(&ctx(&d, &[]), &shown.fingerprint, false, real()).unwrap();
    assert!(early.plan.is_some() && !early.done);
    assert!(
        early
            .problem
            .unwrap()
            .fix
            .contains("Nothing was stopped or removed"),
        "before the stop the words say that nothing was stopped"
    );
    // The yes for the new warnings works.
    let again = run(&ctx(&d, &[]), &new.fingerprint, real(), &ok_hook);
    assert!(again.done, "{again:?}");
}

#[test]
fn no_yes_and_a_yes_for_nothing_are_both_refused() {
    let d = dirs();
    connect(&d, "");
    let outcome = run(&ctx(&d, &[]), "", real(), &ok_hook);
    assert!(!outcome.done && outcome.removed.is_empty());
    assert!(outcome.problem.unwrap().title.contains("needs your yes"));
    let outcome = run(&ctx(&d, &[]), "0000000000000000", real(), &ok_hook);
    assert!(!outcome.done && outcome.removed.is_empty());
    assert_eq!(names(&d.config).len(), 2);
}

#[test]
fn a_check_that_warns_never_blocks_the_plan() {
    let d = dirs();
    connect(&d, "");
    let warn = |_: &Path| Work {
        warnings: vec!["A draft is not sent.".to_owned()],
        went_out: 0,
    };
    let shown = plan(&ctx(&d, &[]), false, &warn);
    assert!(shown.blocked.is_none());
    assert_eq!(shown.warnings, ["A draft is not sent."]);
    let outcome = run(&ctx(&d, &[]), &shown.fingerprint, &warn, &ok_hook);
    assert!(outcome.done, "{outcome:?}");
    // With no warning at all, the yes is still a fixed text that belongs to "nothing to warn about".
    assert_eq!(
        fingerprint(&Work::default()),
        fingerprint(&nothing(Path::new("x")))
    );
    assert_ne!(fingerprint(&Work::default()), shown.fingerprint);
}

// ---- the locks ----------------------------------------------------------------------------------

#[test]
fn a_held_write_lock_refuses_before_anything_is_changed() {
    let d = dirs();
    connect(&d, "");
    make_outbox(&d, |outbox| {
        outbox
            .save_draft(&db(), "acc-1", "1", DRAFT_TEXT, 1, 100)
            .unwrap();
    });
    let yes = yes_for(&d);
    let held = lock::try_lock(&changes_path(&d)).unwrap().unwrap();
    let before = (names(&d.config), names(&d.data));
    // `refusal` runs before the caller stops anything.
    let early = refusal(&ctx(&d, &[]), &yes, false, real()).unwrap();
    let fix = early.problem.unwrap().fix;
    assert!(
        fix.contains("being sent") && fix.contains("Nothing was stopped or removed"),
        "{fix}"
    );
    let shown = plan(&ctx(&d, &[]), false, real());
    assert!(shown.blocked.unwrap().contains("being sent"));
    let outcome = run(&ctx(&d, &[]), &yes, real(), &ok_hook);
    assert!(!outcome.done && outcome.removed.is_empty(), "{outcome:?}");
    assert!(
        outcome.problem.unwrap().fix.contains("restart proji"),
        "after the stop the words say that a restart brings the sync back"
    );
    assert_eq!(before, (names(&d.config), names(&d.data)));
    drop(held);
    assert!(run(&ctx(&d, &[]), &yes, real(), &ok_hook).done);
}

#[test]
fn our_own_sync_is_not_another_copy_but_a_copy_that_is_not_ours_is() {
    let d = dirs();
    connect(&d, "");
    let held = lock::try_lock(&d.data.join(db())).unwrap().unwrap();
    let yes = fingerprint(&Work::default());
    // `own_sync`: this app's engine holds the lock, and the caller is about to stop it.
    assert!(refusal(&ctx(&d, &[]), &yes, true, real()).is_none());
    assert!(plan(&ctx(&d, &[]), true, real()).blocked.is_none());
    // Not ours: another copy.
    let other = refusal(&ctx(&d, &[]), &yes, false, real()).unwrap();
    assert!(other.problem.unwrap().fix.contains("Another copy"));
    assert!(plan(&ctx(&d, &[]), false, real()).blocked.is_some());
    // After the stop nothing of ours holds it: a held lock is another copy, and `run` says what to do.
    let outcome = run(&ctx(&d, &[]), &yes, real(), &ok_hook);
    assert!(!outcome.done && outcome.removed.is_empty());
    let fix = outcome.problem.unwrap().fix;
    assert!(
        fix.contains("Another copy") && fix.contains("restart proji"),
        "{fix}"
    );
    drop(held);
}

#[test]
fn both_lock_files_and_the_changes_file_stay_and_both_locks_are_held_during_the_run() {
    let d = dirs();
    connect(&d, "");
    make_outbox(&d, |outbox| {
        outbox
            .save_draft(&db(), "acc-1", "1", DRAFT_TEXT, 1, 100)
            .unwrap();
    });
    // The write lock file exists because the engine made it. Disconnect keeps it.
    drop(lock::try_lock(&changes_path(&d)).unwrap());
    let sync_lock = d.data.join(format!("{}.lock", db()));
    let write_lock = d.data.join(format!("{}.lock", outbox::file_name(&db())));
    assert!(sync_lock.exists() && write_lock.exists());
    let shown = plan(&ctx(&d, &[]), false, real());
    let seen = Cell::new(0);
    let hook: Hook<'_> = &|_name: &str| {
        // A second taker never gets either lock while the run holds them.
        assert!(lock::try_lock(&d.data.join(db())).unwrap().is_none());
        assert!(lock::try_lock(&changes_path(&d)).unwrap().is_none());
        seen.set(seen.get() + 1);
        Ok(())
    };
    let outcome = run(&ctx(&d, &[]), &shown.fingerprint, real(), hook);
    assert!(outcome.done, "{outcome:?}");
    assert_eq!(seen.get(), 5, "checked before each of the five removals");
    assert!(sync_lock.exists(), "the sync lock file is never removed");
    assert!(write_lock.exists(), "the write lock file is never removed");
    assert!(changes_path(&d).exists(), "the unsent work stays");
    assert!(
        !outcome.removed.iter().any(|line| line
            .path
            .as_deref()
            .is_some_and(|p| p.contains("changes-") || p.ends_with(".lock"))),
        "{:?}",
        outcome.removed
    );
    // The locks are free again once the run has ended.
    assert!(lock::try_lock(&d.data.join(db())).unwrap().is_some());
    assert!(lock::try_lock(&changes_path(&d)).unwrap().is_some());
    let notes = outcome.notes.join(" ");
    assert!(
        notes.contains("changes-") && notes.contains(".lock"),
        "{notes}"
    );
}

// ---- queued changes (story 8.10) ----------------------------------------------------------------

/// Queues a change, as an open session does.
fn enqueue(outbox: &Outbox, id: &str, issue: &str) {
    let site = db();
    let owner = Owner {
        local_id: id,
        site: &site,
        account: "acc-1",
    };
    let kind = status(id, "acc-1", issue).kind().clone();
    let change = PendingChange::queued(owner, kind).unwrap();
    let ticket = outbox::queue::Ticket {
        owner: "session".to_owned(),
        queued_at: 100_000,
        guard: "g".to_owned(),
    };
    let added = outbox.enqueue(&change, &Extra::default(), None, false, &ticket);
    assert!(added.unwrap().is_ok());
}

/// What the end of that session does.
fn cancel_queue(outbox: &Outbox) {
    let which = outbox::queue::Which::Owner("session");
    let why = outbox::Message::plain("Closed", "Nothing was sent.");
    assert_eq!(outbox.settle_queued(which, &why, 200).unwrap(), 2);
}

#[test]
fn queued_changes_are_said_to_be_cancelled_and_one_yes_is_enough() {
    let d = dirs();
    connect(&d, "");
    make_outbox(&d, |outbox| {
        enqueue(outbox, "q1", "10001");
        enqueue(outbox, "q2", "10002");
    });
    let shown = plan(&ctx(&d, &[]), false, real());
    let text = all(&shown.warnings);
    assert!(
        text.contains("2 changes wait to be sent") && text.contains("cancels what waits"),
        "{text}"
    );
    assert!(
        !text.contains("still open") && !text.contains("shows again"),
        "they do not stay and do not show again: {text}"
    );
    assert!(refusal(&ctx(&d, &[]), &shown.fingerprint, false, real()).is_none());
    make_outbox(&d, cancel_queue);
    assert!(run(&ctx(&d, &[]), &shown.fingerprint, real(), &ok_hook).done);
}

#[test]
fn after_the_stop_any_other_difference_still_needs_a_new_yes() {
    type Then = fn(&Outbox);
    let cases: [(&str, Then); 2] = [
        ("a new draft", |outbox| {
            outbox
                .save_draft(&db(), "acc-1", "10009", DRAFT_TEXT, 1, 100)
                .unwrap();
        }),
        ("a change that may have been sent", |outbox| {
            let change = status("u1", "acc-1", "10009");
            insert(outbox, &change);
            let sending = mark_sending(&change, 0..1).unwrap();
            let unclear = mark_unclear(&sending, 0..1, 150).unwrap();
            outbox
                .save(outbox::WriteStep::Result, &unclear, None, 150, None)
                .unwrap();
        }),
    ];
    for (what, then) in cases {
        let d = dirs();
        connect(&d, "");
        make_outbox(&d, |outbox| {
            enqueue(outbox, "q1", "10001");
            enqueue(outbox, "q2", "10002");
        });
        let yes = yes_for(&d);
        let before = names(&d.config);
        make_outbox(&d, |outbox| {
            cancel_queue(outbox);
            then(outbox);
        });
        let refused = run(&ctx(&d, &[]), &yes, real(), &ok_hook);
        assert!(!refused.done && refused.plan.is_some(), "{what}");
        assert_eq!(names(&d.config), before, "{what}: nothing was removed");
    }
}

#[test]
fn before_the_stop_the_whole_yes_must_fit() {
    let d = dirs();
    connect(&d, "");
    make_outbox(&d, |outbox| enqueue(outbox, "q1", "10001"));
    let yes = yes_for(&d);
    make_outbox(&d, |outbox| enqueue(outbox, "q2", "10002"));
    assert!(refusal(&ctx(&d, &[]), &yes, false, real()).is_some());
    for bad in ["", "-", "x", "x-y"] {
        assert!(!run(&ctx(&d, &[]), bad, real(), &ok_hook).done, "{bad}");
    }
}

#[test]
fn a_waiting_change_that_was_sent_after_the_yes_needs_a_new_yes() {
    let d = dirs();
    connect(&d, "");
    make_outbox(&d, |outbox| enqueue(outbox, "q1", "10001"));
    let yes = yes_for(&d);
    assert!(refusal(&ctx(&d, &[]), &yes, false, real()).is_none());
    let before = names(&d.config);
    // Another copy of proji sends it now, and Jira makes the change. The panel said "not sent".
    make_outbox(&d, |outbox| {
        let queued = outbox.queued("session", &db(), "acc-1").unwrap().remove(0);
        let claimed = outbox.claim(&queued, None, 150).unwrap().unwrap();
        let sending = mark_sending(&claimed, 0..1).unwrap();
        let step = outbox::WriteStep::Sending;
        outbox.save(step, &sending, None, 150, None).unwrap();
        let done = mark_done(&sending, 0..1, 160).unwrap();
        let step = outbox::WriteStep::Result;
        outbox.save(step, &done, None, 160, None).unwrap();
    });
    let refused = run(&ctx(&d, &[]), &yes, real(), &ok_hook);
    assert!(
        !refused.done,
        "it was sent, and the yes said that it is not"
    );
    assert_eq!(names(&d.config), before, "nothing was removed");
}

/// Queues a change, and then sends it: it ends `Done`.
fn send_one(outbox: &Outbox, id: &str, issue: &str) {
    enqueue(outbox, id, issue);
    let listed = outbox.queued("session", &db(), "acc-1").unwrap();
    let wanted = |one: &&outbox::queue::Queued| one.change.local_id() == id;
    let queued = listed.iter().find(wanted).unwrap();
    let claimed = outbox.claim(queued, None, 150).unwrap().unwrap();
    let sending = mark_sending(&claimed, 0..1).unwrap();
    let step = outbox::WriteStep::Sending;
    outbox.save(step, &sending, None, 150, None).unwrap();
    let done = mark_done(&sending, 0..1, 160).unwrap();
    let step = outbox::WriteStep::Result;
    outbox.save(step, &done, None, 160, None).unwrap();
}

#[test]
fn a_change_that_went_out_is_noticed_by_its_id_and_the_words_say_so() {
    let d = dirs();
    connect(&d, "");
    // One went out long ago, and one waits.
    make_outbox(&d, |outbox| {
        send_one(outbox, "old", "10001");
        enqueue(outbox, "q1", "10002");
    });
    let shown = plan(&ctx(&d, &[]), false, real());
    assert!(refusal(&ctx(&d, &[]), &shown.fingerprint, false, real()).is_none());
    // The waiting one goes out, and the old one is removed: as many as before, but not the same.
    make_outbox(&d, |outbox| {
        let before = unsent_work(&changes_path(&d));
        outbox
            .store()
            .write(|tx| {
                tx.execute("DELETE FROM changes WHERE local_id = 'old'", [])?;
                tx.execute(
                    "UPDATE changes SET parts = '[{\"s\":\"done\",\"end\":160,\"fresh\":161}]'
                     WHERE local_id = 'q1'",
                    [],
                )?;
                Ok(())
            })
            .unwrap();
        let after = unsent_work(&changes_path(&d));
        assert!(before.went_out != 0 && after.went_out != 0);
        assert_ne!(before.went_out, after.went_out);
    });
    let refused = run(&ctx(&d, &[]), &shown.fingerprint, real(), &ok_hook);
    assert!(!refused.done);
    let problem = refused.problem.unwrap();
    assert_eq!(problem.title, "A change may have been sent");
    // The new plan can be confirmed: it does not ask for ever.
    let again = refused.plan.unwrap();
    assert!(run(&ctx(&d, &[]), &again.fingerprint, real(), &ok_hook).done);
}

#[test]
fn a_look_that_fails_is_never_the_same_as_nothing_went_out() {
    let d = dirs();
    connect(&d, "");
    make_outbox(&d, |outbox| enqueue(outbox, "q1", "10001"));
    let good = unsent_work(&changes_path(&d));
    std::fs::write(changes_path(&d), "not a database").unwrap();
    let bad = unsent_work(&changes_path(&d));
    assert_eq!(good.went_out, 0);
    assert_ne!(bad.went_out, good.went_out);
}
