// Copied from ghit's `jira/search_tests.rs`: the JQL, `delta_minutes` and the
// page tests. Changes are marked. The `retry_until` test is not copied: retries
// come in story 3.2. The issue mapping tests are in `issue_tests.rs`.

use serde_json::json;

use super::*;

fn issue(id: &str, key: &str) -> Value {
    json!({
        "id": id,
        "key": key,
        "fields": {"summary": "Fix login", "status": {"name": "To Do", "statusCategory": {"key": "new"}}}
    })
}

#[test]
fn full_jql_lists_open_plus_the_closed_window() {
    assert_eq!(
        jql("PROJ", None, 168),
        "project = \"PROJ\" AND (statusCategory != Done OR \
         (statusCategory = Done AND updated >= \"-168h\")) ORDER BY updated DESC"
    );
}

#[test]
fn full_jql_with_no_window_lists_everything() {
    assert_eq!(
        jql("PROJ", None, 0),
        "project = \"PROJ\" ORDER BY updated DESC"
    );
}

#[test]
fn incremental_jql_reaches_back_by_relative_minutes() {
    assert_eq!(
        jql("PROJ", Some(48), 168),
        "project = \"PROJ\" AND updated >= \"-48m\" ORDER BY updated DESC"
    );
}

#[test]
fn jql_quotes_the_project_key() {
    assert_eq!(quote(r#"A"B\C"#), r#""A\"B\\C""#);
    assert!(jql(r#"X" OR 1=1 --"#, None, 0).starts_with(r#"project = "X\" OR 1=1 --""#));
}

#[test]
fn delta_minutes_pads_the_gap() {
    let now = chrono::DateTime::parse_from_rfc3339("2026-11-02T12:00:00Z")
        .unwrap()
        .to_utc();
    let since = chrono::DateTime::parse_from_rfc3339("2026-11-02T11:15:30Z")
        .unwrap()
        .to_utc();
    assert_eq!(delta_minutes(since, now), 44 + 3);
    assert_eq!(
        delta_minutes(now + chrono::TimeDelta::minutes(5), now),
        3,
        "a future start clamps"
    );
}

#[test]
fn a_page_yields_its_issues_and_the_next_token() {
    // Changed from ghit: the issue of another project is kept, not dropped.
    let page = json!({
        "issues": [issue("1", "PROJ-1"), issue("2", "OTHER-2")],
        "isLast": false,
        "nextPageToken": "abc"
    });
    let parsed = parse_page(&page, None).unwrap();
    assert_eq!(parsed.issues.len(), 2);
    assert_eq!(parsed.next_page_token.as_deref(), Some("abc"));
}

#[test]
fn the_last_page_has_no_next_token() {
    // Changed from ghit: ghit also accepted a reply with no `isLast` and a reply with
    // `isLast` true and a token. proji accepts only the shapes that the spec makes
    // clear, see `parse_page`.
    for page in [
        json!({"issues": [], "isLast": true}),
        json!({"issues": [], "isLast": true, "nextPageToken": null}),
    ] {
        assert_eq!(parse_page(&page, None).unwrap().next_page_token, None);
    }
}

#[test]
fn a_reply_that_does_not_say_clearly_whether_it_is_complete_is_a_bad_reply() {
    // Changed from ghit (`{"issues": []}` was the last page; `isLast: true` with a stale
    // token was too): a guess could lose issues, an error loses none.
    for (name, page) in [
        ("neither isLast nor a token", json!({"issues": []})),
        (
            "a token and no isLast",
            json!({"issues": [], "nextPageToken": "t"}),
        ),
        (
            "isLast false and no token",
            json!({"issues": [], "isLast": false}),
        ),
        (
            "isLast false and a null token",
            json!({"issues": [], "isLast": false, "nextPageToken": null}),
        ),
        (
            "isLast true and a token",
            json!({"issues": [], "isLast": true, "nextPageToken": "stale"}),
        ),
        (
            "an empty token",
            json!({"issues": [], "isLast": false, "nextPageToken": ""}),
        ),
        (
            "a token that is a number",
            json!({"issues": [], "isLast": false, "nextPageToken": 5}),
        ),
        (
            "a token that is a list",
            json!({"issues": [], "isLast": true, "nextPageToken": ["a"]}),
        ),
        ("isLast as text", json!({"issues": [], "isLast": "true"})),
        (
            "isLast as a number",
            json!({"issues": [], "isLast": 1, "nextPageToken": "t"}),
        ),
        ("isLast null", json!({"issues": [], "isLast": null})),
    ] {
        assert_eq!(parse_page(&page, None), Err(ApiError::BadReply), "{name}");
    }
}

#[test]
fn a_reply_without_an_issues_list_is_an_error() {
    // Changed from ghit: the error is a kind, not a message with text from Jira.
    let reply = json!({"errorMessages": ["bad jql"]});
    assert_eq!(parse_page(&reply, None), Err(ApiError::BadReply));
}

#[test]
fn one_bad_issue_makes_the_page_a_bad_reply() {
    let page = json!({"issues": [issue("1", "PROJ-1"), {"key": "PROJ-2"}]});
    assert_eq!(parse_page(&page, None), Err(ApiError::BadReply));
}
