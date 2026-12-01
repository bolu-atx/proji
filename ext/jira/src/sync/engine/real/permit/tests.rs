//! Story 8.6: each part of the check refuses when it is the only one that should, and a permit allows
//! one request only. In unit tests no client resolves a name (`api/no_names.rs`), and the sites
//! here are names: nothing can leave this Mac.

use super::super::place::MoveFacts;
use super::*;
use crate::api::{ApiError, Client, Timeouts};
use crate::boards::{Sprint, SprintState};
use crate::endpoint::Endpoint;
use crate::pending::Place;
use crate::pending::moves::PlaceList;
use crate::permission::{ACTIONS, Action};
use crate::secret::Secret;
use crate::store::name;
use crate::writes::{WriteClient, WriteOutcome};

const SITE: &str = "https://proji-test.invalid";
const ME: &str = "acc-1";

fn permission() -> Permission {
    Permission {
        site: SITE.to_owned(),
        account_id: ME.to_owned(),
        project: project("10", "APP"),
        actions: ACTIONS.to_vec(),
    }
}

fn project(id: &str, key: &str) -> Project {
    Project {
        id: id.to_owned(),
        key: key.to_owned(),
    }
}

fn endpoint(site: &str, api_base: Option<&str>) -> Endpoint {
    crate::endpoint::resolve(site, api_base).unwrap()
}

/// Everything that a check looks at, all of it right. A test changes one part.
struct World {
    permission: Option<Permission>,
    endpoint: Endpoint,
    db_name: String,
    account: String,
    saved: Option<Project>,
    action: Action,
    signed_in: Option<String>,
    jira: Option<Project>,
    held: bool,
    unchanged: bool,
    /// From, to and what Jira said, for a move on board 7.
    moved: Option<(Place, Place, Option<MoveFacts>)>,
}

fn sprint(id: u64) -> Sprint {
    Sprint {
        id,
        name: format!("Sprint {id}"),
        state: SprintState::Future,
        start: None,
        end: None,
        complete: None,
        origin_board_id: Some(7),
        goal: None,
    }
}

fn list(place: Place, ids: &[&str]) -> PlaceList {
    PlaceList {
        place,
        issues: ids.iter().map(|id| (*id).to_owned()).collect(),
    }
}

/// Board 7 of the project, with sprints 5 and 6. Issue 101 is in the backlog.
fn facts() -> MoveFacts {
    MoveFacts {
        location: Some(project("10", "APP")),
        projects: vec![project("10", "APP")],
        sprints: vec![sprint(5), sprint(6)],
        lists: vec![
            list(Place::Backlog, &["100", "101"]),
            list(Place::Sprint(5), &["102"]),
            list(Place::Sprint(6), &[]),
        ],
    }
}

impl World {
    /// A move of issue 101 from the backlog to sprint 5.
    fn moving() -> Self {
        World {
            action: Action::Move,
            moved: Some((Place::Backlog, Place::Sprint(5), Some(facts()))),
            ..World::right()
        }
    }

    fn facts(&mut self) -> &mut MoveFacts {
        self.moved.as_mut().unwrap().2.as_mut().unwrap()
    }

    fn right() -> Self {
        World {
            permission: Some(permission()),
            endpoint: endpoint(SITE, None),
            db_name: name::file_name(SITE, None),
            account: ME.to_owned(),
            saved: Some(project("10", "APP")),
            action: Action::Comment,
            signed_in: Some(ME.to_owned()),
            jira: Some(project("10", "APP")),
            held: false,
            unchanged: true,
            moved: None,
        }
    }

    fn grant(&self, issue: &str) -> Result<Permit, Refusal> {
        let here = Here {
            endpoint: &self.endpoint,
            db_name: &self.db_name,
            account: &self.account,
            saved_project: self.saved.as_ref(),
            action: self.action,
        };
        let now = Now {
            signed_in: self.signed_in.as_deref(),
            jira_project: self.jira.as_ref(),
            held: self.held,
            unchanged: self.unchanged,
            moved: self.moved.as_ref().map(|(from, to, facts)| MoveNow {
                board: 7,
                from: *from,
                to: *to,
                facts: facts.as_ref(),
            }),
        };
        grant(self.permission.as_ref(), &here, &now, issue)
    }
}

