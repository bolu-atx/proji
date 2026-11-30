//! Paging, tokens and errors of remote text search against a scripted server.
//! None of these touch a real Jira site.

mod common;

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use jira::api::{Client, Timeouts};
use jira::endpoint::resolve;
use jira::remote_search::{self, Search, SearchError};
use jira::secret::Secret;
use jira::views::StatusKind;
use serde_json::{Value, json};

use common::{EMAIL, FAKE_TOKEN, Reply, Server, block_on};

fn client_for(server: &Server) -> Client {
    let endpoint = resolve("https://example.atlassian.net", Some(&server.base())).unwrap();
    let timeouts = Timeouts {
        connect: Duration::from_secs(2),
        total: Duration::from_secs(5),
    };
    Client::new(
        endpoint,
        EMAIL.to_owned(),
        Secret::new(FAKE_TOKEN.to_owned()),
        timeouts,
    )
    .unwrap()
}

fn issue(id: &str) -> Value {
    json!({"id": id, "key": format!("APP-{id}"), "fields": {
        "summary": format!("Title APP-{id}"),
        "status": {"name": "To Do", "statusCategory": {"key": "new"}},
        "project": {"id": "100", "key": "APP"},
        "parent": {"id": "900", "key": "APP-9"},
        "updated": "2026-11-01T10:00:00.000+0000",
    }})
}

fn page(ids: &[&str], token: Option<&str>, last: bool) -> Reply {
    let issues: Vec<Value> = ids.iter().map(|id| issue(id)).collect();
    let mut body = json!({"issues": issues, "isLast": last});
    if let Some(next) = token {
        body["nextPageToken"] = json!(next);
    }
    Reply::ok(&body.to_string())
}

fn search_for(server: &Server, id: u64, text: &str) -> (Client, Search) {
    let client = client_for(server);
    let projects = ["APP".to_owned(), "OPS".to_owned()];
    let query = remote_search::prepare(id, text, &projects).unwrap();
    (client, Search::start(&query))
}

fn empty_saved() -> HashSet<String> {
    HashSet::new()
}

