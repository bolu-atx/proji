//! Shared test code: a scripted local HTTP server, helpers for `credentials.json` and small
//! helpers. Every test uses its own temporary folder and its own server. No
//! test changes the process environment: the code under test takes the
//! environment as a function.
#![allow(dead_code)]

pub mod batch;
pub mod blocker_data;
pub mod board_data;
pub mod board_world;
pub mod details;
pub mod fake_boards;
pub mod fake_devstatus;
pub mod fake_jira;
pub mod fake_jql;
pub mod fake_moves;
pub mod fake_older;
pub mod fake_writes;
pub mod queue;
pub mod search;
pub mod swap;
pub mod timeline;
pub mod world;

use std::collections::HashMap;
use std::ffi::OsString;
use std::future::Future;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

/// An obviously fake token. It protects nothing. Tests search for exactly this
/// text in errors, `Debug` output, reports and saved files.
pub const FAKE_TOKEN: &str = "FAKE-proji-test-token-7f3a91c2=?";
/// A fake account email.
pub const EMAIL: &str = "tester@example.com";

/// Writes an executable `#!/bin/sh` script and returns its path.
pub fn script(dir: &Path, name: &str, body: &str) -> String {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    path.to_str().unwrap().to_owned()
}

/// True if a process with this ID exists (a zombie counts). Checked by ID only.
pub fn alive(pid: i32) -> bool {
    rustix::process::Pid::from_raw(pid)
        .is_some_and(|pid| rustix::process::test_kill_process(pid).is_ok())
}

/// True if any process is in the group with this ID.
pub fn group_alive(pgid: i32) -> bool {
    rustix::process::Pid::from_raw(pgid)
        .is_some_and(|pid| rustix::process::test_kill_process_group(pid).is_ok())
}

/// Waits up to `seconds` for the process to be gone. Returns true if it is.
pub fn gone_within(pid: i32, seconds: u64) -> bool {
    let end = std::time::Instant::now() + Duration::from_secs(seconds);
    while std::time::Instant::now() < end {
        if !alive(pid) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    !alive(pid)
}

/// Reads a process ID that a helper script wrote to `dir/name`.
pub fn pid_file(dir: &Path, name: &str) -> i32 {
    std::fs::read_to_string(dir.join(name))
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

/// Base64 of `bytes`, standard or URL-safe, with or without `=` padding.
pub fn base64(bytes: &[u8], url_safe: bool, pad: bool) -> String {
    let table: &[u8; 64] = if url_safe {
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"
    } else {
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
    };
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(table[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else if pad {
                out.push('=');
            }
        }
    }
    out
}

/// Percent-encodes everything but letters, digits and `-_.~`.
pub fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Every form of the fake token that a leak could take: plain, percent-encoded,
/// and the Base64 of `email:token` (standard and URL-safe, with and without
/// padding) for the test email and for `extra_emails`. Each has a name.
pub fn leak_forms(extra_emails: &[&str]) -> Vec<(String, String)> {
    let mut forms = vec![
        ("plain".to_owned(), FAKE_TOKEN.to_owned()),
        ("percent".to_owned(), percent_encode(FAKE_TOKEN)),
    ];
    let mut emails = vec![EMAIL];
    emails.extend_from_slice(extra_emails);
    for email in emails {
        let raw = format!("{email}:{FAKE_TOKEN}");
        for (name, url_safe, pad) in [
            ("b64-std-pad", false, true),
            ("b64-std-nopad", false, false),
            ("b64-url-pad", true, true),
            ("b64-url-nopad", true, false),
        ] {
            forms.push((name.to_owned(), base64(raw.as_bytes(), url_safe, pad)));
        }
    }
    forms
}

/// Fails if `text` holds the fake token in any form. The failure names the
/// form, never the value.
pub fn assert_clean(text: &str) {
    let found: Vec<String> = leak_forms(&[])
        .into_iter()
        .filter(|(_, form)| text.contains(form.as_str()))
        .map(|(name, _)| name)
        .collect();
    assert!(
        found.is_empty(),
        "the fake token is in the text, as: {found:?}"
    );
}

/// Runs a future on a shared multi-thread runtime, as NSH's runtime does.
pub fn block_on<F: Future>(future: F) -> F::Output {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap()
    })
    .block_on(future)
}

/// An environment function over a fixed list of variables.
pub fn env_of(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> + 'static {
    let map: HashMap<String, OsString> = vars
        .iter()
        .map(|(name, value)| ((*name).to_owned(), OsString::from(*value)))
        .collect();
    move |name| map.get(name).cloned()
}

/// Writes `config.toml` into `dir`.
pub fn write_config(dir: &Path, text: &str) {
    std::fs::write(dir.join("config.toml"), text).unwrap();
}

/// A valid config for the given projects.
pub fn config_text(projects: &[&str]) -> String {
    let list: Vec<String> = projects.iter().map(|key| format!("\"{key}\"")).collect();
    format!(
        "site = \"https://example.atlassian.net\"\nemail = \"{EMAIL}\"\nprojects = [{}]\n",
        list.join(", ")
    )
}

/// The site that `config_text` uses, as `config.rs` normalizes it.
pub const SITE: &str = "https://example.atlassian.net";

