use super::*;
use crate::pending::{AssigneeChange, ChangeKind, Owner, StatusChange, mark_sending};

const SITE: &str = "jira-x.sqlite";
const ACCOUNT: &str = "acc-1";

fn open(dir: &std::path::Path) -> Outbox {
    Outbox::open(dir, SITE, None).unwrap()
}

fn status(local_id: &str, issue: &str) -> PendingChange {
    let owner = Owner {
        local_id,
        site: SITE,
        account: ACCOUNT,
    };
    let kind = ChangeKind::Status(StatusChange {
        issue_id: issue.to_owned(),
        transition_id: "21".to_owned(),
        from_status: "1".to_owned(),
        to_status: "2".to_owned(),
    });
    PendingChange::queued(owner, kind).unwrap()
}

fn ticket(owner: &str, at: i64) -> Ticket {
    Ticket {
        owner: owner.to_owned(),
        queued_at: at,
        guard: "g".to_owned(),
    }
}

fn add(outbox: &Outbox, change: &PendingChange, owner: &str, at: i64) -> bool {
    outbox
        .enqueue(change, &Extra::default(), None, false, &ticket(owner, at))
        .unwrap()
        .is_ok()
}

fn one(local_id: &str) -> Which<'_> {
    Which::One {
        local_id,
        site: SITE,
        account: ACCOUNT,
    }
}

fn message() -> Message {
    Message::plain("Cancelled", "Nothing was sent.")
}

fn state(outbox: &Outbox, local_id: &str) -> PendingState {
    let loaded = outbox.load(SITE, ACCOUNT).unwrap();
    loaded
        .rows
        .iter()
        .find(|row| row.change.local_id() == local_id)
        .unwrap()
        .change
        .state()
}

#[test]
fn the_order_is_the_order_of_the_rows_also_after_the_clock_was_set_back() {
    let dir = tempfile::tempdir().unwrap();
    let outbox = open(dir.path());
    for (id, issue, at) in [("a", "10", 9_000), ("b", "11", 5_000), ("c", "12", 7_000)] {
        assert!(add(&outbox, &status(id, issue), "me", at));
    }
    let found = outbox.queued("me", SITE, ACCOUNT).unwrap();
    let ids: Vec<_> = found.iter().map(|q| q.change.local_id()).collect();
    assert_eq!(ids, ["a", "b", "c"]);
    assert_eq!(found[1].ticket, ticket("me", 5_000));
    assert!(outbox.queued("me", SITE, "acc-2").unwrap().is_empty());
    assert!(outbox.queued("other", SITE, ACCOUNT).unwrap().is_empty());
}

#[test]
fn a_second_change_of_the_same_field_is_refused_but_another_field_is_not() {
    let dir = tempfile::tempdir().unwrap();
    // Two open files of the same outbox, as in two processes.
    let (first, second) = (open(dir.path()), open(dir.path()));
    assert!(add(&first, &status("a", "10"), "one", 1));
    assert!(!add(&second, &status("b", "10"), "two", 2));
    assert!(add(&second, &status("c", "11"), "two", 3));
    let owner = Owner {
        local_id: "d",
        site: SITE,
        account: ACCOUNT,
    };
    let kind = ChangeKind::Assignee(AssigneeChange {
        issue_id: "10".to_owned(),
        from: None,
        to: Some(ACCOUNT.to_owned()),
    });
    let assignee = PendingChange::queued(owner, kind).unwrap();
    assert!(add(&second, &assignee, "two", 4));
    assert_eq!(first.load(SITE, ACCOUNT).unwrap().rows.len(), 3);
}

#[test]
fn two_processes_that_queue_the_same_change_at_once_save_exactly_one() {
    for round in 0..20 {
        let dir = tempfile::tempdir().unwrap();
        let outboxes = [open(dir.path()), open(dir.path())];
        let gate = std::sync::Barrier::new(2);
        let saved = std::thread::scope(|scope| {
            let tries: Vec<_> = outboxes
                .iter()
                .enumerate()
                .map(|(n, outbox)| {
                    let gate = &gate;
                    scope.spawn(move || {
                        let change = status(&format!("c{n}"), "10");
                        gate.wait();
                        add(outbox, &change, "me", 1)
                    })
                })
                .collect();
            tries
                .into_iter()
                .map(|one| one.join().unwrap())
                .filter(|saved| *saved)
                .count()
        });
        assert_eq!(saved, 1, "round {round}");
    }
}