#[test]
fn the_first_page_sends_the_exact_jql_and_returns_ready_rows() {
    let server = Server::start(|request| {
        let body: Value = serde_json::from_str(&request.body).unwrap();
        match body.get("nextPageToken").and_then(Value::as_str) {
            None => page(&["1", "2"], Some("t1"), false),
            Some(_) => page(&["3"], None, true),
        }
    });
    let (client, mut search) = search_for(&server, 7, "login crash");
    let mut saved = HashSet::new();
    saved.insert("2".to_owned());
    let first = block_on(search.first_page(&client, &saved)).unwrap();
    assert_eq!(first.search_id, 7);
    assert_eq!(first.items.len(), 2);
    assert!(first.next.is_some());
    let seen = server.requests();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/rest/api/3/search/jql");
    let body: Value = serde_json::from_str(&seen[0].body).unwrap();
    assert_eq!(
        body["jql"],
        "project IN (\"APP\", \"OPS\") AND text ~ \"login crash\" ORDER BY updated DESC, key DESC"
    );
    assert_eq!(body["maxResults"], 50);
    assert!(body.get("nextPageToken").is_none());
    let fields: Vec<&str> = body["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|field| field.as_str().unwrap())
        .collect();
    for name in ["summary", "status", "parent", "project", "updated"] {
        assert!(fields.contains(&name), "{name} in {fields:?}");
    }
    assert!(
        fields.iter().all(|name| !name.starts_with("customfield_")),
        "no start field is requested"
    );
    let one = &first.items[0];
    assert_eq!(one.id, "1");
    assert_eq!(one.key, "APP-1");
    assert_eq!(one.title, "Title APP-1");
    assert_eq!(one.status_kind, StatusKind::Todo);
    assert_eq!(one.status_name, "To Do");
    assert_eq!(one.project_key.as_deref(), Some("APP"));
    assert_eq!(one.parent_key.as_deref(), Some("APP-9"));
    assert_eq!(one.updated.as_deref(), Some("2026-11-01T10:00:00Z"));
    assert!(!one.saved);
    assert_eq!(one.source_text, "From Jira, not saved here.");
    assert_eq!(
        one.name,
        "APP-1, Title APP-1. Status: To Do. Parent: APP-9. From Jira, not saved here."
    );
    let two = &first.items[1];
    assert!(two.saved);
    assert_eq!(two.source_text, "From Jira, saved here.");
    let cursor = first.next.unwrap();
    assert_eq!(cursor.search_id(), 7);
    let second = block_on(search.next_page(&client, &cursor, &saved)).unwrap();
    assert_eq!(second.search_id, 7);
    assert_eq!(second.items.len(), 1);
    assert_eq!(second.items[0].id, "3");
    assert!(second.next.is_none());
    let bodies: Vec<Value> = server
        .requests()
        .iter()
        .map(|request| serde_json::from_str(&request.body).unwrap())
        .collect();
    assert!(bodies[0].get("nextPageToken").is_none());
    assert_eq!(bodies[1]["nextPageToken"], "t1");
}

#[test]
fn a_400_on_a_key_query_is_tried_once_more_without_the_key_part() {
    let server = Server::start(|request| {
        let body: Value = serde_json::from_str(&request.body).unwrap();
        if body["jql"].as_str().unwrap().contains("key =") {
            Reply::json(400, "{}")
        } else {
            page(&["5"], None, true)
        }
    });
    let (client, mut search) = search_for(&server, 9, "app-142");
    let found = block_on(search.first_page(&client, &empty_saved())).unwrap();
    assert_eq!(found.items.len(), 1);
    assert_eq!(found.items[0].key, "APP-5");
    let seen = server.requests();
    assert_eq!(seen.len(), 2, "exactly one retry");
    let first: Value = serde_json::from_str(&seen[0].body).unwrap();
    let second: Value = serde_json::from_str(&seen[1].body).unwrap();
    assert!(first["jql"].as_str().unwrap().contains("key = \"APP-142\""));
    assert!(!second["jql"].as_str().unwrap().contains("key ="));
    assert_eq!(
        second["jql"],
        "project IN (\"APP\", \"OPS\") AND text ~ \"app\\\\-142\" ORDER BY updated DESC, key DESC"
    );
}

#[test]
fn a_key_query_that_needs_no_retry_sends_one_request() {
    let server = Server::start(|_| page(&["1"], None, true));
    let (client, mut search) = search_for(&server, 9, "app-142");
    block_on(search.first_page(&client, &empty_saved())).unwrap();
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn other_400s_are_never_retried() {
    // Plain text: one request, then the error.
    let server = Server::start(|_| Reply::json(400, "{}"));
    let (client, mut search) = search_for(&server, 1, "login crash");
    assert_eq!(
        block_on(search.first_page(&client, &empty_saved())),
        Err(SearchError::BadRequest)
    );
    assert_eq!(server.requests().len(), 1);
    // A key query whose text-only retry also fails: exactly two requests.
    let server = Server::start(|_| Reply::json(400, "{}"));
    let (client, mut search) = search_for(&server, 1, "app-142");
    assert_eq!(
        block_on(search.first_page(&client, &empty_saved())),
        Err(SearchError::BadRequest)
    );
    assert_eq!(server.requests().len(), 2);
    // A 400 on a later page: no retry even for a key query.
    let server = Server::start(|request| {
        let body: Value = serde_json::from_str(&request.body).unwrap();
        match body.get("nextPageToken").and_then(Value::as_str) {
            None => page(&["1"], Some("t1"), false),
            Some(_) => Reply::json(400, "{}"),
        }
    });
    let (client, mut search) = search_for(&server, 1, "app-142");
    let first = block_on(search.first_page(&client, &empty_saved())).unwrap();
    let cursor = first.next.unwrap();
    assert_eq!(
        block_on(search.next_page(&client, &cursor, &empty_saved())),
        Err(SearchError::BadRequest)
    );
    assert_eq!(server.requests().len(), 2);
}

#[test]
fn issue_ids_that_repeat_across_pages_count_once() {
    let server = Server::start(|request| {
        let body: Value = serde_json::from_str(&request.body).unwrap();
        match body.get("nextPageToken").and_then(Value::as_str) {
            None => page(&["1", "2"], Some("t1"), false),
            Some(_) => page(&["2", "3"], None, true),
        }
    });
    let (client, mut search) = search_for(&server, 1, "login crash");
    let first = block_on(search.first_page(&client, &empty_saved())).unwrap();
    assert_eq!(first.items.len(), 2);
    let cursor = first.next.unwrap();
    let second = block_on(search.next_page(&client, &cursor, &empty_saved())).unwrap();
    assert_eq!(second.next, None);
    let ids: Vec<&str> = second.items.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(ids, ["3"], "issue 2 repeats and counts once");
}

#[test]
fn a_repeated_token_ends_the_search() {
    let server = Server::start(|request| {
        let body: Value = serde_json::from_str(&request.body).unwrap();
        match body.get("nextPageToken").and_then(Value::as_str) {
            None => page(&["1"], Some("t1"), false),
            Some(_) => page(&["2"], Some("t1"), false),
        }
    });
    let (client, mut search) = search_for(&server, 1, "login crash");
    let first = block_on(search.first_page(&client, &empty_saved())).unwrap();
    let cursor = first.next.unwrap();
    assert_eq!(
        block_on(search.next_page(&client, &cursor, &empty_saved())),
        Err(SearchError::RepeatedToken)
    );
    // The second page was really asked for: the reply, not the cursor, showed the repeat.
    assert_eq!(server.requests().len(), 2);
}

#[test]
fn a_page_that_failed_can_be_asked_for_again_with_the_same_cursor() {
    let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let seen = count.clone();
    let server =
        Server::start(
            move |_| match seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst) {
                0 => page(&["1"], Some("t1"), false),
                1 => Reply::json(500, "{}"),
                _ => page(&["2"], None, true),
            },
        );
    let (client, mut search) = search_for(&server, 1, "login crash");
    let first = block_on(search.first_page(&client, &empty_saved())).unwrap();
    let cursor = first.next.unwrap();
    assert!(block_on(search.next_page(&client, &cursor, &empty_saved())).is_err());
    let second = block_on(search.next_page(&client, &cursor, &empty_saved())).unwrap();
    assert_eq!(second.items[0].id, "2");
    assert_eq!(count.load(std::sync::atomic::Ordering::SeqCst), 3);
}

#[test]
fn a_page_with_nothing_new_that_promises_more_ends_the_search() {
    let server = Server::start(|request| {
        let body: Value = serde_json::from_str(&request.body).unwrap();
        match body.get("nextPageToken").and_then(Value::as_str) {
            None => page(&["1"], Some("t1"), false),
            Some(_) => page(&["1"], Some("t2"), false),
        }
    });
    let (client, mut search) = search_for(&server, 1, "login crash");
    let first = block_on(search.first_page(&client, &empty_saved())).unwrap();
    let cursor = first.next.unwrap();
    assert_eq!(
        block_on(search.next_page(&client, &cursor, &empty_saved())),
        Err(SearchError::NoProgress)
    );
}

#[test]
fn more_issues_than_asked_for_is_a_bad_reply() {
    let server = Server::start(|_| {
        let ids: Vec<String> = (1..=51).map(|n| n.to_string()).collect();
        let id_refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        page(&id_refs, None, true)
    });
    let (client, mut search) = search_for(&server, 1, "login crash");
    assert_eq!(
        block_on(search.first_page(&client, &empty_saved())),
        Err(SearchError::TooMany)
    );
}

#[test]
fn a_cursor_from_another_search_is_never_sent() {
    let server = Server::start(|_| page(&["1"], Some("t1"), false));
    let (client, mut first) = search_for(&server, 1, "login crash");
    let page_one = block_on(first.first_page(&client, &empty_saved())).unwrap();
    let cursor = page_one.next.unwrap();
    let (_, mut second) = search_for(&server, 2, "login crash");
    assert_eq!(
        block_on(second.next_page(&client, &cursor, &empty_saved())),
        Err(SearchError::WrongSearch)
    );
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn missing_data_is_unknown() {
    let server = Server::start(|_| {
        Reply::ok(
            &json!({"issues": [{"id": "9", "key": "OPS-9", "fields": {}}], "isLast": true})
                .to_string(),
        )
    });
    let (client, mut search) = search_for(&server, 1, "login crash");
    let found = block_on(search.first_page(&client, &empty_saved())).unwrap();
    assert_eq!(found.items.len(), 1);
    let only = &found.items[0];
    assert_eq!(only.title, "No title");
    assert_eq!(only.status_kind, StatusKind::Unknown);
    assert_eq!(only.status_name, "No status");
    assert_eq!(only.project_key, None);
    assert_eq!(only.parent_key, None);
    assert_eq!(only.updated, None);
    assert!(!only.saved);
}

#[test]
fn every_status_has_a_ready_text() {
    for (status, expected) in [
        (401, SearchError::Unauthorized),
        (403, SearchError::Forbidden),
        (429, SearchError::RateLimited { wait: None }),
        (500, SearchError::BadReply),
    ] {
        let server = Server::start(move |_| Reply::json(status, "{}"));
        let (client, mut search) = search_for(&server, 1, "login crash");
        assert_eq!(
            block_on(search.first_page(&client, &empty_saved())),
            Err(expected),
            "for status {status}"
        );
        assert_eq!(server.requests().len(), 1);
    }
    // A reply that is not JSON, and one that misses `isLast`, are bad replies.
    let server = Server::start(|_| Reply::ok("not json"));
    let (client, mut search) = search_for(&server, 1, "login crash");
    assert_eq!(
        block_on(search.first_page(&client, &empty_saved())),
        Err(SearchError::BadReply)
    );
    let server = Server::start(|_| Reply::ok(&json!({"issues": []}).to_string()));
    let (client, mut search) = search_for(&server, 1, "login crash");
    assert_eq!(
        block_on(search.first_page(&client, &empty_saved())),
        Err(SearchError::BadReply)
    );
}

#[test]
fn a_closed_gate_sends_nothing() {
    let server = Server::start(|_| page(&["1"], None, true));
    let client = client_for(&server).with_gate(Arc::new(|| false));
    let projects = ["APP".to_owned()];
    let query = remote_search::prepare(1, "login crash", &projects).unwrap();
    let mut search = Search::start(&query);
    assert_eq!(
        block_on(search.first_page(&client, &empty_saved())),
        Err(SearchError::Held)
    );
    assert!(server.requests().is_empty());
}

#[test]
fn an_unreachable_server_is_a_network_error() {
    let endpoint = resolve("https://example.atlassian.net", Some("http://127.0.0.1:1")).unwrap();
    let client = Client::new(
        endpoint,
        EMAIL.to_owned(),
        Secret::new(FAKE_TOKEN.to_owned()),
        Timeouts {
            connect: Duration::from_secs(1),
            total: Duration::from_secs(2),
        },
    )
    .unwrap();
    let projects = ["APP".to_owned()];
    let query = remote_search::prepare(1, "login crash", &projects).unwrap();
    let mut search = Search::start(&query);
    assert_eq!(
        block_on(search.first_page(&client, &empty_saved())),
        Err(SearchError::Network)
    );
}

#[test]
fn a_slow_server_is_a_timeout() {
    let server = Server::start(|_| page(&["1"], None, true).slow(Duration::from_secs(5)));
    let endpoint = resolve("https://example.atlassian.net", Some(&server.base())).unwrap();
    let client = Client::new(
        endpoint,
        EMAIL.to_owned(),
        Secret::new(FAKE_TOKEN.to_owned()),
        Timeouts {
            connect: Duration::from_secs(2),
            total: Duration::from_millis(50),
        },
    )
    .unwrap();
    let projects = ["APP".to_owned()];
    let query = remote_search::prepare(1, "login crash", &projects).unwrap();
    let mut search = Search::start(&query);
    assert_eq!(
        block_on(search.first_page(&client, &empty_saved())),
        Err(SearchError::Timeout)
    );
}

#[test]
fn errors_name_no_search_text_jql_or_token() {
    let server = Server::start(|request| {
        let body: Value = serde_json::from_str(&request.body).unwrap();
        match body.get("nextPageToken").and_then(Value::as_str) {
            None => page(&["1"], Some("tok-SECRET-99"), false),
            Some(_) => Reply::json(500, "{\"sorry\": true}"),
        }
    });
    let (client, mut search) = search_for(&server, 1, "KiteSecretText9");
    let first = block_on(search.first_page(&client, &empty_saved())).unwrap();
    let cursor = first.next.unwrap();
    let error = block_on(search.next_page(&client, &cursor, &empty_saved())).unwrap_err();
    let problem = error.problem();
    let shown = format!("{error} {} {}", problem.title, problem.fix);
    for banned in ["KiteSecretText9", "tok-SECRET-99", "sorry", FAKE_TOKEN] {
        assert!(!shown.contains(banned), "{banned} leaks in {shown:?}");
    }
    assert_eq!(server.requests().len(), 2);
}
