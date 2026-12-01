//! Boards, sprints and board issues against a scripted server. None contacts a
//! real site: every test uses its own local server and fake data.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use jira::api::{ApiError, Client, Timeouts};
use jira::boards::issues::{Estimate, IssueList};
use jira::boards::{
    Availability, BoardConfig, BoardList, BoardType, ClosedSprints, ConstraintType, EstimationType,
    SprintList, SprintState,
};
use jira::endpoint::resolve;
use jira::secret::Secret;
use serde_json::{Value, json};

use common::{EMAIL, FAKE_TOKEN, Reply, Server, assert_clean, block_on};

fn client_for(server: &Server) -> Client {
    let endpoint = resolve("https://example.atlassian.net", Some(&server.base())).unwrap();
    let timeouts = Timeouts {
        connect: Duration::from_secs(2),
        total: Duration::from_secs(5),
    };
    let token = Secret::new(FAKE_TOKEN.to_owned());
    Client::new(endpoint, EMAIL.to_owned(), token, timeouts).unwrap()
}

/// Unwraps an available answer, or fails the test with what it was.
fn avail<T: std::fmt::Debug>(result: Availability<T>) -> T {
    match result {
        Availability::Available(value) => value,
        other => panic!("not available: {other:?}"),
    }
}

/// True if the answer failed with a bad reply.
fn is_bad<T: std::fmt::Debug>(result: Availability<T>) -> bool {
    matches!(result, Availability::Failed(ApiError::BadReply))
}

/// True if the answer failed with this status.
fn is_status<T: std::fmt::Debug>(result: Availability<T>, status: u16) -> bool {
    matches!(result, Availability::Failed(ApiError::Status(got)) if got == status)
}

/// The shape of an answer, for status mapping checks.
fn shape_of<T: std::fmt::Debug>(result: Availability<T>) -> &'static str {
    match result {
        Availability::Available(_) => "available",
        Availability::NotPermitted => "not-permitted",
        Availability::NotAvailable => "not-available",
        Availability::Failed(_) => "failed",
    }
}

/// The reply with the value at `pointer` replaced.
fn poke(mut reply: Value, pointer: &str, value: Value) -> Value {
    *reply.pointer_mut(pointer).unwrap() = value;
    reply
}

/// The reply with the object entry at `pointer` removed.
fn unplug(mut reply: Value, pointer: &str) -> Value {
    let (parent, key) = pointer.rsplit_once('/').unwrap();
    reply
        .pointer_mut(parent)
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove(key);
    reply
}

/// Serves each reply in request order (page order, in every paging test).
/// Tests assert the request count, so an unexpected request panics here.
fn script_server(replies: Vec<String>) -> Server {
    let at = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    Server::start(move |_| {
        let n = at.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Reply::ok(&replies[n])
    })
}

/// Serves one broken reply and fails the test unless the call rejects it.
fn assert_bad<T: std::fmt::Debug>(
    name: &str,
    reply: Value,
    call: impl Fn(&Client) -> Availability<T>,
) {
    let server = script_server(vec![reply.to_string()]);
    assert!(is_bad(call(&client_for(&server))), "{name}");
}

/// One agile page holding one entry.
fn agile_body(entry: Value) -> Value {
    json!({"values": [entry], "isLast": true, "total": 1})
}

fn board(id: u64, kind: &str) -> Value {
    json!({"id": id, "name": format!("Board {id}"), "type": kind,
        "location": {"projectId": 100, "projectKey": "APP", "projectName": "App"}})
}

fn agile_page(values: Vec<Value>, last: Option<bool>, total: Option<u64>) -> String {
    let mut page = json!({"values": values});
    if let Some(done) = last {
        page["isLast"] = json!(done);
    }
    if let Some(count) = total {
        page["total"] = json!(count);
    }
    page.to_string()
}

