//! Story 8.6: the engine on a real site. In unit tests no client resolves a name
//! (`api/no_names.rs`), and the site here is a name, so nothing can leave this Mac. "Reached the network" means that every check passed and the one
//! request was tried: it ends as a connection that failed. The two questions to Jira are answered
//! here, not by a network.

use std::collections::HashMap;
use std::ffi::OsString;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use super::super::details::Mode;
use super::super::writes::{Need, Ready, Sender};
use super::super::writes_actions::Target;
use super::*;
use crate::api::ApiError;
use crate::moves_view::IssueMoveRequest;
use crate::pending::{ChangeKind, CommentChange, PendingState};
use crate::permission::ACTIONS;
use crate::store::outbox::Extra;
use crate::sync::open::{SharedEnv, open_with, prepare_with};
use crate::writes::outcome::not_sent_transport;
use crate::writes_view::AnswerKind;

const SITE: &str = "https://proji-test.invalid";
const ME: &str = "acc-1";

type Saved = Result<Option<Permission>, file::Failure>;

/// What the fake Jira answers right before a send.
#[derive(Clone)]
struct Answers {
    signed_in: Result<String, ApiError>,
    project: Result<Project, ApiError>,
    board: Result<MoveFacts, ReadFail>,
    /// The lists after a move, one entry for each look. The last one stays.
    after: Vec<Vec<PlaceList>>,
    /// How many lists were read after a move.
    listed: usize,
    /// Runs while a list is read, and answers in its place.
    during_list: Option<DuringList>,
    /// Runs when it is asked who is signed in.
    during_signed_in: Option<Arc<dyn Fn() + Send + Sync>>,
}

type DuringList = Arc<dyn Fn() -> Result<PlaceList, ReadFail> + Send + Sync>;

struct Fake(Arc<Mutex<Answers>>);

impl RealReads for Fake {
    fn signed_in<'a>(&'a self, _: &'a Client) -> Reading<'a, String> {
        let answers = self.0.lock().unwrap().clone();
        if let Some(during) = &answers.during_signed_in {
            during();
        }
        Box::pin(async move { answers.signed_in })
    }

    fn project<'a>(&'a self, _: &'a Client, _: &'a str) -> Reading<'a, Project> {
        let answer = self.0.lock().unwrap().project.clone();
        Box::pin(async move { answer })
    }

    fn board<'a>(&'a self, _: &'a Client, _: &'a Cancel, _: u64) -> BoardReading<'a, MoveFacts> {
        let answer = self.0.lock().unwrap().board.clone();
        Box::pin(async move { answer })
    }

    /// Each look reads two lists: the new place, then the old one.
    fn list<'a>(
        &'a self,
        _: &'a Client,
        _: &'a Cancel,
        _: u64,
        place: Place,
    ) -> BoardReading<'a, PlaceList> {
        let mut answers = self.0.lock().unwrap();
        let look = (answers.listed / 2).min(answers.after.len().saturating_sub(1));
        answers.listed += 1;
        if let Some(during) = answers.during_list.clone() {
            drop(answers);
            return Box::pin(async move { during() });
        }
        let found = answers.after.get(look).cloned().unwrap_or_default();
        let list = found.into_iter().find(|list| list.place == place);
        Box::pin(async move { list.ok_or(ReadFail::Moved) })
    }
}

fn app() -> Project {
    Project {
        id: "10".to_owned(),
        key: "APP".to_owned(),
    }
}

fn all() -> Permission {
    Permission {
        site: SITE.to_owned(),
        account_id: ME.to_owned(),
        project: app(),
        actions: ACTIONS.to_vec(),
    }
}

struct World {
    root: tempfile::TempDir,
    /// Answers each request in place of a network, once it is set.
    script: Arc<Mutex<Option<crate::api::Script>>>,
    engine: Arc<Engine>,
    permission: Arc<Mutex<Saved>>,
    answers: Arc<Mutex<Answers>>,
    /// How often a client for Jira was made. Without one, no request can go out.
    prepares: Arc<AtomicUsize>,
}

