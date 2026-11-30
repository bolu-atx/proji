//! proji has no proxy support: HTTP_PROXY, HTTPS_PROXY and ALL_PROXY are never
//! used, for a real site or a test server, so data goes only between this Mac and
//! the Jira site (docs/architecture.md).
//!
//! The test must not change this process's environment. So the parent starts a
//! local "proxy" and runs THIS test binary again as a child, with fake proxy
//! variables in the child's environment only. The child runs `proxy_probe_child`,
//! which does nothing unless `PROJI_PROXY_PROBE` is set.
//!
//! The "real site" path is covered without contacting a real site: the sites are
//! under `.invalid`, a name that never resolves (RFC 6761). If the client used the
//! proxy, the proxy would receive a request (a CONNECT for https, a GET for http).
//! A control run with a plain `reqwest::Client` proves that the proxy variables are
//! honored by default and that this wiring sees them.

mod common;

use std::process::Command;
use std::time::Duration;

use jira::api::{Client, Timeouts};
use jira::endpoint::resolve;
use jira::secret::Secret;

use common::{FAKE_TOKEN, Reply, Server, block_on};

const SITES: [&str; 2] = [
    "https://jira.proxy-test.invalid",
    "http://jira.proxy-test.invalid",
];

/// Runs only as the child of `proxies_from_the_environment_are_never_used`.
#[test]
fn proxy_probe_child() {
    let Ok(mode) = std::env::var("PROJI_PROXY_PROBE") else {
        return;
    };
    for site in SITES {
        if mode == "ours" {
            // The code path of a real site: no `JIRA_API_BASE`.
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
        } else {
            let plain = reqwest::Client::builder()
                .timeout(Duration::from_secs(3))
                .build()
                .unwrap();
            let _ = block_on(plain.get(format!("{site}/")).send());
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
    // Control: a default client does use the proxy. If this fails, the test setup
    // is wrong, not the code.
    let control = run_child("control", &proxy.base());
    assert!(
        control.status.success(),
        "the control child failed: {}",
        String::from_utf8_lossy(&control.stderr)
    );
    let control_requests = proxy.requests().len();
    assert!(
        control_requests > 0,
        "the control client did not reach the proxy"
    );
    // proji's client: not one more request.
    let ours = run_child("ours", &proxy.base());
    assert!(
        ours.status.success(),
        "proji's child failed: {}",
        String::from_utf8_lossy(&ours.stderr)
    );
    assert_eq!(
        proxy.requests().len(),
        control_requests,
        "proji's client sent a request to the proxy"
    );
}
