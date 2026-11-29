//! The whole setup check with a scripted server: settings, token, account,
//! each project and the start date field.

mod common;

use std::path::Path;
use std::time::Duration;

use jira::api::Timeouts;
use jira::check::{Inputs, prepare, run};
use jira::report::{CheckState, ProblemCode, Report};
use jira::token::command::Limits;

use common::{
    FAKE_TOKEN, Reply, Server, block_on, config_text, credentials_text, env_of, small_jira,
    write_config, write_credentials,
};

fn timeouts() -> Timeouts {
    Timeouts {
        connect: Duration::from_secs(2),
        total: Duration::from_millis(600),
    }
}

/// Runs the check with the given variables. `JIRA_API_BASE` must be among them
/// when the check may reach the network: these tests never reach a real site.
fn check_with(dir: &Path, vars: &[(&str, &str)]) -> Report {
    let mut all = vec![("PROJI_CONFIG_DIR", dir.to_str().unwrap())];
    all.extend_from_slice(vars);
    let env = env_of(&all);
    let inputs = Inputs {
        env: &env,
        home: None,
        limits: Limits::default(),
        timeouts: timeouts(),
    };
    match prepare(&inputs) {
        Ok(prepared) => {
            assert!(
                prepared.client.endpoint().local,
                "a test must set JIRA_API_BASE before it runs the network check"
            );
            block_on(run(prepared))
        }
        Err(failure) => failure.into_report(),
    }
}

fn local(server: &Server) -> Vec<(&'static str, String)> {
    vec![
        ("JIRA_API_BASE", server.base()),
        ("JIRA_API_TOKEN", FAKE_TOKEN.to_owned()),
    ]
}

fn run_against(server: &Server, config: &str) -> Report {
    let dir = tempfile::tempdir().unwrap();
    write_config(dir.path(), config);
    let vars = local(server);
    let refs: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (*k, v.as_str())).collect();
    check_with(dir.path(), &refs)
}

fn assert_no_token(report: &Report) {
    let shown = format!("{report:?}");
    common::assert_clean(&shown);
}

fn codes(report: &Report) -> Vec<ProblemCode> {
    report.problems.iter().map(|p| p.code).collect()
}

#[test]
fn a_good_setup_with_several_projects_passes() {
    let server = Server::start(small_jira(&["APP", "OPS", "WEB"]));
    let report = run_against(&server, &config_text(&["APP", "OPS", "WEB"]));
    assert!(report.ok, "{report:?}");
    assert!(report.problems.is_empty());
    assert_eq!(report.site.as_deref(), Some("example.atlassian.net"));
    assert_eq!(report.email.as_deref(), Some(common::EMAIL));
    assert_eq!(report.token_source.as_deref(), Some("env"));
    let account = report.account.as_ref().unwrap();
    assert_eq!(account.account_id, "acc-1");
    let keys: Vec<(&str, CheckState)> = report
        .projects
        .iter()
        .map(|p| (p.key.as_str(), p.state))
        .collect();
    assert_eq!(
        keys,
        [
            ("APP", CheckState::Passed),
            ("OPS", CheckState::Passed),
            ("WEB", CheckState::Passed)
        ]
    );
    assert!(
        report
            .projects
            .iter()
            .all(|p| p.id.is_some() && p.name.is_some() && p.problem.is_none())
    );
    assert!(report.start_field.is_none());
    assert!(
        report
            .summary
            .contains("Connected to example.atlassian.net as Test User"),
        "{}",
        report.summary
    );
    assert!(report.summary.contains("3 projects"), "{}", report.summary);
    assert_no_token(&report);
    // The texts to draw: titles, status words and the labelled lines, with no account ID.
    let titles: Vec<(&str, &str)> = report
        .projects
        .iter()
        .map(|p| (p.title.as_str(), p.status.as_str()))
        .collect();
    assert!(
        titles.iter().all(|(_, status)| *status == "Passed"),
        "{titles:?}"
    );
    assert!(titles[0].0.ends_with("(APP)"), "{titles:?}");
    let lines: Vec<(&str, &str)> = report
        .details
        .iter()
        .map(|d| (d.label.as_str(), d.value.as_str()))
        .collect();
    assert_eq!(
        lines,
        [
            ("Site", "example.atlassian.net"),
            ("Email", common::EMAIL),
            ("Token from", "the JIRA_API_TOKEN setting")
        ]
    );
    assert!(!format!("{:?}", report.details).contains("acc-1"));
    // Account first, then one request for each project. No field request.
    let paths: Vec<String> = server.requests().into_iter().map(|r| r.path).collect();
    assert_eq!(paths.len(), 4);
    assert_eq!(paths[0], "/rest/api/3/myself");
    assert!(!paths.iter().any(|p| p.contains("/field")));
}