fn world(permission: Saved) -> World {
    let root = tempfile::tempdir().unwrap();
    let (config, data) = (root.path().join("config"), root.path().join("data"));
    std::fs::create_dir(&config).unwrap();
    std::fs::write(
        config.join("config.toml"),
        format!("site = \"{SITE}\"\nemail = \"you@example.com\"\nprojects = [\"APP\"]\n"),
    )
    .unwrap();
    let vars: HashMap<&str, OsString> = [
        ("PROJI_CONFIG_DIR", config.into_os_string()),
        ("PROJI_DATA_DIR", data.into_os_string()),
        ("JIRA_API_TOKEN", OsString::from("not-a-token")),
        ("PROJI_HTTP_TIMEOUT_MS", OsString::from("2000")),
    ]
    .into_iter()
    .collect();
    let env: SharedEnv = Arc::new(move |name| vars.get(name).cloned());
    let prepares = Arc::new(AtomicUsize::new(0));
    let inner = prepare_with(env.clone(), None);
    let counted = prepares.clone();
    let script: Arc<Mutex<Option<crate::api::Script>>> = Arc::default();
    let answers_of = script.clone();
    let prepare: super::super::Prepare = Arc::new(move || {
        counted.fetch_add(1, Ordering::SeqCst);
        let mut prepared = inner()?;
        if let Some(script) = answers_of.lock().unwrap().clone() {
            prepared.client = prepared.client.with_script(script);
        }
        Ok(prepared)
    });
    let permission = Arc::new(Mutex::new(permission));
    let answers = Arc::new(Mutex::new(Answers {
        signed_in: Ok(ME.to_owned()),
        project: Ok(app()),
        board: Err(ReadFail::Stopped),
        after: Vec::new(),
        listed: 0,
        during_list: None,
        during_signed_in: None,
    }));
    let source = permission.clone();
    // Each look at the clock is one second later: a read counts only in a later second.
    let (start, ticks) = (std::time::SystemTime::now(), AtomicUsize::new(0));
    let options = Options {
        clock: Some(Arc::new(move || {
            start + std::time::Duration::from_secs(ticks.fetch_add(1, Ordering::SeqCst) as u64)
        })),
        permission: Some(PermissionSource(Arc::new(move || {
            source.lock().unwrap().clone()
        }))),
        real_reads: Some(Arc::new(Fake(answers.clone()))),
        ..Options::default()
    };
    let opened = open_with(env, None, prepare, options).unwrap_or_else(|p| panic!("{p:?}"));
    let engine = opened.engine;
    assert!(
        !crate::store::name::is_test_name(engine.db_name()),
        "not test data"
    );
    engine
        .store()
        .write(|tx| {
            tx.execute("UPDATE sync_state SET account_id = ?1", [ME])?;
            for (id, key, project, project_key) in
                [("101", "APP-1", "10", "APP"), ("201", "OPS-1", "11", "OPS")]
            {
                tx.execute(
                    "INSERT INTO issues (id, key, project_id, project_key, fetched_at)
                     VALUES (?1, ?2, ?3, ?4, '2027-01-01T00:00:00Z')",
                    [id, key, project, project_key],
                )?;
            }
            Ok(())
        })
        .unwrap();
    World {
        root,
        script,
        engine,
        permission,
        answers,
        prepares,
    }
}

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(future)
}

impl World {
    /// The saved changes of an issue.
    fn changes(&self, issue: &str) -> usize {
        block_on(self.engine.read_changes(Some(issue.to_owned())))
            .changes
            .len()
    }

    /// The answer's title for one label change of an issue.
    fn label(&self, issue: &str) -> (AnswerKind, String) {
        let engine = self.engine.clone();
        let answer = block_on(engine.change_label(issue.to_owned(), "ready".to_owned(), true));
        (answer.kind, answer.title)
    }

    fn moved(&self) -> String {
        self.moves(one_move())
    }

    fn moves(&self, request: IssueMoveRequest) -> String {
        let engine = self.engine.clone();
        block_on(engine.move_issues(request)).title
    }
}