#[test]
fn everything_right_gives_a_permit_for_exactly_one_request_of_each_action() {
    for (action, method, path) in [
        (
            Action::Status,
            Method::POST,
            "/rest/api/3/issue/101/transitions",
        ),
        (
            Action::Assignee,
            Method::PUT,
            "/rest/api/3/issue/101/assignee",
        ),
        (
            Action::Comment,
            Method::POST,
            "/rest/api/3/issue/101/comment",
        ),
        (Action::Labels, Method::PUT, "/rest/api/3/issue/101"),
    ] {
        let mut world = World::right();
        world.action = action;
        let permit = world.grant("101").unwrap();
        let address = format!("{SITE}{path}");
        assert!(permit.allows(&method, &address, None), "{action:?}");
        for other in [Method::GET, Method::POST, Method::PUT, Method::DELETE] {
            if other != method {
                assert!(!permit.allows(&other, &address, None), "{action:?} {other}");
            }
        }
        for wrong in [
            format!("{SITE}{path}/"),
            format!("{SITE}{path}?notifyUsers=false"),
            format!("{SITE}/rest/api/3/issue/102"),
            format!("{SITE}/rest/agile/1.0/issue/rank"),
            format!("https://other.invalid{path}"),
            format!("http://proji-test.invalid{path}"),
        ] {
            assert!(!permit.allows(&method, &wrong, None), "{action:?} {wrong}");
        }
    }
}

#[test]
fn a_move_gets_a_permit_for_one_issue_one_address_and_one_body() {
    let body = "{\"issues\":[\"101\"]}";
    let mut back = World::moving();
    back.moved = Some((Place::Sprint(5), Place::Backlog, Some(facts())));
    back.facts().lists[0].issues = vec!["100".to_owned()];
    back.facts().lists[1].issues = vec!["101".to_owned()];
    for (world, path) in [
        (World::moving(), "/rest/agile/1.0/sprint/5/issue"),
        (back, "/rest/agile/1.0/backlog/7/issue"),
    ] {
        let permit = world.grant("101").unwrap();
        assert!(permit.is_move());
        let address = format!("{SITE}{path}");
        assert!(permit.allows(&Method::POST, &address, Some(body)), "{path}");
        for other in other_bodies() {
            let other = other.map(|value| value.to_string());
            assert!(!permit.allows(&Method::POST, &address, other.as_deref()));
        }
        for wrong in [
            "/rest/agile/1.0/sprint/6/issue",
            "/rest/agile/1.0/backlog/8/issue",
            "/rest/agile/1.0/backlog/issue",
            "/rest/agile/1.0/board/7/issue",
            "/rest/agile/1.0/issue/rank",
        ] {
            let wrong = format!("{SITE}{wrong}");
            assert!(!permit.allows(&Method::POST, &wrong, Some(body)), "{wrong}");
            assert!(!permit.allows(&Method::PUT, &wrong, Some(body)), "{wrong}");
        }
    }
}