#[test]
fn one_bad_project_does_not_hide_the_good_ones() {
    let server = Server::start(small_jira(&["APP", "WEB"]));
    let report = run_against(&server, &config_text(&["APP", "NOPE", "WEB"]));
    assert!(!report.ok);
    let states: Vec<CheckState> = report.projects.iter().map(|p| p.state).collect();
    assert_eq!(
        states,
        [CheckState::Passed, CheckState::Failed, CheckState::Passed]
    );
    let bad = &report.projects[1];
    let problem = bad.problem.as_ref().unwrap();
    assert_eq!(problem.code, ProblemCode::ProjectNotFound);
    assert_eq!(problem.project.as_deref(), Some("NOPE"));
    assert_eq!(problem.setting.as_deref(), Some("projects"));
    assert!(problem.fix.contains("NOPE"));
    assert_eq!(codes(&report), [ProblemCode::ProjectNotFound]);
    assert!(report.projects[0].name.is_some() && report.projects[2].name.is_some());
    assert!(report.summary.contains("1 problem"), "{}", report.summary);
    assert_eq!(bad.title, "NOPE");
    assert_eq!(bad.status, "Problem");
    assert_eq!(report.projects[0].status, "Passed");
}

#[test]
fn several_bad_projects_are_each_reported_in_config_order() {
    let server = Server::start(small_jira(&["APP"]));
    let report = run_against(&server, &config_text(&["ONE", "APP", "TWO"]));
    let found: Vec<Option<&str>> = report
        .problems
        .iter()
        .map(|p| p.project.as_deref())
        .collect();
    assert_eq!(found, [Some("ONE"), Some("TWO")]);
}

#[test]
fn a_401_on_the_account_stops_the_check_and_marks_the_rest_not_checked() {
    let server = Server::start(|_| Reply::json(401, "{}"));
    let report = run_against(&server, &config_text(&["APP", "OPS"]));
    assert!(!report.ok);
    assert_eq!(codes(&report), [ProblemCode::Unauthorized]);
    assert!(report.account.is_none());
    assert!(
        report
            .projects
            .iter()
            .all(|p| p.state == CheckState::NotChecked)
    );
    assert_eq!(server.requests().len(), 1);
    assert_no_token(&report);
}

#[test]
fn a_403_on_the_account_is_forbidden() {
    let server = Server::start(|_| Reply::json(403, "{}"));
    let report = run_against(&server, &config_text(&["APP"]));
    assert_eq!(codes(&report), [ProblemCode::Forbidden]);
    assert_eq!(report.problems[0].setting.as_deref(), Some("email"));
}

#[test]
fn a_403_on_one_project_is_forbidden_for_that_project_only() {
    let server = Server::start(|request| {
        if request.path.ends_with("/project/OPS") {
            Reply::json(403, "{}")
        } else {
            small_jira(&["APP"])(request)
        }
    });
    let report = run_against(&server, &config_text(&["APP", "OPS"]));
    assert_eq!(codes(&report), [ProblemCode::Forbidden]);
    assert_eq!(report.problems[0].project.as_deref(), Some("OPS"));
    assert_eq!(report.projects[0].state, CheckState::Passed);
}

#[test]
fn a_slow_server_is_a_timeout() {
    let server = Server::start(|_| Reply::ok("{}").slow(Duration::from_secs(4)));
    let report = run_against(&server, &config_text(&["APP"]));
    assert_eq!(codes(&report), [ProblemCode::Timeout]);
    assert_eq!(report.problems[0].setting.as_deref(), Some("site"));
}

#[test]
fn a_closed_port_is_no_network() {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let dir = tempfile::tempdir().unwrap();
    write_config(dir.path(), &config_text(&["APP"]));
    let base = format!("http://127.0.0.1:{port}");
    let report = check_with(
        dir.path(),
        &[
            ("JIRA_API_BASE", base.as_str()),
            ("JIRA_API_TOKEN", FAKE_TOKEN),
        ],
    );
    assert_eq!(codes(&report), [ProblemCode::NoNetwork]);
}