/// Issue 101, from the backlog to sprint 5, on board 7.
fn one_move() -> IssueMoveRequest {
    IssueMoveRequest {
        board: 7,
        issues: vec!["101".to_owned()],
        from_places: vec!["backlog".to_owned()],
        to_place: "sprint-5".to_owned(),
        before: None,
        after: None,
    }
}

/// What lets that move go.
fn board() -> MoveFacts {
    let list = |place, ids: &[&str]| crate::pending::moves::PlaceList {
        place,
        issues: ids.iter().map(|id| (*id).to_owned()).collect(),
    };
    MoveFacts {
        projects: [("101".to_owned(), app())].into_iter().collect(),
        sprints: vec![crate::boards::Sprint {
            id: 5,
            name: "Sprint 5".to_owned(),
            state: crate::boards::SprintState::Active,
            start: None,
            end: None,
            complete: None,
            origin_board_id: Some(7),
            goal: None,
        }],
        lists: vec![list(Place::Backlog, &["101"]), list(Place::Sprint(5), &[])],
    }
}

fn refused(refusal: Refusal) -> String {
    say::real_refused(refusal).title.to_owned()
}

/// Every way to change or to open a menu of changes, with the title it answers.
fn every_way(world: &World) -> Vec<String> {
    let id = || "101".to_owned();
    let engine = || world.engine.clone();
    block_on(async {
        vec![
            engine()
                .allowed_status_changes(id())
                .await
                .text
                .unwrap_or_default(),
            engine().change_status(id(), 1, "11".to_owned()).await.title,
            engine()
                .search_people(id(), String::new(), 0)
                .await
                .text
                .unwrap_or_default(),
            engine().assign(id(), Target::Nobody).await.title,
            engine().post_comment(id(), false, false).await.title,
            engine()
                .change_label(id(), "ready".to_owned(), true)
                .await
                .title,
        ]
    })
}

#[test]
fn with_no_permission_nothing_is_made_asked_or_saved() {
    for (saved, title) in [
        (Ok(None), refused(Refusal::NoPermission)),
        (
            Err(file::Failure::Format),
            say::permission_unreadable().title.to_owned(),
        ),
    ] {
        let world = world(saved);
        for answer in every_way(&world) {
            assert!(answer.starts_with(&title), "{answer}");
        }
        assert_eq!(world.moved(), title);
        assert_eq!(
            world.prepares.load(Ordering::SeqCst),
            0,
            "no client, so no request"
        );
        assert_eq!(world.changes("101"), 0);
    }
}

#[test]
fn a_new_order_and_more_than_one_request_are_refused_with_every_permission_there_is() {
    type Change = fn(&mut IssueMoveRequest);
    let cases: [(&str, Change); 4] = [
        ("an order in the same place", |m| {
            m.to_place = "backlog".to_owned();
            m.after = Some("102".to_owned());
        }),
        ("before another issue", |m| {
            m.before = Some("102".to_owned())
        }),
        ("after another issue", |m| m.after = Some("102".to_owned())),
        ("more than one group", |m| {
            m.issues = (101..160).map(|id| id.to_string()).collect();
            m.from_places = vec!["backlog".to_owned(); 59];
        }),
    ];
    for (what, change) in cases {
        let world = world(Ok(Some(all())));
        let mut request = one_move();
        change(&mut request);
        assert_eq!(world.moves(request), say::moves_real().title, "{what}");
        assert_eq!(
            world.prepares.load(Ordering::SeqCst),
            0,
            "{what}: no client"
        );
        assert_eq!(world.changes("101"), 0, "{what}");
    }
}

#[test]
fn a_move_needs_its_own_action_and_the_project_of_the_permission() {
    let mut others = all();
    others
        .actions
        .retain(|one| *one != crate::permission::Action::Move);
    let without = world(Ok(Some(others)));
    assert_eq!(without.moved(), refused(Refusal::NotAllowed));
    assert_eq!(without.changes("101"), 0);
    let world = world(Ok(Some(all())));
    let mut other = one_move();
    other.issues = vec!["201".to_owned()];
    assert_eq!(world.moves(other), refused(Refusal::OtherProject));
    // The right one is queued, with no request: the queue's thread sends it (story 8.10).
    assert_eq!(world.moved(), say::queued().title);
    assert_eq!(world.changes("101"), 1);
}