#[test]
fn each_part_of_a_move_refuses_by_itself() {
    type Change = fn(&mut World);
    let cases: [(&str, Change, Refusal); 23] = [
        ("no move", |w| w.moved = None, Refusal::BoardUnknown),
        (
            "a read failed",
            |w| w.moved.as_mut().unwrap().2 = None,
            Refusal::BoardUnknown,
        ),
        (
            "another action",
            |w| w.action = Action::Status,
            Refusal::BadIssue,
        ),
        (
            "moves are not listed",
            |w| {
                w.permission
                    .as_mut()
                    .unwrap()
                    .actions
                    .retain(|one| *one != Action::Move)
            },
            Refusal::NotAllowed,
        ),
        (
            "the issue is in another project",
            |w| w.jira = Some(project("11", "OPS")),
            Refusal::OtherProject,
        ),
        ("a hold", |w| w.held = true, Refusal::Held),
        (
            "a change of the settings",
            |w| w.unchanged = false,
            Refusal::Changed,
        ),
        (
            "the board names no project",
            |w| w.facts().location = None,
            Refusal::OtherBoard,
        ),
        (
            "the board names another project",
            |w| w.facts().location = Some(project("11", "OPS")),
            Refusal::OtherBoard,
        ),
        (
            "the board lists no project",
            |w| w.facts().projects.clear(),
            Refusal::OtherBoard,
        ),
        (
            "the board lists two projects",
            |w| w.facts().projects.push(project("11", "OPS")),
            Refusal::OtherBoard,
        ),
        (
            "the board lists another project",
            |w| w.facts().projects = vec![project("10", "OPS")],
            Refusal::OtherBoard,
        ),
        (
            "the same place",
            |w| w.moved.as_mut().unwrap().1 = Place::Backlog,
            Refusal::BadIssue,
        ),
        (
            "a target that is not listed",
            |w| w.moved.as_mut().unwrap().1 = Place::Sprint(9),
            Refusal::BadTarget,
        ),
        (
            "a closed target",
            |w| w.facts().sprints[0].state = SprintState::Closed,
            Refusal::BadTarget,
        ),
        (
            "a target in a state that is not known",
            |w| w.facts().sprints[0].state = SprintState::Unknown("odd".to_owned()),
            Refusal::BadTarget,
        ),
        (
            "a target of another board",
            |w| w.facts().sprints[0].origin_board_id = Some(8),
            Refusal::BadTarget,
        ),
        (
            "a target of no known board",
            |w| w.facts().sprints[0].origin_board_id = None,
            Refusal::BadTarget,
        ),
        (
            "the issue left its place",
            |w| w.facts().lists[0].issues.clear(),
            Refusal::NotThere,
        ),
        (
            "the issue is also in another sprint",
            |w| w.facts().lists[2].issues.push("101".to_owned()),
            Refusal::NotThere,
        ),
        (
            "the issue is in the target already",
            |w| w.facts().lists[1].issues.push("101".to_owned()),
            Refusal::NotThere,
        ),
        (
            "a list is missing",
            |w| drop(w.facts().lists.pop()),
            Refusal::BoardUnknown,
        ),
        (
            "a place has two lists",
            |w| w.facts().lists.push(list(Place::Sprint(6), &[])),
            Refusal::BoardUnknown,
        ),
    ];
    assert!(World::moving().grant("101").is_ok());
    for (what, change, refusal) in cases {
        let mut world = World::moving();
        change(&mut world);
        assert_eq!(world.grant("101"), Err(refusal), "{what}");
    }
    // From a sprint that is closed now, with lists that still name the issue there.
    let mut closed = World::moving();
    closed.moved = Some((Place::Sprint(6), Place::Sprint(5), Some(facts())));
    closed.facts().lists[0].issues.clear();
    closed.facts().lists[2].issues = vec!["101".to_owned()];
    assert!(closed.grant("101").is_ok());
    closed.facts().sprints[1].state = SprintState::Closed;
    assert_eq!(closed.grant("101"), Err(Refusal::NotThere));
    for bad in ["", "APP-1", "101\"", "101,102"] {
        assert_eq!(World::moving().grant(bad), Err(Refusal::BadIssue), "{bad}");
    }
}

