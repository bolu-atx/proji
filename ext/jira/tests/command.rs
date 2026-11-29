//! `token_command` and its process group: the whole group is stopped, the token
//! is not delayed by a helper, partial output is never accepted, and no
//! process is left. Processes are checked by ID, never by name.
//!
//! The runner reads the pipe without a thread (non-blocking), so there is no
//! reader thread to leave behind. A test cannot count threads on macOS, so
//! that part is by design and not tested.

mod common;

use std::time::{Duration, Instant};

use jira::token::command::{self, CommandFailure, Limits};

use common::{alive, gone_within, group_alive, pid_file, script};

fn argv(path: &str) -> Vec<String> {
    vec![path.to_owned()]
}

fn limits(timeout_ms: u64, max_output: usize) -> Limits {
    Limits {
        timeout: Duration::from_millis(timeout_ms),
        max_output,
    }
}

/// A script that records its own ID and the ID of a long-sleeping helper that
/// holds the command's output pipe, then runs `rest`.
fn with_helper(dir: &std::path::Path, rest: &str) -> String {
    let body = format!(
        "echo $$ > {main}\nsleep 20 &\necho $! > {helper}\n{rest}",
        main = dir.join("main.pid").display(),
        helper = dir.join("helper.pid").display(),
    );
    script(dir, "cmd", &body)
}

/// After a call: the script, its helper and the whole group are gone.
fn assert_nothing_left(dir: &std::path::Path) {
    let (main, helper) = (pid_file(dir, "main.pid"), pid_file(dir, "helper.pid"));
    assert!(!alive(main), "the direct child was not reaped (zombie)");
    assert!(gone_within(helper, 3), "the helper is still running");
    assert!(!group_alive(main), "a process of the group is left");
}

#[test]
fn a_helper_that_keeps_the_pipe_open_does_not_delay_the_token() {
    let dir = tempfile::tempdir().unwrap();
    let cmd = with_helper(dir.path(), "echo token-value");
    let started = Instant::now();
    let output = command::run(&argv(&cmd), limits(10_000, 1024)).unwrap();
    assert_eq!(output.trim(), "token-value");
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "took {:?}, not the 10 second limit",
        started.elapsed()
    );
    assert_nothing_left(dir.path());
}

#[test]
fn a_timeout_stops_the_whole_group() {
    let dir = tempfile::tempdir().unwrap();
    let cmd = with_helper(dir.path(), "sleep 20");
    let started = Instant::now();
    assert_eq!(
        command::run(&argv(&cmd), limits(400, 1024)).unwrap_err(),
        CommandFailure::Timeout
    );
    assert!(started.elapsed() < Duration::from_secs(4));
    assert_nothing_left(dir.path());
}

#[test]
fn too_much_output_stops_the_whole_group() {
    let dir = tempfile::tempdir().unwrap();
    let cmd = with_helper(
        dir.path(),
        "while true; do echo aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa; done",
    );
    assert_eq!(
        command::run(&argv(&cmd), limits(8_000, 64)).unwrap_err(),
        CommandFailure::TooMuchOutput
    );
    assert_nothing_left(dir.path());
}

#[test]
fn a_failing_command_stops_its_helpers_and_gives_no_output() {
    let dir = tempfile::tempdir().unwrap();
    let cmd = with_helper(dir.path(), "echo partial-token; exit 3");
    assert_eq!(
        command::run(&argv(&cmd), limits(8_000, 1024)).unwrap_err(),
        CommandFailure::Exit
    );
    assert_nothing_left(dir.path());
}

#[test]
fn output_from_a_command_that_is_still_running_is_never_accepted() {
    let dir = tempfile::tempdir().unwrap();
    let cmd = with_helper(dir.path(), "echo partial-token; sleep 20");
    let result = command::run(&argv(&cmd), limits(500, 1024));
    assert_eq!(result.unwrap_err(), CommandFailure::Timeout);
    assert_nothing_left(dir.path());
}

#[test]
fn a_command_that_ends_quietly_leaves_no_zombie() {
    let dir = tempfile::tempdir().unwrap();
    let cmd = script(
        dir.path(),
        "cmd",
        &format!(
            "echo $$ > {}\necho ok",
            dir.path().join("main.pid").display()
        ),
    );
    assert_eq!(
        command::run(&argv(&cmd), limits(5_000, 1024))
            .unwrap()
            .trim(),
        "ok"
    );
    let main = pid_file(dir.path(), "main.pid");
    assert!(!alive(main));
    assert!(!group_alive(main));
}

#[test]
fn only_the_commands_own_group_is_stopped() {
    // A bystander started by the test, in the test's own group, must survive.
    let mut bystander = std::process::Command::new("sleep")
        .arg("20")
        .spawn()
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let cmd = with_helper(dir.path(), "sleep 20");
    assert_eq!(
        command::run(&argv(&cmd), limits(300, 1024)).unwrap_err(),
        CommandFailure::Timeout
    );
    assert!(alive(bystander.id() as i32), "another process was stopped");
    let _ = bystander.kill();
    let _ = bystander.wait();
}
