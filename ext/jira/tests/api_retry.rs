//! Retries and `Retry-After` (story 3.2): which failures are retried, how often and after how long,
//! when a wait is too long to wait for, and that a stop ends a wait at once. The waits are recorded by
//! a sleeper that returns at once, so no test really waits. NONE of these tests has been run.

mod common;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use jira::api::{ApiError, Client, Retry, Timeouts};
use jira::endpoint::resolve;
use jira::secret::Secret;
use jira::sync::cancel::{Cancel, Stopped};

use common::{EMAIL, FAKE_TOKEN, Reply, Server, block_on};

/// Sun, 06 Nov 1994 08:49:37 GMT.
fn fixed_now() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(784_111_777)
}

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

fn quick() -> Timeouts {
    Timeouts {
        connect: secs(2),
        total: secs(5),
    }
}

/// A policy like the sync's, with no jitter and a sleeper that records the waits.
fn policy() -> (Retry, Arc<Mutex<Vec<Duration>>>) {
    let waits: Arc<Mutex<Vec<Duration>>> = Arc::default();
    let seen = waits.clone();
    let mut retry = Retry::standard(Arc::new(fixed_now));
    retry.random = Arc::new(|| 0.0);
    retry.sleep = Arc::new(move |wait| {
        seen.lock().unwrap().push(wait);
        Box::pin(async {})
    });
    (retry, waits)
}

fn client(base: &str, timeouts: Timeouts, retry: Option<Retry>) -> Client {
    let endpoint = resolve("https://example.atlassian.net", Some(base)).unwrap();
    let client = Client::new(
        endpoint,
        EMAIL.to_owned(),
        Secret::new(FAKE_TOKEN.to_owned()),
        timeouts,
    )
    .unwrap();
    match retry {
        Some(retry) => client.with_retry(retry),
        None => client,
    }
}

fn get(client: &Client) -> Result<serde_json::Value, ApiError> {
    block_on(client.get("/rest/api/3/myself"))
}

/// A server that answers `status` (with these headers) `fails` times, and then 200.
fn flaky(fails: usize, status: u16, headers: &[(&str, &str)]) -> Server {
    let headers: Vec<(String, String)> = headers
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    let seen = Arc::new(Mutex::new(0usize));
    Server::start(move |_| {
        let mut count = seen.lock().unwrap();
        *count += 1;
        if *count <= fails {
            let mut reply = Reply::json(status, "{}");
            reply.headers.extend(headers.clone());
            reply
        } else {
            Reply::ok(r#"{"ok":true}"#)
        }
    })
}

#[test]
fn a_client_without_a_policy_never_retries() {
    let server = flaky(5, 503, &[]);
    assert_eq!(
        get(&client(&server.base(), quick(), None)),
        Err(ApiError::Status(503))
    );
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn each_retried_status_is_tried_three_times_in_all_with_waits_of_one_and_two_seconds() {
    for status in [429, 502, 503, 504] {
        let server = flaky(10, status, &[]);
        let (retry, waits) = policy();
        let error = get(&client(&server.base(), quick(), Some(retry))).unwrap_err();
        assert_eq!(error, ApiError::Status(status), "{status}");
        assert_eq!(server.requests().len(), 3, "{status}: 3 tries in all");
        assert_eq!(*waits.lock().unwrap(), [secs(1), secs(2)], "{status}");
    }
}

#[test]
fn a_request_that_works_on_a_retry_gives_its_reply() {
    let server = flaky(2, 502, &[]);
    let (retry, waits) = policy();
    let value = get(&client(&server.base(), quick(), Some(retry))).unwrap();
    assert_eq!(value["ok"], true);
    assert_eq!(server.requests().len(), 3);
    assert_eq!(waits.lock().unwrap().len(), 2);
}

#[test]
fn a_network_error_and_a_timeout_are_retried() {
    let (retry, waits) = policy();
    // Nothing listens on port 1.
    let error = get(&client("http://127.0.0.1:1", quick(), Some(retry))).unwrap_err();
    assert_eq!(error, ApiError::Network);
    assert_eq!(waits.lock().unwrap().len(), 2, "three tries, two waits");

    let server = Server::start(|_| Reply::ok("{}").slow(Duration::from_millis(700)));
    let short = Timeouts {
        connect: secs(1),
        total: Duration::from_millis(150),
    };
    let (retry, waits) = policy();
    let error = get(&client(&server.base(), short, Some(retry))).unwrap_err();
    assert_eq!(error, ApiError::Timeout);
    assert_eq!(waits.lock().unwrap().len(), 2);
    assert_eq!(server.requests().len(), 3);
}

#[test]
fn the_other_statuses_and_bad_json_are_never_retried() {
    for status in [400, 401, 403, 404, 500, 501] {
        let server = flaky(10, status, &[("Retry-After", "1")]);
        let (retry, waits) = policy();
        assert!(get(&client(&server.base(), quick(), Some(retry))).is_err());
        assert_eq!(server.requests().len(), 1, "{status}");
        assert!(waits.lock().unwrap().is_empty(), "{status}");
    }
    let server = Server::start(|_| Reply::ok("{not json"));
    let (retry, waits) = policy();
    assert_eq!(
        get(&client(&server.base(), quick(), Some(retry))),
        Err(ApiError::BadReply)
    );
    assert_eq!(server.requests().len(), 1);
    assert!(waits.lock().unwrap().is_empty());
}

#[test]
fn a_post_is_retried_with_the_same_body() {
    let server = flaky(1, 503, &[]);
    let (retry, _) = policy();
    let client = client(&server.base(), quick(), Some(retry));
    let body = serde_json::json!({"jql": "x"});
    assert!(block_on(client.post("/rest/api/3/search/jql", &body)).is_ok());
    let seen = server.requests();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0].body, seen[1].body);
    assert_eq!(seen[1].method, "POST");
}

