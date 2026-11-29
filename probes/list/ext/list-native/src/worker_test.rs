use super::*;

#[test]
fn stop_interrupts_sleep_joins_twice_and_deletes_folder() {
    let (worker, _events) = Worker::start(1, 100, 60_000).unwrap();
    let path = worker.path.clone();
    assert!(std::path::Path::new(&path).exists());
    let (done, rx) = mpsc::channel();
    let copy = worker.clone();
    thread::spawn(move || {
        copy.join().unwrap();
        copy.join().unwrap();
        done.send(()).unwrap();
    });
    // A bounded wait diagnoses an uninterruptible 60-second sleep; no timed test action.
    rx.recv_timeout(Duration::from_secs(5))
        .expect("stop did not interrupt worker sleep");
    assert!(worker.reader.lock().unwrap().is_none());
    assert!(!std::path::Path::new(&path).exists());
}

#[test]
fn stop_waits_for_open_write_to_commit_then_closes_connections_and_folder() {
    let (worker, _events) = Worker::start(1, 100, 0).unwrap();
    let path = worker.path.clone();
    let (entered, at_write) = mpsc::channel();
    let (release, waiting) = mpsc::channel();
    let (committed, revision) = mpsc::channel();
    worker
        .tx
        .send(Command::HeldWrite(entered, waiting, committed))
        .unwrap();
    at_write.recv_timeout(Duration::from_secs(5)).unwrap();
    worker.request_stop();
    assert_eq!(
        worker.read(None).unwrap().revision,
        1,
        "open write is not visible"
    );
    assert!(std::path::Path::new(&path).exists());
    // Release only after requesting stop. save_with returns only after commit succeeds.
    release.send(()).unwrap();
    assert_eq!(revision.recv_timeout(Duration::from_secs(5)).unwrap(), 2);
    worker.join().unwrap();
    assert!(worker.reader.lock().unwrap().is_none());
    assert!(!std::path::Path::new(&path).exists());
}

fn run_batch(worker: &Worker, batch: Option<changes::Batch>) -> Result<u32> {
    let (answer, result) = oneshot::channel();
    worker.tx.send(Command::Batch(batch, answer)).unwrap();
    let (done, wait) = mpsc::channel();
    thread::spawn(move || done.send(result.blocking_recv().unwrap()).unwrap());
    wait.recv_timeout(Duration::from_secs(5))
        .expect("the worker did not answer")
}

#[test]
fn the_worker_prepares_a_batch_while_the_ui_read_connection_is_locked() {
    let (worker, _events) = Worker::start(1, 100, 0).unwrap();
    // The UI's read connection is busy. A worker that prepared its batch through it would wait.
    let reader = worker.reader.lock().unwrap();
    assert_eq!(run_batch(&worker, None).unwrap(), 2);
    drop(reader);
    worker.join().unwrap();
}

#[test]
fn a_failed_save_rolls_back_reports_the_error_and_the_worker_goes_on() {
    let (worker, mut events) = Worker::start(1, 100, 0).unwrap();
    let before = worker.read(None).unwrap();
    worker.fail_next.store(true, Ordering::SeqCst);
    assert_eq!(run_batch(&worker, None).unwrap_err(), "injected rollback");
    assert_eq!(
        worker.read(None).unwrap(),
        before,
        "data and revision are unchanged"
    );
    let failed = events.blocking_recv().unwrap();
    assert_eq!(failed.error.as_deref(), Some("injected rollback"));
    assert_eq!(failed.revision, before.revision);
    // The thread still runs, and the next save works and clears the error.
    assert_eq!(run_batch(&worker, None).unwrap(), before.revision + 1);
    let saved = events.blocking_recv().unwrap();
    assert_eq!((saved.error, saved.revision), (None, before.revision + 1));
    worker.join().unwrap();
}

#[test]
fn update_100_changes_only_existing_issues_and_never_resurrects_or_makes_a_cycle() {
    let (worker, _events) = Worker::start(1, 100, 0).unwrap();
    let edits = crate::fixture::Fixture::updates(1, 1);
    let rows = worker.read(None).unwrap().issues;
    // After a removal: the removed issue stays removed.
    let gone = edits[99].id.clone();
    run_batch(
        &worker,
        Some(changes::Batch {
            changed: vec![],
            removed: vec![gone.clone()],
        }),
    )
    .unwrap();
    // The exact parent case: X (an edited issue under A) becomes a root, and A moves under X. An
    // old copy of X would put it back under A.
    let x = edits
        .iter()
        .find(|e| e.parent_id.as_ref().is_some_and(|p| *p != gone) && e.id != gone)
        .unwrap();
    let a = x.parent_id.clone().unwrap();
    let mut x_row = rows.iter().find(|r| r.issue.id == x.id).unwrap().clone();
    x_row.issue.parent_id = None;
    let mut a_row = worker
        .read(None)
        .unwrap()
        .issues
        .into_iter()
        .find(|r| r.issue.id == a)
        .unwrap();
    a_row.issue.parent_id = Some(x.id.clone());
    run_batch(
        &worker,
        Some(changes::Batch {
            changed: vec![x_row, a_row],
            removed: vec![],
        }),
    )
    .unwrap();
    let (answer, result) = oneshot::channel();
    worker
        .tx
        .send(Command::Edits(edits.clone(), answer))
        .unwrap();
    result.blocking_recv().unwrap().unwrap();
    let now = worker.read(None).unwrap().issues;
    assert!(
        now.iter().all(|r| r.issue.id != gone),
        "a removed issue is not brought back"
    );
    let x_now = now.iter().find(|r| r.issue.id == x.id).unwrap();
    assert_eq!(
        x_now.issue.parent_id, None,
        "the edit does not restore the old parent"
    );
    assert_eq!(x_now.issue.title, x.title, "but the title is edited");
    let parents: std::collections::HashMap<_, _> = now
        .iter()
        .map(|r| (r.issue.id.as_str(), r.issue.parent_id.as_deref()))
        .collect();
    for id in parents.keys() {
        let mut seen = std::collections::HashSet::new();
        let mut next = Some(*id);
        while let Some(id) = next {
            assert!(seen.insert(id), "cycle at {id}");
            next = parents.get(id).copied().flatten();
        }
    }
    worker.join().unwrap();
}
