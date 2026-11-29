//! Token sources, their order, each failure, `token_command` and hidden tokens.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

use jira::keychain::KeychainError;
use jira::secret::Secret;
use jira::token::command::{self, CommandFailure, Limits};
use jira::token::{Sources, TokenError, TokenSource, resolve};

use common::{FAKE_TOKEN, FakeKeychain};

fn argv(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).to_owned()).collect()
}

use common::script;

struct Case<'a> {
    env: Option<&'a str>,
    local_only: bool,
    command: Option<&'a [String]>,
    keychain: &'a FakeKeychain,
}

fn run(case: Case<'_>) -> Result<jira::token::Token, TokenError> {
    resolve(&Sources {
        env_token: case.env,
        local_only: case.local_only,
        command: case.command,
        limits: Limits::default(),
        keychain: case.keychain,
        account: "tester@example.com@example.atlassian.net",
    })
}

#[test]
fn the_environment_beats_the_command_and_the_keychain() {
    let keychain = FakeKeychain::holding("from-keychain");
    let command = argv(&["/nonexistent/never-run"]);
    let token = run(Case {
        env: Some(" from-env \n"),
        local_only: false,
        command: Some(&command),
        keychain: &keychain,
    })
    .unwrap();
    assert_eq!(token.source, TokenSource::Env);
    assert_eq!(token.secret.expose(), "from-env", "the value is trimmed");
    assert_eq!(keychain.reads(), 0);
}

#[test]
fn the_command_beats_the_keychain_and_its_output_is_trimmed() {
    let dir = tempfile::tempdir().unwrap();
    let program = script(dir.path(), "tok", "printf '  from-command\\n\\n'");
    let keychain = FakeKeychain::holding("from-keychain");
    let command = argv(&[&program]);
    let token = run(Case {
        env: None,
        local_only: false,
        command: Some(&command),
        keychain: &keychain,
    })
    .unwrap();
    assert_eq!(token.source, TokenSource::Command);
    assert_eq!(token.secret.expose(), "from-command");
    assert_eq!(
        keychain.reads(),
        0,
        "the keychain is not read when a command is set"
    );
}

#[test]
fn the_keychain_is_used_last_with_the_service_and_account() {
    let keychain = FakeKeychain::holding("from-keychain\n");
    let token = run(Case {
        env: None,
        local_only: false,
        command: None,
        keychain: &keychain,
    })
    .unwrap();
    assert_eq!(token.source, TokenSource::Keychain);
    assert_eq!(token.secret.expose(), "from-keychain");
    assert_eq!(
        keychain.calls.lock().unwrap().as_slice(),
        [(
            "com.boluatx.proji".to_owned(),
            "tester@example.com@example.atlassian.net".to_owned()
        )]
    );
}

#[test]
fn no_source_means_no_token_only_when_the_keychain_has_no_entry() {
    let keychain = FakeKeychain::empty();
    let error = run(Case {
        env: None,
        local_only: false,
        command: None,
        keychain: &keychain,
    })
    .err()
    .unwrap();
    assert_eq!(error, TokenError::NoToken { local_only: false });
}

#[test]
fn a_failing_keychain_is_its_own_error_not_no_token() {
    for failure in [
        KeychainError::Unavailable,
        KeychainError::Denied,
        KeychainError::Failed,
    ] {
        let keychain = FakeKeychain::failing(failure);
        let error = run(Case {
            env: None,
            local_only: false,
            command: None,
            keychain: &keychain,
        })
        .err()
        .unwrap();
        assert_eq!(error, TokenError::Keychain(failure));
    }
}

#[test]
fn an_empty_token_is_an_error_in_every_source() {
    let dir = tempfile::tempdir().unwrap();
    let silent = script(dir.path(), "silent", "printf ' \\n'");
    let silent = argv(&[&silent]);
    let stored = FakeKeychain::holding("  ");
    let fallback = FakeKeychain::holding("must-not-be-used");
    // A variable that is set but empty is an error. It does not fall through.
    for env in ["", "  ", "\n"] {
        let error = run(Case {
            env: Some(env),
            local_only: false,
            command: None,
            keychain: &fallback,
        })
        .err()
        .unwrap();
        assert_eq!(error, TokenError::Empty(TokenSource::Env));
    }
    let error = run(Case {
        env: None,
        local_only: false,
        command: Some(&silent),
        keychain: &fallback,
    })
    .err()
    .unwrap();
    assert_eq!(error, TokenError::Empty(TokenSource::Command));
    let error = run(Case {
        env: None,
        local_only: false,
        command: None,
        keychain: &stored,
    })
    .err()
    .unwrap();
    assert_eq!(error, TokenError::Empty(TokenSource::Keychain));
    assert_eq!(fallback.reads(), 0);
}

#[test]
fn a_token_with_a_line_break_inside_is_invalid() {
    let keychain = FakeKeychain::empty();
    for env in ["abc\ndef", "abc\u{0}def", "abc\tdef"] {
        let error = run(Case {
            env: Some(env),
            local_only: false,
            command: None,
            keychain: &keychain,
        })
        .err()
        .unwrap();
        assert_eq!(error, TokenError::Invalid(TokenSource::Env));
    }
}