#[test]
fn boards_request_query_order_and_repeats() {
    let dup = poke(board(2, "scrum"), "/type", json!("kanban"));
    let team = json!({"id": 3, "name": "T", "type": "team"});
    let user_board =
        json!({"id": 4, "name": "U", "type": "scrum", "location": {"userAccountId": "u"}});
    let pages = vec![
        agile_page(
            vec![board(1, "scrum"), board(2, "scrum")],
            Some(false),
            Some(5),
        ),
        agile_page(vec![dup, team, user_board], Some(true), Some(5)),
    ];
    let server = script_server(pages);
    let boards: BoardList = avail(block_on(client_for(&server).boards_for_project("APP")));
    assert_eq!(server.requests()[0].method, "GET");
    assert_eq!(
        server.requests()[0].path,
        "/rest/agile/1.0/board?projectKeyOrId=APP&startAt=0&maxResults=50"
    );
    assert_eq!(server.requests().len(), 2);
    assert!(server.requests()[1].path.contains("startAt=2"));
    let ids: Vec<u64> = boards.boards.iter().map(|board| board.id).collect();
    assert_eq!(ids, [1, 2, 3, 4]);
    assert_eq!(boards.boards[1].kind, BoardType::Scrum);
    assert_eq!(boards.boards[2].kind, BoardType::Other("team".into()));
    assert_eq!(
        boards.boards[0].project.as_ref().unwrap().key.as_deref(),
        Some("APP")
    );
    assert!(boards.boards[3].project.is_none());
    assert!(boards.moved);
    let server = script_server(vec![agile_page(vec![], Some(true), Some(0))]);
    let empty: BoardList = avail(block_on(client_for(&server).boards_for_project("A&B C")));
    assert!(empty.boards.is_empty());
    assert!(
        server.requests()[0]
            .path
            .starts_with("/rest/agile/1.0/board?projectKeyOrId=A%26B%20C&")
    );
}

#[test]
fn boards_paging_follows_total_and_is_last() {
    let server = script_server(vec![agile_page(vec![board(1, "scrum")], None, Some(1))]);
    let boards: BoardList = avail(block_on(client_for(&server).boards_for_project("APP")));
    assert_eq!(boards.boards.len(), 1);
    assert_eq!(server.requests().len(), 1);
    // Pages serve in request order: the full first page, one more issue, then the empty end.
    let mut pages = vec![String::new(); 3];
    let all: Vec<Value> = (1..=50).map(|id| board(id, "scrum")).collect();
    pages[0] = json!({"values": all}).to_string();
    pages[1] = json!({"values": [board(51, "scrum")]}).to_string();
    pages[2] = r#"{"values": []}"#.to_string();
    let server = script_server(pages);
    let boards: BoardList = avail(block_on(client_for(&server).boards_for_project("APP")));
    assert_eq!(boards.boards.len(), 51);
    assert_eq!(server.requests().len(), 3);
    let server = script_server(vec![agile_page(vec![], Some(false), Some(5))]);
    assert!(is_bad(block_on(
        client_for(&server).boards_for_project("APP")
    )));
}

#[test]
fn agile_failure_on_page_two_fails_the_whole_list() {
    let board_page = agile_page(vec![board(1, "scrum")], Some(false), Some(2));
    let sprint_page = agile_page(vec![sprint(1, "closed")], Some(false), Some(2));
    // A real 500 on the second page of each list: odd requests fail, even ones serve a page.
    let pages = [board_page, sprint_page.clone(), sprint_page];
    let at = Arc::new(AtomicUsize::new(0));
    let server = Server::start(move |_| {
        let n = at.fetch_add(1, Ordering::SeqCst);
        if n.is_multiple_of(2) {
            Reply::ok(&pages[n / 2])
        } else {
            Reply::json(500, "{}")
        }
    });
    let client = client_for(&server);
    assert!(
        is_status(block_on(client.boards_for_project("APP")), 500),
        "boards"
    );
    assert!(
        is_status(block_on(client.open_sprints(7)), 500),
        "open sprints"
    );
    assert!(
        is_status(block_on(client.closed_sprints(7, 10)), 500),
        "closed sprints"
    );
}

