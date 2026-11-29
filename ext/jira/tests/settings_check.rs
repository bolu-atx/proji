//! The network half of Settings against a scripted server (a test server replaces Jira, so only loopback
//! is used): the choices, the check of a change, the check of a token. NONE of these tests has been run.

mod common;

use std::sync::Arc;
use std::time::Duration;

use jira::api::Timeouts;
use jira::report::ProblemCode;
use jira::secret::Secret;
use jira::settings::Ctx;
use jira::settings::choices;
use jira::settings::hold::Hold;
use jira::settings::review::check_change;
use jira::settings::token::verify_token;
use jira::settings::view::SettingsChange;
use serde_json::json;

use common::fake_jira::FakeJira;
use common::world::{World, fake_world, options, sync};
use common::{EMAIL, FAKE_TOKEN, Recorded, Reply, Server, block_on};

const NEW_TOKEN: &str = "FAKE-new-token-0d52=?";

/// The fake Jira, plus the two routes that Settings needs and the fake does not have: the field list
/// and the project list.
fn jira_with_lists(fake: &FakeJira) -> impl Fn(&Recorded) -> Reply + Send + Sync + 'static {
    let inner = fake.handler();
    move |request| {
        let path = request.path.split('?').next().unwrap_or("");
        match path {
            "/rest/api/3/field" => Reply::ok(
                &json!([
                    {"id": "duedate", "name": "Due date", "schema": {"type": "date"}},
                    {"id": "customfield_10015", "name": "Start date", "schema": {"type": "date"}},
                    {"id": "customfield_10016", "name": "Start date", "schema": {"type": "date"}},
                    {"id": "customfield_10017", "name": "Start date", "schema": {"type": "datetime"}},
                    {"id": "customfield_10018", "name": "Notes", "schema": {"type": "string"}}
                ])
                .to_string(),
            ),
            "/rest/api/3/project/search" => Reply::ok(
                &json!({"isLast": true, "values": [
                    {"key": "APP", "name": "App"}, {"key": "OPS", "name": "Operations"}, {"key": "WEB", "name": "Web"}
                ]})
                .to_string(),
            ),
            _ => inner(request),
        }
    }
}

struct Setup {
    world: World,
    server: Server,
    ctx: Ctx,
}

fn setup(configured: &[&str]) -> Setup {
    let world = fake_world(
        &[("1", "APP"), ("2", "OPS"), ("3", "WEB")],
        configured,
        None,
    );
    let server = Server::start(jira_with_lists(&world.fake));
    let ctx = Ctx {
        env: world.env_for(&server.base(), true),
        home: None,
        timeouts: Timeouts {
            connect: Duration::from_secs(1),
            total: Duration::from_secs(1),
        },
    };
    Setup { world, server, ctx }
}

fn change(projects: &[&str], field: Option<&str>, days: u32) -> SettingsChange {
    SettingsChange {
        projects: projects.iter().map(|k| (*k).to_owned()).collect(),
        start_field: field.map(str::to_owned),
        closed_days: days,
    }
}

#[test]
fn the_choices_list_projects_and_only_date_fields_by_name_and_id() {
    let s = setup(&["APP"]);
    let hold = Hold::default();
    let found = block_on(choices::load(&s.ctx, &hold)).unwrap();
    assert!(found.ok && !found.stale, "{found:?}");
    assert_eq!(
        found
            .projects
            .iter()
            .map(|p| p.title.as_str())
            .collect::<Vec<_>>(),
        ["App (APP)", "Operations (OPS)", "Web (WEB)"]
    );
    // Two fields share the name "Start date": both show, with their IDs. The datetime and string
    // fields are left out.
    let titles: Vec<&str> = found.fields.iter().map(|f| f.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "Due date (duedate)",
            "Start date (customfield_10015)",
            "Start date (customfield_10016)"
        ]
    );
}

#[test]
fn an_answer_that_comes_after_a_reset_is_stale_and_changes_nothing() {
    let s = setup(&["APP"]);
    s.world.fake.with(|st| st.slow_search = None);
    let slow = Server::start({
        let inner = jira_with_lists(&s.world.fake);
        move |request| {
            let reply = inner(request);
            if request.path.starts_with("/rest/api/3/field") {
                reply.slow(Duration::from_millis(600))
            } else {
                reply
            }
        }
    });
    let ctx = Ctx {
        env: s.world.env_for(&slow.base(), true),
        ..s.ctx.clone()
    };
    let hold = Arc::new(Hold::default());
    let worker = {
        let hold = hold.clone();
        std::thread::spawn(move || block_on(choices::load(&ctx, &hold)).unwrap())
    };
    std::thread::sleep(Duration::from_millis(250));
    hold.reset();
    let found = worker.join().unwrap();
    assert!(found.stale && !found.ok && found.projects.is_empty());
}

