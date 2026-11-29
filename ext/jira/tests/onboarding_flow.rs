//! One onboarding attempt against a scripted server (a test server replaces Jira, so only
//! loopback is ever used): the form, the sign-in and each error, old results, cancelling, the
//! project list, and the test-run save that touches no file.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use jira::api::Timeouts;
use jira::onboarding::session::Session;
use jira::onboarding::view::ProjectsView;
use jira::report::ProblemCode;
use serde_json::json;

use common::{
    EMAIL, FAKE_TOKEN, Recorded, Reply, Server, block_on, config_text, env_of, write_config,
};

const SITE: &str = "acme";
const ADDRESS: &str = "https://acme.atlassian.net";

fn timeouts() -> Timeouts {
    Timeouts {
        connect: Duration::from_secs(2),
        total: Duration::from_secs(3),
    }
}

fn session_for(base: &str, dir: &Path) -> Arc<Session> {
    let env = env_of(&[
        ("PROJI_CONFIG_DIR", dir.to_str().unwrap()),
        ("JIRA_API_BASE", base),
    ]);
    Arc::new(Session::new(Arc::new(env), None, timeouts()))
}

fn auth_ok(request: &Recorded, token: &str) -> bool {
    let want = format!(
        "Basic {}",
        common::base64(format!("{EMAIL}:{token}").as_bytes(), false, true)
    );
    request.header("authorization") == Some(want.as_str())
}

fn query_of(request: &Recorded, name: &str) -> Option<String> {
    let (_, query) = request.path.split_once('?')?;
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix(&format!("{name}=")).map(str::to_owned))
}

/// A small Jira with `count` projects (P000, P001, ...), for the token `token`.
fn jira_with(count: usize, token: &'static str) -> impl Fn(&Recorded) -> Reply + Send + Sync {
    move |request| {
        if !auth_ok(request, token) {
            return Reply::json(401, "{}");
        }
        let path = request.path.split('?').next().unwrap();
        if path == "/rest/api/3/myself" {
            return Reply::ok(r#"{"accountId":"acc-1","displayName":"Test User"}"#);
        }
        if path == "/rest/api/3/project/search" {
            let start: usize = query_of(request, "startAt")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            let end = (start + 100).min(count);
            let values: Vec<_> = (start..end)
                .map(|n| json!({"key": format!("P{n:03}"), "name": format!("Project number {n}")}))
                .collect();
            return Reply::ok(&json!({"values": values, "isLast": end >= count, "startAt": start, "maxResults": 100}).to_string());
        }
        Reply::json(404, "{}")
    }
}

fn connected(server: &Server, dir: &Path) -> Arc<Session> {
    let session = session_for(&server.base(), dir);
    let result = block_on(session.connect(SITE, EMAIL, Some(FAKE_TOKEN.to_owned())));
    assert!(result.ok, "{result:?}");
    session
}

fn rows(view: &ProjectsView) -> Vec<&str> {
    view.rows.iter().map(|r| r.key.as_str()).collect()
}

// --- the form -------------------------------------------------------------------------

#[test]
fn the_form_check_has_a_reason_for_every_disabled_button_and_sends_nothing() {
    let server = Server::start(|_| Reply::json(500, "{}"));
    let dir = tempfile::tempdir().unwrap();
    let session = session_for(&server.base(), dir.path());
    let good = session.check_form(SITE, EMAIL, true);
    assert!(good.ok && good.blocked.is_none());
    assert_eq!(good.site.address.as_deref(), Some(ADDRESS));
    assert!(good.confirm.unwrap().contains(ADDRESS));
    let bad_site = session.check_form("http://acme", EMAIL, true);
    assert!(!bad_site.ok && bad_site.blocked.as_deref().unwrap().contains("https"));
    assert!(bad_site.confirm.is_none());
    let bad_email = session.check_form(SITE, "nobody", true);
    assert!(bad_email.email_error.is_some() && bad_email.blocked == bad_email.email_error);
    let no_token = session.check_form(SITE, EMAIL, false);
    assert_eq!(
        no_token.token_error.as_deref(),
        Some("Paste your API token.")
    );
    assert!(!no_token.ok);
    // The first reason shown is the first field that is wrong.
    let all_bad = session.check_form("", "", false);
    assert_eq!(
        all_bad.blocked.as_deref(),
        all_bad.site.text.as_str().into()
    );
    assert!(server.requests().is_empty());
}

// --- connecting -----------------------------------------------------------------------

#[test]
fn a_good_sign_in_says_who_signed_in_and_the_token_goes_only_in_the_header_to_the_server() {
    let server = Server::start(jira_with(3, FAKE_TOKEN));
    let dir = tempfile::tempdir().unwrap();
    let session = session_for(&server.base(), dir.path());
    let result = block_on(session.connect(
        "  Acme ",
        &format!(" {EMAIL} "),
        Some(format!(" {FAKE_TOKEN}\n")),
    ));
    assert!(result.ok && !result.stale);
    assert_eq!(result.welcome.as_deref(), Some("Signed in as Test User."));
    common::assert_clean(&format!("{result:?}"));
    let seen = server.requests();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].path, "/rest/api/3/myself");
    assert!(
        auth_ok(&seen[0], FAKE_TOKEN),
        "the token is trimmed and sent as Basic auth"
    );
    assert!(!seen[0].path.contains(FAKE_TOKEN) && !seen[0].body.contains(FAKE_TOKEN));
    assert!(session.token_held());
}