#[test]
fn boards_fields_missing_null_or_broken_fail() {
    let call = |client: &Client| block_on(client.boards_for_project("APP"));
    let no_id = agile_body(unplug(board(1, "scrum"), "/id"));
    let null_name = agile_body(poke(board(1, "scrum"), "/name", Value::Null));
    let bad_type = agile_body(poke(board(1, "scrum"), "/type", json!(5)));
    let no_type = agile_body(unplug(board(1, "scrum"), "/type"));
    let bad_location = agile_body(poke(board(1, "scrum"), "/location", json!("x")));
    let bad_project = agile_body(poke(board(1, "scrum"), "/location/projectId", json!("x")));
    assert_bad("no id", no_id, call);
    assert_bad("null name", null_name, call);
    assert_bad("bad type", bad_type, call);
    assert_bad("no type", no_type, call);
    assert_bad("bad location", bad_location, call);
    assert_bad("bad project", bad_project, call);
}

fn config() -> Value {
    json!({
        "id": 7, "name": "Board",
        "columnConfig": {"constraintType": "issueCount", "columns": [
            {"name": "To Do", "statuses": [{"id": "1"}, {"id": "4"}]},
            {"name": "Doing", "min": 1, "max": 4, "statuses": [{"id": "3"}]},
            {"name": "Done", "statuses": [{"id": "5"}]}
        ]},
        "estimation": {"type": "field",
            "field": {"fieldId": "customfield_10002", "displayName": "Story points"}},
        "ranking": {"rankCustomFieldId": 10020}
    })
}

#[test]
fn config_request_path_and_every_field() {
    let server = script_server(vec![config().to_string()]);
    let got: BoardConfig = avail(block_on(client_for(&server).board_configuration(7)));
    assert_eq!(
        server.requests()[0].path,
        "/rest/agile/1.0/board/7/configuration"
    );
    assert_eq!((got.id, got.name.as_str()), (7, "Board"));
    assert_eq!(got.columns.len(), 3);
    assert_eq!(got.columns[0].status_ids, ["1", "4"]);
    assert_eq!((got.columns[1].min, got.columns[1].max), (Some(1), Some(4)));
    assert_eq!(got.columns[2].status_ids, ["5"]);
    assert!(matches!(got.constraint, Some(ConstraintType::IssueCount)));
    assert!(matches!(got.estimation.kind, EstimationType::Field));
    assert_eq!(
        got.estimation.field_id.as_deref(),
        Some("customfield_10002")
    );
    assert_eq!(got.estimation.field_name.as_deref(), Some("Story points"));
    assert_eq!(got.ranking_field_id, Some(10020));
}

#[test]
fn config_lenient_shapes_are_kept() {
    let mut reply = unplug(config(), "/columnConfig/columns/0/statuses");
    reply["columnConfig"]["columns"][1]["statuses"] = Value::Null;
    reply["columnConfig"]["constraintType"] = json!("countSubs");
    reply["estimation"]["type"] = json!("tshirt");
    let server = script_server(vec![reply.to_string()]);
    let got: BoardConfig = avail(block_on(client_for(&server).board_configuration(7)));
    assert_eq!(got.columns.len(), 3);
    assert!(got.columns[0].status_ids.is_empty());
    assert!(got.columns[1].status_ids.is_empty());
    assert!(matches!(got.constraint, Some(ConstraintType::Other(_))));
    assert!(matches!(got.estimation.kind, EstimationType::Other(_)));
    let bare = json!({"id": 7, "name": "B", "columnConfig": {"columns": []}});
    for estimation in [json!({"type": "none"}), Value::Null] {
        // `poke` cannot add a missing entry, so the key is set directly.
        let mut reply = bare.clone();
        reply["estimation"] = estimation;
        let server = script_server(vec![reply.to_string()]);
        let got: BoardConfig = avail(block_on(client_for(&server).board_configuration(7)));
        assert!(matches!(got.estimation.kind, EstimationType::None));
        assert!(got.estimation.field_id.is_none());
    }
}

