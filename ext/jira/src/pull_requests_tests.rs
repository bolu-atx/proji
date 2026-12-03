// Story 4.6: the summary names the sources, the detail reply gives the pull requests, and the order and the URL rules.
// The replies are made-up data in the shape a real site gave on 2026-12-03 (#125).
use serde_json::json;

use super::*;

const SOURCE: &str = "oAuth-com.github.integration.production";

fn summary(count: u64, by: serde_json::Value) -> Value {
    json!({ "errors": [], "summary": { "pullrequest": { "overall": { "count": count, "state": "OPEN", "open": true }, "byInstanceType": by } } })
}

fn pull(id: &str, status: &str, url: &str, updated: &str) -> Value {
    json!({
        "id": id, "name": format!("Change {id}"), "status": status, "url": url, "lastUpdate": updated,
        "repositoryName": "example/app", "author": { "name": "A Person", "avatar": "https://example.com/a.png" },
        "reviewers": [], "commentCount": 0
    })
}

fn detail(pulls: Vec<Value>) -> Value {
    json!({ "errors": [], "detail": [{ "branches": [], "pullRequests": pulls, "repositories": [], "_instance": { "type": SOURCE } }] })
}

#[test]
fn no_pull_requests_needs_no_detail_read() {
    assert_eq!(sources(&summary(0, json!({}))), Some(vec![]));
}

#[test]
fn only_sources_with_pull_requests_are_read() {
    let by = json!({ SOURCE: { "count": 2, "name": "GitHub" }, "other-source": { "count": 0 } });
    assert_eq!(sources(&summary(2, by)), Some(vec![SOURCE.to_owned()]));
}

#[test]
fn a_summary_of_another_shape_or_a_strange_source_is_unavailable() {
    assert_eq!(sources(&json!({ "summary": {} })), None);
    assert_eq!(
        sources(&summary(1, json!({ "bad/key?x=1": { "count": 1 } }))),
        None
    );
    let many: serde_json::Map<String, Value> = (0..=MAX_SOURCES)
        .map(|i| (format!("s{i}"), json!({ "count": 1 })))
        .collect();
    assert_eq!(sources(&summary(6, Value::Object(many))), None);
}

#[test]
fn a_detail_reply_gives_each_pull_request_with_its_state_and_utc_time() {
    let found = parse_detail(&detail(vec![pull(
        "#2",
        "DRAFT",
        "https://github.com/example/app/pull/2",
        "2026-12-03T10:00:00.000+0100",
    )]))
    .unwrap();
    assert_eq!(
        found,
        vec![PullRequest {
            number: "#2".into(),
            title: "Change #2".into(),
            state: PullState::Draft,
            url: "https://github.com/example/app/pull/2".into(),
            repository: "example/app".into(),
            updated: Some("2026-12-03T09:00:00Z".into()),
        }]
    );
}

#[test]
fn a_url_that_is_not_github_s_is_left_out() {
    let bad = [
        "http://github.com/example/app/pull/1",
        "https://github.com.evil.example/x",
        "https://evil.example/https://github.com/",
        "https://github.com/a b",
        "https://github.com/@evil.example",
        "javascript:alert(1)",
    ];
    let pulls = bad.iter().map(|url| pull("#1", "OPEN", url, "")).collect();
    assert_eq!(parse_detail(&detail(pulls)), Some(vec![]));
}

#[test]
fn an_unknown_state_is_unknown_and_closed_is_declined() {
    assert_eq!(PullState::of("SUPERSEDED"), PullState::Unknown);
    assert_eq!(PullState::of("closed"), PullState::Declined);
    for state in [
        PullState::Open,
        PullState::Draft,
        PullState::Merged,
        PullState::Declined,
        PullState::Unknown,
    ] {
        assert_eq!(PullState::of(state.name()), state);
    }
}

#[test]
fn a_detail_reply_of_another_shape_is_unavailable() {
    assert_eq!(
        parse_detail(&json!({ "detail": [{ "pullRequests": {} }] })),
        None
    );
    assert_eq!(parse_detail(&json!({ "errors": [] })), None);
}

#[test]
fn open_and_draft_come_first_then_the_newest_and_a_repeat_is_kept_once() {
    let at = |n: &str, state, updated: &str| PullRequest {
        number: n.into(),
        title: n.into(),
        state,
        url: format!("https://github.com/x/y/pull/{n}"),
        repository: "x/y".into(),
        updated: Some(updated.into()),
    };
    let list = vec![
        at("1", PullState::Merged, "2026-12-03T00:00:00Z"),
        at("2", PullState::Open, "2026-12-01T00:00:00Z"),
        at("3", PullState::Draft, "2026-12-02T00:00:00Z"),
        at("2", PullState::Open, "2026-12-01T00:00:00Z"),
    ];
    let order: Vec<_> = ordered(list).into_iter().map(|p| p.number).collect();
    assert_eq!(order, ["3", "2", "1"]);
}