#[test]
fn an_unexpected_reply_is_its_own_problem() {
    for (name, handler) in [
        (
            "500",
            Box::new(|_: &common::Recorded| Reply::json(500, "{}"))
                as Box<dyn Fn(&common::Recorded) -> Reply + Send + Sync>,
        ),
        (
            "bad json",
            Box::new(|_: &common::Recorded| Reply::ok("{oops")),
        ),
        (
            "no account id",
            Box::new(|_: &common::Recorded| Reply::ok("{}")),
        ),
        (
            "404 on myself",
            Box::new(|_: &common::Recorded| Reply::json(404, "{}")),
        ),
    ] {
        let server = Server::start(handler);
        let report = run_against(&server, &config_text(&["APP"]));
        assert_eq!(codes(&report), [ProblemCode::UnexpectedReply], "{name}");
    }
}

#[test]
fn the_project_check_is_unexpected_when_a_project_reply_is_bad() {
    let server = Server::start(|request| {
        if request.path.ends_with("/project/APP") {
            Reply::ok(r#"{"name":"no id or key"}"#)
        } else {
            small_jira(&[])(request)
        }
    });
    let report = run_against(&server, &config_text(&["APP"]));
    assert_eq!(codes(&report), [ProblemCode::UnexpectedReply]);
    assert_eq!(report.problems[0].project.as_deref(), Some("APP"));
}

// --- the start date field ------------------------------------------------------

const FIELDS: &str = r#"[
  {"id":"duedate","name":"Due date","schema":{"type":"date"}},
  {"id":"customfield_10015","name":"Start date","schema":{"type":"date"}},
  {"id":"customfield_10016","name":"Start date","schema":{"type":"datetime"}},
  {"id":"customfield_10017","name":"Start date","schema":{"type":"string"}}
]"#;

fn with_fields(reply: &'static str) -> Server {
    Server::start(move |request| {
        if request.path == "/rest/api/3/field" {
            Reply::ok(reply)
        } else {
            small_jira(&["APP"])(request)
        }
    })
}

fn config_with_start(field: &str) -> String {
    format!("{}start_date_field = \"{field}\"\n", config_text(&["APP"]))
}

#[test]
fn a_good_start_field_passes_and_shows_its_name() {
    let server = with_fields(FIELDS);
    let report = run_against(&server, &config_with_start("customfield_10015"));
    assert!(report.ok, "{report:?}");
    let field = report.start_field.unwrap();
    assert_eq!(
        (field.id.as_str(), field.name.as_deref(), field.state),
        ("customfield_10015", Some("Start date"), CheckState::Passed)
    );
}

#[test]
fn a_start_field_of_the_wrong_type_is_a_problem_and_no_other_field_is_chosen() {
    let server = with_fields(FIELDS);
    for id in ["customfield_10016", "customfield_10017"] {
        let report = run_against(&server, &config_with_start(id));
        assert_eq!(codes(&report), [ProblemCode::StartFieldWrongType], "{id}");
        assert_eq!(
            report.problems[0].setting.as_deref(),
            Some("start_date_field")
        );
        assert_eq!(report.start_field.unwrap().state, CheckState::Failed);
    }
}

#[test]
fn an_unavailable_start_field_is_a_problem() {
    let server = with_fields(FIELDS);
    let report = run_against(&server, &config_with_start("customfield_99999"));
    assert_eq!(codes(&report), [ProblemCode::StartFieldMissing]);
    assert_eq!(report.start_field.as_ref().unwrap().name, None);
}

#[test]
fn a_failing_field_list_is_a_problem_about_the_start_field() {
    for (status, expected) in [
        (403, ProblemCode::Forbidden),
        (500, ProblemCode::UnexpectedReply),
    ] {
        let server = Server::start(move |request| {
            if request.path == "/rest/api/3/field" {
                Reply::json(status, "{}")
            } else {
                small_jira(&["APP"])(request)
            }
        });
        let report = run_against(&server, &config_with_start("customfield_10015"));
        assert_eq!(codes(&report), [expected]);
        assert_eq!(
            report.problems[0].setting.as_deref(),
            Some("start_date_field")
        );
    }
}

