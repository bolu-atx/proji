//! The HTTP client: the token goes only in the header, each problem has its
//! own error, every request has a timeout, and a redirect never takes the
//! token to another host.

mod common;

use std::time::{Duration, Instant};

use jira::api::{ApiError, Client, Timeouts};
use jira::endpoint::resolve;
use jira::secret::Secret;

use common::{EMAIL, FAKE_TOKEN, Reply, Server, block_on};

fn client_for(base: &str, timeouts: Timeouts) -> Client {
    let endpoint = resolve("https://example.atlassian.net", Some(base)).unwrap();
    Client::new(
        endpoint,
        EMAIL.to_owned(),
        Secret::new(FAKE_TOKEN.to_owned()),
        timeouts,
    )
    .unwrap()
}

fn quick() -> Timeouts {
    Timeouts {
        connect: Duration::from_secs(2),
        total: Duration::from_secs(5),
    }
}

fn basic(email: &str, token: &str) -> String {
    format!(
        "Basic {}",
        common::base64(format!("{email}:{token}").as_bytes(), false, true)
    )
}

#[test]
fn the_token_goes_only_in_the_authorization_header() {
    let server = Server::start(|_| Reply::ok(r#"{"accountId":"a"}"#));
    let client = client_for(&server.base(), quick());
    block_on(client.get("/rest/api/3/myself")).unwrap();
    block_on(client.post("/rest/api/3/search/jql", &serde_json::json!({"jql": "x"}))).unwrap();
    let seen = server.requests();
    assert_eq!(seen.len(), 2);
    for request in &seen {
        assert_eq!(
            request.header("authorization"),
            Some(basic(EMAIL, FAKE_TOKEN).as_str())
        );
        common::assert_clean(&request.path);
        common::assert_clean(&request.body);
        assert_eq!(request.header("accept"), Some("application/json"));
        for (name, value) in &request.headers {
            if !name.eq_ignore_ascii_case("authorization") {
                common::assert_clean(value);
            }
        }
    }
    assert_eq!(seen[1].header("content-type"), Some("application/json"));
    assert_eq!(seen[1].body, r#"{"jql":"x"}"#);
}

#[test]
fn the_client_hides_the_token_in_debug_output() {
    let client = client_for("http://127.0.0.1:1", quick());
    for shown in [format!("{client:?}"), format!("{client:#?}")] {
        common::assert_clean(&shown);
    }
}

#[test]
fn each_http_problem_has_its_own_error() {
    for (status, expected) in [
        (401, ApiError::Unauthorized),
        (403, ApiError::Forbidden),
        (404, ApiError::NotFound),
        (400, ApiError::Status(400)),
        (429, ApiError::Status(429)),
        (500, ApiError::Status(500)),
        (503, ApiError::Status(503)),
    ] {
        let body = format!(r#"{{"errorMessages":["leak {FAKE_TOKEN}"]}}"#);
        let server = Server::start(move |_| Reply::json(status, &body));
        let client = client_for(&server.base(), quick());
        let error = block_on(client.get("/rest/api/3/myself")).unwrap_err();
        assert_eq!(error, expected, "{status}");
        // The reply body never reaches the error.
        let shown = format!("{error:?} {error}");
        assert!(!shown.contains("leak"), "a reply body reached the error");
        common::assert_clean(&shown);
    }
}

#[test]
fn bad_json_and_an_empty_body_are_a_bad_reply() {
    for body in ["{not json", "", "<html>login</html>"] {
        let server = Server::start(move |_| Reply::ok(body));
        let client = client_for(&server.base(), quick());
        assert_eq!(
            block_on(client.get("/rest/api/3/myself")).unwrap_err(),
            ApiError::BadReply,
            "{body:?}"
        );
    }
}

#[test]
fn a_slow_reply_times_out_at_the_total_limit() {
    let server = Server::start(|_| Reply::ok("{}").slow(Duration::from_secs(4)));
    let client = client_for(
        &server.base(),
        Timeouts {
            connect: Duration::from_secs(2),
            total: Duration::from_millis(400),
        },
    );
    let started = Instant::now();
    assert_eq!(
        block_on(client.get("/rest/api/3/myself")).unwrap_err(),
        ApiError::Timeout
    );
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_body_that_stalls_after_the_headers_also_times_out() {
    // The server sends headers that promise a body, then nothing.
    use std::io::Write;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buffer = [0u8; 2048];
            let _ = std::io::Read::read(&mut stream, &mut buffer);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n{");
            let _ = stream.flush();
            std::thread::sleep(Duration::from_secs(4));
        }
    });
    let client = client_for(
        &format!("http://{addr}"),
        Timeouts {
            connect: Duration::from_secs(2),
            total: Duration::from_millis(400),
        },
    );
    assert_eq!(
        block_on(client.get("/rest/api/3/myself")).unwrap_err(),
        ApiError::Timeout
    );
}

#[test]
fn a_closed_port_is_no_network() {
    // Bind to find a free port, then close it.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let client = client_for(&format!("http://127.0.0.1:{port}"), quick());
    assert_eq!(
        block_on(client.get("/rest/api/3/myself")).unwrap_err(),
        ApiError::Network
    );
}

#[test]
fn a_connection_that_closes_without_a_reply_is_no_network() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        if let Ok((stream, _)) = listener.accept() {
            drop(stream);
        }
    });
    let client = client_for(&format!("http://{addr}"), quick());
    assert_eq!(
        block_on(client.get("/rest/api/3/myself")).unwrap_err(),
        ApiError::Network
    );
}