#[test]
fn a_write_client_with_a_move_permit_sends_only_that_move_once() {
    use crate::writes::RankTo;
    let writer =
        || WriteClient::with_permit(&client(SITE), World::moving().grant("101").unwrap()).unwrap();
    let one = ["101".to_owned()];
    let two = ["101".to_owned(), "102".to_owned()];
    let none = RankTo::default();
    let refused = |result: &crate::writes::WriteResult| {
        result.outcome == WriteOutcome::NotSent
            && ["Not allowed", "Not a test server"].contains(&result.title)
    };
    block_on(async {
        let kept = writer();
        // None of these uses the permit up.
        assert!(refused(&kept.move_to_sprint(&two, "5", &none).await));
        for rank in [
            RankTo {
                before: Some("100".to_owned()),
                ..RankTo::default()
            },
            RankTo {
                after: Some("100".to_owned()),
                ..RankTo::default()
            },
            RankTo {
                field: Some("10019".to_owned()),
                ..RankTo::default()
            },
        ] {
            assert!(
                refused(&kept.move_to_sprint(&one, "5", &rank).await),
                "{rank:?}"
            );
            assert!(refused(
                &kept.move_to_backlog_board(&one, "7", &rank).await.result
            ));
            assert!(refused(&kept.rank_issues(&one, &rank).await.result));
        }
        assert!(refused(&kept.move_to_backlog(&one).await));
        assert!(refused(&kept.move_to_board(&one, "7", &none).await.result));
        // The right one gets as far as the network, which no unit test has. Then the permit is used up.
        let sent = kept.move_to_sprint(&one, "5", &none).await;
        assert!(
            sent.outcome == WriteOutcome::NotSent && !refused(&sent),
            "{sent:?}"
        );
        assert!(refused(&kept.move_to_sprint(&one, "5", &none).await));
    });
    // Another issue, sprint, place or change is refused by the sender itself: no connection is tried.
    let held = crate::writes::outcome::not_sent_transport(true).title;
    let other = ["102".to_owned()];
    block_on(async {
        assert_eq!(
            writer().move_to_sprint(&other, "5", &none).await.title,
            held
        );
        assert_eq!(writer().move_to_sprint(&one, "6", &none).await.title, held);
        let backlog = writer().move_to_backlog_board(&one, "7", &none).await;
        assert_eq!(backlog.result.title, held);
        assert_eq!(writer().add_comment("101", "Hello").await.title, held);
    });
}

/// A permit for a request whose address does not name the issue (story 8.9).
fn with_body(body: &serde_json::Value) -> Permit {
    Permit {
        method: Method::POST,
        address: format!("{SITE}/rest/agile/1.0/sprint/5/issue"),
        body: Some(body.to_string()),
    }
}

/// Bodies that a permit to move only issue 101 must never allow.
fn other_bodies() -> Vec<Option<serde_json::Value>> {
    use serde_json::json;
    vec![
        None,
        Some(json!({})),
        Some(json!({"issues": []})),
        Some(json!({"issues": ["102"]})),
        Some(json!({"issues": ["101", "102"]})),
        Some(json!({"issues": ["101", "101"]})),
        Some(json!({"issues": [101]})),
        Some(json!({"issues": ["101"], "rankBeforeIssue": "102"})),
        Some(json!({"issues": ["101"], "rankAfterIssue": "102"})),
        Some(json!({"issues": ["101"], "rankCustomFieldId": 10019})),
    ]
}

#[test]
fn a_permit_with_a_body_allows_only_exactly_that_text() {
    let body = serde_json::json!({"issues": ["101"]});
    let permit = with_body(&body);
    let address = format!("{SITE}/rest/agile/1.0/sprint/5/issue");
    let text = body.to_string();
    assert!(permit.allows(&Method::POST, &address, Some(&text)));
    for other in other_bodies() {
        let other = other.map(|value| value.to_string());
        assert!(
            !permit.allows(&Method::POST, &address, other.as_deref()),
            "{other:?}"
        );
    }
    // The same JSON with other text is another body.
    assert!(!permit.allows(&Method::POST, &address, Some("{\"issues\": [\"101\"]}")));
    // The right body does not make up for another address or method.
    let other_sprint = format!("{SITE}/rest/agile/1.0/sprint/6/issue");
    assert!(!permit.allows(&Method::POST, &other_sprint, Some(&text)));
    assert!(!permit.allows(&Method::PUT, &address, Some(&text)));
}

#[test]
fn send_once_compares_the_body_that_it_sends() {
    let path = "/rest/agile/1.0/sprint/5/issue";
    let right = serde_json::json!({"issues": ["101"]});
    let client = Client::new(
        endpoint(SITE, None),
        "tester@example.com".to_owned(),
        Secret::new("test-token".to_owned()),
        Timeouts::default(),
    )
    .unwrap();
    let send = |body: Option<&serde_json::Value>| {
        let permit = Some(with_body(&right));
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(client.send_once(Method::POST, path, body, permit))
            .unwrap_err()
    };
    for other in other_bodies() {
        let failed = send(other.as_ref());
        assert_eq!(failed.error, ApiError::Held, "{other:?}");
        assert!(!failed.is_connect, "{other:?}");
    }
    // The right body goes as far as the network, which no unit test has.
    let failed = send(Some(&right));
    assert!(failed.is_connect, "{:?}", failed.error);
}

