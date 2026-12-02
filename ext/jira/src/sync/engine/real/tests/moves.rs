//! Story 8.9: a move from the request to its end, with made-up answers of Jira. The answer to the
//! request comes after the real permit check. Nothing here has a network.

use super::*;
use crate::api::RawReply;
use crate::pending::PendingState::{Done, Rejected, Unclear};
use crate::permission::Action;
use crate::store::outbox::Row;

pub(super) fn raw(status: u16, body: &serde_json::Value) -> RawReply {
    RawReply {
        status,
        body: body.to_string().into_bytes(),
        retry_after: None,
    }
}

fn list(place: Place, ids: &[&str]) -> PlaceList {
    PlaceList {
        place,
        issues: ids.iter().map(|id| (*id).to_owned()).collect(),
    }
}

/// Issues 101 and 102 go from the backlog to sprint 5.
fn two() -> IssueMoveRequest {
    let mut request = one_move();
    request.issues = vec!["101".to_owned(), "102".to_owned()];
    request.from_places = vec!["backlog".to_owned(); 2];
    request
}

/// What each look shows in the sprint, as the answers of [`Fake`].
fn looks(looks: &[&[&str]]) -> Vec<Vec<PlaceList>> {
    let look = |moved: &&[&str]| {
        let rest: Vec<&str> = ["101", "102"]
            .into_iter()
            .filter(|id| !moved.contains(id))
            .collect();
        vec![list(Place::Sprint(5), moved), list(Place::Backlog, &rest)]
    };
    looks.iter().map(look).collect()
}

fn saved(ready: &Ready) -> Row {
    let scope = &ready.scope;
    let loaded = scope.outbox.load(&scope.site, &scope.account).unwrap();
    loaded.rows.into_iter().next().unwrap()
}

fn states(row: &Row) -> Vec<PendingState> {
    row.change.parts().iter().map(|part| part.state).collect()
}

fn title(row: &Row) -> Option<String> {
    row.message.as_ref().map(|message| message.title.clone())
}

/// Sends [`two`] and gets `status` and `body` as the answer. Returns the saved row, and how many
/// requests went out and lists were read.
fn sent(status: u16, body: serde_json::Value, after: &[&[&str]]) -> (Row, usize, usize) {
    let world = world(Ok(Some(all())));
    let mut facts = board();
    facts.projects.insert("102".to_owned(), app());
    facts.lists[0].issues = vec!["101".to_owned(), "102".to_owned()];
    {
        let mut answers = world.answers.lock().unwrap();
        answers.board = Ok(facts);
        answers.after = looks(after);
    }
    let posts = Arc::new(AtomicUsize::new(0));
    let counted = posts.clone();
    let row = block_on(async {
        let mut ready = ready_for(&world, Action::Move).await;
        ready.client = ready
            .client
            .with_script(Arc::new(move |method, path, text| {
                assert_eq!(method, reqwest::Method::POST);
                assert_eq!(path, "/rest/agile/1.0/sprint/5/issue");
                assert_eq!(text, Some("{\"issues\":[\"101\",\"102\"]}"));
                counted.fetch_add(1, Ordering::SeqCst);
                raw(status, &body)
            }));
        let answer = world.engine.send_saved_move(&ready, two()).await;
        assert_eq!(answer.requests_sent, 1);
        saved(&ready)
    });
    let listed = world.answers.lock().unwrap().listed;
    (row, posts.load(Ordering::SeqCst), listed)
}

#[test]
fn an_answer_alone_never_makes_a_move_done_and_jiras_lists_do() {
    for status in [204, 200] {
        let body = serde_json::json!({});
        let (row, posts, listed) = sent(status, body.clone(), &[&[]]);
        assert_eq!((states(&row), posts), (vec![Unclear; 2], 1), "{status}");
        assert_eq!(listed, 10, "{status}: five looks at two lists");
        assert!(row.message.is_some(), "{status}");

        let (row, posts, _) = sent(status, body.clone(), &[&[], &["101", "102"]]);
        assert_eq!((states(&row), posts), (vec![Done; 2], 1), "{status}");
        assert_eq!(title(&row), None, "{status}: no old words stay");

        let (row, _, _) = sent(status, body, &[&["101"], &["101", "102"]]);
        assert_eq!(states(&row), vec![Done; 2], "{status}");
        assert_eq!(title(&row), None, "{status}: confirmed in two steps");
    }
}