#[test]
fn a_wrong_token_is_a_clear_error_and_the_token_is_kept_for_another_try() {
    let server = Server::start(jira_with(3, "the-right-token"));
    let dir = tempfile::tempdir().unwrap();
    let session = session_for(&server.base(), dir.path());
    let first = block_on(session.connect(SITE, EMAIL, Some(FAKE_TOKEN.to_owned())));
    let problem = first.problem.clone().unwrap();
    assert!(!first.ok && problem.code == ProblemCode::Unauthorized);
    for part in ["Create API token", "with scopes", "expires"] {
        assert!(problem.fix.contains(part), "{part}: {}", problem.fix);
    }
    common::assert_clean(&format!("{first:?}"));
    // The token is still held: a retry with no new text sends it again, and fails the same way.
    assert!(session.token_held());
    let again = block_on(session.connect(SITE, EMAIL, None));
    assert_eq!(again.problem.unwrap().code, ProblemCode::Unauthorized);
    assert_eq!(server.requests().len(), 2);
    // A new token replaces it.
    let good = block_on(session.connect(SITE, EMAIL, Some("the-right-token".to_owned())));
    assert!(good.ok);
}

#[test]
fn each_sign_in_problem_has_its_own_code() {
    for (name, reply, code) in [
        ("403", Reply::json(403, "{}"), ProblemCode::Forbidden),
        ("404", Reply::json(404, "{}"), ProblemCode::SiteNotFound),
        (
            "302",
            Reply::redirect("http://127.0.0.1:1/"),
            ProblemCode::SiteNotFound,
        ),
        ("500", Reply::json(500, "{}"), ProblemCode::UnexpectedReply),
        ("bad json", Reply::ok("{oops"), ProblemCode::UnexpectedReply),
        (
            "no account id",
            Reply::ok("{}"),
            ProblemCode::UnexpectedReply,
        ),
        ("401", Reply::json(401, "{}"), ProblemCode::Unauthorized),
    ] {
        let server = Server::start(move |_| reply.clone());
        let dir = tempfile::tempdir().unwrap();
        let session = session_for(&server.base(), dir.path());
        let result = block_on(session.connect(SITE, EMAIL, Some(FAKE_TOKEN.to_owned())));
        assert_eq!(
            result.problem.as_ref().map(|p| p.code),
            Some(code),
            "{name}"
        );
        common::assert_clean(&format!("{result:?}"));
        assert!(!session.check_form(SITE, EMAIL, false).ok || session.token_held());
    }
}

