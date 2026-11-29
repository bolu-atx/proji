// Tests of the token save of Settings: every step failing, changed files, every token source, links.
// NONE OF THESE TESTS HAS BEEN RUN. Every file is made by the test in its own temporary folder.

use std::io;
use std::os::unix::fs::PermissionsExt;

use crate::credentials;
use crate::onboarding::save::{self, Stage, Step, Which};
use crate::report::ProblemCode;
use crate::secret::Secret;

use super::hold::{CheckedToken, Hold};
use super::tests::{
    Dirs, EMAIL, NEW_TOKEN, SITE, TOKEN, bytes, config_text, connect, ctx, dirs, names, write,
};

// ---- saving the token --------------------------------------------------------------------------

fn checked(d: &Dirs, hold: &Hold) {
    let located = ctx(d, &[]).config_folder().unwrap();
    let folder = save::open_folder(&located, false).unwrap().unwrap();
    let inspection = save::inspect(&folder).unwrap();
    let attempt = hold.begin();
    assert!(hold.keep_token(
        attempt,
        CheckedToken {
            secret: Secret::new(NEW_TOKEN.to_owned()),
            site: SITE.to_owned(),
            email: EMAIL.to_owned(),
            inspection: Some(inspection),
        }
    ));
}

#[test]
fn a_new_token_replaces_only_credentials_json_and_reads_back() {
    let d = dirs();
    connect(&d, "");
    let config_before = bytes(&d.config.join("config.toml"));
    let hold = Hold::default();
    checked(&d, &hold);
    let outcome = super::token::save_token(&ctx(&d, &[]), &hold, None, true, &|_| Ok(()));
    assert!(outcome.ok, "{outcome:?}");
    let token = credentials::read(&d.config, SITE, EMAIL).unwrap().unwrap();
    assert_eq!(token.expose(), NEW_TOKEN);
    assert_eq!(bytes(&d.config.join("config.toml")), config_before);
    assert_eq!(
        std::fs::metadata(d.config.join("credentials.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    assert_eq!(names(&d.config), ["config.toml", "credentials.json"]);
    let shown = format!("{outcome:?}");
    assert!(!shown.contains(NEW_TOKEN) && !shown.contains(TOKEN));
    assert!(!hold.has_token(), "the held token is gone after the save");
}

#[test]
fn a_new_token_needs_the_yes_and_a_second_press_does_nothing() {
    let d = dirs();
    connect(&d, "");
    let hold = Hold::default();
    checked(&d, &hold);
    let no = super::token::save_token(&ctx(&d, &[]), &hold, None, false, &|_| Ok(()));
    assert_eq!(no.problem.unwrap().code, ProblemCode::ConfirmNeeded);
    assert_eq!(
        credentials::read(&d.config, SITE, EMAIL)
            .unwrap()
            .unwrap()
            .expose(),
        TOKEN
    );
    assert!(super::token::save_token(&ctx(&d, &[]), &hold, None, true, &|_| Ok(())).ok);
    let again = super::token::save_token(&ctx(&d, &[]), &hold, None, true, &|_| Ok(()));
    assert!(!again.ok, "the token was taken by the first press");
}

#[test]
fn a_failure_at_any_step_keeps_the_working_token_byte_for_byte() {
    for step in [
        Step::Create,
        Step::Write,
        Step::Sync,
        Step::Verify,
        Step::Rename,
    ] {
        let d = dirs();
        connect(&d, "");
        let before = bytes(&d.config.join("credentials.json"));
        let config_before = bytes(&d.config.join("config.toml"));
        let hold = Hold::default();
        checked(&d, &hold);
        let hook = |stage: Stage| {
            if stage.which == Which::Credentials && stage.step == step {
                Err(io::Error::other("a test failure"))
            } else {
                Ok(())
            }
        };
        let outcome = super::token::save_token(&ctx(&d, &[]), &hold, None, true, &hook);
        assert!(!outcome.ok, "{step:?}");
        assert_eq!(
            bytes(&d.config.join("credentials.json")),
            before,
            "{step:?}"
        );
        assert_eq!(
            bytes(&d.config.join("config.toml")),
            config_before,
            "{step:?}"
        );
        assert_eq!(
            names(&d.config),
            ["config.toml", "credentials.json"],
            "{step:?}"
        );
    }
}

#[test]
fn a_file_that_changed_after_the_check_is_never_replaced() {
    for which in [Which::Credentials, Which::Config] {
        let d = dirs();
        connect(&d, "");
        let hold = Hold::default();
        checked(&d, &hold);
        let path = d.config.join(which.name());
        let text = match which {
            Which::Credentials => {
                save::credentials_bytes(SITE, EMAIL, &Secret::new("FAKE-other".to_owned()))
            }
            Which::Config => config_text("sync_interval_seconds = 99\n").into_bytes(),
        };
        write(&path, &text, 0o600);
        let credentials_now = bytes(&d.config.join("credentials.json"));
        let outcome = super::token::save_token(&ctx(&d, &[]), &hold, None, true, &|_| Ok(()));
        assert!(!outcome.ok);
        assert_eq!(
            outcome.problem.unwrap().code,
            ProblemCode::FileChanged,
            "{which:?}"
        );
        assert_eq!(bytes(&d.config.join("credentials.json")), credentials_now);
        assert_eq!(bytes(&path), text);
    }
}

#[test]
fn a_token_from_the_environment_or_a_command_or_a_test_run_is_never_replaced() {
    let d = dirs();
    connect(&d, "");
    let before = bytes(&d.config.join("credentials.json"));
    for extra in [
        vec![("JIRA_API_TOKEN", "FAKE-env")],
        vec![("JIRA_API_BASE", "http://127.0.0.1:9")],
    ] {
        let hold = Hold::default();
        checked(&d, &hold);
        let outcome = super::token::save_token(&ctx(&d, &extra), &hold, None, true, &|_| Ok(()));
        assert!(!outcome.ok, "{extra:?}");
        assert_eq!(bytes(&d.config.join("credentials.json")), before);
    }
    connect(&d, "token_command = [\"/bin/echo\", \"MARKERARG\"]\n");
    let before = bytes(&d.config.join("credentials.json"));
    let hold = Hold::default();
    checked(&d, &hold);
    let outcome = super::token::save_token(&ctx(&d, &[]), &hold, None, true, &|_| Ok(()));
    assert!(!outcome.ok);
    assert_eq!(bytes(&d.config.join("credentials.json")), before);
    assert!(!format!("{outcome:?}").contains("MARKERARG"));
}

#[test]
fn a_symbolic_link_for_the_token_file_is_refused() {
    let d = dirs();
    connect(&d, "");
    let hold = Hold::default();
    checked(&d, &hold);
    let target = d.root.path().join("elsewhere.json");
    write(&target, b"{}", 0o600);
    std::fs::remove_file(d.config.join("credentials.json")).unwrap();
    std::os::unix::fs::symlink(&target, d.config.join("credentials.json")).unwrap();
    let outcome = super::token::save_token(&ctx(&d, &[]), &hold, None, true, &|_| Ok(()));
    assert!(!outcome.ok);
    assert_eq!(bytes(&target), b"{}");
}

#[test]
fn a_hard_linked_token_file_is_refused_as_the_token_that_is_read_must_have_one_link() {
    // Settings uses the strictest existing rule (`credentials::check_file`: one hard link), not the
    // looser one of onboarding's replace. A second name would keep the old token after the rename.
    let d = dirs();
    connect(&d, "");
    let other = d.root.path().join("other-name.json");
    std::fs::hard_link(d.config.join("credentials.json"), &other).unwrap();
    let other_before = bytes(&other);
    let before = bytes(&d.config.join("credentials.json"));
    let hold = Hold::default();
    checked(&d, &hold);
    let outcome = super::token::save_token(&ctx(&d, &[]), &hold, None, true, &|_| Ok(()));
    assert!(!outcome.ok, "{outcome:?}");
    let problem = outcome.problem.unwrap();
    assert!(
        problem.fix.contains("more than one hard link")
            && problem.fix.contains("Nothing was saved"),
        "{problem:?}"
    );
    assert_eq!(bytes(&other), other_before);
    assert_eq!(bytes(&d.config.join("credentials.json")), before);
    // With the extra link removed, the same save works.
    std::fs::remove_file(&other).unwrap();
    let hold = Hold::default();
    checked(&d, &hold);
    assert!(super::token::save_token(&ctx(&d, &[]), &hold, None, true, &|_| Ok(())).ok);
}