#[test]
fn each_part_refuses_by_itself() {
    type Change = fn(&mut World);
    let cases: [(&str, Change, Refusal); 22] = [
        (
            "a local endpoint",
            |w| w.endpoint = endpoint(SITE, Some("http://127.0.0.1:9")),
            Refusal::NotReal,
        ),
        (
            "test data",
            |w| w.db_name = name::file_name(SITE, Some("http://127.0.0.1:9")),
            Refusal::NotReal,
        ),
        (
            "no permission",
            |w| w.permission = None,
            Refusal::NoPermission,
        ),
        (
            "no actions",
            |w| w.permission.as_mut().unwrap().actions.clear(),
            Refusal::NoPermission,
        ),
        (
            "a bad project ID",
            |w| w.permission.as_mut().unwrap().project.id = "APP".to_owned(),
            Refusal::NoPermission,
        ),
        (
            "another site in the permission",
            |w| w.permission.as_mut().unwrap().site = "https://other.invalid".to_owned(),
            Refusal::OtherSite,
        ),
        (
            "another endpoint",
            |w| w.endpoint = endpoint("https://other.invalid", None),
            Refusal::OtherSite,
        ),
        (
            "saved issues of another site",
            |w| w.db_name = name::file_name("https://other.invalid", None),
            Refusal::OtherSite,
        ),
        (
            "saved issues of another account",
            |w| w.account = "acc-2".to_owned(),
            Refusal::OtherAccount,
        ),
        (
            "no saved project",
            |w| w.saved = None,
            Refusal::ProjectUnknown,
        ),
        (
            "another saved project ID",
            |w| w.saved = Some(project("11", "APP")),
            Refusal::OtherProject,
        ),
        (
            "another saved project key",
            |w| w.saved = Some(project("10", "OPS")),
            Refusal::OtherProject,
        ),
        (
            "an action that is not listed",
            |w| w.permission.as_mut().unwrap().actions = vec![Action::Status],
            Refusal::NotAllowed,
        ),
        (
            "nobody signed in",
            |w| w.signed_in = None,
            Refusal::AccountUnknown,
        ),
        (
            "another account signed in",
            |w| w.signed_in = Some("acc-2".to_owned()),
            Refusal::OtherAccount,
        ),
        (
            "Jira says no project",
            |w| w.jira = None,
            Refusal::ProjectUnknown,
        ),
        (
            "the issue moved",
            |w| w.jira = Some(project("11", "OPS")),
            Refusal::OtherProject,
        ),
        (
            "the key moved only",
            |w| w.jira = Some(project("10", "OPS")),
            Refusal::OtherProject,
        ),
        ("a hold", |w| w.held = true, Refusal::Held),
        (
            "a change of the settings",
            |w| w.unchanged = false,
            Refusal::Changed,
        ),
        (
            "an empty account",
            |w| w.permission.as_mut().unwrap().account_id.clear(),
            Refusal::NoPermission,
        ),
        (
            "a site with a path",
            |w| w.permission.as_mut().unwrap().site = format!("{SITE}/jira"),
            Refusal::NoPermission,
        ),
    ];
    assert!(World::right().grant("101").is_ok());
    for (what, change, refusal) in cases {
        let mut world = World::right();
        change(&mut world);
        assert_eq!(world.grant("101"), Err(refusal), "{what}");
    }
    for bad in ["", "APP-1", "101/comment", "101?x=1", "../myself"] {
        assert_eq!(World::right().grant(bad), Err(Refusal::BadIssue), "{bad}");
    }
}

fn client(site: &str) -> Client {
    Client::new(
        endpoint(site, None),
        "tester@example.com".to_owned(),
        Secret::new("test-token".to_owned()),
        Timeouts::default(),
    )
    .unwrap()
}

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(future)
}

