//! Jira writes, local test server only. Nothing here may run against a real
//! site: every test serves a fake on 127.0.0.1. None of these tests have been
//! run.

mod common;

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use jira::api::{Client, Timeouts};
use jira::endpoint::resolve;
use jira::secret::Secret;
use jira::writes::{RankTo, WriteClient, WriteOutcome, split_groups};

use common::{EMAIL, FAKE_TOKEN, Reply, Server, block_on};

fn quick() -> Timeouts {
    Timeouts {
        connect: Duration::from_secs(2),
        total: Duration::from_secs(5),
    }
}

fn client_at(base: &str, timeouts: Timeouts) -> Client {
    let endpoint = resolve("https://example.atlassian.net", Some(base)).unwrap();
    assert!(endpoint.local);
    Client::new(
        endpoint,
        EMAIL.to_owned(),
        Secret::new(FAKE_TOKEN.to_owned()),
        timeouts,
    )
    .unwrap()
}

fn client_for(server: &Server) -> Client {
    client_at(&server.base(), quick())
}

fn writer(server: &Server) -> WriteClient {
    WriteClient::for_test_server(&client_for(server)).expect("local endpoint must give a client")
}

fn writer_at(base: &str, total: Duration) -> WriteClient {
    let timeouts = Timeouts {
        connect: Duration::from_secs(2),
        total,
    };
    WriteClient::for_test_server(&client_at(base, timeouts)).unwrap()
}

fn retrying(server: &Server) -> Client {
    client_for(server).with_retry(jira::api::Retry {
        tries: 3,
        waits: vec![Duration::ZERO],
        jitter_percent: 0,
        longest_wait: Duration::from_secs(30),
        sleep: Arc::new(|_| {
            Box::pin(async {}) as std::pin::Pin<Box<dyn Future<Output = ()> + Send>>
        }),
        clock: Arc::new(SystemTime::now),
        random: Arc::new(|| 0.0),
    })
}

fn no_rank() -> RankTo {
    RankTo {
        before: None,
        after: None,
        field: None,
    }
}

fn after_nine() -> RankTo {
    RankTo {
        after: Some("9".to_owned()),
        ..no_rank()
    }
}

/// Every write sends exactly one request, even with a retry policy.
fn one_request(server: &Server) {
    assert_eq!(server.requests().len(), 1, "a write is sent exactly once");
}

/// One status table: a fresh server per status, one checked write each.
fn status_table(cases: &[(u16, WriteOutcome)], check: impl Fn(WriteClient, WriteOutcome, u16)) {
    // `&(status, outcome)` copies both out: the server handler must be `'static`.
    for &(status, outcome) in cases {
        let server = Server::start(move |_| Reply::json(status, "{}"));
        check(writer(&server), outcome, status);
        one_request(&server);
    }
}

/// A loopback address where nothing listens (the listener is dropped).
fn dead_port() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    format!("http://{addr}")
}

/// A loopback address that reads one request, then closes without an answer.
fn black_hole() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        use std::io::Read;
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buffer = [0u8; 4096];
            let _ = stream.read(&mut buffer);
        }
    });
    format!("http://{addr}")
}

fn one_id() -> Vec<String> {
    vec!["1".to_owned()]
}