#[test]
fn a_cancel_and_a_claim_never_both_win() {
    for round in 0..20 {
        let dir = tempfile::tempdir().unwrap();
        let (worker, person) = (open(dir.path()), open(dir.path()));
        assert!(add(&worker, &status("a", "10"), "me", 1));
        let queued = worker.queued("me", SITE, ACCOUNT).unwrap().remove(0);
        let gate = std::sync::Barrier::new(2);
        let (claimed, cancelled) = std::thread::scope(|scope| {
            let claim = scope.spawn(|| {
                gate.wait();
                worker.claim(&queued, None, 5).unwrap().is_some()
            });
            let cancel = scope.spawn(|| {
                gate.wait();
                person.settle_queued(one("a"), &message(), 5).unwrap() == 1
            });
            (claim.join().unwrap(), cancel.join().unwrap())
        });
        assert_ne!(claimed, cancelled, "round {round}");
        let expected = if claimed {
            PendingState::Saved
        } else {
            PendingState::NotSent
        };
        assert_eq!(state(&worker, "a"), expected, "round {round}");
    }
}

#[test]
fn only_the_owner_claims_and_only_once() {
    let dir = tempfile::tempdir().unwrap();
    let outbox = open(dir.path());
    assert!(add(&outbox, &status("a", "10"), "me", 1));
    let queued = outbox.queued("me", SITE, ACCOUNT).unwrap().remove(0);
    for wrong in [
        ticket("other", 1),
        ticket("me", 2),
        Ticket {
            guard: "another".to_owned(),
            ..ticket("me", 1)
        },
    ] {
        let wrong = Queued {
            ticket: wrong,
            ..queued.clone()
        };
        assert!(outbox.claim(&wrong, None, 5).unwrap().is_none());
    }
    let claimed = outbox.claim(&queued, None, 5).unwrap().unwrap();
    assert_eq!(claimed.state(), PendingState::Saved);
    assert!(outbox.claim(&queued, None, 6).unwrap().is_none());
    // Once claimed, nothing here can settle it.
    for which in [one("a"), Which::Owner("me")] {
        assert_eq!(outbox.settle_queued(which, &message(), 7).unwrap(), 0);
    }
    assert!(outbox.queued("me", SITE, ACCOUNT).unwrap().is_empty());
    assert!(mark_sending(&claimed, claimed.all_parts()).is_ok());
}

#[test]
fn recovery_leaves_queued_changes_alone_and_makes_a_claimed_one_not_sent() {
    let dir = tempfile::tempdir().unwrap();
    let outbox = open(dir.path());
    assert!(add(&outbox, &status("a", "10"), "me", 1));
    assert!(add(&outbox, &status("b", "11"), "me", 2));
    let first = outbox.queued("me", SITE, ACCOUNT).unwrap().remove(0);
    outbox.claim(&first, None, 5).unwrap().unwrap();
    assert_eq!(outbox.recover(9).unwrap(), 1);
    assert_eq!(state(&outbox, "a"), PendingState::NotSent);
    assert_eq!(state(&outbox, "b"), PendingState::Queued);
    assert_eq!(outbox.queue_owners().unwrap(), ["me"]);
    // It says why: nobody waits for its answer.
    let loaded = outbox.load(SITE, ACCOUNT).unwrap();
    let why = loaded.rows[0].message.as_ref().map(|m| m.title.as_str());
    assert_eq!(why, Some("It was stopped before it was sent"));
    assert!(loaded.rows[1].message.is_none());
}

#[test]
fn settling_an_owner_says_why_and_leaves_other_owners_alone() {
    let dir = tempfile::tempdir().unwrap();
    let outbox = open(dir.path());
    assert!(add(&outbox, &status("a", "10"), "gone", 1));
    assert!(add(&outbox, &status("b", "11"), "here", 2));
    let settle = |which| outbox.settle_queued(which, &message(), 9).unwrap();
    assert_eq!(settle(Which::Owner("gone")), 1);
    assert_eq!(state(&outbox, "a"), PendingState::NotSent);
    assert_eq!(state(&outbox, "b"), PendingState::Queued);
    assert_eq!(outbox.queue_owners().unwrap(), ["here"]);
    let other_account = Which::One {
        local_id: "b",
        site: SITE,
        account: "acc-2",
    };
    assert_eq!(settle(other_account), 0);
    let loaded = outbox.load(SITE, ACCOUNT).unwrap();
    assert_eq!(loaded.rows[0].message, Some(message()));
    assert_eq!(loaded.rows[0].finished_at, Some(9));
}

#[test]
fn a_step_that_fails_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let good = open(dir.path());
    assert!(add(&good, &status("a", "10"), "me", 1));
    let hook = std::sync::Arc::new(|at: WriteStep| Err(StoreError::Injected(format!("{at:?}"))));
    let bad = Outbox::open(dir.path(), SITE, Some(hook)).unwrap();
    let queued = good.queued("me", SITE, ACCOUNT).unwrap().remove(0);
    let extra = Extra::default();
    assert!(
        bad.enqueue(&status("b", "11"), &extra, None, false, &ticket("me", 2))
            .is_err()
    );
    assert!(bad.claim(&queued, None, 5).is_err());
    assert!(bad.settle_queued(one("a"), &message(), 5).is_err());
    assert_eq!(good.load(SITE, ACCOUNT).unwrap().rows.len(), 1);
    assert_eq!(state(&good, "a"), PendingState::Queued);
}