#[test]
fn a_bad_project_and_a_bad_start_field_are_both_reported() {
    let server = with_fields(FIELDS);
    let config = format!(
        "{}start_date_field = \"customfield_99999\"\n",
        config_text(&["NOPE"])
    );
    let report = run_against(&server, &config);
    assert_eq!(
        codes(&report),
        [ProblemCode::ProjectNotFound, ProblemCode::StartFieldMissing]
    );
}

// --- settings and token problems --------------------------------------------------

#[test]
fn a_missing_config_file_is_config_missing_and_sends_no_request() {
    let server = Server::start(small_jira(&["APP"]));
    let dir = tempfile::tempdir().unwrap();
    let vars = local(&server);
    let refs: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let report = check_with(dir.path(), &refs);
    assert_eq!(codes(&report), [ProblemCode::ConfigMissing]);
    assert!(report.projects.is_empty() && report.site.is_none());
    assert!(server.requests().is_empty());
}

#[test]
fn a_bad_config_is_config_invalid_and_names_the_setting() {
    let server = Server::start(small_jira(&["APP"]));
    let report = run_against(
        &server,
        "site = \"https://x.net\"\nemail = \"a@b.c\"\nprojects = []\n",
    );
    assert_eq!(codes(&report), [ProblemCode::ConfigInvalid]);
    assert_eq!(report.problems[0].setting.as_deref(), Some("projects"));
    assert!(server.requests().is_empty());
}

#[test]
fn a_token_in_the_config_file_is_refused_and_never_shown() {
    let server = Server::start(small_jira(&["APP"]));
    let config = format!("{}token = \"{FAKE_TOKEN}\"\n", config_text(&["APP"]));
    let report = run_against(&server, &config);
    assert_eq!(codes(&report), [ProblemCode::ConfigInvalid]);
    assert_eq!(report.problems[0].setting.as_deref(), Some("token"));
    assert_no_token(&report);
    assert!(server.requests().is_empty());
}

#[test]
fn no_token_is_reported_with_the_projects_not_checked() {
    let server = Server::start(small_jira(&["APP"]));
    let dir = tempfile::tempdir().unwrap();
    write_config(dir.path(), &config_text(&["APP", "OPS"]));
    // A good credentials.json must not be used while a local server is in use.
    write_credentials(dir.path(), &credentials_text("file-must-not-be-read"));
    let base = server.base();
    let report = check_with(dir.path(), &[("JIRA_API_BASE", base.as_str())]);
    assert_eq!(codes(&report), [ProblemCode::NoToken]);
    assert_eq!(
        report.problems[0].setting.as_deref(),
        Some("JIRA_API_TOKEN")
    );
    assert!(
        report
            .projects
            .iter()
            .all(|p| p.state == CheckState::NotChecked)
    );
    assert_eq!(report.site.as_deref(), Some("example.atlassian.net"));
    assert!(report.projects.iter().all(|p| p.status == "Not checked"));
    // The details name the site and the email, and no token source: none was found.
    let labels: Vec<&str> = report.details.iter().map(|d| d.label.as_str()).collect();
    assert_eq!(labels, ["Site", "Email"]);
    assert!(server.requests().is_empty());
}

#[test]
fn a_local_server_never_uses_the_command_or_credentials_json() {
    let server = Server::start(small_jira(&["APP"]));
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("ran");
    let config = format!(
        "{}token_command = [\"/usr/bin/touch\", \"{}\"]\n",
        config_text(&["APP"]),
        marker.display()
    );
    write_config(dir.path(), &config);
    // A file that would be an error if anything opened it.
    write_credentials(dir.path(), "not json at all");
    let base = server.base();
    let report = check_with(dir.path(), &[("JIRA_API_BASE", base.as_str())]);
    assert_eq!(codes(&report), [ProblemCode::NoToken]);
    assert!(!marker.exists());
}

#[test]
fn a_bad_api_base_is_refused_before_any_request() {
    let dir = tempfile::tempdir().unwrap();
    write_config(dir.path(), &config_text(&["APP"]));
    for base in [
        "https://example.atlassian.net",
        "http://192.168.0.5:80",
        "",
        "garbage",
    ] {
        let report = check_with(
            dir.path(),
            &[("JIRA_API_BASE", base), ("JIRA_API_TOKEN", FAKE_TOKEN)],
        );
        assert_eq!(codes(&report), [ProblemCode::ConfigInvalid], "{base:?}");
        assert_eq!(report.problems[0].setting.as_deref(), Some("JIRA_API_BASE"));
        assert_no_token(&report);
    }
}

