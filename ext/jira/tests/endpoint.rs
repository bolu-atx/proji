//! `JIRA_API_BASE` is for tests only and must be a loopback address.

use jira::endpoint::{EndpointError, resolve};

const SITE: &str = "https://example.atlassian.net";

#[test]
fn without_the_variable_the_site_is_used() {
    let endpoint = resolve(SITE, None).unwrap();
    assert!(!endpoint.local);
    assert_eq!(
        endpoint.url("/rest/api/3/myself"),
        "https://example.atlassian.net/rest/api/3/myself"
    );
}

#[test]
fn loopback_addresses_are_accepted_and_marked_local() {
    for base in [
        "http://127.0.0.1:8080",
        "http://127.0.0.1:8080/",
        "http://127.1:9",
        "http://127.255.255.254:80",
        "http://[::1]:8080",
        "https://127.0.0.1:8443",
    ] {
        let endpoint = resolve(SITE, Some(base)).unwrap_or_else(|e| panic!("{base}: {e:?}"));
        assert!(endpoint.local, "{base}");
        assert!(!endpoint.url("/x").contains(SITE));
    }
    assert_eq!(
        resolve(SITE, Some("http://127.0.0.1:8080/"))
            .unwrap()
            .url("/rest/api/3/myself"),
        "http://127.0.0.1:8080/rest/api/3/myself"
    );
}

#[test]
fn any_other_host_is_refused_so_a_token_cannot_go_elsewhere() {
    for base in [
        "https://example.atlassian.net",
        "http://example.com",
        "http://localhost:8080",
        "http://0.0.0.0:8080",
        "http://192.168.1.10:8080",
        "http://10.0.0.1",
        "http://[::ffff:8.8.8.8]:80",
        "http://127.0.0.1.example.com",
        "http://8.8.8.8",
        "http://2130706433.example.com",
    ] {
        assert_eq!(
            resolve(SITE, Some(base)).unwrap_err(),
            EndpointError::NotLoopback,
            "{base}"
        );
    }
}

#[test]
fn an_empty_or_malformed_value_is_an_error_and_never_the_site() {
    assert_eq!(resolve(SITE, Some("")).unwrap_err(), EndpointError::Empty);
    for base in [
        "not a url",
        "ftp://127.0.0.1",
        "127.0.0.1:8080",
        "http://user:pass@127.0.0.1:8080",
        "http://127.0.0.1:8080/jira",
        "http://127.0.0.1:8080/?a=1",
        "http://127.0.0.1:8080/#f",
    ] {
        assert_eq!(
            resolve(SITE, Some(base)).unwrap_err(),
            EndpointError::Invalid,
            "{base}"
        );
    }
}