#[test]
fn config_broken_values_fail() {
    let good = config();
    let no_field = poke(good.clone(), "/estimation", json!({"type": "field"}));
    let bad_min = poke(good.clone(), "/columnConfig/columns/1/min", json!("x"));
    let bad_status = poke(
        good.clone(),
        "/columnConfig/columns/0/statuses",
        json!([{"id": 1}]),
    );
    let bad_name = poke(good.clone(), "/columnConfig/columns/0/name", json!(5));
    let bad_field = poke(good.clone(), "/estimation/field/fieldId", json!(7));
    let bad_ranking = poke(good.clone(), "/ranking/rankCustomFieldId", json!("x"));
    let bad_type = poke(good.clone(), "/estimation/type", json!(5));
    let call = |client: &Client| block_on(client.board_configuration(7));
    assert_bad("no field", no_field, call);
    assert_bad("bad min", bad_min, call);
    assert_bad("bad status", bad_status, call);
    assert_bad("bad column name", bad_name, call);
    assert_bad("bad field id", bad_field, call);
    assert_bad("bad ranking", bad_ranking, call);
    assert_bad("bad est type", bad_type, call);
}

fn sprint(id: u64, state: &str) -> Value {
    json!({"id": id, "name": format!("Sprint {id}"), "state": state,
        "startDate": "2015-04-11T15:22:00.000+10:00",
        "endDate": "2015-04-20T01:22:00.000+10:00",
        "completeDate": "2015-04-20T11:04:00.000+10:00",
        "originBoardId": 7, "goal": "ship it"})
}

#[test]
fn open_sprints_request_states_and_convert_dates_to_utc() {
    let sprints = vec![
        sprint(1, "active"),
        sprint(2, "future"),
        sprint(3, "archived"),
    ];
    let server = script_server(vec![agile_page(sprints, Some(true), Some(3))]);
    let sprints: SprintList = avail(block_on(client_for(&server).open_sprints(7)));
    assert_eq!(
        server.requests()[0].path,
        "/rest/agile/1.0/board/7/sprint?state=active%2Cfuture&startAt=0&maxResults=50"
    );
    assert_eq!(sprints.sprints.len(), 3);
    assert!(matches!(sprints.sprints[0].state, SprintState::Active));
    assert_eq!(
        sprints.sprints[0].start.as_deref(),
        Some("2015-04-11T05:22:00Z")
    );
    assert_eq!(
        sprints.sprints[0].end.as_deref(),
        Some("2015-04-19T15:22:00Z")
    );
    assert_eq!(
        sprints.sprints[0].complete.as_deref(),
        Some("2015-04-20T01:04:00Z")
    );
    assert_eq!(sprints.sprints[0].origin_board_id, Some(7));
    assert_eq!(sprints.sprints[0].goal.as_deref(), Some("ship it"));
    assert!(matches!(sprints.sprints[1].state, SprintState::Future));
    assert!(matches!(sprints.sprints[2].state, SprintState::Unknown(_)));
}

#[test]
fn closed_sprints_take_the_newest_and_say_if_more_exist() {
    let first = vec![sprint(1, "closed"), sprint(2, "closed")];
    let rest = vec![
        sprint(3, "closed"),
        sprint(4, "closed"),
        sprint(5, "closed"),
    ];
    let pages = [
        agile_page(first, Some(false), Some(5)),
        agile_page(rest, Some(true), Some(5)),
    ];
    let server = script_server(vec![
        pages[0].clone(),
        pages[1].clone(),
        pages[0].clone(),
        pages[1].clone(),
    ]);
    let client = client_for(&server);
    let newest: ClosedSprints = avail(block_on(client.closed_sprints(7, 2)));
    let ids: Vec<u64> = newest.sprints.iter().map(|sprint| sprint.id).collect();
    // The same completion time for all: the highest ID first.
    assert_eq!(ids, [5, 4]);
    assert!(
        newest
            .sprints
            .iter()
            .all(|sprint| matches!(sprint.state, SprintState::Closed))
    );
    assert!(newest.has_more);
    let all: ClosedSprints = avail(block_on(client.closed_sprints(7, 10)));
    assert_eq!(all.sprints.len(), 5);
    assert!(!all.has_more);
    assert!(server.requests()[0].path.contains("state=closed"));
}