#[test]
fn a_bad_config_folder_variable_is_config_invalid() {
    let env = env_of(&[
        ("PROJI_CONFIG_DIR", "relative/dir"),
        ("JIRA_API_TOKEN", FAKE_TOKEN),
    ]);
    let inputs = Inputs {
        env: &env,
        home: None,
        limits: Limits::default(),
        timeouts: timeouts(),
    };
    let report = prepare(&inputs).err().unwrap().into_report();
    assert_eq!(codes(&report), [ProblemCode::ConfigInvalid]);
    assert_eq!(
        report.problems[0].setting.as_deref(),
        Some("PROJI_CONFIG_DIR")
    );
}

/// Without `JIRA_API_BASE` the check would target the real site, so these
/// tests call `prepare` only and never `run`.
fn prepare_only(
    dir: &Path,
    vars: &[(&str, &str)],
) -> Result<jira::token::TokenSource, Box<Report>> {
    let mut all = vec![("PROJI_CONFIG_DIR", dir.to_str().unwrap())];
    all.extend_from_slice(vars);
    let env = env_of(&all);
    let inputs = Inputs {
        env: &env,
        home: None,
        limits: Limits::default(),
        timeouts: timeouts(),
    };
    match prepare(&inputs) {
        Ok(prepared) => {
            assert!(!prepared.client.endpoint().local);
            Ok(prepared.source)
        }
        Err(failure) => Err(Box::new(failure.into_report())),
    }
}

#[test]
fn a_failing_token_command_is_a_token_source_problem_and_does_not_fall_through() {
    let dir = tempfile::tempdir().unwrap();
    let failing = format!(
        "{}token_command = [\"/usr/bin/false\"]\n",
        config_text(&["APP"])
    );
    write_config(dir.path(), &failing);
    // A good file: it must not be used after a failing command.
    write_credentials(dir.path(), &credentials_text("must-not-be-used"));
    let report = prepare_only(dir.path(), &[]).unwrap_err();
    assert_eq!(codes(&report), [ProblemCode::TokenSourceFailed]);
    assert_eq!(report.problems[0].setting.as_deref(), Some("token_command"));
    assert!(
        report
            .projects
            .iter()
            .all(|p| p.state == CheckState::NotChecked)
    );
}

#[test]
fn without_a_local_server_the_order_is_env_then_command_then_file() {
    use jira::token::TokenSource;
    let dir = tempfile::tempdir().unwrap();
    write_config(dir.path(), &config_text(&["APP"]));
    write_credentials(dir.path(), &credentials_text("from-file"));
    assert_eq!(
        prepare_only(dir.path(), &[("JIRA_API_TOKEN", "e")]).unwrap(),
        TokenSource::Env
    );
    assert_eq!(prepare_only(dir.path(), &[]).unwrap(), TokenSource::File);
    let with_command = format!(
        "{}token_command = [\"/bin/echo\", \"c\"]\n",
        config_text(&["APP"])
    );
    write_config(dir.path(), &with_command);
    assert_eq!(prepare_only(dir.path(), &[]).unwrap(), TokenSource::Command);
    assert_eq!(
        prepare_only(dir.path(), &[("JIRA_API_TOKEN", "e")]).unwrap(),
        TokenSource::Env
    );
}

#[test]
fn a_missing_credentials_file_says_how_to_give_a_token_with_a_quoted_path() {
    // The folder name has a space, as the real one does ("Application Support").
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("Application Support").join("it's");
    std::fs::create_dir_all(&dir).unwrap();
    write_config(&dir, &config_text(&["APP"]));
    let report = prepare_only(&dir, &[]).unwrap_err();
    assert_eq!(codes(&report), [ProblemCode::NoToken]);
    let fix = &report.problems[0].fix;
    for part in [
        "JIRA_API_TOKEN",
        "token_command",
        "credentials.json",
        "same site and email as config.toml",
        "\"token\": \"PASTE-YOUR-TOKEN-HERE\"",
        "plain text",
        "chmod 600 '",
        "Application Support",
        "it'\\''s",
    ] {
        assert!(fix.contains(part), "{part} not in: {fix}");
    }
    // The file must be private before the token goes in it.
    let at = |part: &str| fix.find(part).unwrap();
    assert!(at("touch '") < at("chmod 600 '"));
    assert!(at("chmod 600 '") < at("put your token in it"));
    assert_eq!(report.problems[0].setting.as_deref(), Some("token"));
}

