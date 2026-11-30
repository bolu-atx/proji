//! The site rules of onboarding: what a person types becomes one https address, and every way
//! that a token could go to the wrong host is refused before any request.

use jira::onboarding::session::{site_error_text, site_view};
use jira::onboarding::site::{SiteError, Written, is_reserved, resolve};

fn address(input: &str) -> String {
    resolve(input)
        .unwrap_or_else(|e| panic!("{input:?}: {e:?}"))
        .address
}

#[test]
fn a_short_name_a_host_and_a_full_address_become_one_https_address() {
    for (input, written) in [
        ("acme", Written::Short),
        ("  Acme  ", Written::Short),
        ("ACME", Written::Short),
        ("acme-corp-2", Written::Short),
        ("acme.atlassian.net", Written::Host),
        ("Acme.Atlassian.Net", Written::Host),
        ("https://acme.atlassian.net", Written::Full),
        ("https://acme.atlassian.net/", Written::Full),
        ("HTTPS://ACME.ATLASSIAN.NET", Written::Full),
    ] {
        let found = resolve(input).unwrap_or_else(|e| panic!("{input:?}: {e:?}"));
        assert_eq!(
            found.address,
            "https://acme.atlassian.net".replace(
                "acme",
                if input.contains("acme-corp-2") {
                    "acme-corp-2"
                } else {
                    "acme"
                }
            ),
            "{input}"
        );
        assert_eq!(found.written, written, "{input}");
        assert!(found.is_atlassian());
    }
    assert_eq!(
        address("https://jira.company.com"),
        "https://jira.company.com"
    );
}

#[test]
fn a_short_name_always_becomes_atlassian_net() {
    // Whatever the name, the host ends with .atlassian.net, so a short name can never mean
    // another host.
    for name in ["a", "evil", "evil-com", "x1", "a-b-c"] {
        let found = resolve(name).unwrap();
        assert_eq!(found.host, format!("{name}.atlassian.net"));
    }
}

#[test]
fn only_letters_digits_and_hyphens_are_allowed_in_a_name() {
    for bad in [
        "acme corp",
        "acme_corp",
        "-acme",
        "acme-",
        "acme.com",
        "acme.evil.com",
        "acme.atlassian.net.evil.com",
        "evil.com/acme.atlassian.net",
        "acme/",
        "acme?x=1",
        "acme#x",
        "acme@evil.com",
        "acme:443",
        "acme.atlassian.net.",
        ".atlassian.net",
        "a.b.atlassian.net",
        "-.atlassian.net",
        "acme\\evil",
        "аcme",
        "acme\u{ff0e}atlassian\u{ff0e}net",
        "acme\n.evil.com",
        "ac\tme",
        "\u{0}",
        &"a".repeat(64),
    ] {
        let error = resolve(bad).unwrap_err();
        assert!(
            matches!(
                error,
                SiteError::BadName | SiteError::Empty | SiteError::BadAddress
            ),
            "{bad:?}: {error:?}"
        );
    }
    assert_eq!(resolve("").unwrap_err(), SiteError::Empty);
    assert_eq!(resolve("   ").unwrap_err(), SiteError::Empty);
    // Space or a tab around the name is trimmed (site.rs `input.trim()`); only one inside the name is bad.
    assert!(resolve("  acme\t").is_ok());
    assert!(resolve(&"a".repeat(63)).is_ok());
}

#[test]
fn only_https_is_accepted() {
    for bad in [
        "http://acme.atlassian.net",
        "ftp://acme.atlassian.net",
        "javascript://acme.atlassian.net",
        "file:///etc/passwd",
        "ws://acme.atlassian.net",
        "HTTP://ACME.ATLASSIAN.NET",
        "//acme.atlassian.net",
    ] {
        let error = resolve(bad).unwrap_err();
        assert!(
            matches!(
                error,
                SiteError::NotHttps | SiteError::BadName | SiteError::BadAddress
            ),
            "{bad}: {error:?}"
        );
    }
    assert_eq!(
        resolve("http://acme.atlassian.net").unwrap_err(),
        SiteError::NotHttps
    );
    assert_eq!(resolve("ftp://x.y").unwrap_err(), SiteError::NotHttps);
}

#[test]
fn a_full_address_with_a_user_a_path_a_port_a_query_or_an_ip_is_refused() {
    for bad in [
        "https://evil.com@acme.atlassian.net",
        "https://acme.atlassian.net@evil.com",
        "https://user:pass@acme.atlassian.net",
        "https://acme.atlassian.net/jira",
        "https://acme.atlassian.net/?a=1",
        "https://acme.atlassian.net#frag",
        "https://acme.atlassian.net:8443",
        "https://evil.com\\@acme.atlassian.net",
        "https://acme.atlassian.net\\evil.com",
        "https://127.0.0.1",
        "https://8.8.8.8",
        "https://[::1]",
        "https://2130706433",
        "https://localhost",
        "https://acme",
        "https://",
        "https://.atlassian.net",
        "https://acme..atlassian.net",
        "https://-acme.atlassian.net",
        "https://acme.atlassian.net\n.evil.com",
        "https://acme.atlassian.net .evil.com",
        "https://аcme.atlassian.net",
        "https://acme\u{ff0e}atlassian\u{ff0e}net",
        "https://acme.atlassian.net%2f@evil.com",
        "https://acme.atlassian.net.:443",
    ] {
        assert!(resolve(bad).is_err(), "{bad:?} must be refused");
    }
}

#[test]
fn reserved_example_names_are_refused_before_any_request() {
    for bad in [
        "https://your-company.invalid",
        "https://acme.invalid",
        "https://x.example",
        "https://x.test",
        "https://x.localhost",
        "https://example.com",
        "https://www.example.com",
        "https://example.net",
        "https://a.b.example.org",
        "https://EXAMPLE.COM",
        "https://acme.example.com",
    ] {
        assert_eq!(resolve(bad).unwrap_err(), SiteError::Reserved, "{bad}");
    }
    assert!(is_reserved("x.INVALID") && is_reserved("example.org") && is_reserved("a.example.net"));
    // Not reserved: a name that only contains one of the words.
    for good in [
        "https://examples.com",
        "https://myexample.com",
        "https://test.com",
        "https://acme.atlassian.net",
    ] {
        assert!(resolve(good).is_ok(), "{good}");
    }
}

#[test]
fn a_lookalike_full_address_is_allowed_but_shown_with_a_warning() {
    let view = site_view("https://acme.atlassian.net.evil.example.io");
    assert!(view.ok);
    assert_eq!(
        view.address.as_deref(),
        Some("https://acme.atlassian.net.evil.example.io")
    );
    assert!(
        view.notice
            .as_deref()
            .unwrap()
            .contains("not an atlassian.net address")
    );
    assert!(site_view("acme").notice.is_none());
}

#[test]
fn the_site_text_shows_the_final_address_and_never_what_was_typed_in_an_error() {
    assert_eq!(
        site_view("acme").text,
        "proji will use https://acme.atlassian.net"
    );
    for bad in [
        "SECRETWORD acme",
        "http://SECRETWORD.example.net",
        "https://u:SECRETWORD@acme.atlassian.net",
        "SECRETWORD_x",
    ] {
        let view = site_view(bad);
        assert!(!view.ok && view.address.is_none());
        assert!(!view.text.contains("SECRETWORD"), "{}", view.text);
    }
    for error in [
        SiteError::Empty,
        SiteError::NotHttps,
        SiteError::BadName,
        SiteError::BadAddress,
        SiteError::Reserved,
    ] {
        assert!(!site_error_text(error).is_empty());
    }
}
