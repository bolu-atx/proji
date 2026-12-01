//! Queued changes on a real site (story 8.10), all the way to the request. Every request is answered by
//! a script inside the client, after its checks. No name resolves here, so nothing can leave this Mac.

use super::*;
use crate::pending::PendingState::{self, Done, NotSent};
use crate::permission::file::FILE_NAME;
use crate::sync::lock::{SyncLock, try_lock};

/// A world whose config folder has the saved permission. Gives the number of write requests.
fn queue_world() -> (World, Arc<AtomicUsize>) {
    let world = world(Ok(Some(all())));
    save_permission(&world);
    let writes = Arc::new(AtomicUsize::new(0));
    let counted = writes.clone();
    *world.script.lock().unwrap() = Some(Arc::new(move |method, path, text| {
        if *method == reqwest::Method::PUT {
            assert!(path.starts_with("/rest/api/3/issue/101"), "{path}");
            assert!(text.is_some_and(|text| text.contains("ready")));
            counted.fetch_add(1, Ordering::SeqCst);
            return super::moves::raw(204, &serde_json::json!({}));
        }
        assert_eq!(*method, reqwest::Method::GET);
        if path.contains("/myself") {
            let me = serde_json::json!({"accountId": ME, "displayName": "Me", "active": true});
            return super::moves::raw(200, &me);
        }
        let issue = serde_json::json!({"id": "101", "key": "APP-1", "fields": {"labels": []}});
        super::moves::raw(200, &issue)
    }));
    (world, writes)
}

/// Puts a new file in place, as each save in Settings does. The text is always the same.
fn save_permission(world: &World) {
    let dir = world.root.path().join("config");
    std::fs::write(dir.join("new.tmp"), file::bytes(&all())).unwrap();
    std::fs::rename(dir.join("new.tmp"), dir.join(FILE_NAME)).unwrap();
}

/// While this is held, the queue waits.
fn block(world: &World) -> SyncLock {
    let outbox = world.engine.writes().outbox.clone().unwrap();
    try_lock(outbox.path()).unwrap().expect("free")
}

/// The end of the one change: its state and its title.
fn ended(world: &World) -> (PendingState, String) {
    let outbox = world.engine.writes().outbox.clone().unwrap();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        let rows = outbox.load(world.engine.db_name(), ME).unwrap().rows;
        assert_eq!(rows.len(), 1);
        let state = rows[0].change.state();
        if !matches!(
            state,
            PendingState::Queued | PendingState::Saved | PendingState::Sending
        ) {
            let title = rows[0].message.as_ref().map(|m| m.title.clone());
            world.engine.stop();
            world.engine.join_all();
            return (state, title.unwrap_or_default());
        }
        assert!(std::time::Instant::now() < until, "it is still {state:?}");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn a_permitted_queued_change_goes_out_exactly_once() {
    let (world, writes) = queue_world();
    assert_eq!(world.label("101").0, AnswerKind::Queued);
    assert_eq!(ended(&world), (Done, String::new()));
    assert_eq!(writes.load(Ordering::SeqCst), 1);
}

#[test]
fn off_and_on_again_with_the_same_choices_never_brings_a_change_back() {
    // `told`: this session did it. If not, another process did, and nothing here is cancelled, as
    // when a cancellation cannot be saved.
    for told in [true, false] {
        let (world, writes) = queue_world();
        let held = block(&world);
        assert_eq!(world.label("101").0, AnswerKind::Queued);
        std::fs::remove_file(world.root.path().join("config").join(FILE_NAME)).unwrap();
        if told {
            world.engine.permission_saved();
        }
        save_permission(&world);
        drop(held);
        let changed = (NotSent, say::queue_changed().title.to_owned());
        assert_eq!(ended(&world), changed, "{told}");
        assert_eq!(writes.load(Ordering::SeqCst), 0, "{told}");
    }
}

#[test]
fn a_permission_that_is_saved_again_during_the_last_questions_stops_the_request() {
    let (world, writes) = queue_world();
    let folder = world.root.path().join("config");
    // Who is signed in is asked after "Sending" is saved. The answer comes late enough for this.
    let again = Arc::new(move || {
        std::fs::write(folder.join("new.tmp"), file::bytes(&all())).unwrap();
        std::fs::rename(folder.join("new.tmp"), folder.join(FILE_NAME)).unwrap();
    });
    world.answers.lock().unwrap().during_signed_in = Some(again);
    assert_eq!(world.label("101").0, AnswerKind::Queued);
    let changed = (NotSent, say::queue_changed().title.to_owned());
    assert_eq!(ended(&world), changed);
    assert_eq!(writes.load(Ordering::SeqCst), 0);
}

#[test]
fn another_account_or_project_at_the_last_question_stops_the_request() {
    type Edit = fn(&mut Answers);
    let cases: [(Edit, Refusal); 2] = [
        (
            |answers| answers.signed_in = Ok("acc-2".to_owned()),
            Refusal::OtherAccount,
        ),
        (
            |answers| {
                answers.project = Ok(Project {
                    id: "11".to_owned(),
                    key: "OPS".to_owned(),
                });
            },
            Refusal::OtherProject,
        ),
    ];
    for (edit, refusal) in cases {
        let (world, writes) = queue_world();
        edit(&mut world.answers.lock().unwrap());
        assert_eq!(world.label("101").0, AnswerKind::Queued);
        assert_eq!(ended(&world), (NotSent, refused(refusal)));
        assert_eq!(writes.load(Ordering::SeqCst), 0);
    }
}

#[test]
fn a_cancellation_during_the_last_questions_stops_the_request_by_itself() {
    let (world, writes) = queue_world();
    // No file changes here, so the saved files still fit. Only the cancellation can stop it.
    let engine = Arc::downgrade(&world.engine);
    world.answers.lock().unwrap().during_signed_in = Some(Arc::new(move || {
        if let Some(engine) = engine.upgrade() {
            engine.permission_saved();
        }
    }));
    assert_eq!(world.label("101").0, AnswerKind::Queued);
    let changed = (NotSent, say::queue_changed().title.to_owned());
    assert_eq!(ended(&world), changed);
    assert_eq!(writes.load(Ordering::SeqCst), 0);
}

#[test]
fn a_quit_during_the_last_questions_stops_the_request() {
    let (world, writes) = queue_world();
    let engine = Arc::downgrade(&world.engine);
    world.answers.lock().unwrap().during_signed_in = Some(Arc::new(move || {
        if let Some(engine) = engine.upgrade() {
            engine.stop_queue();
        }
    }));
    assert_eq!(world.label("101").0, AnswerKind::Queued);
    assert_eq!(ended(&world).0, NotSent);
    assert_eq!(writes.load(Ordering::SeqCst), 0);
}
