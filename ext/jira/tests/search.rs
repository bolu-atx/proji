//! Paged search and lookup by ID against a scripted server.

mod common;

use std::time::Duration;

use jira::api::{ApiError, Client, Timeouts};
use jira::endpoint::resolve;
use jira::issue::DateField;
use jira::secret::Secret;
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

fn issue(id: u32) -> Value {
    json!({"id": id.to_string(), "key": format!("APP-{id}"), "fields": {
        "summary": format!("Issue {id}"),
        "duedate": "2026-12-01",
        "customfield_10015": null,
        "issuetype": {"id": "1", "name": "Story", "hierarchyLevel": 0},
        "parent": {"id": "900", "key": "OTHER-1"}
    }})
}

/// Three pages of 2, 2 and 1 issues, with tokens `t1` and `t2`.
fn three_pages(request: &common::Recorded) -> Reply {
    let body: Value = serde_json::from_str(&request.body).unwrap();
    let page = match body.get("nextPageToken").and_then(Value::as_str) {
        None => json!({"issues": [issue(1), issue(2)], "isLast": false, "nextPageToken": "t1"}),
        Some("t1") => {
            json!({"issues": [issue(3), issue(4)], "isLast": false, "nextPageToken": "t2"})
        }
        Some("t2") => json!({"issues": [issue(5)], "isLast": true}),
        Some(_) => return Reply::json(400, "{}"),
    };
    Reply::ok(&page.to_string())
}

#[test]
fn every_page_is_read_with_no_row_cap() {
    let server = Server::start(three_pages);
    let issues =
        block_on(client_for(&server).search_all("project = \"APP\"", Some("customfield_10015")))
            .unwrap();
    let keys: Vec<&str> = issues.iter().map(|issue| issue.key.as_str()).collect();
    assert_eq!(keys, ["APP-1", "APP-2", "APP-3", "APP-4", "APP-5"]);
    let seen = server.requests();
    assert_eq!(seen.len(), 3);
    assert!(
        seen.iter()
            .all(|r| r.method == "POST" && r.path == "/rest/api/3/search/jql")
    );
}

#[test]
fn the_request_asks_for_the_relationship_and_date_fields_and_follows_the_token() {
    let server = Server::start(three_pages);
    block_on(client_for(&server).search_all("project = \"APP\"", Some("customfield_10015")))
        .unwrap();
    let bodies: Vec<Value> = server
        .requests()
        .iter()
        .map(|r| serde_json::from_str(&r.body).unwrap())
        .collect();
    for body in &bodies {
        assert_eq!(body["jql"], "project = \"APP\"");
        assert_eq!(body["maxResults"], 100);
        let fields: Vec<&str> = body["fields"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f.as_str().unwrap())
            .collect();
        for name in [
            "parent",
            "issuelinks",
            "issuetype",
            "duedate",
            "customfield_10015",
            "project",
        ] {
            assert!(fields.contains(&name), "{name} in {fields:?}");
        }
    }
    assert!(
        bodies[0].get("nextPageToken").is_none(),
        "the first page has no token"
    );
    assert_eq!(bodies[1]["nextPageToken"], "t1");
    assert_eq!(bodies[2]["nextPageToken"], "t2");
}

#[test]
fn no_start_field_means_no_custom_field_is_requested() {
    let server = Server::start(three_pages);
    block_on(client_for(&server).search_page("project = \"APP\"", None, None)).unwrap();
    let body: Value = serde_json::from_str(&server.requests()[0].body).unwrap();
    let fields = body["fields"].as_array().unwrap();
    assert!(
        fields
            .iter()
            .all(|f| !f.as_str().unwrap().starts_with("customfield_"))
    );
}

#[test]
fn parents_in_other_projects_and_null_dates_survive_paging() {
    let server = Server::start(three_pages);
    let issues = block_on(client_for(&server).search_all("x", Some("customfield_10015"))).unwrap();
    assert_eq!(
        issues[0].parent.value().unwrap().key.as_deref(),
        Some("OTHER-1")
    );
    assert_eq!(issues[0].start, DateField::Empty);
    assert!(matches!(issues[0].due, DateField::Day(_)));
}

