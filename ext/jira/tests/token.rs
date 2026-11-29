//! Token sources, their order, each failure, `token_command` and hidden tokens.
//! The credentials file itself is tested in `credentials.rs`.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

use jira::credentials::CredentialsFailure;
use jira::secret::Secret;
use jira::token::command::{self, CommandFailure, Limits};
use jira::token::{Sources, TokenError, TokenSource, resolve};

use common::{EMAIL, FAKE_TOKEN, SITE, dir_with_garbage, dir_with_token, script};

fn argv(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).to_owned()).collect()
}

struct Case<'a> {
    env: Option<&'a str>,
    local_only: bool,
    command: Option<&'a [String]>,
    /// The config folder. Its `credentials.json` (if any) is the last source.
    dir: &'a Path,
}

fn run(case: Case<'_>) -> Result<jira::token::Token, TokenError> {
    resolve(&Sources {
        env_token: case.env,
        local_only: case.local_only,
        command: case.command,
        limits: Limits::default(),
        credentials_dir: case.dir,
        site: SITE,
        email: EMAIL,
    })
}

// A folder whose `credentials.json` is garbage proves "not read": any read of it is an error.

#[test]
fn the_environment_beats_the_command_and_the_file() {
    let dir = dir_with_garbage();
    let command = argv(&["/nonexistent/never-run"]);
    let token = run(Case {
        env: Some(" from-env \n"),
        local_only: false,
        command: Some(&command),
        dir: dir.path(),
    })
    .unwrap();
    assert_eq!(token.source, TokenSource::Env);
    assert_eq!(token.secret.expose(), "from-env", "the value is trimmed");
}

#[test]
fn the_command_beats_the_file_and_its_output_is_trimmed() {
    let scripts = tempfile::tempdir().unwrap();
    let program = script(scripts.path(), "tok", "printf '  from-command\\n\\n'");
    let dir = dir_with_garbage();
    let command = argv(&[&program]);
    let token = run(Case {
        env: None,
        local_only: false,
        command: Some(&command),
        dir: dir.path(),
    })
    .unwrap();
    assert_eq!(token.source, TokenSource::Command);
    assert_eq!(token.secret.expose(), "from-command");
}

#[test]
fn the_file_is_used_last() {
    let dir = dir_with_token(" from-file ");
    let token = run(Case {
        env: None,
        local_only: false,
        command: None,
        dir: dir.path(),
    })
    .unwrap();
    assert_eq!(token.source, TokenSource::File);
    assert_eq!(token.secret.expose(), "from-file");
    assert_eq!(token.source.name(), "file");
}

#[test]
fn only_a_missing_file_means_no_token() {
    let dir = tempfile::tempdir().unwrap();
    let error = run(Case {
        env: None,
        local_only: false,
        command: None,
        dir: dir.path(),
    })
    .err()
    .unwrap();
    assert_eq!(error, TokenError::NoToken { local_only: false });
}

#[test]
fn a_file_with_a_problem_is_its_own_error_not_no_token() {
    let dir = dir_with_garbage();
    let error = run(Case {
        env: None,
        local_only: false,
        command: None,
        dir: dir.path(),
    })
    .err()
    .unwrap();
    assert_eq!(error, TokenError::File(CredentialsFailure::Format));
}

#[test]
fn an_empty_token_is_an_error_in_every_source() {
    let scripts = tempfile::tempdir().unwrap();
    let silent = script(scripts.path(), "silent", "printf ' \\n'");
    let silent = argv(&[&silent]);
    let fallback = dir_with_token("must-not-be-used");
    // A variable that is set but empty is an error. It does not fall through.
    for env in ["", "  ", "\n"] {
        let error = run(Case {
            env: Some(env),
            local_only: false,
            command: None,
            dir: fallback.path(),
        })
        .err()
        .unwrap();
        assert_eq!(error, TokenError::Empty(TokenSource::Env));
    }
    let error = run(Case {
        env: None,
        local_only: false,
        command: Some(&silent),
        dir: fallback.path(),
    })
    .err()
    .unwrap();
    assert_eq!(error, TokenError::Empty(TokenSource::Command));
    let blank = dir_with_token("   ");
    let error = run(Case {
        env: None,
        local_only: false,
        command: None,
        dir: blank.path(),
    })
    .err()
    .unwrap();
    assert_eq!(error, TokenError::Empty(TokenSource::File));
}

