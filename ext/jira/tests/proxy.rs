//! proji has no proxy support: HTTP_PROXY, HTTPS_PROXY and ALL_PROXY are never
//! used, for a real site or a test server, so data goes only between this Mac and
//! the Jira site (docs/architecture.md).
//!
//! The test must not change this process's environment. So the parent starts a
//! local "proxy" and runs THIS test binary again as a child, with fake proxy
//! variables in the child's environment only. The child runs `proxy_probe_child`,
//! which does nothing unless `PROJI_PROXY_PROBE` is set.
//!
//! The fake server plays both parts: the proxy (it records every request it gets,
//! with an absolute URI or CONNECT when the request came through a proxy) and a
//! local test server (an origin-form request goes straight to it). A control run
//! with a plain `reqwest::Client` proves that the proxy variables are honored by
//! default and that this wiring sees them. proji's client goes straight to the
//! local server instead: its answer proves that it sent, and the parent checks
//! that nothing arrived with a proxy shape.

mod common;

use std::process::Command;
use std::time::Duration;

use jira::api::{ApiError, Client, Timeouts};
use jira::endpoint::resolve;
use jira::secret::Secret;

use common::{FAKE_TOKEN, Reply, Server};

/// Runs one future on a current-thread runtime, as this crate's own code does
/// (`api.rs`, the sync engine): the child has no other runtime.
fn block_on<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(future)
}

/// True if the request reached the server through a proxy: an absolute URI for
/// http, or CONNECT for https.
fn is_proxied(method: &str, path: &str) -> bool {
    method == "CONNECT" || path.starts_with("http://") || path.starts_with("https://")
}

/// Runs only as the child of `proxies_from_the_environment_are_never_used`.
#[test]
fn proxy_probe_child() {
    let Ok(mode) = std::env::var("PROJI_PROXY_PROBE") else {
        return;
    };
    if mode == "ours" {
        // proji's own client, aimed straight at the local server as a test
        // server (`JIRA_API_BASE` shape): it must send, proxy variables set or
        // not. The 502 from the fake server proves the round trip; anything
        // else (never sent, refused to build) fails the child.
        let proxy = std::env::var("HTTP_PROXY").unwrap();
        let endpoint = resolve("https://ours.proxy-test.invalid", Some(&proxy)).unwrap();
        assert!(endpoint.local);
        let timeouts = Timeouts {
            connect: Duration::from_secs(2),
            total: Duration::from_secs(3),
        };
        let client = Client::new(
            endpoint,
            "tester@example.com".to_owned(),
            Secret::new(FAKE_TOKEN.to_owned()),
            timeouts,
        )
        .unwrap();
        let error = block_on(client.get("/rest/api/3/myself")).unwrap_err();
        assert_eq!(error, ApiError::Status(502));
        // The code path of a real site too (no `JIRA_API_BASE`): the names never resolve (RFC 6761),
        // so a request can arrive only if the client uses the proxy. The parent counts them all.
        for site in [
            "https://jira.proxy-test.invalid",
            "http://jira.proxy-test.invalid",
        ] {
            let endpoint = resolve(site, None).unwrap();
            assert!(!endpoint.local);
            let timeouts = Timeouts {
                connect: Duration::from_secs(2),
                total: Duration::from_secs(3),
            };
            let client = Client::new(
                endpoint,
                "tester@example.com".to_owned(),
                Secret::new(FAKE_TOKEN.to_owned()),
                timeouts,
            )
            .unwrap();
            assert!(block_on(client.get("/rest/api/3/myself")).is_err());
        }
    } else {
        // A plain client goes through the proxy: the parent checks that both
        // requests arrived with a proxy shape. (The https one answers 502 to
        // the CONNECT, so only the http answer is read here.)
        let plain = reqwest::Client::builder()
            .timeout(Duration::from_secs(3))
            .build()
            .unwrap();
        for site in [
            "https://jira.proxy-test.invalid",
            "http://jira.proxy-test.invalid",
        ] {
            // `send()` itself needs the runtime (its time limit), so it runs inside it.
            let _ = block_on(async { plain.get(format!("{site}/")).send().await });
        }
    }
}

fn run_child(mode: &str, proxy: &str) -> std::process::Output {
    let exe = std::env::current_exe().unwrap();
    let mut command = Command::new(exe);
    command
        .args([
            "--exact",
            "proxy_probe_child",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("PROJI_PROXY_PROBE", mode)
        .env_remove("NO_PROXY")
        .env_remove("no_proxy");
    for name in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
    ] {
        command.env(name, proxy);
    }
    command.output().unwrap()
}

#[test]
fn proxies_from_the_environment_are_never_used() {
    let proxy = Server::start(|_| Reply::json(502, "{}"));
    // A default client does use the proxy. If this fails, the test setup is
    // wrong, not the code.
    let control = run_child("control", &proxy.base());
    assert!(
        control.status.success(),
        "the control child failed: {}",
        String::from_utf8_lossy(&control.stderr)
    );
    // Both plain requests arrived with a proxy shape: without them, nothing
    // proves that the variables were honored.
    let seen = proxy.requests();
    assert_eq!(
        seen.len(),
        2,
        "the control requests did not reach the proxy: {seen:?}"
    );
    assert!(
        seen.iter().all(|got| is_proxied(&got.method, &got.path)),
        "the control requests did not go through the proxy: {seen:?}"
    );
    // proji's client: it sent (the child fails otherwise), and its request
    // arrived straight, with nothing more in a proxy shape.
    let ours = run_child("ours", &proxy.base());
    assert!(
        ours.status.success(),
        "proji's child failed: {}",
        String::from_utf8_lossy(&ours.stderr)
    );
    let seen = proxy.requests();
    assert_eq!(
        seen.len(),
        3,
        "proji's client did not send its request to the local server: {seen:?}"
    );
    let direct = &seen[2];
    assert_eq!(direct.method, "GET");
    assert_eq!(direct.path, "/rest/api/3/myself");
    assert!(
        !is_proxied(&direct.method, &direct.path),
        "proji's client sent its request through the proxy: {seen:?}"
    );
}