#[test]
fn a_slow_site_is_a_timeout_and_a_closed_port_is_no_network() {
    let server = Server::start(|_| Reply::ok("{}").slow(Duration::from_secs(4)));
    let dir = tempfile::tempdir().unwrap();
    let env = env_of(&[
        ("PROJI_CONFIG_DIR", dir.path().to_str().unwrap()),
        ("JIRA_API_BASE", &server.base()),
    ]);
    let quick = Timeouts {
        connect: Duration::from_secs(1),
        total: Duration::from_millis(300),
    };
    let session = Arc::new(Session::new(Arc::new(env), None, quick));
    let result = block_on(session.connect(SITE, EMAIL, Some(FAKE_TOKEN.to_owned())));
    assert_eq!(result.problem.unwrap().code, ProblemCode::Timeout);

    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let session = session_for(&format!("http://127.0.0.1:{port}"), dir.path());
    let result = block_on(session.connect(SITE, EMAIL, Some(FAKE_TOKEN.to_owned())));
    assert_eq!(result.problem.unwrap().code, ProblemCode::NoNetwork);
}

#[test]
fn a_bad_site_email_or_token_sends_nothing_at_all() {
    let server = Server::start(jira_with(3, FAKE_TOKEN));
    let dir = tempfile::tempdir().unwrap();
    let session = session_for(&server.base(), dir.path());
    let cases = [
        (
            "http://acme.atlassian.net",
            EMAIL,
            Some(FAKE_TOKEN),
            ProblemCode::SiteInvalid,
        ),
        (
            "https://your-company.invalid",
            EMAIL,
            Some(FAKE_TOKEN),
            ProblemCode::SiteInvalid,
        ),
        (
            "https://example.com",
            EMAIL,
            Some(FAKE_TOKEN),
            ProblemCode::SiteInvalid,
        ),
        (
            "https://u:p@acme.atlassian.net",
            EMAIL,
            Some(FAKE_TOKEN),
            ProblemCode::SiteInvalid,
        ),
        (SITE, "nobody", Some(FAKE_TOKEN), ProblemCode::EmailInvalid),
        (SITE, EMAIL, Some(""), ProblemCode::TokenInvalid),
        (SITE, EMAIL, Some("   "), ProblemCode::TokenInvalid),
        (SITE, EMAIL, Some("abc\ndef"), ProblemCode::TokenInvalid),
        (
            SITE,
            EMAIL,
            Some("PASTE-YOUR-TOKEN-HERE"),
            ProblemCode::TokenInvalid,
        ),
        (SITE, EMAIL, None, ProblemCode::TokenInvalid),
    ];
    for (site, email, token, code) in cases {
        let result = block_on(session.connect(site, email, token.map(str::to_owned)));
        assert_eq!(
            result.problem.as_ref().map(|p| p.code),
            Some(code),
            "{site} {email} {token:?}"
        );
        common::assert_clean(&format!("{result:?}"));
        assert!(!format!("{result:?}").contains("u:p"));
    }
    assert!(
        server.requests().is_empty(),
        "no request, so the token went nowhere"
    );
    assert!(
        !session.token_held(),
        "a token that was refused is not kept"
    );
}

#[test]
fn a_new_token_replaces_the_held_one_even_after_a_bad_site() {
    let server = Server::start(jira_with(3, FAKE_TOKEN));
    let dir = tempfile::tempdir().unwrap();
    let session = session_for(&server.base(), dir.path());
    let bad = block_on(session.connect("http://acme", EMAIL, Some("first-token".to_owned())));
    assert!(!bad.ok);
    // The site was refused before the token was looked at, so nothing is held.
    assert!(!session.token_held());
    assert!(block_on(session.connect(SITE, EMAIL, Some(FAKE_TOKEN.to_owned()))).ok);
}

// --- old results ----------------------------------------------------------------------

#[test]
fn an_older_sign_in_that_ends_late_is_stale_and_changes_nothing() {
    let first = Arc::new(AtomicUsize::new(0));
    let counter = first.clone();
    let server = Server::start(move |request| {
        if counter.fetch_add(1, Ordering::SeqCst) == 0 {
            std::thread::sleep(Duration::from_millis(600));
        }
        jira_with(3, FAKE_TOKEN)(request)
    });
    let dir = tempfile::tempdir().unwrap();
    let session = session_for(&server.base(), dir.path());
    let (older, newer) = block_on(async {
        let a = {
            let session = session.clone();
            tokio::spawn(async move {
                session
                    .connect(SITE, EMAIL, Some(FAKE_TOKEN.to_owned()))
                    .await
            })
        };
        tokio::time::sleep(Duration::from_millis(150)).await;
        let newer = session.connect("other", EMAIL, None).await;
        (a.await.unwrap(), newer)
    });
    assert!(newer.ok && !newer.stale, "{newer:?}");
    assert!(
        older.stale && !older.ok && older.problem.is_none(),
        "{older:?}"
    );
    // The connection is the newer one: the old address no longer matches.
    let old_address = block_on(session.load_projects(SITE, EMAIL, ""));
    assert_eq!(old_address.problem.unwrap().code, ProblemCode::NotConnected);
    assert!(block_on(session.load_projects("other", EMAIL, "")).ok);
}

