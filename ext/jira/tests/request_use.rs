//! Every try that is sent is counted once, with what Jira says about its limit (story 6.5). Only
//! local servers, and each test has its own record.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use jira::api::{Client, Retry, Timeouts};
use jira::endpoint::resolve;
use jira::secret::Secret;
use jira::usage::{Usage, UseLevel};
use jira::writes::WriteClient;

use common::{EMAIL, FAKE_TOKEN, Reply, Server, block_on};

fn record() -> Arc<Usage> {
    Arc::new(Usage::new(Arc::new(|| Duration::from_secs(1000))))
}

fn client(base: &str, usage: &Arc<Usage>) -> Client {
    let timeouts = Timeouts {
        connect: Duration::from_secs(2),
        total: Duration::from_secs(5),
    };
    let mut retry = Retry::standard(Arc::new(SystemTime::now));
    retry.sleep = Arc::new(|_| Box::pin(async {}));
    Client::new(
        resolve("https://example.atlassian.net", Some(base)).unwrap(),
        EMAIL.to_owned(),
        Secret::new(FAKE_TOKEN.to_owned()),
        timeouts,
    )
    .unwrap()
    .with_retry(retry)
    .with_usage(usage.clone())
}

fn with(mut reply: Reply, headers: &[(&str, &str)]) -> Reply {
    for (name, value) in headers {
        reply
            .headers
            .push(((*name).to_owned(), (*value).to_owned()));
    }
    reply
}

fn has(usage: &Usage, line: &str) -> bool {
    usage.read().lines.iter().any(|one| one == line)
}

#[test]
fn each_retry_of_a_read_counts_and_the_answers_set_the_light() {
    let usage = record();
    let seen = Arc::new(AtomicUsize::new(0));
    let number = seen.clone();
    let server = Server::start(move |_| match number.fetch_add(1, Ordering::SeqCst) {
        0 | 1 => Reply::json(429, "{}"),
        _ => with(
            Reply::ok("{}"),
            &[
                ("X-RateLimit-Limit", "350"),
                ("X-RateLimit-Remaining", "12"),
            ],
        ),
    });
    block_on(client(&server.base(), &usage).get("/rest/api/3/myself")).unwrap();
    assert_eq!(seen.load(Ordering::SeqCst), 3);
    assert!(has(&usage, "Last minute: 3 requests"), "{:?}", usage.read());
    assert!(has(&usage, "Other 3"));
    assert!(has(&usage, "Limited by Jira in the last hour: 2 times"));
    assert!(has(&usage, "Least left in the last minute: 12 of 350"));
    assert_eq!(usage.read().level, UseLevel::Limited);
}

#[test]
fn a_good_answer_near_the_limit_and_one_with_a_long_wait() {
    let usage = record();
    let server = Server::start(|_| with(Reply::ok("{}"), &[("X-RateLimit-NearLimit", "true")]));
    block_on(client(&server.base(), &usage).get("/rest/agile/1.0/board?x=1")).unwrap();
    assert_eq!(usage.read().level, UseLevel::Near);
    assert!(has(&usage, "Boards 1"));

    // A wait counts also for a client that never retries, such as the check of a token.
    for status in [429, 503] {
        let usage = record();
        let server =
            Server::start(move |_| with(Reply::json(status, "{}"), &[("Retry-After", "120")]));
        let mut plain = client(&server.base(), &usage);
        plain = plain.with_retry({
            let mut once = Retry::standard(Arc::new(SystemTime::now));
            once.tries = 1;
            once
        });
        assert!(block_on(plain.get("/rest/api/3/myself")).is_err());
        assert_eq!(usage.read().level, UseLevel::Limited, "{status}");
        assert!(
            has(&usage, "Jira asked proji to wait: 2 min left"),
            "{status}"
        );
        assert!(has(&usage, "Last minute: 1 request"), "{status}");
    }
}

#[test]
fn a_client_with_no_retries_reports_a_wait_too() {
    let usage = record();
    let server = Server::start(|_| with(Reply::json(429, "{}"), &[("Retry-After", "120")]));
    let plain = Client::new(
        resolve("https://example.atlassian.net", Some(&server.base())).unwrap(),
        EMAIL.to_owned(),
        Secret::new(FAKE_TOKEN.to_owned()),
        Timeouts::default(),
    )
    .unwrap()
    .with_usage(usage.clone());
    assert!(block_on(plain.get("/rest/api/3/myself")).is_err());
    assert!(
        has(&usage, "Jira asked proji to wait: 2 min left"),
        "{:?}",
        usage.read()
    );
}

#[test]
fn a_change_counts_once_and_so_does_a_try_that_gets_no_answer() {
    let usage = record();
    let server = Server::start(|_| {
        with(
            Reply::json(429, "{}"),
            &[
                ("Retry-After", "40"),
                ("X-RateLimit-Limit", "50"),
                ("X-RateLimit-Remaining", "0"),
            ],
        )
    });
    let writer = WriteClient::for_test_server(&client(&server.base(), &usage)).unwrap();
    block_on(writer.assign_issue("101", None));
    assert_eq!(server.requests().len(), 1, "a change is never tried again");
    assert!(has(&usage, "Changes 1"), "{:?}", usage.read());
    assert!(has(&usage, "Least left in the last minute: 0 of 50"));
    assert!(has(&usage, "Jira asked proji to wait: 40 s left"));

    // Nothing listens on this port any more. A try with no answer was still sent.
    let usage = record();
    let base = {
        let gone = Server::start(|_| Reply::ok("{}"));
        gone.base()
    };
    let lost = client(&base, &usage);
    assert!(block_on(lost.get("/rest/api/3/issue/101")).is_err());
    let read = usage.read();
    assert!(
        read.lines.iter().any(|line| line.starts_with("Details ")),
        "{read:?}"
    );
    assert_eq!(read.level, UseLevel::NoData);
}

#[test]
fn what_is_stopped_before_it_is_sent_does_not_count_and_nothing_private_is_kept() {
    let usage = record();
    let server = Server::start(|_| Reply::ok("{}"));
    let open = client(&server.base(), &usage);
    let closed = open.clone().with_gate(Arc::new(|| false));
    assert!(block_on(closed.get("/rest/api/3/myself")).is_err());
    let writer = WriteClient::for_test_server(&closed).unwrap();
    block_on(writer.assign_issue("101", None));
    assert!(block_on(open.post("/rest/api/3/issue/101/comment", &serde_json::json!({}))).is_err());
    assert!(server.requests().is_empty());
    assert!(has(&usage, "Last hour: 0 requests"), "{:?}", usage.read());

    block_on(open.get("/rest/api/3/issue/777001?fields=secret-field")).unwrap();
    let text = format!("{:?}", usage.read());
    for private in [
        "777001",
        "secret-field",
        "/rest",
        "example",
        EMAIL,
        FAKE_TOKEN,
    ] {
        assert!(!text.contains(private), "{private}");
    }
}