/// Runs the move from its save to its end, as `move_issues` does after its own reads. `between`
/// changes the world after those.
fn send_move(world: &World, between: impl FnOnce(&World, &Ready)) -> (String, u32) {
    world.answers.lock().unwrap().board = Ok(board());
    block_on(async {
        let ready = ready_for(world, crate::permission::Action::Move).await;
        between(world, &ready);
        let answer = world.engine.send_saved_move(&ready, one_move()).await;
        assert_eq!(answer.issues[0].kind, AnswerKind::NotSent);
        (answer.issues[0].title.clone(), answer.requests_sent)
    })
}

#[test]
fn a_permitted_move_is_saved_and_sent_once_to_the_network() {
    let world = world(Ok(Some(all())));
    let reached = not_sent_transport(false).title.to_owned();
    assert_eq!(send_move(&world, |_, _| {}), (reached, 1));
    assert_eq!(world.changes("101"), 1, "saved before it was sent");
}

#[test]
fn right_before_a_move_each_change_in_the_world_refuses_by_itself() {
    type Between = fn(&World, &Ready);
    let cases: [(&str, Between, Refusal); 10] = [
        (
            "the permission is gone",
            |w, _| *w.permission.lock().unwrap() = Ok(None),
            Refusal::NoPermission,
        ),
        (
            "the permission no longer names moves",
            |w, _| {
                let mut fewer = all();
                fewer.actions = vec![crate::permission::Action::Status];
                *w.permission.lock().unwrap() = Ok(Some(fewer));
            },
            Refusal::NotAllowed,
        ),
        (
            "another account is signed in",
            |w, _| w.answers.lock().unwrap().signed_in = Ok("acc-2".to_owned()),
            Refusal::OtherAccount,
        ),
        (
            "Jira does not say the project",
            |w, _| w.answers.lock().unwrap().project = Err(ApiError::Network),
            Refusal::ProjectUnknown,
        ),
        (
            "a board read failed",
            |w, _| w.answers.lock().unwrap().board = Err(ReadFail::Moved),
            Refusal::BoardUnknown,
        ),
        (
            "a board read says that the sign-in is not accepted",
            |w, _| {
                w.answers.lock().unwrap().board = Err(ReadFail::Api(ApiError::Unauthorized));
            },
            Refusal::Held,
        ),
        (
            "the list names another project",
            |w, _| {
                change_board(w, |board| {
                    let other = Project {
                        id: "11".to_owned(),
                        key: "OPS".to_owned(),
                    };
                    board.projects.insert("101".to_owned(), other);
                });
            },
            Refusal::OtherProject,
        ),
        (
            "the issue left its place",
            |w, _| change_board(w, |board| board.lists[0].issues.clear()),
            Refusal::NotThere,
        ),
        (
            "the change was stopped",
            |_, ready| ready.mine.cancel(),
            Refusal::Changed,
        ),
        (
            "the target is closed",
            |w, _| {
                change_board(w, |board| {
                    board.sprints[0].state = crate::boards::SprintState::Closed;
                });
            },
            Refusal::BadTarget,
        ),
    ];
    for (what, between, refusal) in cases {
        let world = world(Ok(Some(all())));
        let answer = send_move(&world, between);
        assert_eq!(answer, (refused(refusal), 0), "{what}");
        assert_eq!(world.changes("101"), 1, "{what}: it is kept as Not sent");
    }
}

/// A move whose request got an answer: its issues are not known yet. Two issues go from the backlog
/// to sprint 5. `looks` says which of them each look at Jira shows in the sprint.
fn confirm(looks: &[&[&str]]) -> (Vec<PendingState>, Vec<PendingState>, usize) {
    confirm_with(looks, |change| change.clone())
}