/// The same two issues from sprint 5 to the backlog, as [`sent`]. The looks show them in the backlog.
fn sent_back(status: u16, body: serde_json::Value, after: &[&[&str]]) -> (Row, usize) {
    let world = world(Ok(Some(all())));
    let mut facts = board();
    facts.projects.insert("102".to_owned(), app());
    facts.lists = vec![
        list(Place::Backlog, &[]),
        list(Place::Sprint(5), &["101", "102"]),
    ];
    let back = |look: Vec<PlaceList>| {
        let swap = |one: PlaceList| PlaceList {
            place: match one.place {
                Place::Backlog => Place::Sprint(5),
                Place::Sprint(_) => Place::Backlog,
            },
            ..one
        };
        look.into_iter().map(swap).collect()
    };
    {
        let mut answers = world.answers.lock().unwrap();
        answers.board = Ok(facts);
        answers.after = looks(after).into_iter().map(back).collect();
    }
    let posts = Arc::new(AtomicUsize::new(0));
    let counted = posts.clone();
    let row = block_on(async {
        let mut ready = ready_for(&world, Action::Move).await;
        ready.client = ready
            .client
            .with_script(Arc::new(move |method, path, text| {
                assert_eq!(method, reqwest::Method::POST);
                assert_eq!(path, "/rest/agile/1.0/backlog/7/issue");
                assert_eq!(text, Some("{\"issues\":[\"101\",\"102\"]}"));
                counted.fetch_add(1, Ordering::SeqCst);
                raw(status, &body)
            }));
        let mut request = two();
        request.from_places = vec!["sprint-5".to_owned(); 2];
        request.to_place = "backlog".to_owned();
        world.engine.send_saved_move(&ready, request).await;
        saved(&ready)
    });
    (row, posts.load(Ordering::SeqCst))
}

#[test]
fn a_move_to_the_backlog_is_done_by_the_lists_also_after_the_200_that_jira_gives() {
    for status in [200, 204] {
        let body = serde_json::json!({});
        let (row, posts) = sent_back(status, body.clone(), &[&[]]);
        assert_eq!((states(&row), posts), (vec![Unclear; 2], 1), "{status}");
        let (row, posts) = sent_back(status, body, &[&[], &["101", "102"]]);
        assert_eq!((states(&row), posts), (vec![Done; 2], 1), "{status}");
        assert_eq!(title(&row), None, "{status}");
    }
}

#[test]
fn a_207_keeps_what_jira_refused_and_confirms_the_rest() {
    let body = serde_json::json!({"entries": [
        {"issueId": 101, "status": 200}, {"issueId": 102, "status": 400}]});
    let (row, posts) = sent_back(207, body.clone(), &[&[]]);
    assert_eq!((states(&row), posts), (vec![Unclear, Rejected], 1));
    let (row, posts) = sent_back(207, body, &[&["101"]]);
    assert_eq!((states(&row), posts), (vec![Done, Rejected], 1));
    assert_eq!(title(&row).as_deref(), Some("Some issues did not move"));
}

#[test]
fn the_words_fit_when_a_later_check_proves_only_some_issues() {
    let world = world(Ok(Some(all())));
    let row = block_on(async {
        let mut ready = ready_for(&world, Action::Move).await;
        ready.client = ready.client.with_script(Arc::new(|_, path, _| {
            let sprint = path.contains("/sprint/5/");
            raw(200, &page(if sprint { &["101"] } else { &["102"] }))
        }));
        world.engine.unclear_move(&ready, two()).await;
        let (row, started) = (saved(&ready), world.engine.now_secs() + 1000);
        let engine = &world.engine;
        engine.check_move(&ready.scope, &ready, row, started).await;
        saved(&ready)
    });
    assert_eq!(states(&row), [Done, Unclear]);
    let words = say::moves_partly_confirmed().title;
    assert_eq!(title(&row).as_deref(), Some(words));
}

#[test]
fn a_clear_no_stays_and_is_never_asked_about_again() {
    let (row, posts, listed) = sent(400, serde_json::json!({}), &[&["101", "102"]]);
    assert_eq!((states(&row), posts, listed), (vec![Rejected; 2], 1, 0));
}

#[test]
fn the_words_fit_when_some_issues_moved_and_jira_refused_the_rest() {
    // The sprint endpoint gives one answer for all, so the parts are made here.
    let world = world(Ok(Some(all())));
    world.answers.lock().unwrap().after = looks(&[&["101"]]);
    let row = block_on(async {
        let ready = ready_for(&world, Action::Move).await;
        let change = world.engine.mixed_move(&ready, two()).await;
        world.engine.confirm_move(&ready, change).await;
        saved(&ready)
    });
    assert_eq!(states(&row), [Done, Rejected]);
    assert_eq!(title(&row).as_deref(), Some("Some issues did not move"));
}