#[test]
fn a_redirect_to_another_host_is_not_followed_and_gets_no_token() {
    // The "other host" is a second local server on another port: another origin.
    let other = Server::start(|_| Reply::ok(r#"{"accountId":"stolen"}"#));
    let target = format!("{}/rest/api/3/myself", other.base());
    let first = Server::start(move |_| Reply::redirect(&target));
    let client = client_for(&first.base(), quick());
    let error = block_on(client.get("/rest/api/3/myself")).unwrap_err();
    assert_eq!(error, ApiError::Status(302));
    assert_eq!(first.requests().len(), 1);
    assert!(
        other.requests().is_empty(),
        "the other host got no request at all"
    );
}

#[test]
fn a_redirect_inside_the_same_origin_is_followed_with_the_token() {
    let server = Server::start(|request| {
        if request.path == "/old" {
            Reply::redirect("/rest/api/3/myself")
        } else {
            Reply::ok(r#"{"accountId":"a"}"#)
        }
    });
    let client = client_for(&server.base(), quick());
    assert!(block_on(client.get("/old")).is_ok());
    let seen = server.requests();
    assert_eq!(seen.len(), 2);
    assert_eq!(
        seen[1].header("authorization"),
        Some(basic(EMAIL, FAKE_TOKEN).as_str())
    );
}

#[test]
fn a_redirect_loop_ends_with_an_error() {
    let server = Server::start(|_| Reply::redirect("/again"));
    let client = client_for(&server.base(), quick());
    let error = block_on(client.get("/again")).unwrap_err();
    assert!(matches!(error, ApiError::Status(302)), "{error:?}");
    assert!(server.requests().len() <= 6);
}

#[test]
fn the_account_and_project_calls_read_their_replies() {
    let server = Server::start(common::small_jira(&["APP"]));
    let client = client_for(&server.base(), quick());
    let account = block_on(client.myself()).unwrap();
    assert_eq!(
        (account.account_id.as_str(), account.display_name.as_deref()),
        ("acc-1", Some("Test User"))
    );
    let project = block_on(client.project("APP")).unwrap();
    assert_eq!(
        (project.key.as_str(), project.name.as_deref()),
        ("APP", Some("Project APP"))
    );
    assert_eq!(
        block_on(client.project("NOPE")).unwrap_err(),
        ApiError::NotFound
    );
    // A key that is not a valid key is never put in a URL.
    let before = server.requests().len();
    assert_eq!(
        block_on(client.project("../myself")).unwrap_err(),
        ApiError::NotFound
    );
    assert_eq!(server.requests().len(), before);
}

#[test]
fn an_account_reply_without_an_account_id_is_a_bad_reply() {
    for body in [
        r#"{"displayName":"x"}"#,
        r#"{"accountId":""}"#,
        r#"{"accountId":5}"#,
        "[]",
    ] {
        let server = Server::start(move |_| Reply::ok(body));
        let client = client_for(&server.base(), quick());
        assert_eq!(
            block_on(client.myself()).unwrap_err(),
            ApiError::BadReply,
            "{body}"
        );
    }
}

#[test]
fn the_timeout_variable_counts_only_for_a_local_server_and_never_lengthens() {
    let default = Timeouts::default();
    // No local server: the variable is ignored.
    assert_eq!(
        Timeouts::from_env(&common::env_of(&[("PROJI_HTTP_TIMEOUT_MS", "100")])),
        default
    );
    // A local server: the total limit is shortened.
    let local = Timeouts::from_env(&common::env_of(&[
        ("JIRA_API_BASE", "http://127.0.0.1:1"),
        ("PROJI_HTTP_TIMEOUT_MS", "250"),
    ]));
    assert_eq!(local.total, Duration::from_millis(250));
    assert_eq!(local.connect, Duration::from_millis(250));
    // Never longer than the default; bad values are ignored.
    for value in ["999999999", "0", "-5", "abc", ""] {
        let found = Timeouts::from_env(&common::env_of(&[
            ("JIRA_API_BASE", "http://127.0.0.1:1"),
            ("PROJI_HTTP_TIMEOUT_MS", value),
        ]));
        assert!(found.total <= default.total, "{value}");
        if value != "999999999" {
            assert_eq!(found, default, "{value}");
        }
    }
}