/// The same, but `meanwhile` makes the row that the file has after the request and before the
/// looks: a check or a close in another window, while the write lock is free (story 8.10).
fn confirm_with(
    looks: &[&[&str]],
    meanwhile: fn(&crate::pending::PendingChange) -> crate::pending::PendingChange,
) -> (Vec<PendingState>, Vec<PendingState>, usize) {
    let world = world(Ok(Some(all())));
    let all_ids = ["101", "102"];
    let list = |place, ids: Vec<&str>| PlaceList {
        place,
        issues: ids.into_iter().map(str::to_owned).collect(),
    };
    world.answers.lock().unwrap().after = looks
        .iter()
        .map(|moved| {
            let rest = all_ids.into_iter().filter(|id| !moved.contains(id));
            vec![
                list(Place::Sprint(5), moved.to_vec()),
                list(Place::Backlog, rest.collect()),
            ]
        })
        .collect();
    let engine = world.engine.clone();
    let (now, saved) = block_on(async {
        let ready = ready_for(&world, crate::permission::Action::Move).await;
        let mut request = one_move();
        request.issues = all_ids.map(str::to_owned).to_vec();
        request.from_places = vec!["backlog".to_owned(); 2];
        let change = engine.unclear_move(&ready, request).await;
        let newer = meanwhile(&change);
        if newer != change {
            let scope = &ready.scope;
            scope.outbox.save_checked(&newer, None, 0).unwrap();
        }
        engine.confirm_move(&ready, change).await;
        let scope = &ready.scope;
        let loaded = scope.outbox.load(&scope.site, &scope.account).unwrap();
        let saved = loaded.rows[0].change.clone();
        (saved.clone(), saved)
    });
    let states = |change: &crate::pending::PendingChange| {
        change.parts().iter().map(|part| part.state).collect()
    };
    let listed = world.answers.lock().unwrap().listed;
    (states(&now), states(&saved), listed)
}

#[test]
fn a_move_is_done_only_for_the_issues_that_jira_shows_in_their_new_place() {
    use PendingState::{Done, Unclear};
    // Jira's reads are late: the third look shows both, and nothing is read after it.
    let late = confirm(&[&[], &["101"], &["101", "102"]]);
    assert_eq!(late, (vec![Done, Done], vec![Done, Done], 6));
    // One issue never shows there: it stays unclear, also in the file, and the looks end.
    let part = confirm(&[&["101"]]);
    assert_eq!(part, (vec![Done, Unclear], vec![Done, Unclear], 10));
    let none = confirm(&[&[]]);
    assert_eq!(none, (vec![Unclear; 2], vec![Unclear; 2], 10));
    // A list cannot be read: nothing is proved, and it does not ask again.
    let failed = confirm(&[]);
    assert_eq!(failed, (vec![Unclear; 2], vec![Unclear; 2], 1));
}

#[test]
fn a_late_confirmation_never_replaces_a_newer_result_in_the_file() {
    use PendingState::{ClosedUnknown, Done};
    // A check in another window proved 102 first. The look proves only 101: 102 stays done.
    let checked = confirm_with(&[&["101"]], |change| {
        let ended = change.parts()[1].request_ended.unwrap_or_default();
        crate::pending::apply_field_check(change, 1, &crate::pending::FieldCheck::Done, ended + 1)
            .unwrap()
    });
    assert_eq!(checked.1, vec![Done, Done]);
    // The person closed the move. Jira then shows both issues moved: the change stays closed.
    let closed = confirm_with(&[&["101", "102"]], |change| {
        crate::pending::close_unclear(change, change.all_parts(), true).unwrap()
    });
    assert_eq!(closed.1, vec![ClosedUnknown, ClosedUnknown]);
}

fn change_board(world: &World, change: impl FnOnce(&mut MoveFacts)) {
    change(world.answers.lock().unwrap().board.as_mut().unwrap());
}