/// What `send_once` does with a request to the made-up site: refused before the network, or tried
/// (in unit tests no name resolves, so the connection fails).
fn sent(method: Method, path: &str, permit: Option<Permit>) -> (ApiError, bool) {
    let failed = block_on(client(SITE).send_once(method, path, None, permit)).unwrap_err();
    (failed.error, failed.is_connect)
}

#[test]
fn the_sender_takes_a_real_address_only_with_the_permit_for_that_request() {
    let permit = || World::right().grant("101").unwrap();
    let comment = "/rest/api/3/issue/101/comment";
    let held = (ApiError::Held, false);
    assert_eq!(sent(Method::POST, comment, None), held);
    assert_eq!(sent(Method::PUT, comment, Some(permit())), held);
    assert_eq!(
        sent(
            Method::POST,
            "/rest/api/3/issue/102/comment",
            Some(permit())
        ),
        held
    );
    assert_eq!(
        sent(Method::PUT, "/rest/agile/1.0/issue/rank", Some(permit())),
        held
    );
    // Only the right one gets as far as the network.
    assert_eq!(
        sent(Method::POST, comment, Some(permit())),
        (ApiError::Network, true)
    );
}

#[test]
fn a_post_that_is_not_one_of_the_two_reads_is_never_sent() {
    for path in [
        "/rest/api/3/issue/101/comment",
        "/rest/api/3/issue/101/transitions",
        "/rest/agile/1.0/backlog/issue",
        "/rest/api/3/search/jql?x=1",
    ] {
        let refused = block_on(client(SITE).post(path, &serde_json::json!({})));
        assert_eq!(refused.unwrap_err(), ApiError::Held, "{path}");
    }
    let read = block_on(client(SITE).post(crate::api::POST_READS[0], &serde_json::json!({})));
    assert_eq!(read.unwrap_err(), ApiError::Network);
}

#[test]
fn a_permitted_write_client_sends_its_one_change_once_and_never_a_move() {
    assert!(WriteClient::for_test_server(&client(SITE)).is_none());
    let local = Client::new(
        endpoint(SITE, Some("http://127.0.0.1:9")),
        "tester@example.com".to_owned(),
        Secret::new("test-token".to_owned()),
        Timeouts::default(),
    )
    .unwrap();
    let permit = || World::right().grant("101").unwrap();
    assert!(WriteClient::with_permit(&local, permit()).is_none());
    let writer = WriteClient::with_permit(&client(SITE), permit()).unwrap();
    let ids = ["101".to_owned()];
    let rank = crate::writes::RankTo {
        before: None,
        after: None,
        field: None,
    };
    // A permit for a comment counts for nothing in a move or a rank, and is not used up by them.
    block_on(async {
        let moved = writer.move_to_sprint(&ids, "7", &rank).await;
        assert_eq!(moved.title, "Not a test server");
        assert_eq!(
            writer.move_to_backlog(&ids).await.title,
            "Not a test server"
        );
        let board = writer.move_to_backlog_board(&ids, "7", &rank).await;
        assert_eq!(board.result.title, "Not a test server");
        let onto = writer.move_to_board(&ids, "7", &rank).await;
        assert_eq!(onto.result.title, "Not a test server");
        let ranked = writer.rank_issues(&ids, &rank).await;
        assert_eq!(ranked.result.title, "Not a test server");
        // The comment goes as far as the network: proved by a failed connection, not a refusal.
        let first = writer.add_comment(ids[0].as_str(), "Hello").await;
        assert_eq!(first.outcome, WriteOutcome::NotSent);
        assert_ne!(first.title, "Not allowed");
        // The permit is used up.
        let second = writer.add_comment(ids[0].as_str(), "Hello").await;
        assert_eq!(second.title, "Not allowed");
    });
    // A permit for one action does not carry another.
    let writer = WriteClient::with_permit(&client(SITE), permit()).unwrap();
    let assigned = block_on(writer.assign_issue("101", None));
    let held = block_on(
        WriteClient::with_permit(&client(SITE), permit())
            .unwrap()
            .add_comment("102", "Hello"),
    );
    assert_eq!(assigned.outcome, WriteOutcome::NotSent);
    assert_eq!(held.outcome, WriteOutcome::NotSent);
}