#[test]
fn closing_stops_the_request_forgets_the_token_and_makes_later_results_stale() {
    let server = Server::start(|_| Reply::ok("{}").slow(Duration::from_secs(3)));
    let dir = tempfile::tempdir().unwrap();
    let session = session_for(&server.base(), dir.path());
    let started = Instant::now();
    let result = block_on(async {
        let running = {
            let session = session.clone();
            tokio::spawn(async move {
                session
                    .connect(SITE, EMAIL, Some(FAKE_TOKEN.to_owned()))
                    .await
            })
        };
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert!(session.token_held());
        session.close();
        running.await.unwrap()
    });
    assert!(result.stale);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "the request was stopped, not waited for"
    );
    assert!(!session.token_held());
    session.close(); // again: nothing happens
    let later = block_on(session.connect(SITE, EMAIL, Some(FAKE_TOKEN.to_owned())));
    assert!(later.stale);
    assert!(!session.token_held());
    assert!(!block_on(session.load_projects(SITE, EMAIL, "")).ok);
}

#[test]
fn changing_the_site_or_the_email_after_connecting_makes_the_connection_invalid() {
    let server = Server::start(jira_with(3, FAKE_TOKEN));
    let dir = tempfile::tempdir().unwrap();
    let session = connected(&server, dir.path());
    let before = server.requests().len();
    for (site, email) in [
        ("other", EMAIL),
        (SITE, "someone@example.com"),
        ("http://acme", EMAIL),
        ("", ""),
    ] {
        let view = block_on(session.load_projects(site, email, ""));
        assert_eq!(
            view.problem.map(|p| p.code),
            Some(ProblemCode::NotConnected),
            "{site} {email}"
        );
        assert!(!session.review(site, email).ok);
        assert!(!session.save(site, email, true).ok);
    }
    assert_eq!(
        server.requests().len(),
        before,
        "nothing was sent for an invalid connection"
    );
    // The same inputs, written another way, are still the same connection.
    assert!(block_on(session.load_projects("ACME.atlassian.net", &format!(" {EMAIL}"), "")).ok);
}

// --- projects -------------------------------------------------------------------------

#[test]
fn every_page_is_read_and_the_view_is_filtered_and_limited_by_rust() {
    let server = Server::start(jira_with(250, FAKE_TOKEN));
    let dir = tempfile::tempdir().unwrap();
    let session = connected(&server, dir.path());
    let view = block_on(session.load_projects(SITE, EMAIL, ""));
    assert!(view.ok);
    let searches: Vec<String> = server
        .requests()
        .iter()
        .filter(|r| r.path.contains("project/search"))
        .map(|r| r.path.clone())
        .collect();
    assert_eq!(searches.len(), 3);
    assert!(
        searches[0].contains("startAt=0")
            && searches[1].contains("startAt=100")
            && searches[2].contains("startAt=200")
    );
    assert!(searches.iter().all(|p| p.contains("maxResults=100")
        && p.contains("orderBy=key")
        && p.contains("action=view")));
    assert_eq!(view.rows.len(), 200);
    assert!(
        view.summary.contains("250 projects") && view.summary.contains("first 200"),
        "{}",
        view.summary
    );
    let filtered = session.projects_view("NUMBER 24");
    assert_eq!(rows(&filtered).first().copied(), Some("P024"));
    assert!(
        filtered.summary.contains("of 250 projects match"),
        "{}",
        filtered.summary
    );
    let by_key = session.projects_view("p249");
    assert_eq!(rows(&by_key), ["P249"]);
    assert_eq!(by_key.rows[0].title, "Project number 249 (P249)");
    let none = session.projects_view("zzz");
    assert!(
        none.rows.is_empty() && none.empty.as_deref() == Some("No project matches the filter.")
    );
}