#[test]
fn what_is_not_allowed_is_refused_before_anything_is_saved_or_asked() {
    let mut other_site = all();
    other_site.site = "https://other.invalid".to_owned();
    let mut other_account = all();
    other_account.account_id = "acc-2".to_owned();
    let mut status_only = all();
    status_only.actions = vec![crate::permission::Action::Status];
    for (permission, issue, refusal) in [
        (all(), "201", Refusal::OtherProject),
        (all(), "999", Refusal::ProjectUnknown),
        (other_site, "101", Refusal::OtherSite),
        (other_account, "101", Refusal::OtherAccount),
        (status_only, "101", Refusal::NotAllowed),
    ] {
        let world = world(Ok(Some(permission)));
        assert_eq!(world.label(issue), (AnswerKind::NotSent, refused(refusal)));
        assert_eq!(world.changes(issue), 0);
    }
}

#[test]
fn what_is_allowed_is_queued_and_gets_as_far_as_asking_jira_who_is_signed_in() {
    let world = world(Ok(Some(all())));
    assert_eq!(world.label("101").0, AnswerKind::Queued);
    // The queue makes a client to ask Jira. No name resolves here, so the change waits.
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while world.prepares.load(Ordering::SeqCst) == 0 {
        assert!(std::time::Instant::now() < end, "it never asked");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let states = || -> Vec<_> {
        let read = block_on(world.engine.read_changes(Some("101".to_owned())));
        let of = |one: &crate::writes_view::ChangeInfo| (one.state, one.can_cancel);
        read.changes.iter().map(of).collect()
    };
    use crate::writes_view::StateView;
    assert_eq!(states(), [(StateView::Queued, true)]);
    // The end of the session settles it: it is never sent later.
    world.engine.stop();
    world.engine.join_all();
    assert_eq!(states(), [(StateView::NotSent, false)]);
}

#[test]
fn checking_an_unclear_change_needs_no_permission() {
    let world = world(Ok(None));
    let checked = block_on(world.engine.ready("101", Mode::Explicit, Need::Check));
    // It goes on to ask Jira who is signed in: the permission is not asked for.
    assert_eq!(
        checked.err().map(|no| no.title),
        Some("Jira could not be checked".to_owned())
    );
}

/// What `ready` gives for an action that the permission allows.
async fn ready_for(world: &World, action: crate::permission::Action) -> Ready {
    let engine = world.engine.clone();
    let scope = engine.scope().await.ok().unwrap();
    let prepared = (engine.prepare)().ok().unwrap();
    Ready {
        scope,
        client: engine.gated(&prepared.client, Mode::Explicit),
        sender: Sender::Real(Real {
            action,
            settings: (engine.settings_source)().ok().unwrap(),
            permission: all(),
        }),
        mine: engine.new_cancel(),
    }
}

/// Runs one comment from "ready" to its end, as the queue does after its checks and its claim. `between`
/// changes the world after the checks of "ready" would have passed.
fn comment(world: &World, between: impl FnOnce(&World, &Ready)) -> (AnswerKind, String) {
    block_on(async {
        let engine = world.engine.clone();
        let ready = ready_for(world, crate::permission::Action::Comment).await;
        between(world, &ready);
        let kind =
            ChangeKind::Comment(CommentChange::from_text("101", "101", "Hello", None).unwrap());
        // Saved, then the one way to send (`send_saved`), as the queue does after its claim.
        let local = engine.new_local_id();
        let owner = crate::pending::Owner {
            local_id: &local,
            site: &ready.scope.site,
            account: &ready.scope.account,
        };
        let candidate = crate::pending::PendingChange::new(owner, kind).unwrap();
        let extra = Extra::default();
        let now = engine.now_secs();
        ready
            .scope
            .outbox
            .insert(&candidate, &extra, None, now)
            .unwrap();
        let answer = engine.send_saved(&ready, None, candidate, None).await;
        (answer.kind, answer.title)
    })
}

#[test]
fn a_permitted_change_is_saved_and_sent_once_to_the_network() {
    let world = world(Ok(Some(all())));
    let reached = not_sent_transport(false).title.to_owned();
    assert_eq!(comment(&world, |_, _| {}), (AnswerKind::NotSent, reached));
    assert_eq!(world.changes("101"), 1, "saved before it was sent");
}

#[test]
fn right_before_the_request_each_change_in_the_world_refuses_by_itself() {
    type Between = fn(&World, &Ready);
    let cases: [(&str, Between, Refusal); 9] = [
        (
            "the permission is gone",
            |w, _| *w.permission.lock().unwrap() = Ok(None),
            Refusal::NoPermission,
        ),
        (
            "the permission no longer names comments",
            |w, _| {
                let mut fewer = all();
                fewer.actions = vec![crate::permission::Action::Status];
                *w.permission.lock().unwrap() = Ok(Some(fewer));
            },
            Refusal::NotAllowed,
        ),
        (
            "another account is signed in",
            |w, _| w.answers.lock().unwrap().signed_in = Ok("acc-2".to_owned()),
            Refusal::OtherAccount,
        ),
        (
            "Jira does not say who",
            |w, _| w.answers.lock().unwrap().signed_in = Err(ApiError::BadReply),
            Refusal::AccountUnknown,
        ),
        (
            "the issue moved to another project",
            |w, _| {
                let moved = Project {
                    id: "11".to_owned(),
                    key: "OPS".to_owned(),
                };
                w.answers.lock().unwrap().project = Ok(moved);
            },
            Refusal::OtherProject,
        ),
        (
            "Jira does not say the project",
            |w, _| w.answers.lock().unwrap().project = Err(ApiError::Network),
            Refusal::ProjectUnknown,
        ),
        (
            "the saved issue is in another project now",
            |w, _| {
                w.engine
                    .store()
                    .write(|tx| {
                        tx.execute("UPDATE issues SET project_id = '11' WHERE id = '101'", [])?;
                        Ok(())
                    })
                    .unwrap();
            },
            Refusal::OtherProject,
        ),
        (
            "the change was stopped",
            |_, ready| ready.mine.cancel(),
            Refusal::Changed,
        ),
        (
            "the sign-in is paused",
            |w, _| w.engine.read_failed_effects(ApiError::Unauthorized),
            Refusal::Held,
        ),
    ];
    for (what, between, refusal) in cases {
        let world = world(Ok(Some(all())));
        let answer = comment(&world, between);
        assert_eq!(answer, (AnswerKind::NotSent, refused(refusal)), "{what}");
    }
}

#[test]
fn a_permission_that_the_screens_did_not_show_is_refused_once_and_then_shown() {
    let world = world(Ok(Some(all())));
    let badge = || world.engine.real_note().map(|note| note.badge);
    assert_eq!(badge().as_deref(), Some("Real changes: APP"));
    // Another process allows another project: the screens here still name APP.
    let mut other = all();
    other.project = Project {
        id: "11".to_owned(),
        key: "OPS".to_owned(),
    };
    *world.permission.lock().unwrap() = Ok(Some(other));
    let before = world.engine.writes().revision;
    let changed = (AnswerKind::NotSent, refused(Refusal::Changed));
    assert_eq!(world.label("201"), changed);
    assert_eq!(badge().as_deref(), Some("Real changes: OPS"));
    assert_ne!(
        world.engine.writes().revision,
        before,
        "the screens are told"
    );
    assert_eq!(world.changes("201"), 0);
    // Now the screens name it: the same change is queued.
    assert_eq!(world.label("201").0, AnswerKind::Queued);
    world.engine.stop();
    world.engine.join_all();
}

#[test]
fn a_change_keeps_the_permission_that_it_began_with() {
    let world = world(Ok(Some(all())));
    let answer = comment(&world, |w, _| {
        // It still allows comments, and another change already showed it.
        let mut fewer = all();
        fewer.actions = vec![crate::permission::Action::Comment];
        *w.permission.lock().unwrap() = Ok(Some(fewer.clone()));
        w.engine.remember_permission(Some(fewer));
    });
    assert_eq!(answer, (AnswerKind::NotSent, refused(Refusal::Changed)));
}

#[test]
fn an_unreadable_permission_right_before_the_request_sends_nothing() {
    let world = world(Ok(Some(all())));
    let answer = comment(&world, |w, _| {
        *w.permission.lock().unwrap() = Err(file::Failure::Format);
    });
    let title = say::permission_unreadable().title.to_owned();
    assert_eq!(answer, (AnswerKind::NotSent, title));
}

mod moves;
mod queue;
