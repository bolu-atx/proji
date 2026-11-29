//! Runs `token_command`: a program and arguments, never through a shell.
//!
//! The command has a time limit and an output limit. Its output is the token,
//! so no error repeats it. Its standard error is thrown away.
//!
//! The command runs in its own process group. Whatever the outcome (success,
//! failure, time limit, too much output), the whole group is stopped with
//! `SIGKILL` before the direct child is reaped, so no helper process is left
//! running, and the group ID cannot belong to anyone else yet: a process group
//! ID is not reused while its leader is a zombie. Only this one group is ever
//! signalled. The direct child is always waited for, so it leaves no zombie.
//!
//! The one exception: if the state of the direct child cannot be read, it may
//! already be reaped and its ID reused. Then nothing is signalled or waited for.
//!
//! The output is read without a thread: the pipe is non-blocking and the loop
//! polls it. A helper that keeps the pipe open after the command exited cannot
//! make the call wait for the full time limit: after [`GRACE`] the call uses
//! what the command had written when it exited, then stops the group.

use std::io::{ErrorKind, Read};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use rustix::fs::{OFlags, fcntl_setfl};
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid};

/// How long to keep reading after the command exited, for a helper that holds
/// the pipe open.
const GRACE: Duration = Duration::from_millis(200);
const POLL: Duration = Duration::from_millis(5);

/// How long the command may run, and how much it may print.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The longest run time.
    pub timeout: Duration,
    /// The most bytes of output.
    pub max_output: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(15),
            max_output: 16 * 1024,
        }
    }
}

/// Why the command gave no output. None of these holds the command's output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandFailure {
    /// The program could not be started.
    Start,
    /// It ran past the time limit and was stopped.
    Timeout,
    /// It printed more than the output limit and was stopped.
    TooMuchOutput,
    /// It exited with a code other than 0, or was stopped by a signal.
    Exit,
    /// Its output is not UTF-8 text.
    NotText,
}

/// Stops the whole group, then reaps the direct child. `pid` is the child's
/// ID, which is also its process group ID.
fn stop_group(child: &mut Child, pid: Pid) -> Option<std::process::ExitStatus> {
    // The leader is still there (running or a zombie), so the group ID is ours.
    let _ = kill_process_group(pid, Signal::KILL);
    child.wait().ok()
}

/// Reads what is waiting in the pipe. `Ok(true)` means end of file.
fn drain(out: &mut std::process::ChildStdout, bytes: &mut Vec<u8>) -> std::io::Result<bool> {
    let mut chunk = [0u8; 4096];
    loop {
        match out.read(&mut chunk) {
            Ok(0) => return Ok(true),
            Ok(n) => bytes.extend_from_slice(&chunk[..n]),
            Err(error) if error.kind() == ErrorKind::WouldBlock => return Ok(false),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
        // Stop reading at once if the output is far over the limit.
        if bytes.len() > 1 << 20 {
            return Ok(false);
        }
    }
}

/// Runs `args` (program first) and returns its standard output.
pub fn run(args: &[String], limits: Limits) -> Result<String, CommandFailure> {
    let (program, rest) = args.split_first().ok_or(CommandFailure::Start)?;
    let mut child = Command::new(program)
        .args(rest)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|_| CommandFailure::Start)?;
    let pid = Pid::from_child(&child);
    let Some(mut stdout) = child.stdout.take() else {
        stop_group(&mut child, pid);
        return Err(CommandFailure::Start);
    };
    if fcntl_setfl(&stdout, OFlags::NONBLOCK).is_err() {
        stop_group(&mut child, pid);
        return Err(CommandFailure::Start);
    }

    let deadline = Instant::now() + limits.timeout;
    let mut bytes: Vec<u8> = Vec::new();
    let mut exited_at: Option<Instant> = None;
    loop {
        let at_end = match drain(&mut stdout, &mut bytes) {
            Ok(at_end) => at_end,
            Err(_) => {
                stop_group(&mut child, pid);
                return Err(CommandFailure::Start);
            }
        };
        if bytes.len() > limits.max_output {
            stop_group(&mut child, pid);
            return Err(CommandFailure::TooMuchOutput);
        }
        if exited_at.is_none() {
            // `NOWAIT`: learn that it exited without reaping it, so that the
            // group ID stays ours until the group is stopped.
            let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
            match waitid(WaitId::Pid(pid), options) {
                Ok(Some(_)) => exited_at = Some(Instant::now()),
                Ok(None) | Err(rustix::io::Errno::INTR) => {}
                // The child may already be reaped, so its ID may belong to
                // another process group now. Signal nothing.
                Err(_) => return Err(CommandFailure::Start),
            }
        }
        match exited_at {
            Some(_) if at_end => break,
            Some(when) if when.elapsed() >= GRACE => break,
            Some(_) => {}
            None if Instant::now() >= deadline => {
                stop_group(&mut child, pid);
                return Err(CommandFailure::Timeout);
            }
            None => {}
        }
        sleep(POLL);
    }
    // One last read of what is already written, then stop the group (a helper
    // that held the pipe open dies here) and reap the child.
    let _ = drain(&mut stdout, &mut bytes);
    let status = stop_group(&mut child, pid);
    drop(stdout);
    if !status.is_some_and(|status| status.success()) {
        return Err(CommandFailure::Exit);
    }
    if bytes.len() > limits.max_output {
        return Err(CommandFailure::TooMuchOutput);
    }
    String::from_utf8(bytes).map_err(|_| CommandFailure::NotText)
}