#[test]
fn sprints_broken_entries_fail() {
    let call = |client: &Client| block_on(client.open_sprints(7));
    let no_state = agile_body(unplug(sprint(1, "active"), "/state"));
    let bad_date = agile_body(poke(sprint(1, "active"), "/startDate", json!(5)));
    let bad_origin = agile_body(poke(sprint(1, "active"), "/originBoardId", json!("x")));
    assert_bad("no state", no_state, call);
    assert_bad("bad date", bad_date, call);
    assert_bad("bad origin", bad_origin, call);
    // The spec does not require the origin board, so a sprint without one is fine.
    let body = agile_body(unplug(sprint(1, "active"), "/originBoardId"));
    let server = script_server(vec![body.to_string()]);
    let sprints: SprintList = avail(block_on(client_for(&server).open_sprints(7)));
    assert_eq!(sprints.sprints[0].origin_board_id, None);
}

fn issue(id: u32, estimate: Option<Value>) -> Value {
    let mut fields = json!({"summary": format!("Issue {id}")});
    if let Some(value) = estimate {
        fields["customfield_10002"] = value;
    }
    json!({"id": id.to_string(), "key": format!("APP-{id}"), "fields": fields})
}

fn software_page(issues: Vec<Value>, last: bool, token: Option<&str>) -> String {
    let mut page = json!({"issues": issues, "isLast": last});
    if let Some(next) = token {
        page["nextPageToken"] = json!(next);
    }
    page.to_string()
}

#[test]
fn board_issues_request_fields_follow_the_token_and_parse_estimates() {
    let second = vec![
        issue(3, None),
        issue(1, Some(json!(9))),
        issue(4, Some(json!(0))),
        issue(5, Some(json!(2.5))),
        issue(6, Some(json!("3"))),
    ];
    let pages = vec![
        software_page(
            vec![issue(1, Some(json!(3))), issue(2, Some(Value::Null))],
            false,
            Some("t1"),
        ),
        software_page(second, true, None),
    ];
    let server = script_server(pages);
    let client = client_for(&server);
    let list: IssueList = avail(block_on(client.board_issues(7, Some("customfield_10002"))));
    assert_eq!(server.requests()[0].method, "GET");
    let first = &server.requests()[0].path;
    assert!(first.starts_with("/rest/software/1.0/board/7/issue?fields="));
    assert!(first.contains("customfield_10002"));
    assert!(first.contains("maxResults=100"));
    assert_eq!(server.requests().len(), 2);
    assert!(server.requests()[1].path.contains("nextPageToken=t1"));
    let keys: Vec<&str> = list
        .issues
        .iter()
        .map(|item| item.issue.key.as_str())
        .collect();
    assert_eq!(keys, ["APP-1", "APP-2", "APP-3", "APP-4", "APP-5", "APP-6"]);
    let estimates: Vec<Estimate> = list.issues.iter().map(|item| item.estimate).collect();
    assert_eq!(estimates[0], Estimate::Value(3.0));
    assert_eq!(estimates[1], Estimate::Null);
    assert_eq!(estimates[2], Estimate::Absent);
    assert_eq!(estimates[3], Estimate::Value(0.0));
    assert_eq!(estimates[4], Estimate::Value(2.5));
    assert_eq!(estimates[5], Estimate::Invalid);
    assert!(list.moved);
}

#[test]
fn sprint_and_backlog_issues_use_their_paths() {
    // One empty last page for each of the two lists.
    let page = software_page(vec![], true, None);
    let server = script_server(vec![page.clone(), page]);
    let client = client_for(&server);
    let sprint: IssueList = avail(block_on(client.sprint_issues(7, 9, None)));
    let backlog: IssueList = avail(block_on(client.backlog_issues(7, None)));
    assert!(sprint.issues.is_empty() && backlog.issues.is_empty());
    assert!(
        server.requests()[0]
            .path
            .starts_with("/rest/software/1.0/board/7/sprint/9/issue?fields=")
    );
    assert!(
        server.requests()[1]
            .path
            .starts_with("/rest/software/1.0/board/7/backlog?fields=")
    );
}

#[test]
fn unsafe_estimate_ids_are_never_requested() {
    for id in [
        "summary",
        "customfield_",
        "customfield_abc",
        "customfield_1x",
        "x\"y",
    ] {
        let server = script_server(vec![software_page(vec![issue(1, None)], true, None)]);
        let list: IssueList = avail(block_on(client_for(&server).board_issues(7, Some(id))));
        assert!(
            !server.requests()[0].path.contains("customfield"),
            "{id} was requested"
        );
        assert_eq!(list.issues[0].estimate, Estimate::Absent, "{id}");
    }
}