#[test]
fn a_later_check_never_says_that_a_move_on_a_real_site_was_not_made() {
    for (there, expected) in [(false, Unclear), (true, Done)] {
        let world = world(Ok(Some(all())));
        let row = block_on(async {
            let mut ready = ready_for(&world, Action::Move).await;
            ready.client = ready.client.with_script(Arc::new(move |_, path, _| {
                let ids: &[&str] = if path.contains("/sprint/5/") == there {
                    &["101", "102"]
                } else {
                    &[]
                };
                raw(200, &page(ids))
            }));
            world.engine.unclear_move(&ready, two()).await;
            let row = saved(&ready);
            // Long after the request: an old place would be "not made" on a test server.
            let started = world.engine.now_secs() + 1000;
            world
                .engine
                .check_move(&ready.scope, &ready, row, started)
                .await;
            saved(&ready)
        });
        assert_eq!(states(&row), vec![expected; 2], "{there}");
    }
}

/// One complete page of issues of project APP.
fn page(ids: &[&str]) -> serde_json::Value {
    let issue = |id: &&str| {
        serde_json::json!({"id": id, "key": format!("APP-{id}"),
            "fields": {"summary": "One", "project": {"id": "10", "key": "APP"}}})
    };
    let issues: Vec<_> = ids.iter().map(issue).collect();
    serde_json::json!({"issues": issues, "isLast": true})
}

#[test]
fn the_look_stops_after_a_change_of_the_settings_and_an_old_401_pauses_nothing() {
    // The settings are saved while a list is read, and the answer is a 401 of the old token.
    let world = world(Ok(Some(all())));
    let engine = world.engine.clone();
    block_on(async {
        let ready = ready_for(&world, Action::Move).await;
        let change = engine.unclear_move(&ready, two()).await;
        {
            let (saving, mut answers) = (engine.clone(), world.answers.lock().unwrap());
            answers.during_list = Some(Arc::new(move || {
                saving.settings_saved().ok().unwrap();
                Err(ReadFail::Api(ApiError::Unauthorized))
            }));
        }
        engine.confirm_move(&ready, change.clone()).await;
        assert!(
            engine.pause_why().is_none(),
            "the new sign-in is not paused"
        );
        assert_eq!(world.answers.lock().unwrap().listed, 1);
        // Now the settings are newer than this move: nothing is read.
        engine.confirm_move(&ready, change).await;
        assert_eq!(world.answers.lock().unwrap().listed, 1);
    });
}

#[test]
fn the_reads_before_a_move_hold_every_open_list_and_each_project() {
    let ask = |broken: &'static str| {
        let world = world(Ok(Some(all())));
        block_on(async {
            let ready = ready_for(&world, Action::Move).await;
            let client = ready.client.with_script(Arc::new(move |_, path, _| {
                if !broken.is_empty() && path.contains(broken) {
                    return raw(500, &serde_json::json!({}));
                }
                let sprint = |id: u64, state: &str| {
                    serde_json::json!({"id": id, "name": "One", "state": state})
                };
                let reply = if path.starts_with("/rest/agile/1.0/board/7/sprint?") {
                    serde_json::json!({"isLast": true,
                        "values": [sprint(5, "active"), sprint(6, "future")]})
                } else if path.contains("/sprint/5/") {
                    page(&["102"])
                } else if path.contains("/sprint/6/") {
                    page(&[])
                } else {
                    assert!(path.contains("/board/7/backlog"), "{path}");
                    page(&["101"])
                };
                raw(200, &reply)
            }));
            place::read_facts(&client, &world.engine.cancel, 7).await
        })
    };
    let facts = ask("").unwrap();
    assert_eq!(
        facts.lists,
        [
            list(Place::Backlog, &["101"]),
            list(Place::Sprint(5), &["102"]),
            list(Place::Sprint(6), &[]),
        ]
    );
    assert_eq!(facts.projects.len(), 2);
    assert!(facts.projects.values().all(|project| *project == app()));
    for broken in ["sprint?state", "/backlog", "/sprint/5/", "/sprint/6/"] {
        assert!(ask(broken).is_err(), "{broken}");
    }
}

#[test]
fn a_list_that_keeps_moving_is_no_list() {
    let world = world(Ok(Some(all())));
    block_on(async {
        let ready = ready_for(&world, Action::Move).await;
        // Issue 101 is on both pages each time.
        let client = ready.client.with_script(Arc::new(|_, path, _| {
            let second = path.contains("nextPageToken");
            let mut reply = page(if second { &["101", "102"] } else { &["101"] });
            if !second {
                reply["isLast"] = false.into();
                reply["nextPageToken"] = "next".into();
            }
            raw(200, &reply)
        }));
        let cancel = &world.engine.cancel;
        let read = place::read_list(&client, cancel, 7, Place::Backlog).await;
        assert_eq!(read, Err(ReadFail::Moved));
    });
}