#[test]
fn every_credentials_problem_has_its_own_text_and_repeats_nothing_from_the_file() {
    use std::os::unix::fs::PermissionsExt;
    const MARKERS: [&str; 4] = ["MARKERTOKEN", "MARKERKEY", "marker-host", "marker@mail"];
    let dir = tempfile::tempdir().unwrap();
    write_config(dir.path(), &config_text(&["APP"]));
    let file = dir.path().join("credentials.json");
    let cases: Vec<(&str, String, &str)> = vec![
        ("format", "{\"MARKERKEY\": \"MARKERTOKEN\"}".to_owned(), "credentials.json has a problem"),
        ("placeholder", credentials_text("PASTE-YOUR-TOKEN-HERE"), "credentials.json holds the example token"),
        (
            "site",
            "{\"site\": \"https://marker-host.example\", \"email\": \"tester@example.com\", \"token\": \"MARKERTOKEN\"}".to_owned(),
            "credentials.json is for another site",
        ),
        (
            "email",
            "{\"site\": \"https://example.atlassian.net\", \"email\": \"marker@mail.example\", \"token\": \"MARKERTOKEN\"}".to_owned(),
            "credentials.json is for another email",
        ),
        ("empty token", credentials_text("  "), "The token is empty"),
    ];
    for (name, content, title) in cases {
        write_credentials(dir.path(), &content);
        let report = prepare_only(dir.path(), &[]).unwrap_err();
        assert_eq!(codes(&report), [ProblemCode::TokenSourceFailed], "{name}");
        assert_eq!(report.problems[0].title, title, "{name}");
        assert_eq!(
            report.problems[0].setting.as_deref(),
            Some("credentials.json"),
            "{name}"
        );
        let shown = format!("{report:?}");
        for marker in MARKERS {
            assert!(!shown.contains(marker), "{name}: {marker}");
        }
        assert_no_token(&report);
    }
    // File type and permission problems say how to fix them, with the quoted path.
    write_credentials(dir.path(), &credentials_text("t"));
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
    let report = prepare_only(dir.path(), &[]).unwrap_err();
    assert_eq!(report.problems[0].title, "credentials.json is not private");
    assert!(
        report.problems[0].fix.contains("chmod 600 '"),
        "{}",
        report.problems[0].fix
    );
    std::fs::remove_file(&file).unwrap();
    std::os::unix::fs::symlink("/nonexistent/target", &file).unwrap();
    let report = prepare_only(dir.path(), &[]).unwrap_err();
    assert_eq!(
        report.problems[0].title,
        "credentials.json is a symbolic link"
    );
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    let report = prepare_only(dir.path(), &[]).unwrap_err();
    assert_eq!(
        report.problems[0].title,
        "credentials.json is not a regular file"
    );
    std::fs::remove_dir(&file).unwrap();
    write_credentials(dir.path(), &credentials_text("t"));
    std::fs::hard_link(&file, dir.path().join("second")).unwrap();
    let report = prepare_only(dir.path(), &[]).unwrap_err();
    assert_eq!(
        report.problems[0].title,
        "credentials.json has more than one hard link"
    );
    std::fs::remove_file(dir.path().join("second")).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
    let report = prepare_only(dir.path(), &[]).unwrap_err();
    assert_eq!(report.problems[0].title, "credentials.json cannot be read");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o777)).unwrap();
    let report = prepare_only(dir.path(), &[]).unwrap_err();
    assert_eq!(
        report.problems[0].title,
        "Other users can change the config folder"
    );
    assert!(
        report.problems[0].fix.contains("chmod go-w '"),
        "{}",
        report.problems[0].fix
    );
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
}

// --- pasted tokens, Debug, limits ---------------------------------------------------