#[test]
fn a_change_with_an_unknown_project_names_it_and_holds_nothing() {
    let s = setup(&["APP"]);
    let hold = Hold::default();
    let review = block_on(check_change(
        &s.ctx,
        &hold,
        None,
        change(&["APP", "NOPE"], None, 90),
    ))
    .unwrap();
    assert!(!review.ok && !review.stale);
    let problem = review.problem.unwrap();
    assert_eq!(problem.code, ProblemCode::ProjectNotFound);
    assert_eq!(problem.project.as_deref(), Some("NOPE"));
    assert!(
        hold.take_review(1).is_none(),
        "nothing to save after a failed check"
    );
}

#[test]
fn a_change_with_a_start_field_that_is_not_a_date_is_refused() {
    let s = setup(&["APP"]);
    let hold = Hold::default();
    let review = block_on(check_change(
        &s.ctx,
        &hold,
        None,
        change(&["APP"], Some("customfield_10017"), 90),
    ))
    .unwrap();
    assert!(!review.ok);
    assert_eq!(
        review.problem.unwrap().code,
        ProblemCode::StartFieldWrongType
    );
    let review = block_on(check_change(
        &s.ctx,
        &hold,
        None,
        change(&["APP"], Some("customfield_99999"), 90),
    ))
    .unwrap();
    assert_eq!(review.problem.unwrap().code, ProblemCode::StartFieldMissing);
}

#[test]
fn a_good_change_says_what_changes_and_holds_the_review_for_save() {
    let s = setup(&["APP", "OPS"]);
    let hold = Hold::default();
    let review = block_on(check_change(
        &s.ctx,
        &hold,
        None,
        change(&["APP", "WEB"], Some("customfield_10015"), 30),
    ))
    .unwrap();
    assert!(
        review.ok && review.changed && review.full_sync,
        "{review:?}"
    );
    let text = review.lines.join(" ");
    assert!(
        text.contains("added: WEB") && text.contains("removed: OPS"),
        "{text}"
    );
    assert!(
        text.contains("30 days") && text.contains("customfield_10015"),
        "{text}"
    );
    assert!(review.rewrite.contains("comments"));
    assert!(hold.take_review(review.review_id).is_some());
}

#[test]
fn a_change_that_changes_nothing_makes_no_request() {
    let s = setup(&["APP", "OPS"]);
    let hold = Hold::default();
    let review = block_on(check_change(
        &s.ctx,
        &hold,
        None,
        change(&["APP", "OPS"], None, 90),
    ))
    .unwrap();
    assert!(review.ok && !review.changed && !review.full_sync);
    assert!(s.server.requests().is_empty());
}

#[test]
fn a_value_outside_the_limits_is_refused_before_any_request() {
    let s = setup(&["APP"]);
    let hold = Hold::default();
    for days in [6, 366, 0] {
        let review = block_on(check_change(
            &s.ctx,
            &hold,
            None,
            change(&["APP"], None, days),
        ))
        .unwrap();
        assert!(!review.ok, "{days}");
        assert_eq!(
            review.problem.unwrap().setting.as_deref(),
            Some("closed_issue_days")
        );
    }
    assert!(s.server.requests().is_empty());
}