#[test]
fn selecting_works_up_to_the_limit_and_the_filter_does_not_lose_the_choice() {
    let server = Server::start(jira_with(120, FAKE_TOKEN));
    let dir = tempfile::tempdir().unwrap();
    let session = connected(&server, dir.path());
    let first = block_on(session.load_projects(SITE, EMAIL, ""));
    assert_eq!(first.selected_count, 0);
    assert_eq!(
        first.blocked.as_deref(),
        Some("Select at least one project.")
    );
    assert!(!first.can_continue);
    let one = session.toggle_project("P005", "");
    assert!(one.can_continue && one.selected_count == 1 && one.blocked.is_none());
    assert!(one.rows.iter().find(|r| r.key == "P005").unwrap().selected);
    // A filter that hides it keeps it selected.
    let hidden = session.projects_view("P09");
    assert_eq!(hidden.selected_count, 1);
    assert!(session.toggle_project("P005", "").selected_count == 0);
    session.toggle_project("P005", "");
    for n in 0..60 {
        session.toggle_project(&format!("P{n:03}"), "");
    }
    let full = session.projects_view("");
    assert_eq!(
        full.selected_count, 50,
        "at most 50, the limit of config.toml"
    );
    assert!(
        full.selected_text.contains("the most proji allows"),
        "{}",
        full.selected_text
    );
    let off = session.toggle_project("P000", "");
    assert_eq!(off.selected_count, 49);
    // A key that is not in the list changes nothing.
    assert_eq!(session.toggle_project("NOPE", "").selected_count, 49);
}

#[test]
fn an_account_with_no_projects_gets_a_clear_message() {
    let server = Server::start(jira_with(0, FAKE_TOKEN));
    let dir = tempfile::tempdir().unwrap();
    let session = connected(&server, dir.path());
    let view = block_on(session.load_projects(SITE, EMAIL, ""));
    assert!(view.ok && view.rows.is_empty() && !view.can_continue);
    assert!(view.empty.unwrap().contains("no projects"));
}