#[test]
fn issue_failure_on_page_two_fails_each_list() {
    let first = software_page(vec![issue(1, None)], false, Some("t1"));
    // A real 500 on the second page of each list: odd requests fail, even ones serve the first page.
    let at = Arc::new(AtomicUsize::new(0));
    let server = Server::start(move |_| {
        let n = at.fetch_add(1, Ordering::SeqCst);
        if n.is_multiple_of(2) {
            Reply::ok(&first)
        } else {
            Reply::json(500, "{}")
        }
    });
    let client = client_for(&server);
    assert!(
        is_status(block_on(client.board_issues(7, None)), 500),
        "board issues"
    );
    assert!(
        is_status(block_on(client.sprint_issues(7, 9, None)), 500),
        "sprint issues"
    );
    assert!(
        is_status(block_on(client.backlog_issues(7, None)), 500),
        "backlog"
    );
}

#[test]
fn issue_pages_that_do_not_agree_on_completeness_fail() {
    let first = software_page(vec![issue(1, None)], false, Some("t1"));
    for (name, second) in [
        ("no token", software_page(vec![issue(2, None)], false, None)),
        (
            "token on last",
            software_page(vec![issue(2, None)], true, Some("t2")),
        ),
        ("empty page", software_page(vec![], false, Some("t2"))),
        (
            "same token",
            software_page(vec![issue(2, None)], false, Some("same")),
        ),
    ] {
        let server = script_server(vec![first.clone(), second.clone(), second]);
        assert!(
            is_bad(block_on(client_for(&server).board_issues(7, None))),
            "{name}"
        );
        assert!(server.requests().len() <= 3, "{name}");
    }
}

#[test]
fn availability_maps_statuses_and_network_failures() {
    for (status, want) in [
        (403, Availability::NotPermitted),
        (404, Availability::NotAvailable),
        (400, Availability::Failed(ApiError::Status(400))),
        (401, Availability::Failed(ApiError::Unauthorized)),
        (429, Availability::Failed(ApiError::Status(429))),
    ] {
        let server = Server::start(move |_| Reply::json(status, "{}"));
        let list: Availability<BoardList> = block_on(client_for(&server).boards_for_project("APP"));
        assert_eq!(list, want, "boards list {status}");
    }
    for (status, shape) in [(403, "not-permitted"), (404, "not-available")] {
        let server = Server::start(move |_| Reply::json(status, "{}"));
        let client = client_for(&server);
        let config: Availability<BoardConfig> = block_on(client.board_configuration(7));
        assert_eq!(shape_of(config), shape, "config {status}");
        let sprints: Availability<SprintList> = block_on(client.open_sprints(7));
        assert_eq!(shape_of(sprints), shape, "sprints {status}");
        let issues: Availability<IssueList> = block_on(client.backlog_issues(7, None));
        assert_eq!(shape_of(issues), shape, "backlog {status}");
    }
    let endpoint = resolve("https://example.atlassian.net", Some("http://127.0.0.1:1")).unwrap();
    let timeouts = Timeouts {
        connect: Duration::from_secs(1),
        total: Duration::from_secs(2),
    };
    let client = Client::new(
        endpoint,
        EMAIL.to_owned(),
        Secret::new(FAKE_TOKEN.to_owned()),
        timeouts,
    )
    .unwrap();
    let failed = block_on(client.backlog_issues(7, None));
    assert!(matches!(
        failed,
        Availability::Failed(ApiError::Network | ApiError::Timeout)
    ));
}

#[test]
fn results_and_errors_hold_no_token_or_body() {
    let server = script_server(vec![agile_page(vec![], Some(true), Some(0))]);
    let client = client_for(&server);
    assert_clean(&format!("{:?}", block_on(client.boards_for_project("APP"))));
    assert_clean(&format!(
        "{:?}",
        Availability::<BoardList>::Failed(ApiError::Status(500))
    ));
    assert_clean(&format!("{client:?}"));
    assert_clean(&format!("{}", ApiError::BadReply));
}