#[test]
fn a_pasted_token_that_reads_as_a_key_is_never_in_the_report() {
    // Atlassian tokens contain `=`, so TOML reads `NAME=value` as a key and a value.
    // Nothing from such a key may reach the report, in any shape of key.
    const PASTED: &str = "ATATTfake-proji-test-7f3a91c2";
    let server = Server::start(small_jira(&["APP"]));
    let top = config_text(&["APP"]);
    for extra in [
        format!("{PASTED}=12345678\n"),
        format!("{PASTED}.inner = 1\n"),
        format!("\"{PASTED}=more=12345678\" = 1\n"),
        format!("[{PASTED}]\ninner = 12345678\n"),
        format!("[[{PASTED}]]\ninner = 12345678\n"),
        format!("token.{PASTED} = 12345678\n"),
        format!("Token = \"{PASTED}=12345678\"\n"),
    ] {
        let report = run_against(&server, &format!("{top}{extra}"));
        assert_eq!(codes(&report), [ProblemCode::ConfigInvalid], "{extra}");
        let shown = format!("{report:?}");
        for part in ["ATATT", "12345678", "7f3a91c2"] {
            assert!(
                !shown.contains(part),
                "the report repeats part of a key or value"
            );
        }
        assert_no_token(&report);
    }
    assert!(server.requests().is_empty());
}

#[test]
fn debug_output_of_the_prepared_check_and_of_a_failure_hides_token_command() {
    let dir = tempfile::tempdir().unwrap();
    let with_secret_args = |program: &str| {
        format!(
            "{}token_command = [\"{program}\", \"{FAKE_TOKEN}\"]\n",
            config_text(&["APP"])
        )
    };
    // A command that works: `prepare` succeeds without any request.
    write_config(dir.path(), &with_secret_args("/bin/echo"));
    let env = env_of(&[("PROJI_CONFIG_DIR", dir.path().to_str().unwrap())]);
    let inputs = Inputs {
        env: &env,
        home: None,
        limits: Limits::default(),
        timeouts: timeouts(),
    };
    let prepared = prepare(&inputs).ok().unwrap();
    let shown = format!("{prepared:?} {:#?}", prepared.config);
    common::assert_clean(&shown);
    assert!(!shown.contains("echo"), "the command is not shown");
    // A command that fails: the failure keeps the settings, without the command.
    write_config(dir.path(), &with_secret_args("/usr/bin/false"));
    let failure = prepare(&inputs).err().unwrap();
    let shown = format!("{failure:?}");
    common::assert_clean(&shown);
    assert!(!shown.contains("false"), "the command is not shown");
}

#[test]
fn too_many_projects_is_a_clear_config_error_and_sends_no_request() {
    let server = Server::start(small_jira(&["APP"]));
    let keys: Vec<String> = (0..51).map(|n| format!("P{n}")).collect();
    let refs: Vec<&str> = keys.iter().map(String::as_str).collect();
    let report = run_against(&server, &config_text(&refs));
    assert_eq!(codes(&report), [ProblemCode::ConfigInvalid]);
    assert_eq!(report.problems[0].setting.as_deref(), Some("projects"));
    assert!(
        report.problems[0].fix.contains("at most 50"),
        "{}",
        report.problems[0].fix
    );
    assert!(server.requests().is_empty());
}

#[test]
fn at_most_four_project_requests_overlap_and_results_keep_config_order() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static KEYS: [&str; 10] = ["P0", "P1", "P2", "P3", "P4", "P5", "P6", "P7", "P8", "P9"];
    let (active, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (a, m) = (active.clone(), most.clone());
    let inner = small_jira(&KEYS);
    let server = Server::start(move |request| {
        if request.path.contains("/project/") {
            let now = a.fetch_add(1, Ordering::SeqCst) + 1;
            m.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(200));
            a.fetch_sub(1, Ordering::SeqCst);
        }
        inner(request)
    });
    // Reverse the order in the config, to see that the order of the report follows it.
    let wanted: Vec<&str> = KEYS.iter().rev().copied().collect();
    let report = run_against(&server, &config_text(&wanted));
    assert!(report.ok, "{report:?}");
    let got: Vec<&str> = report.projects.iter().map(|p| p.key.as_str()).collect();
    assert_eq!(got, wanted);
    let peak = most.load(Ordering::SeqCst);
    assert!(peak <= 4, "{peak} requests overlapped");
    assert!(peak >= 2, "the requests did not overlap at all ({peak})");
    assert_eq!(
        server.requests().len(),
        11,
        "one account request and ten projects"
    );
}