#[test]
fn a_failure_on_page_two_fails_the_whole_search() {
    let server = Server::start(|request| {
        if request.body.contains("nextPageToken") {
            Reply::json(500, "{}")
        } else {
            Reply::ok(
                &json!({"issues": [issue(1)], "isLast": false, "nextPageToken": "t1"}).to_string(),
            )
        }
    });
    let error = block_on(client_for(&server).search_all("x", None)).unwrap_err();
    assert_eq!(error, ApiError::Status(500));
}

#[test]
fn a_repeated_page_token_is_a_bad_reply_not_an_endless_loop() {
    let server = Server::start(|_| {
        Reply::ok(
            &json!({"issues": [issue(1)], "isLast": false, "nextPageToken": "same"}).to_string(),
        )
    });
    let error = block_on(client_for(&server).search_all("x", None)).unwrap_err();
    assert_eq!(error, ApiError::BadReply);
    assert!(server.requests().len() <= 3);
}

#[test]
fn an_empty_result_is_an_empty_list() {
    let server = Server::start(|_| Reply::ok(r#"{"issues":[],"isLast":true}"#));
    assert!(
        block_on(client_for(&server).search_all("x", None))
            .unwrap()
            .is_empty()
    );
}

/// Page 1 is good. Page 2 is `second`.
fn bad_second_page(second: Value) -> jira::api::ApiError {
    let server = Server::start(move |request| {
        if request.body.contains("nextPageToken") {
            Reply::ok(&second.to_string())
        } else {
            Reply::ok(
                &json!({"issues": [issue(1)], "isLast": false, "nextPageToken": "t1"}).to_string(),
            )
        }
    });
    block_on(client_for(&server).search_all("x", None)).unwrap_err()
}

#[test]
fn a_page_that_does_not_say_clearly_that_it_is_complete_fails_the_search_also_on_page_two() {
    // The first page is fine. Each of these as page 2 must fail the whole search,
    // never end it early with fewer issues.
    for (name, second) in [
        (
            "isLast false and no token",
            json!({"issues": [issue(2)], "isLast": false}),
        ),
        (
            "isLast true with a token",
            json!({"issues": [issue(2)], "isLast": true, "nextPageToken": "t2"}),
        ),
        ("no isLast and no token", json!({"issues": [issue(2)]})),
        (
            "empty token",
            json!({"issues": [issue(2)], "isLast": false, "nextPageToken": ""}),
        ),
        (
            "token not text",
            json!({"issues": [issue(2)], "isLast": false, "nextPageToken": 7}),
        ),
        (
            "isLast not a boolean",
            json!({"issues": [issue(2)], "isLast": "yes"}),
        ),
    ] {
        assert_eq!(bad_second_page(second), ApiError::BadReply, "{name}");
    }
}

#[test]
fn the_first_page_is_checked_the_same_way() {
    let server = Server::start(|_| Reply::ok(&json!({"issues": [issue(1)]}).to_string()));
    assert_eq!(
        block_on(client_for(&server).search_all("x", None)).unwrap_err(),
        ApiError::BadReply
    );
    assert_eq!(server.requests().len(), 1);
}

/// A server for bulk fetch. `answer` gets the requested IDs of one call.
fn bulk_server(answer: impl Fn(&[String]) -> Value + Send + Sync + 'static) -> Server {
    Server::start(move |request| {
        let body: Value = serde_json::from_str(&request.body).unwrap();
        let ids: Vec<String> = body["issueIdsOrKeys"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        Reply::ok(&answer(&ids).to_string())
    })
}

fn ids(range: std::ops::RangeInclusive<u32>) -> Vec<String> {
    range.map(|n| n.to_string()).collect()
}

/// Asserts that every distinct requested ID is in exactly one list.
fn assert_partition(requested: &[String], fetched: &jira::search::Fetched) {
    let mut all: Vec<String> = fetched.found.iter().map(|i| i.id.clone()).collect();
    all.extend(fetched.failed.iter().cloned());
    all.extend(fetched.not_found.iter().cloned());
    all.sort();
    let mut want: Vec<String> = requested.to_vec();
    want.sort();
    want.dedup();
    assert_eq!(all, want, "every distinct ID is in exactly one list");
}

#[test]
fn lookup_by_id_asks_in_chunks_of_100_and_sorts_the_ids_into_three_lists() {
    let server = bulk_server(|asked| {
        // 7 is not found (left out). 8 fails with an error. The rest are found.
        let issues: Vec<Value> = asked
            .iter()
            .filter(|id| *id != "7" && *id != "8")
            .map(|id| issue(id.parse().unwrap()))
            .collect();
        let errors: Vec<Value> = asked
            .iter()
            .filter(|id| *id == "8")
            .map(|id| json!({"id": id, "errorMessage": "try later"}))
            .collect();
        json!({"issues": issues, "issueErrors": errors})
    });
    let requested = ids(1..=250);
    let fetched = block_on(client_for(&server).issues_by_id(&requested, None)).unwrap();
    assert_eq!(fetched.found.len(), 248);
    assert_eq!(fetched.failed, ["8"]);
    assert_eq!(fetched.not_found, ["7"]);
    assert_partition(&requested, &fetched);
    let seen = server.requests();
    assert!(seen.iter().all(|r| r.path == "/rest/api/3/issue/bulkfetch"));
    let sizes: Vec<usize> = seen
        .iter()
        .map(|r| {
            serde_json::from_str::<Value>(&r.body).unwrap()["issueIdsOrKeys"]
                .as_array()
                .unwrap()
                .len()
        })
        .collect();
    assert_eq!(sizes, [100, 100, 50]);
}

#[test]
fn repeated_ids_are_asked_once_and_listed_once() {
    let server = bulk_server(|asked| {
        let issues: Vec<Value> = asked
            .iter()
            .filter(|id| *id != "2")
            .map(|id| issue(id.parse().unwrap()))
            .collect();
        json!({"issues": issues, "issueErrors": []})
    });
    let requested: Vec<String> = ["1", "2", "1", "3", "2", "1"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let fetched = block_on(client_for(&server).issues_by_id(&requested, None)).unwrap();
    assert_eq!(fetched.found.len(), 2);
    assert_eq!(fetched.not_found, ["2"]);
    assert!(fetched.failed.is_empty());
    assert_partition(&requested, &fetched);
    let asked: Value = serde_json::from_str(&server.requests()[0].body).unwrap();
    assert_eq!(asked["issueIdsOrKeys"], json!(["1", "2", "3"]));
}

#[test]
fn issue_errors_with_numeric_ids_are_matched() {
    let server = bulk_server(|asked| {
        let issues: Vec<Value> = asked
            .iter()
            .filter(|id| *id != "2")
            .map(|id| issue(id.parse().unwrap()))
            .collect();
        json!({"issues": issues, "issueErrors": [{"id": 2, "errorMessage": "try later"}]})
    });
    let requested = ids(1..=3);
    let fetched = block_on(client_for(&server).issues_by_id(&requested, None)).unwrap();
    assert_eq!(fetched.failed, ["2"]);
    assert!(fetched.not_found.is_empty());
    assert_partition(&requested, &fetched);
}

#[test]
fn an_error_that_cannot_be_matched_makes_every_missing_id_failed_never_not_found() {
    for (name, errors) in [
        ("not a list", json!("boom")),
        ("an object", json!({"id": "2"})),
        ("null", Value::Null),
        ("an entry with no id", json!([{"errorMessage": "x"}])),
        (
            "an entry with an id that is not a number or text",
            json!([{"id": [2], "errorMessage": "x"}]),
        ),
        (
            "an entry with an empty id",
            json!([{"id": "", "errorMessage": "x"}]),
        ),
        (
            "an entry with an ID that was not asked for",
            json!([{"id": "999", "errorMessage": "x"}]),
        ),
        ("an entry that is not an object", json!(["2"])),
    ] {
        let server = bulk_server(move |asked| {
            // 2 is left out of `issues`. 1 and 3 are returned.
            let issues: Vec<Value> = asked
                .iter()
                .filter(|id| *id != "2")
                .map(|id| issue(id.parse().unwrap()))
                .collect();
            json!({"issues": issues, "issueErrors": errors.clone()})
        });
        let requested = ids(1..=3);
        let fetched = block_on(client_for(&server).issues_by_id(&requested, None)).unwrap();
        assert_eq!(fetched.found.len(), 2, "{name}");
        assert_eq!(fetched.failed, ["2"], "{name}");
        assert!(fetched.not_found.is_empty(), "{name}");
        assert_partition(&requested, &fetched);
    }
}

#[test]
fn a_reply_without_issue_errors_does_not_prove_that_an_id_is_gone() {
    // The spec says the list "is empty when there are no errors", so a missing list is
    // not understood. The safe reading keeps the saved issue.
    let server = bulk_server(|asked| {
        let issues: Vec<Value> = asked
            .iter()
            .filter(|id| *id != "2")
            .map(|id| issue(id.parse().unwrap()))
            .collect();
        json!({"issues": issues})
    });
    let fetched = block_on(client_for(&server).issues_by_id(&ids(1..=3), None)).unwrap();
    assert_eq!(fetched.failed, ["2"]);
    assert!(fetched.not_found.is_empty());
}

#[test]
fn one_bad_entry_does_not_discard_the_other_ids_or_chunks() {
    // Chunk 1 holds an issue entry that cannot be read (no key). Chunk 2 is fine.
    let server = bulk_server(|asked| {
        let issues: Vec<Value> = asked
            .iter()
            .map(|id| {
                if id == "5" {
                    json!({"id": "5"})
                } else {
                    issue(id.parse().unwrap())
                }
            })
            .collect();
        json!({"issues": issues, "issueErrors": []})
    });
    let requested = ids(1..=150);
    let fetched = block_on(client_for(&server).issues_by_id(&requested, None)).unwrap();
    assert_eq!(fetched.failed, ["5"]);
    assert_eq!(fetched.found.len(), 149);
    assert!(fetched.not_found.is_empty());
    assert_partition(&requested, &fetched);
    // An entry with no usable ID at all: every ID that was not returned is failed.
    let server = bulk_server(|asked| {
        let mut issues: Vec<Value> = asked
            .iter()
            .filter(|id| *id != "2")
            .map(|id| issue(id.parse().unwrap()))
            .collect();
        issues.push(json!({"key": "X-1"}));
        json!({"issues": issues, "issueErrors": []})
    });
    let fetched = block_on(client_for(&server).issues_by_id(&ids(1..=3), None)).unwrap();
    assert_eq!(fetched.failed, ["2"]);
    assert!(fetched.not_found.is_empty());
}

#[test]
fn an_id_that_is_both_returned_and_in_the_errors_is_failed() {
    let server = bulk_server(|asked| {
        let issues: Vec<Value> = asked.iter().map(|id| issue(id.parse().unwrap())).collect();
        json!({"issues": issues, "issueErrors": [{"id": "2", "errorMessage": "x"}]})
    });
    let requested = ids(1..=3);
    let fetched = block_on(client_for(&server).issues_by_id(&requested, None)).unwrap();
    assert_eq!(fetched.failed, ["2"]);
    assert_eq!(fetched.found.len(), 2);
    assert_partition(&requested, &fetched);
}

#[test]
fn issues_that_were_not_asked_for_are_ignored() {
    let server = bulk_server(|asked| {
        let mut issues: Vec<Value> = asked.iter().map(|id| issue(id.parse().unwrap())).collect();
        issues.push(issue(777));
        json!({"issues": issues, "issueErrors": []})
    });
    let requested = ids(1..=2);
    let fetched = block_on(client_for(&server).issues_by_id(&requested, None)).unwrap();
    assert_eq!(fetched.found.len(), 2);
    assert_partition(&requested, &fetched);
}

#[test]
fn lookup_with_no_ids_sends_nothing() {
    let server = Server::start(|_| Reply::ok("{}"));
    let fetched = block_on(client_for(&server).issues_by_id(&[], None)).unwrap();
    assert!(fetched.found.is_empty() && fetched.failed.is_empty() && fetched.not_found.is_empty());
    assert!(server.requests().is_empty());
}

#[test]
fn a_lookup_reply_without_issues_is_a_bad_reply_and_a_failed_request_is_an_error() {
    let server = Server::start(|_| Reply::ok(r#"{"errorMessages":["x"]}"#));
    let error = block_on(client_for(&server).issues_by_id(&["1".into()], None)).unwrap_err();
    assert_eq!(error, ApiError::BadReply);
    let server = Server::start(|_| Reply::json(500, "{}"));
    let error = block_on(client_for(&server).issues_by_id(&["1".into()], None)).unwrap_err();
    assert_eq!(error, ApiError::Status(500));
}