#[test]
fn closed_sprints_go_by_completion_time_not_by_jiras_order() {
    let done = |id, day: &str| {
        poke(
            sprint(id, "closed"),
            "/completeDate",
            json!(format!("2026-{day}T10:00:00.000+00:00")),
        )
    };
    let never = unplug(sprint(9, "closed"), "/completeDate");
    let body = agile_page(
        vec![done(1, "06-01"), done(2, "09-01"), done(3, "03-01"), never],
        Some(true),
        Some(4),
    );
    let server = script_server(vec![body]);
    let found: ClosedSprints = avail(block_on(client_for(&server).closed_sprints(7, 3)));
    let ids: Vec<u64> = found.sprints.iter().map(|sprint| sprint.id).collect();
    assert_eq!(ids, [2, 1, 3]);
    assert!(found.has_more);
}

#[test]
fn a_page_with_nothing_new_that_promises_more_is_a_bad_reply() {
    let page = agile_page(vec![board(1, "scrum")], Some(false), None);
    let server = script_server(vec![page.clone(), page]);
    assert!(is_bad(block_on(
        client_for(&server).boards_for_project("APP")
    )));
    assert_eq!(server.requests().len(), 2);
    let server = script_server(vec![
        software_page(vec![issue(1, None)], false, Some("t1")),
        software_page(vec![issue(1, None)], false, Some("t2")),
    ]);
    assert!(is_bad(block_on(client_for(&server).board_issues(7, None))));
    assert_eq!(server.requests().len(), 2);
}

#[test]
fn is_last_false_is_never_ended_by_the_total() {
    let server = script_server(vec![
        agile_page(vec![board(1, "scrum")], Some(false), Some(1)),
        agile_page(vec![board(2, "scrum")], Some(true), Some(2)),
    ]);
    let boards: BoardList = avail(block_on(client_for(&server).boards_for_project("APP")));
    assert_eq!(boards.boards.len(), 2);
}

#[test]
fn a_board_names_its_project_or_none_and_never_another_boards() {
    let location = json!({"projectId": 10, "projectKey": "APP", "projectName": "App"});
    let reply = |id: u64, location: Value| {
        json!({"id": id, "name": "Board", "type": "simple", "location": location}).to_string()
    };
    let call = |body: String| {
        let server = Server::start(move |_| Reply::ok(&body));
        let answer = block_on(client_for(&server).board_location(7));
        assert_eq!(server.requests()[0].path, "/rest/agile/1.0/board/7");
        answer
    };
    let named = avail(call(reply(7, location.clone()))).unwrap();
    assert_eq!((named.id.as_str(), named.key.as_str()), ("10", "APP"));
    for partial in [
        json!(null),
        json!({"projectId": 10}),
        json!({"projectKey": "APP"}),
    ] {
        assert_eq!(avail(call(reply(7, partial))), None);
    }
    assert!(is_bad(call(reply(8, location))));
}

#[test]
fn the_projects_of_a_board_are_read_on_every_page() {
    let one = |id: &str, key: &str| json!({"id": id, "key": key, "name": key});
    let server = script_server(vec![
        agile_page(vec![one("10", "APP")], Some(false), None),
        agile_page(vec![one("11", "OPS")], Some(true), None),
    ]);
    let list = avail(block_on(client_for(&server).board_projects(7)));
    let keys: Vec<_> = list.projects.iter().map(|one| one.key.as_str()).collect();
    assert_eq!((keys, list.moved), (vec!["APP", "OPS"], false));
    let paths: Vec<_> = server
        .requests()
        .iter()
        .map(|one| one.path.clone())
        .collect();
    assert_eq!(
        paths,
        [
            "/rest/agile/1.0/board/7/project?startAt=0&maxResults=50",
            "/rest/agile/1.0/board/7/project?startAt=1&maxResults=50",
        ]
    );
    for broken in [json!({"id": "10"}), json!({"key": "APP"})] {
        let server = script_server(vec![agile_page(vec![broken], Some(true), None)]);
        assert!(is_bad(block_on(client_for(&server).board_projects(7))));
    }
}