#[test]
fn transition_sends_exact_request_and_done_on_204() {
    let server = Server::start(|_| Reply::json(204, ""));
    let result = block_on(writer(&server).transition_issue("10001", "5"));
    assert_eq!(result.outcome, WriteOutcome::Done);
    one_request(&server);
    let seen = server.requests();
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/rest/api/3/issue/10001/transitions");
    assert_eq!(seen[0].body, r#"{"transition":{"id":"5"}}"#);
    common::assert_clean(&seen[0].path);
    common::assert_clean(&seen[0].body);
}

#[test]
fn each_transition_status_maps_to_its_result() {
    use WriteOutcome::{Done, Rejected, Unclear};
    let cases = [
        (204, Done),
        (400, Rejected),
        (401, Rejected),
        (404, Rejected),
        (409, Unclear),
        (422, Unclear),
        (429, Unclear),
        (500, Unclear),
        (503, Unclear),
        (418, Unclear),
    ];
    status_table(&cases, |writer, outcome, status| {
        let result = block_on(writer.transition_issue("10001", "5"));
        assert_eq!(result.outcome, outcome, "status {status}");
        common::assert_clean(&format!("{:?}", result));
    });
}

#[test]
fn assign_sets_clears_and_refuses_shortcuts() {
    let server = Server::start(|_| Reply::json(204, ""));
    let writer = writer(&server);
    let set = block_on(writer.assign_issue("10001", Some("5b10ac8d82e05b22cc7d4ef5")));
    assert_eq!(set.outcome, WriteOutcome::Done);
    let clear = block_on(writer.assign_issue("10001", None));
    assert_eq!(clear.outcome, WriteOutcome::Done);
    assert_eq!(server.requests().len(), 2);
    let seen = server.requests();
    assert_eq!(seen[0].method, "PUT");
    assert_eq!(seen[0].path, "/rest/api/3/issue/10001/assignee");
    assert_eq!(seen[0].body, r#"{"accountId":"5b10ac8d82e05b22cc7d4ef5"}"#);
    assert_eq!(seen[1].body, r#"{"accountId":null}"#);
    // Never -1, empty or with control characters: refused before anything is sent. A name the
    // account-ID shape cannot tell from an ID (like "Bob", shaped like "abc" which must be
    // sent) is Jira's to reject, not the client's to guess.
    for bad in [Some("-1"), Some(""), Some("a\nb")] {
        let before = server.requests().len();
        let result = block_on(writer.assign_issue("10001", bad));
        assert_eq!(result.outcome, WriteOutcome::NotSent, "{bad:?}");
        assert_eq!(
            server.requests().len(),
            before,
            "nothing is sent for {bad:?}"
        );
    }
}

#[test]
fn each_assign_status_maps_to_its_result() {
    use WriteOutcome::{Done, Rejected, Unclear};
    let cases = [
        (204, Done),
        (400, Rejected),
        (403, Rejected),
        (404, Rejected),
        (401, Unclear),
        (500, Unclear),
    ];
    status_table(&cases, |writer, outcome, status| {
        let result = block_on(writer.assign_issue("10001", Some("abc")));
        assert_eq!(result.outcome, outcome, "status {status}");
    });
}

#[test]
fn a_label_change_sends_one_operation_and_never_the_list() {
    let server = Server::start(|_| Reply::json(204, ""));
    let writer = writer(&server);
    let added = block_on(writer.change_label("10001", "front-end", true));
    assert_eq!(added.outcome, WriteOutcome::Done);
    // A label that breaks Jira's rules can still be removed.
    let removed = block_on(writer.change_label("10001", "two words", false));
    assert_eq!(removed.outcome, WriteOutcome::Done);
    let seen = server.requests();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0].method, "PUT");
    assert_eq!(seen[0].path, "/rest/api/3/issue/10001");
    assert_eq!(
        seen[0].body,
        r#"{"update":{"labels":[{"add":"front-end"}]}}"#
    );
    assert_eq!(
        seen[1].body,
        r#"{"update":{"labels":[{"remove":"two words"}]}}"#
    );
    let long = "a".repeat(256);
    for (issue, label, add) in [
        ("10001", "", true),
        ("10001", "", false),
        ("10001", "two words", true),
        ("10001", long.as_str(), true),
        ("PR-1", "fine", true),
    ] {
        let result = block_on(writer.change_label(issue, label, add));
        assert_eq!(result.outcome, WriteOutcome::NotSent, "{issue} {label:?}");
    }
    assert_eq!(server.requests().len(), 2, "nothing else was sent");
}

#[test]
fn each_label_status_maps_to_its_result() {
    use WriteOutcome::{Done, Rejected, Unclear};
    let cases = [
        (204, Done),
        (200, Unclear),
        (400, Rejected),
        (401, Rejected),
        (403, Rejected),
        (404, Rejected),
        (409, Unclear),
        (422, Unclear),
        (429, Unclear),
        (500, Unclear),
        (307, Unclear),
    ];
    status_table(&cases, |writer, outcome, status| {
        let result = block_on(writer.change_label("10001", "x", true));
        assert_eq!(result.outcome, outcome, "status {status}");
    });
}

#[test]
fn comment_sends_adf_and_returns_the_new_id() {
    let server = Server::start(|_| Reply::json(201, r#"{"id":"10000"}"#));
    let result = block_on(writer(&server).add_comment("10001", "first\n\nsecond"));
    assert_eq!(result.outcome, WriteOutcome::Done);
    assert_eq!(result.comment_id.as_deref(), Some("10000"));
    assert!(result.wait.is_none());
    one_request(&server);
    let seen = server.requests();
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/rest/api/3/issue/10001/comment");
    let body: serde_json::Value = serde_json::from_str(&seen[0].body).unwrap();
    assert_eq!(body["body"]["type"], "doc");
    common::assert_clean(&format!("{:?}", result));
}

#[test]
fn each_comment_status_maps_to_its_result() {
    use WriteOutcome::{Rejected, Unclear};
    let cases = [
        (400, Rejected),
        (401, Rejected),
        (404, Rejected),
        (413, Rejected),
        (409, Unclear),
        (500, Unclear),
        (429, Unclear),
    ];
    status_table(&cases, |writer, outcome, status| {
        let result = block_on(writer.add_comment("10001", "hi"));
        assert_eq!(result.outcome, outcome, "status {status}");
        assert!(result.comment_id.is_none(), "no ID is guessed");
    });
}

#[test]
fn bad_json_after_201_is_unclear_and_bad_text_is_not_sent() {
    let server = Server::start(|_| Reply::json(201, "{not json"));
    let result = block_on(writer(&server).add_comment("10001", "hi"));
    assert_eq!(result.outcome, WriteOutcome::Unclear);
    assert_eq!(
        block_on(writer(&server).add_comment("10001", "  \n ")).outcome,
        WriteOutcome::NotSent
    );
    let long = "x".repeat(30_001);
    assert_eq!(
        block_on(writer(&server).add_comment("10001", &long)).outcome,
        WriteOutcome::NotSent
    );
    assert_eq!(server.requests().len(), 1, "only the 201 went out");
}

#[test]
fn sprint_backlog_board_and_rank_send_exact_requests() {
    let server = Server::start(|_| Reply::json(204, ""));
    let writer = writer(&server);
    let rank_before = RankTo {
        before: Some("9".to_owned()),
        after: None,
        field: Some("10521".to_owned()),
    };
    let sprint =
        block_on(writer.move_to_sprint(&["1".to_owned(), "2".to_owned()], "7", &rank_before));
    assert_eq!(sprint.outcome, WriteOutcome::Done);
    assert_eq!(
        block_on(writer.move_to_backlog(&one_id())).outcome,
        WriteOutcome::Done
    );
    let board = block_on(writer.move_to_board(&one_id(), "3", &no_rank()));
    assert_eq!(board.result.outcome, WriteOutcome::Done);
    assert_eq!(board.done, one_id());
    let back = block_on(writer.move_to_backlog_board(&one_id(), "3", &no_rank()));
    assert_eq!(back.result.outcome, WriteOutcome::Done);
    let rank_after = RankTo {
        before: None,
        after: Some("9".to_owned()),
        field: None,
    };
    let rank = block_on(writer.rank_issues(&one_id(), &rank_after));
    assert_eq!(rank.result.outcome, WriteOutcome::Done);
    assert_eq!(server.requests().len(), 5);
    let seen = server.requests();
    assert_eq!(seen[0].path, "/rest/agile/1.0/sprint/7/issue");
    assert!(seen[0].body.contains(r#""rankBeforeIssue":"9""#));
    assert!(seen[0].body.contains("10521"));
    assert_eq!(seen[1].path, "/rest/agile/1.0/backlog/issue");
    assert_eq!(seen[2].path, "/rest/agile/1.0/board/3/issue");
    assert_eq!(seen[3].path, "/rest/agile/1.0/backlog/3/issue");
    assert_eq!(seen[4].method, "PUT");
    assert_eq!(seen[4].path, "/rest/agile/1.0/issue/rank");
    assert!(seen[4].body.contains(r#""rankAfterIssue":"9""#));
    for request in &seen {
        common::assert_clean(&request.path);
        common::assert_clean(&request.body);
    }
}

#[test]
fn move_status_tables_and_bad_207_are_unclear() {
    use WriteOutcome::{Rejected, Unclear};
    let cases = [
        (400, Rejected),
        (401, Rejected),
        (403, Rejected),
        (404, Rejected),
        (500, Unclear),
    ];
    status_table(&cases, |writer, outcome, status| {
        let sprint = block_on(writer.move_to_sprint(&one_id(), "7", &no_rank()));
        assert_eq!(sprint.outcome, outcome, "sprint {status}");
    });
    status_table(&cases, |writer, outcome, status| {
        let backlog = block_on(writer.move_to_backlog(&one_id()));
        assert_eq!(backlog.outcome, outcome, "backlog {status}");
    });
    // A board 404 is NOT listed in the spec: unclear, not rejected.
    let server = Server::start(|_| Reply::json(404, "{}"));
    let board = block_on(writer(&server).move_to_board(&one_id(), "3", &no_rank()));
    assert_eq!(board.result.outcome, WriteOutcome::Unclear);
    // Bad JSON after 207: every issue unclear, never done as a whole.
    let server = Server::start(|_| Reply::json(207, "not json"));
    let rank =
        block_on(writer(&server).rank_issues(&["1".to_owned(), "2".to_owned()], &after_nine()));
    assert_eq!(rank.result.outcome, WriteOutcome::Unclear);
    assert_eq!(rank.unclear, vec!["1".to_owned(), "2".to_owned()]);
    assert!(rank.done.is_empty());
}

#[test]
fn partial_missing_repeated_and_unknown_207_entries() {
    let body = r#"{"entries":[{"issueId":1,"status":200},{"issueId":2,"status":400},{"issueId":4,"status":503},{"issueId":4,"status":200},{"issueId":99,"status":200}]}"#;
    let server = Server::start(move |_| Reply::json(207, body));
    let asked = ["1", "2", "3", "4"]
        .iter()
        .map(|s| s.to_string())
        .collect::<Vec<_>>();
    let rank = block_on(writer(&server).rank_issues(&asked, &after_nine()));
    assert_ne!(
        rank.result.outcome,
        WriteOutcome::Done,
        "a 207 is never done as a whole"
    );
    assert_eq!(rank.done, vec!["1".to_owned()]);
    assert_eq!(rank.rejected, vec![("2".to_owned(), 400)]);
    assert!(rank.unclear.contains(&"3".to_owned()), "missing is unclear");
    assert!(
        rank.unclear.contains(&"4".to_owned()),
        "repeated is unclear"
    );
    one_request(&server);
}

#[test]
fn bad_ids_zero_and_51_issues_send_nothing() {
    let server = Server::start(|_| Reply::json(204, ""));
    let writer = writer(&server);
    let not_sent = WriteOutcome::NotSent;
    assert_eq!(
        block_on(writer.transition_issue("PR-1", "5")).outcome,
        not_sent
    );
    assert_eq!(
        block_on(writer.transition_issue("10001", "close")).outcome,
        not_sent
    );
    assert_eq!(block_on(writer.assign_issue("key", None)).outcome, not_sent);
    assert_eq!(block_on(writer.move_to_backlog(&[])).outcome, not_sent);
    let many: Vec<String> = (1..=51).map(|n| n.to_string()).collect();
    assert_eq!(block_on(writer.move_to_backlog(&many)).outcome, not_sent);
    assert_eq!(
        block_on(writer.move_to_backlog(&["1".to_owned(), "1".to_owned()])).outcome,
        not_sent
    );
    assert_eq!(
        block_on(writer.move_to_sprint(&one_id(), "s", &no_rank())).outcome,
        not_sent
    );
    let board = block_on(writer.move_to_board(&one_id(), "b", &no_rank()));
    assert_eq!(board.result.outcome, not_sent);
    let both = RankTo {
        before: Some("1".to_owned()),
        after: Some("2".to_owned()),
        field: None,
    };
    assert_eq!(
        block_on(writer.rank_issues(&one_id(), &both))
            .result
            .outcome,
        not_sent
    );
    let nowhere = block_on(writer.rank_issues(&one_id(), &no_rank()));
    assert_eq!(nowhere.result.outcome, not_sent, "a rank needs an anchor");
    assert!(server.requests().is_empty(), "bad input sends nothing");
}

#[test]
fn fifty_issues_go_and_splitting_keeps_order() {
    let fifty: Vec<String> = (1..=50).map(|n| n.to_string()).collect();
    let server = Server::start(|_| Reply::json(204, ""));
    assert_eq!(
        block_on(writer(&server).move_to_backlog(&fifty)).outcome,
        WriteOutcome::Done
    );
    one_request(&server);
    // Splitting and order live in `split_groups`; here the full batch wire shape is checked.
    assert_eq!(split_groups(&fifty, 50).len(), 1);
    let long: Vec<String> = (0..120).map(|n| n.to_string()).collect();
    let groups = split_groups(&long, 50);
    assert_eq!(
        [groups[0].len(), groups[1].len(), groups[2].len()],
        [50, 50, 20]
    );
    assert_eq!(groups.into_iter().flatten().collect::<Vec<_>>(), long);
}

#[test]
fn redirects_are_never_followed_whatever_the_kind() {
    for status in [301, 302, 303, 307, 308] {
        let server = Server::start(move |request| {
            if request.path.starts_with("/second") {
                return Reply::json(204, "");
            }
            Reply {
                status,
                headers: vec![("Location".to_owned(), "/second".to_owned())],
                body: String::new(),
                delay: Duration::ZERO,
            }
        });
        let result = block_on(writer(&server).transition_issue("10001", "5"));
        assert_eq!(result.outcome, WriteOutcome::Unclear, "status {status}");
        assert_eq!(
            server.requests().len(),
            1,
            "status {status}: exactly one request"
        );
        assert!(
            server
                .requests()
                .iter()
                .all(|r| !r.path.starts_with("/second"))
        );
    }
}

#[test]
fn a_retry_policy_and_rate_limits_still_send_exactly_once() {
    for status in [429, 500, 503] {
        let server = Server::start(move |_| Reply {
            status,
            headers: vec![("Retry-After".to_owned(), "120".to_owned())],
            body: "{}".to_owned(),
            delay: Duration::ZERO,
        });
        let writer = WriteClient::for_test_server(&retrying(&server)).unwrap();
        let result = block_on(writer.transition_issue("10001", "5"));
        assert_eq!(result.outcome, WriteOutcome::Unclear, "status {status}");
        assert_eq!(
            server.requests().len(),
            1,
            "status {status}: no retry of a write"
        );
        if status != 500 {
            assert_eq!(result.wait, Some(Duration::from_secs(120)));
        }
    }
}

#[test]
fn a_closed_gate_sends_nothing() {
    let server = Server::start(|_| Reply::json(204, ""));
    let endpoint = resolve("https://example.atlassian.net", Some(&server.base())).unwrap();
    let gate: Arc<dyn Fn() -> bool + Send + Sync> = Arc::new(|| false);
    let client = Client::new(
        endpoint,
        EMAIL.to_owned(),
        Secret::new(FAKE_TOKEN.to_owned()),
        quick(),
    )
    .unwrap()
    .with_gate(gate);
    let writer = WriteClient::for_test_server(&client).unwrap();
    assert_eq!(
        block_on(writer.transition_issue("10001", "5")).outcome,
        WriteOutcome::NotSent
    );
    assert!(server.requests().is_empty());
}

#[test]
fn a_real_site_client_cannot_make_a_write_client() {
    let endpoint = resolve("https://example.atlassian.net", None).unwrap();
    assert!(!endpoint.local);
    let client = Client::new(
        endpoint,
        EMAIL.to_owned(),
        Secret::new(FAKE_TOKEN.to_owned()),
        quick(),
    )
    .unwrap();
    assert!(WriteClient::for_test_server(&client).is_none());
    // The constructor is the only way in (private fields, no Default): with
    // None, no write method can run, so nothing is ever sent.
}

#[test]
fn timeouts_before_and_after_the_server_reads_are_unclear() {
    // The server reads the request, then answers too late.
    let server = Server::start(|_| Reply::json(204, "").slow(Duration::from_secs(4)));
    let writer = writer_at(&server.base(), Duration::from_millis(400));
    assert_eq!(
        block_on(writer.transition_issue("10001", "5")).outcome,
        WriteOutcome::Unclear
    );
    // The server never answers at all: also unclear, since it may have read it.
    let hanging = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = hanging.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        if hanging.accept().is_ok() {
            std::thread::sleep(Duration::from_secs(4));
        }
    });
    let writer = writer_at(&format!("http://{addr}"), Duration::from_millis(400));
    assert_eq!(
        block_on(writer.transition_issue("10001", "5")).outcome,
        WriteOutcome::Unclear
    );
}

#[test]
fn refused_before_sending_is_not_sent_but_a_broken_reply_is_unclear() {
    // Nothing listens: reqwest proves the refused connection (is_connect).
    let writer = writer_at(&dead_port(), Duration::from_secs(5));
    assert_eq!(
        block_on(writer.transition_issue("10001", "5")).outcome,
        WriteOutcome::NotSent
    );
    // A close after the request was read is unclear: the change may have happened.
    let writer = writer_at(&black_hole(), Duration::from_secs(5));
    assert_eq!(
        block_on(writer.transition_issue("10001", "5")).outcome,
        WriteOutcome::Unclear
    );
}

#[test]
fn transitions_read_available_and_needs_fields() {
    let body = r#"{"transitions":[{"id":"5","name":"Close","isAvailable":true,"hasScreen":false,"to":{"id":"6","name":"Closed","statusCategory":{"key":"done"}},"fields":{}},
        {"id":"7","name":"Review","isAvailable":true,"hasScreen":false,"to":{"id":"8","name":"In Review"},"fields":{"resolution":{"required":true,"hasDefaultValue":false}}},
        {"id":"9","name":"Hold","isAvailable":false,"hasScreen":true,"to":{"id":"10","name":"On Hold"},"fields":{}}]}"#;
    let server = Server::start(move |_| Reply::json(200, body));
    let changes = block_on(client_for(&server).allowed_transitions("10001")).unwrap();
    assert_eq!(changes.len(), 3);
    assert!(!changes[0].needs_fields);
    assert!(changes[0].available);
    assert_eq!(changes[0].to_category.as_deref(), Some("done"));
    assert!(changes[1].needs_fields);
    assert!(changes[2].needs_fields);
    let seen = server.requests();
    assert_eq!(seen.len(), 1);
    assert!(seen[0].path.contains("/rest/api/3/issue/10001/transitions"));
    assert!(seen[0].path.contains("expand=transitions.fields"));
    // Unclear reply data counts as needing more, never as none.
    let unclear =
        Server::start(|_| Reply::json(200, r#"{"transitions":[{"id":"5","name":"Close"}]}"#));
    let changes = block_on(client_for(&unclear).allowed_transitions("10001")).unwrap();
    assert!(changes[0].needs_fields);
    common::assert_clean(&format!("{:?}", changes));
}

#[test]
fn assignable_people_skip_no_ids_and_keep_no_email() {
    let body = r#"[{"accountId":"a1","displayName":"Amy","active":true,"emailAddress":"amy@example.com"},{"displayName":"No Id","active":true},{"accountId":"a2","displayName":"Amy","active":false}]"#;
    let server = Server::start(move |_| Reply::json(200, body));
    let people = block_on(client_for(&server).assignable_people("10001", "amy lee", 0)).unwrap();
    assert_eq!(people.len(), 2, "people without an ID are left out");
    assert_eq!(people[0].account_id, "a1");
    assert!(people[0].active);
    assert!(!people[1].active, "inactive people are kept, flagged");
    let seen = server.requests();
    assert!(
        seen[0].path.contains("query=amy%20lee"),
        "query text is encoded"
    );
    assert!(seen[0].path.contains("maxResults=50"));
    assert_eq!(people[0].display_name.as_deref(), Some("Amy"));
    let shown = format!("{:?}", people);
    common::assert_clean(&shown);
    assert!(!shown.contains('@'), "no email in Debug output");
}

#[test]
fn comment_pages_follow_the_strict_rules() {
    let good = r#"{"startAt":0,"total":1,"maxResults":100,"comments":[{"id":"10","author":{"accountId":"a1","displayName":"Amy"},"created":"2021-01-17T12:34:00.000+0000","body":null}]}"#;
    let server = Server::start(move |_| Reply::json(200, good));
    let page = block_on(client_for(&server).comment_page("10001", 0)).unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.comments.len(), 1);
    let bad_total = r#"{"startAt":5,"total":1,"comments":[]}"#;
    let bad_empty = r#"{"startAt":0,"total":2,"comments":[]}"#;
    let bad_repeat = r#"{"startAt":0,"total":1,"comments":[{"id":"10"},{"id":"10"}]}"#;
    for bad in [bad_total, bad_empty, bad_repeat] {
        let server = Server::start(move |_| Reply::json(200, bad));
        assert!(block_on(client_for(&server).comment_page("10001", 0)).is_err());
    }
}

#[test]
fn the_lists_of_a_batch_agree_with_its_result() {
    let lists =
        |r: &jira::writes::BatchMoveResult| (r.done.len(), r.rejected.len(), r.unclear.len());
    let server = Server::start(|_| Reply::json(403, "{}"));
    let no = block_on(writer(&server).rank_issues(&one_id(), &after_nine()));
    assert_eq!(no.result.outcome, WriteOutcome::Rejected);
    assert_eq!(lists(&no), (0, 0, 0), "a clear no is never also unclear");
    let closed = client_for(&server).with_gate(Arc::new(|| false));
    let held = block_on(
        WriteClient::for_test_server(&closed)
            .unwrap()
            .move_to_board(&one_id(), "3", &no_rank()),
    );
    assert_eq!(held.result.outcome, WriteOutcome::NotSent);
    assert_eq!(lists(&held), (0, 0, 0), "not sent is never unclear");
    let server = Server::start(|_| Reply::json(500, "{}"));
    let maybe = block_on(writer(&server).rank_issues(&one_id(), &after_nine()));
    assert_eq!(maybe.result.outcome, WriteOutcome::Unclear);
    assert_eq!(lists(&maybe), (0, 0, 1));
}

/// A server that answers the first request and says it keeps the connection open, then closes it.
/// A client that reuses connections could send the second write twice.
#[test]
fn each_write_uses_its_own_connection() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut seen = Vec::new();
            let mut buffer = [0u8; 4096];
            while !seen.ends_with(b"}}") {
                let n = stream.read(&mut buffer).unwrap();
                assert!(n > 0, "the request ended early");
                seen.extend_from_slice(&buffer[..n]);
            }
            stream
                .write_all(b"HTTP/1.1 204 No Content\r\nConnection: keep-alive\r\n\r\n")
                .unwrap();
            // The client closes it: nothing else comes on this connection.
            assert_eq!(stream.read(&mut buffer).unwrap_or(0), 0);
        }
    });
    let writer = writer_at(&base, Duration::from_secs(5));
    block_on(async {
        for _ in 0..2 {
            let result = writer.transition_issue("1", "11").await;
            assert_eq!(result.outcome, WriteOutcome::Done);
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    });
    server.join().unwrap();
}