#[test]
fn a_failing_command_gives_its_error_and_does_not_fall_back() {
    let dir = tempfile::tempdir().unwrap();
    let failing = script(
        dir.path(),
        "bad",
        "echo secret-output; echo secret-error >&2; exit 3",
    );
    let keychain = FakeKeychain::holding("from-keychain");
    for (command, expected) in [
        (argv(&[&failing]), CommandFailure::Exit),
        (argv(&["/nonexistent/never-run"]), CommandFailure::Start),
    ] {
        let error = run(Case {
            env: None,
            local_only: false,
            command: Some(&command),
            keychain: &keychain,
        })
        .err()
        .unwrap();
        assert_eq!(error, TokenError::Command(expected));
        let shown = format!("{error:?} {error:?}");
        assert!(
            !shown.contains("secret-output") && !shown.contains("secret-error"),
            "{shown}"
        );
    }
    assert_eq!(keychain.reads(), 0, "no fall through to the keychain");
}

#[test]
fn only_the_environment_counts_while_a_local_server_is_used() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("ran");
    let program = script(
        dir.path(),
        "tok",
        &format!("touch {}; echo from-command", marker.display()),
    );
    let command = argv(&[&program]);
    let keychain = FakeKeychain::holding("from-keychain");
    let error = run(Case {
        env: None,
        local_only: true,
        command: Some(&command),
        keychain: &keychain,
    })
    .err()
    .unwrap();
    assert_eq!(error, TokenError::NoToken { local_only: true });
    assert!(!marker.exists(), "the command must not run");
    assert_eq!(keychain.reads(), 0, "the keychain must not be read");
    let token = run(Case {
        env: Some("from-env"),
        local_only: true,
        command: Some(&command),
        keychain: &keychain,
    })
    .unwrap();
    assert_eq!(token.source, TokenSource::Env);
}

// --- the command runner ------------------------------------------------------

#[test]
fn the_command_runs_without_a_shell() {
    // A shell would expand `$HOME`, split on `;` and run `echo hacked`.
    let output = command::run(
        &argv(&["/bin/echo", "$HOME;echo hacked", "*", "~"]),
        Limits::default(),
    )
    .unwrap();
    assert_eq!(output.trim(), "$HOME;echo hacked * ~");
}

#[test]
fn a_program_with_a_space_in_its_name_is_not_split() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("my tool");
    std::fs::write(&path, "#!/bin/sh\necho spaced\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    let output = command::run(&argv(&[path.to_str().unwrap()]), Limits::default()).unwrap();
    assert_eq!(output.trim(), "spaced");
}

#[test]
fn a_slow_command_is_stopped_at_the_time_limit() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("finished");
    let slow = script(
        dir.path(),
        "slow",
        &format!("sleep 6; touch {}", marker.display()),
    );
    let limits = Limits {
        timeout: Duration::from_millis(300),
        max_output: 1024,
    };
    let started = Instant::now();
    let error = command::run(&argv(&[&slow]), limits).unwrap_err();
    assert_eq!(error, CommandFailure::Timeout);
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "{:?}",
        started.elapsed()
    );
    std::thread::sleep(Duration::from_millis(300));
    assert!(!marker.exists(), "the command was killed");
}

#[test]
fn a_command_that_prints_too_much_is_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let endless = script(
        dir.path(),
        "endless",
        "while true; do echo aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa; done",
    );
    let limits = Limits {
        timeout: Duration::from_secs(5),
        max_output: 64,
    };
    let started = Instant::now();
    assert_eq!(
        command::run(&argv(&[&endless]), limits).unwrap_err(),
        CommandFailure::TooMuchOutput
    );
    assert!(started.elapsed() < Duration::from_secs(4));
    // Output just over the limit that then exits is also refused.
    let over = script(dir.path(), "over", "printf '%0100d' 0");
    assert_eq!(
        command::run(&argv(&[&over]), limits).unwrap_err(),
        CommandFailure::TooMuchOutput
    );
    // Output exactly at the limit is accepted.
    let exact = script(dir.path(), "exact", "printf '%064d' 0");
    assert_eq!(command::run(&argv(&[&exact]), limits).unwrap().len(), 64);
}

#[test]
fn output_that_is_not_text_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let binary = script(dir.path(), "bin", "printf '\\377\\376'");
    assert_eq!(
        command::run(&argv(&[&binary]), Limits::default()).unwrap_err(),
        CommandFailure::NotText
    );
}

// --- hidden tokens -----------------------------------------------------------

#[test]
fn a_secret_hides_its_value_in_debug_and_display() {
    let secret = Secret::new(FAKE_TOKEN.to_owned());
    for shown in [
        format!("{secret:?}"),
        format!("{secret}"),
        format!("{secret:#?}"),
    ] {
        common::assert_clean(&shown);
        assert!(shown.contains("hidden"));
    }
    assert_eq!(secret.expose(), FAKE_TOKEN);
}

#[test]
fn a_resolved_token_and_every_token_error_hide_the_value() {
    let keychain = FakeKeychain::empty();
    let token = run(Case {
        env: Some(FAKE_TOKEN),
        local_only: false,
        command: None,
        keychain: &keychain,
    })
    .unwrap();
    for shown in [format!("{token:?}"), format!("{token:#?}")] {
        common::assert_clean(&shown);
    }
    // A token with a bad character: the error must not repeat it.
    let bad = format!("{FAKE_TOKEN}\nmore");
    let error = run(Case {
        env: Some(&bad),
        local_only: false,
        command: None,
        keychain: &keychain,
    })
    .err()
    .unwrap();
    common::assert_clean(&format!("{error:?}"));
}