#[test]
fn jitter_adds_a_little_and_never_more_than_the_limit() {
    let server = flaky(10, 503, &[]);
    let (mut retry, waits) = policy();
    retry.random = Arc::new(|| 0.999);
    let _ = get(&client(&server.base(), quick(), Some(retry)));
    for (wait, base) in waits.lock().unwrap().iter().zip([secs(1), secs(2)]) {
        assert!(*wait > base && *wait <= base.mul_f64(1.2), "{wait:?}");
    }
}

#[test]
fn retry_after_in_seconds_up_to_30_replaces_the_normal_wait_and_30_is_waited_for() {
    for (header, wait) in [("7", 7), ("0", 0), ("30", 30)] {
        let server = flaky(1, 429, &[("Retry-After", header)]);
        let (retry, waits) = policy();
        assert!(
            get(&client(&server.base(), quick(), Some(retry))).is_ok(),
            "{header}"
        );
        assert_eq!(*waits.lock().unwrap(), [secs(wait)], "{header}");
    }
    // The same on a 503.
    let server = flaky(1, 503, &[("Retry-After", "12")]);
    let (retry, waits) = policy();
    assert!(get(&client(&server.base(), quick(), Some(retry))).is_ok());
    assert_eq!(*waits.lock().unwrap(), [secs(12)]);
}

#[test]
fn retry_after_as_an_http_date_is_the_time_from_now() {
    let server = flaky(1, 429, &[("Retry-After", "Sun, 06 Nov 1994 08:49:52 GMT")]);
    let (retry, waits) = policy();
    assert!(get(&client(&server.base(), quick(), Some(retry))).is_ok());
    assert_eq!(*waits.lock().unwrap(), [secs(15)]);
    // A date in the past is no wait.
    let server = flaky(1, 503, &[("Retry-After", "Sun, 06 Nov 1994 08:00:00 GMT")]);
    let (retry, waits) = policy();
    assert!(get(&client(&server.base(), quick(), Some(retry))).is_ok());
    assert_eq!(*waits.lock().unwrap(), [secs(0)]);
}