/// The text of a valid `credentials.json` for `config_text`, with this token.
pub fn credentials_text(token: &str) -> String {
    format!("{{\"site\": \"{SITE}\", \"email\": \"{EMAIL}\", \"token\": \"{token}\"}}\n")
}

/// Writes `credentials.json` into `dir` with mode 0600. The mode is set directly: the process
/// umask is never changed, because tests run at the same time.
pub fn write_credentials(dir: &Path, content: &str) {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("credentials.json");
    std::fs::write(&path, content).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
}

/// A new temporary config folder (mode 0700) with a valid `credentials.json` for this token.
pub fn dir_with_token(token: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write_credentials(dir.path(), &credentials_text(token));
    dir
}

/// A new temporary config folder whose `credentials.json` is not JSON at all. If any code reads
/// it, that code gets an error. Tests use it to prove that a file is NOT read.
pub fn dir_with_garbage() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write_credentials(dir.path(), "not json at all");
    dir
}

/// One request that the test server received.
#[derive(Debug, Clone)]
pub struct Recorded {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Recorded {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// What the server sends back.
#[derive(Debug, Clone)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub delay: Duration,
}

impl Reply {
    pub fn json(status: u16, body: &str) -> Self {
        Self {
            status,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: body.to_owned(),
            delay: Duration::ZERO,
        }
    }
    pub fn ok(body: &str) -> Self {
        Self::json(200, body)
    }
    pub fn redirect(location: &str) -> Self {
        Self {
            status: 302,
            headers: vec![("Location".into(), location.to_owned())],
            body: String::new(),
            delay: Duration::ZERO,
        }
    }
    pub fn slow(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }
}

type Handler = Arc<dyn Fn(&Recorded) -> Reply + Send + Sync>;

/// A local HTTP server on 127.0.0.1 and a free port. It answers each request
/// with the handler and records it. It stops when dropped.
pub struct Server {
    pub addr: SocketAddr,
    requests: Arc<Mutex<Vec<Recorded>>>,
    stop: Arc<AtomicBool>,
}

impl Server {
    pub fn start(handler: impl Fn(&Recorded) -> Reply + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let requests: Arc<Mutex<Vec<Recorded>>> = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let handler: Handler = Arc::new(handler);
        let (log, flag) = (requests.clone(), stop.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if flag.load(Ordering::SeqCst) {
                    return;
                }
                let Ok(stream) = stream else { continue };
                let (handler, log) = (handler.clone(), log.clone());
                std::thread::spawn(move || serve(stream, handler, log));
            }
        });
        Self {
            addr,
            requests,
            stop,
        }
    }

    /// The base address, such as `http://127.0.0.1:41234`.
    pub fn base(&self) -> String {
        format!("http://{}", self.addr)
    }

    pub fn requests(&self) -> Vec<Recorded> {
        self.requests.lock().unwrap().clone()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wake the accept loop so that its thread ends.
        let _ = TcpStream::connect(self.addr);
    }
}

fn serve(mut stream: TcpStream, handler: Handler, log: Arc<Mutex<Vec<Recorded>>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buffer: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(at) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break at;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => buffer.extend_from_slice(&chunk[..n]),
        }
    };
    let head = String::from_utf8_lossy(&buffer[..head_end]).into_owned();
    let mut lines = head.lines();
    let first = lines.next().unwrap_or_default();
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or_default().to_owned();
    let path = parts.next().unwrap_or_default().to_owned();
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| (key.trim().to_owned(), value.trim().to_owned()))
        .collect();
    let length: usize = headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.parse().ok())
        .unwrap_or(0);
    let mut body: Vec<u8> = buffer[head_end + 4..].to_vec();
    while body.len() < length {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => body.extend_from_slice(&chunk[..n]),
        }
    }
    let recorded = Recorded {
        method,
        path,
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    };
    log.lock().unwrap().push(recorded.clone());
    let reply = handler(&recorded);
    std::thread::sleep(reply.delay);
    let mut out = format!("HTTP/1.1 {} X\r\n", reply.status);
    for (key, value) in &reply.headers {
        out.push_str(&format!("{key}: {value}\r\n"));
    }
    out.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n{}",
        reply.body.len(),
        reply.body
    ));
    let _ = stream.write_all(out.as_bytes());
    let _ = stream.flush();
}

/// Replies like a small Jira: `/myself`, `/project/<KEY>` for the keys in
/// `projects`, and 404 for the rest of the projects. Anything else is 404.
pub fn small_jira(projects: &'static [&'static str]) -> impl Fn(&Recorded) -> Reply + Send + Sync {
    move |request| {
        let path = request.path.split('?').next().unwrap();
        if path == "/rest/api/3/myself" {
            return Reply::ok(r#"{"accountId":"acc-1","displayName":"Test User"}"#);
        }
        if let Some(key) = path.strip_prefix("/rest/api/3/project/") {
            if projects.contains(&key) {
                return Reply::ok(&format!(
                    r#"{{"id":"1{}","key":"{key}","name":"Project {key}"}}"#,
                    key.len()
                ));
            }
            return Reply::json(404, r#"{"errorMessages":["No project could be found"]}"#);
        }
        Reply::json(404, "{}")
    }
}