#[test]
fn a_token_of_another_account_is_refused_for_a_change_and_for_a_token() {
    let s = setup(&["APP"]);
    let opened = s.world.open(options());
    sync(&opened.engine); // the saved issues now belong to acc-1
    s.world.fake.with(|st| st.account_id = "acc-2".to_owned());
    let hold = Hold::default();
    let store = Some(opened.engine.store().clone());
    let review = block_on(check_change(
        &s.ctx,
        &hold,
        store,
        change(&["APP"], None, 30),
    ))
    .unwrap();
    assert!(!review.ok);
    let fix = review.problem.unwrap().fix;
    assert!(fix.contains("disconnect first"), "{fix}");
    // A token check has the same rule (the part that asks `/myself`).
    let config = jira::config::load(&s.world.config_dir(), true).unwrap();
    let attempt = hold.begin();
    let refused = block_on(verify_token(
        &s.ctx,
        &hold,
        attempt,
        &config,
        &Secret::new(FAKE_TOKEN.to_owned()),
        Some("acc-1"),
    ));
    assert!(refused.unwrap_err().fix.contains("disconnect first"));
    s.world.fake.with(|st| st.account_id = "acc-1".to_owned());
    let attempt = hold.begin();
    let same = block_on(verify_token(
        &s.ctx,
        &hold,
        attempt,
        &config,
        &Secret::new(FAKE_TOKEN.to_owned()),
        Some("acc-1"),
    ));
    assert_eq!(same.unwrap().as_deref(), Some("Test User"));
}

fn token_server(accept: &'static str, status_for_wrong: u16) -> Server {
    Server::start(move |request: &Recorded| {
        let want = format!(
            "Basic {}",
            common::base64(format!("{EMAIL}:{accept}").as_bytes(), false, true)
        );
        if request.header("authorization") != Some(want.as_str()) {
            return Reply::json(status_for_wrong, "{}");
        }
        Reply::ok(r#"{"accountId":"acc-1","displayName":"Test User"}"#)
    })
}

#[test]
fn a_token_is_checked_at_the_saved_site_with_the_saved_email_and_no_other_request() {
    let s = setup(&["APP"]);
    let server = token_server(NEW_TOKEN, 401);
    let ctx = Ctx {
        env: s.world.env_for(&server.base(), false),
        ..s.ctx.clone()
    };
    let config = jira::config::load(&s.world.config_dir(), true).unwrap();
    let hold = Hold::default();
    let attempt = hold.begin();
    let ok = block_on(verify_token(
        &ctx,
        &hold,
        attempt,
        &config,
        &Secret::new(NEW_TOKEN.to_owned()),
        None,
    ));
    assert_eq!(ok.unwrap().as_deref(), Some("Test User"));
    let seen = server.requests();
    assert_eq!(seen.len(), 1);
    assert!(seen[0].path.ends_with("/rest/api/3/myself"));
    let attempt = hold.begin();
    let wrong = block_on(verify_token(
        &ctx,
        &hold,
        attempt,
        &config,
        &Secret::new("FAKE-wrong".to_owned()),
        None,
    ));
    assert_eq!(wrong.unwrap_err().code, ProblemCode::Unauthorized);
}

#[test]
fn a_403_a_missing_site_and_a_slow_answer_each_have_their_own_problem() {
    let s = setup(&["APP"]);
    let config = jira::config::load(&s.world.config_dir(), true).unwrap();
    let hold = Hold::default();
    let secret = Secret::new(NEW_TOKEN.to_owned());
    let forbidden = Server::start(|_| Reply::json(403, "{}"));
    let missing = Server::start(|_| Reply::json(404, "{}"));
    let slow = Server::start(|_| Reply::ok("{}").slow(Duration::from_secs(3)));
    for (server, code) in [
        (&forbidden, ProblemCode::Forbidden),
        (&missing, ProblemCode::SiteNotFound),
        (&slow, ProblemCode::Timeout),
    ] {
        let ctx = Ctx {
            env: s.world.env_for(&server.base(), false),
            ..s.ctx.clone()
        };
        let attempt = hold.begin();
        let result = block_on(verify_token(&ctx, &hold, attempt, &config, &secret, None));
        assert_eq!(result.unwrap_err().code, code);
    }
}

#[test]
fn no_problem_or_view_from_a_check_holds_the_token() {
    let s = setup(&["APP"]);
    let config = jira::config::load(&s.world.config_dir(), true).unwrap();
    let hold = Hold::default();
    let server = Server::start(|_| Reply::json(401, "{}"));
    let ctx = Ctx {
        env: s.world.env_for(&server.base(), false),
        ..s.ctx.clone()
    };
    let attempt = hold.begin();
    let problem = block_on(verify_token(
        &ctx,
        &hold,
        attempt,
        &config,
        &Secret::new(NEW_TOKEN.to_owned()),
        None,
    ))
    .unwrap_err();
    common::assert_clean(&format!("{problem:?}"));
    assert!(!format!("{problem:?}").contains(NEW_TOKEN));
}