#[test]
fn a_token_with_a_line_break_inside_is_invalid() {
    let dir = tempfile::tempdir().unwrap();
    for env in ["abc\ndef", "abc\u{0}def", "abc\tdef"] {
        let error = run(Case {
            env: Some(env),
            local_only: false,
            command: None,
            dir: dir.path(),
        })
        .err()
        .unwrap();
        assert_eq!(error, TokenError::Invalid(TokenSource::Env));
    }
    // In the file, `\n` is JSON for a line break inside the token.
    let file = dir_with_token("abc\\ndef");
    let error = run(Case {
        env: None,
        local_only: false,
        command: None,
        dir: file.path(),
    })
    .err()
    .unwrap();
    assert_eq!(error, TokenError::Invalid(TokenSource::File));
}

#[test]
fn a_failing_command_gives_its_error_and_does_not_fall_back() {
    let scripts = tempfile::tempdir().unwrap();
    let failing = script(
        scripts.path(),
        "bad",
        "echo secret-output; echo secret-error >&2; exit 3",
    );
    // A good file that must not be used after a failing command.
    let dir = dir_with_token("from-file");
    for (command, expected) in [
        (argv(&[&failing]), CommandFailure::Exit),
        (argv(&["/nonexistent/never-run"]), CommandFailure::Start),
    ] {
        let error = run(Case {
            env: None,
            local_only: false,
            command: Some(&command),
            dir: dir.path(),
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
}

#[test]
fn only_the_environment_counts_while_a_local_server_is_used() {
    let scripts = tempfile::tempdir().unwrap();
    let marker = scripts.path().join("ran");
    let program = script(
        scripts.path(),
        "tok",
        &format!("touch {}; echo from-command", marker.display()),
    );
    let command = argv(&[&program]);
    // A good file: if it were read, the result would be a token, not "no token".
    let dir = dir_with_token("from-file");
    let error = run(Case {
        env: None,
        local_only: true,
        command: Some(&command),
        dir: dir.path(),
    })
    .err()
    .unwrap();
    assert_eq!(error, TokenError::NoToken { local_only: true });
    assert!(!marker.exists(), "the command must not run");
    let token = run(Case {
        env: Some("from-env"),
        local_only: true,
        command: Some(&command),
        dir: dir.path(),
    })
    .unwrap();
    assert_eq!(token.source, TokenSource::Env);
}

#[test]
fn local_mode_never_opens_credentials_json_not_even_to_look() {
    // Three files that would each give a different result if they were opened: one that cannot
    // be read (mode 000), a FIFO, and a folder with that name. Local mode gives "no token" for
    // all of them, because it never touches the name.
    for kind in ["unreadable", "fifo", "directory", "symlink"] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("credentials.json");
        match kind {
            "unreadable" => {
                std::fs::write(&path, "x").unwrap();
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
            }
            "fifo" => {
                assert!(
                    std::process::Command::new("mkfifo")
                        .arg(&path)
                        .status()
                        .unwrap()
                        .success()
                );
            }
            "directory" => std::fs::create_dir(&path).unwrap(),
            _ => std::os::unix::fs::symlink("/nonexistent/target", &path).unwrap(),
        }
        let error = run(Case {
            env: None,
            local_only: true,
            command: None,
            dir: dir.path(),
        })
        .err()
        .unwrap();
        assert_eq!(error, TokenError::NoToken { local_only: true }, "{kind}");
    }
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
    let dir = tempfile::tempdir().unwrap();
    let token = run(Case {
        env: Some(FAKE_TOKEN),
        local_only: false,
        command: None,
        dir: dir.path(),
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
        dir: dir.path(),
    })
    .err()
    .unwrap();
    common::assert_clean(&format!("{error:?}"));
}