#[test]
fn a_list_that_never_ends_is_cut_off_and_says_so() {
    let server = Server::start(|request| {
        if request.path.contains("myself") {
            return Reply::ok(r#"{"accountId":"a","displayName":"T"}"#);
        }
        let start: usize = query_of(request, "startAt")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let values: Vec<_> = (start..start + 100)
            .map(|n| json!({"key": format!("P{n:04}"), "name": "x"}))
            .collect();
        Reply::ok(&json!({"values": values, "isLast": false}).to_string())
    });
    let dir = tempfile::tempdir().unwrap();
    let session = connected(&server, dir.path());
    let view = block_on(session.load_projects(SITE, EMAIL, ""));
    assert!(view.ok);
    assert!(
        view.summary.contains("cut off after 2000 projects"),
        "{}",
        view.summary
    );
    let pages = server
        .requests()
        .iter()
        .filter(|r| r.path.contains("project/search"))
        .count();
    assert_eq!(pages, 20, "a sensible limit");
}

#[test]
fn a_project_reply_that_is_not_understood_is_an_error_not_a_short_list() {
    for (name, reply) in [
        ("no isLast", Reply::ok(r#"{"values": []}"#)),
        ("no values", Reply::ok(r#"{"isLast": true}"#)),
        (
            "an empty page that is not the last",
            Reply::ok(r#"{"values": [], "isLast": false}"#),
        ),
        ("bad json", Reply::ok("{oops")),
    ] {
        let server = Server::start(move |request| {
            if request.path.contains("myself") {
                Reply::ok(r#"{"accountId":"a"}"#)
            } else {
                reply.clone()
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let session = connected(&server, dir.path());
        let view = block_on(session.load_projects(SITE, EMAIL, ""));
        assert!(!view.ok && view.rows.is_empty(), "{name}");
        assert_eq!(
            view.problem.unwrap().code,
            ProblemCode::UnexpectedReply,
            "{name}"
        );
    }
}

#[test]
fn the_projects_of_a_real_config_for_the_same_site_are_selected_from_the_start() {
    let server = Server::start(jira_with(10, FAKE_TOKEN));
    let dir = tempfile::tempdir().unwrap();
    write_config(
        dir.path(),
        &format!(
            "site = \"{ADDRESS}\"\nemail = \"{EMAIL}\"\nprojects = [\"P002\", \"GONE\", \"P007\"]\n"
        ),
    );
    let session = connected(&server, dir.path());
    let view = block_on(session.load_projects(SITE, EMAIL, ""));
    let chosen: Vec<&str> = view
        .rows
        .iter()
        .filter(|r| r.selected)
        .map(|r| r.key.as_str())
        .collect();
    assert_eq!(
        chosen,
        ["P002", "P007"],
        "a project that is no longer visible is dropped"
    );
    // Another site's settings are not used.
    let other = tempfile::tempdir().unwrap();
    write_config(other.path(), &config_text(&["P002"]));
    let session = connected(&server, other.path());
    assert_eq!(
        block_on(session.load_projects(SITE, EMAIL, "")).selected_count,
        0
    );
}

// --- a test run saves nothing ---------------------------------------------------------

#[test]
fn in_a_test_run_the_review_and_the_save_touch_no_file_and_forget_the_token() {
    let server = Server::start(jira_with(5, FAKE_TOKEN));
    let root = tempfile::tempdir().unwrap();
    // The folder does not exist, and must not be created.
    let dir = root.path().join("config");
    let session = connected(&server, &dir);
    block_on(session.load_projects(SITE, EMAIL, ""));
    session.toggle_project("P001", "");
    let review = session.review(SITE, EMAIL);
    assert!(review.ok && review.local_test && !review.needs_confirmation);
    assert!(review.files.iter().all(|f| f.action == "not touched"));
    assert!(review.notes[0].contains("test"));
    let saved = session.save(SITE, EMAIL, false);
    assert!(saved.ok && !saved.saved && saved.local_test);
    assert_eq!(saved.title, "Nothing was saved");
    assert!(saved.summary.contains("test"));
    assert!(!dir.exists(), "the config folder was not created");
    assert!(!session.token_held(), "the token is forgotten at the end");
    common::assert_clean(&format!("{review:?} {saved:?}"));
}

#[test]
fn in_a_test_run_a_file_that_cannot_be_read_is_never_opened() {
    let server = Server::start(jira_with(5, FAKE_TOKEN));
    let dir = tempfile::tempdir().unwrap();
    for name in ["credentials.json", "config.toml"] {
        std::fs::write(dir.path().join(name), "x").unwrap();
        std::fs::set_permissions(
            dir.path().join(name),
            std::fs::Permissions::from_mode(0o000),
        )
        .unwrap();
    }
    let session = connected(&server, dir.path());
    block_on(session.load_projects(SITE, EMAIL, ""));
    session.toggle_project("P001", "");
    let review = session.review(SITE, EMAIL);
    assert!(review.ok, "{review:?}");
    assert!(session.save(SITE, EMAIL, false).ok);
    for name in ["credentials.json", "config.toml"] {
        std::fs::set_permissions(
            dir.path().join(name),
            std::fs::Permissions::from_mode(0o600),
        )
        .unwrap();
        assert_eq!(std::fs::read_to_string(dir.path().join(name)).unwrap(), "x");
    }
}

#[test]
fn a_review_without_a_choice_and_a_save_without_a_review_are_refused() {
    let server = Server::start(jira_with(5, FAKE_TOKEN));
    let dir = tempfile::tempdir().unwrap();
    let session = connected(&server, dir.path());
    assert!(!session.review(SITE, EMAIL).ok);
    block_on(session.load_projects(SITE, EMAIL, ""));
    assert!(!session.review(SITE, EMAIL).ok, "nothing is selected");
    assert!(!session.save(SITE, EMAIL, true).ok, "no review was done");
    session.toggle_project("P001", "");
    assert!(session.review(SITE, EMAIL).ok);
    // A change of the choice after the review makes the review out of date.
    session.toggle_project("P002", "");
    assert!(!session.save(SITE, EMAIL, true).ok);
}