#[test]
fn a_retry_after_over_30_seconds_fails_at_once_with_the_wait_and_sends_no_second_request() {
    for (header, wait) in [
        ("31", 31),
        ("120", 120),
        ("7200", 3600), // limited to 1 hour
        ("99999999999999999999", 3600),
        ("Sun, 06 Nov 1994 09:49:37 GMT", 3600),
    ] {
        for status in [429, 503] {
            let server = flaky(10, status, &[("Retry-After", header)]);
            let (retry, waits) = policy();
            let error = get(&client(&server.base(), quick(), Some(retry))).unwrap_err();
            assert_eq!(
                error,
                ApiError::RateLimited { wait: secs(wait) },
                "{header} {status}"
            );
            assert_eq!(server.requests().len(), 1, "{header}");
            assert!(waits.lock().unwrap().is_empty(), "{header}");
        }
    }
}

#[test]
fn a_bad_retry_after_counts_as_absent_and_other_statuses_ignore_it() {
    for header in ["soon", "-5", "1.5", ""] {
        let server = flaky(1, 429, &[("Retry-After", header)]);
        let (retry, waits) = policy();
        assert!(
            get(&client(&server.base(), quick(), Some(retry))).is_ok(),
            "{header:?}"
        );
        assert_eq!(
            *waits.lock().unwrap(),
            [secs(1)],
            "{header:?}: the normal wait"
        );
    }
    // 502 and 504 do not read it, so a long value does not fail the request.
    for status in [502, 504] {
        let server = flaky(1, status, &[("Retry-After", "600")]);
        let (retry, waits) = policy();
        assert!(
            get(&client(&server.base(), quick(), Some(retry))).is_ok(),
            "{status}"
        );
        assert_eq!(*waits.lock().unwrap(), [secs(1)], "{status}");
    }
}

#[test]
fn a_stop_ends_a_retry_wait_at_once() {
    let server = flaky(10, 503, &[]);
    let (mut retry, _) = policy();
    // A wait that never ends.
    retry.sleep = Arc::new(|_| Box::pin(std::future::pending()));
    let client = client(&server.base(), quick(), Some(retry));
    let cancel = Cancel::new();
    let started = Instant::now();
    let result = std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_millis(150));
            cancel.cancel();
        });
        block_on(cancel.guard(client.get("/rest/api/3/myself")))
    });
    assert_eq!(result.unwrap_err(), Stopped);
    assert!(started.elapsed() < secs(3));
    assert_eq!(server.requests().len(), 1, "no request after the stop");
}

#[test]
fn no_error_holds_the_token_a_header_or_a_reply_body() {
    let body = format!(r#"{{"errorMessages":["leak {FAKE_TOKEN}"]}}"#);
    let server = Server::start(move |_| {
        let mut reply = Reply::json(429, &body);
        reply.headers.push(("Retry-After".into(), "120".into()));
        reply
    });
    let (retry, _) = policy();
    let error = get(&client(&server.base(), quick(), Some(retry))).unwrap_err();
    let shown = format!("{error:?} {error}");
    assert!(!shown.contains("leak"));
    common::assert_clean(&shown);
}

#[test]
fn a_closed_gate_sends_nothing_at_first_and_before_a_retry() {
    let server = flaky(1, 503, &[]);
    let (retry, _) = policy();
    let shut = client(&server.base(), quick(), Some(retry.clone())).with_gate(Arc::new(|| false));
    assert_eq!(get(&shut), Err(ApiError::Held));
    assert!(server.requests().is_empty());
    // The gate is open for the first try and closed before the retry.
    let asked = Arc::new(Mutex::new(0));
    let count = asked.clone();
    let closing = client(&server.base(), quick(), Some(retry)).with_gate(Arc::new(move || {
        let mut asked = count.lock().unwrap();
        *asked += 1;
        *asked == 1
    }));
    assert_eq!(get(&closing), Err(ApiError::Held));
    assert_eq!(server.requests().len(), 1, "the retry was not sent");
}

#[test]
fn a_sign_in_is_the_same_only_with_the_same_email_and_token() {
    let make = |email: &str, token: &str| {
        Client::new(
            resolve("https://example.atlassian.net", None).unwrap(),
            email.to_owned(),
            Secret::new(token.to_owned()),
            quick(),
        )
        .unwrap()
    };
    let one = make(EMAIL, "FAKE-a");
    assert!(one.same_sign_in(&make(EMAIL, "FAKE-a")));
    assert!(!one.same_sign_in(&make(EMAIL, "FAKE-b")));
    assert!(!one.same_sign_in(&make("other@example.com", "FAKE-a")));
}
