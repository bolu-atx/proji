//! The HTTP client for Jira Cloud's REST API v3.
//!
//! One `reqwest` client with a connect timeout and a total timeout on every
//! request. The token is sent only in the `Authorization` header (Basic, email
//! and token). It is never in a URL, an error or `Debug` output. Redirects are
//! followed only inside the same origin, so a redirect cannot carry the token
//! to another host. No proxy is ever used. A client retries only if it holds a [`Retry`] policy
//! (`retry.rs`): the sync turns it on, the setup check and onboarding never do.
//!
//! No error holds a reply body, a header or a request URL. An error says only
//! what kind of problem it is.

#[cfg(test)]
mod no_names;
pub mod retry;

use std::sync::Arc;
use std::time::Duration;

use reqwest::redirect::{Attempt, Policy};
use reqwest::{Method, Url, header};
use serde_json::Value;

use crate::endpoint::{self, Endpoint};
use crate::secret::Secret;
use crate::sync::engine::real::permit::Permit;
use crate::usage::{self, Kind, Usage};

pub use retry::{HOLD_LIMIT, Retry, Sleeper};

const MAX_BODY_BYTES: usize = 32 * 1024 * 1024;
const MAX_REDIRECTS: usize = 3;

/// The only paths that [`Client::post`] sends: the two reads that Jira takes by POST.
pub const POST_READS: [&str; 2] = ["/rest/api/3/search/jql", "/rest/api/3/issue/bulkfetch"];

/// The time limits of every request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timeouts {
    /// The longest time to open a connection.
    pub connect: Duration,
    /// The longest time for a whole request, including the reply body.
    pub total: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            connect: Duration::from_secs(10),
            total: Duration::from_secs(30),
        }
    }
}

/// The variable that shortens the timeouts for a test. It counts only while
/// `JIRA_API_BASE` points at a local test server.
pub const TIMEOUT_VAR: &str = "PROJI_HTTP_TIMEOUT_MS";

impl Timeouts {
    /// The default limits. While a local test server is used (`JIRA_API_BASE`
    /// is set), `PROJI_HTTP_TIMEOUT_MS` may shorten the total limit, so that a
    /// timeout test is quick. It never makes a limit longer. A value that is
    /// not a number from 1 up is ignored.
    pub fn from_env(env: crate::folders::Env<'_>) -> Self {
        let default = Self::default();
        if env(crate::endpoint::API_BASE_VAR).is_none() {
            return default;
        }
        let millis = env(TIMEOUT_VAR)
            .and_then(|value| value.to_str().and_then(|text| text.parse::<u64>().ok()))
            .filter(|millis| *millis >= 1);
        match millis {
            None => default,
            Some(millis) => {
                let total = Duration::from_millis(millis).min(default.total);
                Self {
                    connect: total.min(default.connect),
                    total,
                }
            }
        }
    }
}

/// What went wrong with a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiError {
    /// The client could not be built.
    ClientBuild,
    /// 401: Jira does not accept the email and token.
    Unauthorized,
    /// 403: the account may not do this.
    Forbidden,
    /// 404: there is no such thing, or the account may not see it.
    NotFound,
    /// Any other status that is not a success, including a redirect that was
    /// not followed.
    Status(u16),
    /// The request ran past a time limit.
    Timeout,
    /// The server could not be reached or the connection broke.
    Network,
    /// The reply is not the JSON that Jira documents.
    BadReply,
    /// Jira (429 or 503) asked proji to wait longer than a request waits for. No request may go
    /// out before the wait ends. The wait is at most [`HOLD_LIMIT`].
    RateLimited {
        /// How long Jira asked proji to wait.
        wait: Duration,
    },
    /// Nothing was sent: the client's [`Gate`] was closed.
    Held,
}

/// Says whether a request may go out now. The client asks before EVERY send, also each retry.
pub type Gate = std::sync::Arc<dyn Fn() -> bool + Send + Sync>;

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::ClientBuild => f.write_str("the HTTP client could not be built"),
            ApiError::Unauthorized => f.write_str("Jira answered 401"),
            ApiError::Forbidden => f.write_str("Jira answered 403"),
            ApiError::NotFound => f.write_str("Jira answered 404"),
            ApiError::Status(status) => write!(f, "Jira answered {status}"),
            ApiError::Timeout => f.write_str("the request timed out"),
            ApiError::Network => f.write_str("Jira could not be reached"),
            ApiError::BadReply => f.write_str("Jira sent a reply that proji does not understand"),
            ApiError::RateLimited { wait } => {
                write!(f, "Jira asked proji to wait {} s", wait.as_secs())
            }
            ApiError::Held => f.write_str("the request was not sent"),
        }
    }
}

impl std::error::Error for ApiError {}

/// A Jira client for one account. Cloning is cheap.
#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    /// A second client that never follows redirects. Only [`Client::send_once`]
    /// (the write path) uses it, so a write is never sent
    /// twice after a 301, 302, 303, 307 or 308.
    direct: reqwest::Client,
    endpoint: Endpoint,
    email: String,
    token: Secret,
    retry: Option<Retry>,
    /// Told the wait of a 429 that no try was left to wait for (`Client::with_wait_report`).
    report_wait: Option<WaitReport>,
    gate: Option<Gate>,
    /// Counts every try that is sent (story 6.5).
    usage: Arc<Usage>,
    /// The site's Development field (story 6.11), if the sync found one: every issue search and
    /// bulk fetch asks for it.
    pull_field: Option<String>,
    /// Answers in place of a network. Only in unit tests.
    #[cfg(test)]
    script: Option<Script>,
}

/// Told how long Jira asked to wait, when no try is left to wait for it.
pub type WaitReport = Arc<dyn Fn(Duration) + Send + Sync>;

/// What a unit test answers to a request that passed every check: its method, path and body.
#[cfg(test)]
pub(crate) type Script =
    std::sync::Arc<dyn Fn(&Method, &str, Option<&str>) -> RawReply + Send + Sync>;

/// Never shows the token.
impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("endpoint", &self.endpoint)
            .field("email", &self.email)
            .field("token", &self.token)
            .finish()
    }
}

/// True if both addresses have the same scheme, host and port.
fn same_origin(a: &Url, b: &Url) -> bool {
    a.scheme() == b.scheme()
        && a.host_str() == b.host_str()
        && a.port_or_known_default() == b.port_or_known_default()
}

fn redirect_rule(attempt: Attempt<'_>) -> reqwest::redirect::Action {
    let same = attempt
        .previous()
        .first()
        .is_some_and(|first| same_origin(first, attempt.url()));
    if same && attempt.previous().len() <= MAX_REDIRECTS {
        attempt.follow()
    } else {
        attempt.stop()
    }
}

/// Where every HTTP client starts. In unit tests it resolves no names, so that no test can reach
/// another machine by its name, whatever the network's DNS answers.
fn http_builder() -> reqwest::ClientBuilder {
    let builder = reqwest::Client::builder();
    #[cfg(test)]
    let builder = builder.dns_resolver(no_names::NoNames);
    builder
}

impl Client {
    /// Builds a client. Nothing is sent yet.
    pub fn new(
        endpoint: Endpoint,
        email: String,
        token: Secret,
        timeouts: Timeouts,
    ) -> Result<Self, ApiError> {
        // `no_proxy()` for every client, real site or test server: proji has no proxy
        // support. HTTP_PROXY, HTTPS_PROXY and ALL_PROXY are ignored, so the token
        // and the data go only between this Mac and the Jira site.
        let builder = http_builder()
            .user_agent("proji")
            .connect_timeout(timeouts.connect)
            .timeout(timeouts.total)
            .redirect(Policy::custom(redirect_rule))
            .no_proxy();
        let http = builder.build().map_err(|_| ApiError::ClientBuild)?;
        // The write path never follows a redirect, so a write is sent at most
        // once even after a 307 or 308 (reqwest would re-send the method and
        // body). Same timeouts, agent and proxy rules; only the policy differs.
        let direct = http_builder()
            .user_agent("proji")
            .connect_timeout(timeouts.connect)
            .timeout(timeouts.total)
            .redirect(Policy::none())
            .no_proxy()
            // reqwest re-sends after some protocol errors by default, and hyper re-sends when a reused
            // connection turns out to be closed. Both are off for writes: one call, one send.
            .retry(reqwest::retry::never())
            .pool_max_idle_per_host(0)
            .http1_only()
            .build()
            .map_err(|_| ApiError::ClientBuild)?;
        Ok(Self {
            http,
            direct,
            endpoint,
            email,
            token,
            retry: None,
            report_wait: None,
            gate: None,
            usage: usage::shared(),
            pull_field: None,
            #[cfg(test)]
            script: None,
        })
    }

    /// The same client with made-up answers, for a unit test.
    #[cfg(test)]
    pub(crate) fn with_script(mut self, script: Script) -> Self {
        self.script = Some(script);
        self
    }

    /// The same client with a retry policy. Only for requests that read data.
    #[must_use]
    pub fn with_retry(mut self, retry: Retry) -> Self {
        self.retry = Some(retry);
        self
    }

    /// The same client, which tells `report` the wait that the LAST try's 429 asked for, if any. No try
    /// is left to wait for it, so the engine holds every request until it ends.
    #[must_use]
    pub fn with_wait_report(mut self, report: WaitReport) -> Self {
        self.report_wait = Some(report);
        self
    }

    /// The same client with its own record, for a test. Every other client uses the app's.
    #[must_use]
    pub fn with_usage(mut self, usage: Arc<Usage>) -> Self {
        self.usage = usage;
        self
    }

    /// The same client with a gate. While it is closed nothing is sent, and a request or a retry
    /// ends with [`ApiError::Held`].
    #[must_use]
    pub fn with_gate(mut self, gate: Gate) -> Self {
        self.gate = Some(gate);
        self
    }

    /// The same client, which asks for the Development field `field` with every issue (story 6.11).
    #[must_use]
    pub fn with_pull_field(mut self, field: Option<String>) -> Self {
        self.pull_field = field;
        self
    }

    /// The Development field that issue reads ask for, if any.
    pub fn pull_field(&self) -> Option<&str> {
        self.pull_field.as_deref()
    }

    /// True if both clients sign in with the same email and token.
    pub fn same_sign_in(&self, other: &Self) -> bool {
        self.email == other.email && self.token.expose() == other.token.expose()
    }

    /// The endpoint requests go to.
    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    /// `GET path`. `path` starts with `/rest/api/3/`.
    pub async fn get(&self, path: &str) -> Result<Value, ApiError> {
        self.send(Method::GET, path, None).await
    }

    /// `POST path` with a JSON body: a READ that Jira takes by POST. Only the two searches in
    /// [`POST_READS`] are sent. Any other path is refused with [`ApiError::Held`], so that no
    /// change can go out this way.
    pub async fn post(&self, path: &str, body: &Value) -> Result<Value, ApiError> {
        if !POST_READS.contains(&path) {
            return Err(ApiError::Held);
        }
        self.send(Method::POST, path, Some(body)).await
    }

    /// Sends one write request, exactly once. Only the write path (`writes`) may
    /// call this. It refuses every address itself unless it is a local test
    /// server, or `permit` allows exactly this method and `https` address, and this
    /// body if the permit names one (stories 8.6 and 8.9, `sync/engine/real/permit.rs`). The permit is used up. It checks the gate, never
    /// retries, and never follows a redirect (it uses
    /// the [`Policy::none`] client, so a 301, 302, 303, 307 or 308 comes back
    /// as a status instead of a second send). Any received status, including
    /// 204 (empty), 201, 207 and 3xx, is returned as [`RawReply`] so the caller
    /// can tell them apart. Only a transport failure, a closed gate, a
    /// non-local endpoint or an over-large body is an error. `Retry-After` on
    /// 429 or 503 is parsed (seconds or an HTTP date, through
    /// [`retry::retry_after`]) and carried on the reply.
    pub(crate) async fn send_once(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        permit: Option<Permit>,
    ) -> Result<RawReply, OnceFailure> {
        // A test server: the flag AND the address that the request really goes to. A real site:
        // only the permit counts.
        let url = self.endpoint.url(path);
        // Made once: the text that the permit is checked against is the text that is sent.
        let body = body.map(Value::to_string);
        let allowed = if self.endpoint.local {
            endpoint::is_loopback(&url)
        } else {
            permit.is_some_and(|permit| permit.allows(&method, &url, body.as_deref()))
        };
        if !allowed {
            return Err(OnceFailure::of(ApiError::Held));
        }
        if self.gate.as_ref().is_some_and(|open| !open()) {
            return Err(OnceFailure::of(ApiError::Held));
        }
        #[cfg(test)]
        if let Some(script) = &self.script {
            return Ok(script(&method, path, body.as_deref()));
        }
        let mut request = self
            .direct
            .request(method, url)
            .basic_auth(&self.email, Some(self.token.expose()))
            .header(header::ACCEPT, "application/json");
        if let Some(body) = body {
            request = request
                .header(header::CONTENT_TYPE, "application/json")
                .body(body);
        }
        self.usage.sent(Kind::Changes);
        let mut response = request.send().await.map_err(|error| {
            let is_connect = error.is_connect();
            OnceFailure {
                error: map_transport(error),
                is_connect,
                after: None,
            }
        })?;
        let status = response.status().as_u16();
        let after = if matches!(status, 429 | 503) {
            response
                .headers()
                .get(header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok())
                .and_then(|text| retry::retry_after(text, std::time::SystemTime::now()))
        } else {
            None
        };
        self.usage.answered(status, response.headers(), after);
        let mut bytes: Vec<u8> = Vec::new();
        // The server has answered, so no failure from here on can mean "not sent".
        while let Some(chunk) = response.chunk().await.map_err(|error| OnceFailure {
            error: map_transport(error),
            is_connect: false,
            after,
        })? {
            if bytes.len() + chunk.len() > MAX_BODY_BYTES {
                return Err(OnceFailure::of(ApiError::BadReply));
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(RawReply {
            status,
            body: bytes,
            retry_after: after,
        })
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Value, ApiError> {
        let Some(policy) = &self.retry else {
            return self
                .attempt(&method, path, body)
                .await
                .map_err(|failed| failed.error);
        };
        let mut tried = 0;
        loop {
            tried += 1;
            let failed = match self.attempt(&method, path, body).await {
                Ok(value) => return Ok(value),
                Err(failed) => failed,
            };
            if !retry::retryable(failed.error) {
                return Err(failed.error);
            }
            let wait = match failed.after {
                // Jira named a time. A long one is not waited for here: the engine holds all
                // requests until it ends.
                Some(after) if after > policy.longest_wait => {
                    return Err(ApiError::RateLimited {
                        wait: after.min(HOLD_LIMIT),
                    });
                }
                Some(after) => after,
                None => policy.pause(tried),
            };
            if tried >= policy.tries {
                // No try is left to wait for it here. Each caller handles the error as always (a sync
                // backs off), and the wait is told apart, so that NO request goes out before it ends.
                if let (ApiError::Status(429), Some(after), Some(report)) =
                    (failed.error, failed.after, &self.report_wait)
                    && !after.is_zero()
                {
                    report(after);
                }
                return Err(failed.error);
            }
            (policy.sleep)(wait).await;
        }
    }

    /// One try.
    async fn attempt(
        &self,
        method: &Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Value, Failed> {
        if self.gate.as_ref().is_some_and(|open| !open()) {
            return Err(Failed::of(ApiError::Held));
        }
        #[cfg(test)]
        if let Some(script) = &self.script {
            let reply = script(method, path, None);
            return match reply.status {
                200 => {
                    serde_json::from_slice(&reply.body).map_err(|_| Failed::of(ApiError::BadReply))
                }
                401 => Err(Failed::of(ApiError::Unauthorized)),
                other => Err(Failed::of(ApiError::Status(other))),
            };
        }
        let mut request = self
            .http
            .request(method.clone(), self.endpoint.url(path))
            .basic_auth(&self.email, Some(self.token.expose()))
            .header(header::ACCEPT, "application/json");
        if let Some(body) = body {
            request = request
                .header(header::CONTENT_TYPE, "application/json")
                .body(body.to_string());
        }
        self.usage.sent(Kind::of_read(path));
        let mut response = request
            .send()
            .await
            .map_err(|e| Failed::of(map_transport(e)))?;
        let status = response.status().as_u16();
        // Also for a client that does not retry: the light says what Jira asked for.
        let wait = response
            .headers()
            .get(header::RETRY_AFTER)
            .and_then(|value| value.to_str().ok())
            .and_then(|text| retry::retry_after(text, std::time::SystemTime::now()));
        self.usage.answered(status, response.headers(), wait);
        match status {
            200..=299 => {}
            401 => return Err(Failed::of(ApiError::Unauthorized)),
            403 => return Err(Failed::of(ApiError::Forbidden)),
            404 => return Err(Failed::of(ApiError::NotFound)),
            other => {
                let after = match (&self.retry, other) {
                    (Some(policy), 429 | 503) => response
                        .headers()
                        .get(header::RETRY_AFTER)
                        .and_then(|value| value.to_str().ok())
                        .and_then(|text| retry::retry_after(text, (policy.clock)())),
                    _ => None,
                };
                return Err(Failed {
                    error: ApiError::Status(other),
                    after,
                });
            }
        }
        let mut bytes: Vec<u8> = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|e| Failed::of(map_transport(e)))?
        {
            if bytes.len() + chunk.len() > MAX_BODY_BYTES {
                return Err(Failed::of(ApiError::BadReply));
            }
            bytes.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&bytes).map_err(|_| Failed::of(ApiError::BadReply))
    }
}

/// One answered write request: the status, the raw body (empty for 204) and
/// the `Retry-After` wait Jira asked for on 429 or 503, if it could be read.
#[derive(Clone)]
pub(crate) struct RawReply {
    /// The HTTP status.
    pub status: u16,
    /// The raw body. Empty for 204. Parsed by the caller, so 204, 201 and
    /// 207 can be told apart.
    pub body: Vec<u8>,
    /// The wait Jira asked for, if any.
    pub retry_after: Option<Duration>,
}

/// Never shows the body: it can hold comment text.
impl std::fmt::Debug for RawReply {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RawReply")
            .field("status", &self.status)
            .field("body_len", &self.body.len())
            .field("retry_after", &self.retry_after)
            .finish()
    }
}

/// Why a [`Client::send_once`] call sent nothing, or read no answer. `error`
/// is the same kind the read path reports. `is_connect` is reqwest's
/// `is_connect()` at the time of the failure: true means the connection was
/// refused before anything was sent (hyper reported a connect error), so the
/// caller may report "not sent". Any other transport failure may have reached
/// the server, so the caller must report "unclear". `after` carries a
/// `Retry-After` wait read before the body broke.
#[derive(Debug, Clone, Copy)]
pub(crate) struct OnceFailure {
    /// The kind of failure.
    pub error: ApiError,
    /// True only if reqwest proved the connection failed before sending.
    pub is_connect: bool,
    /// The wait Jira asked for, if one was read.
    pub after: Option<Duration>,
}

impl OnceFailure {
    /// A failure with no connect proof and no wait.
    pub(crate) fn of(error: ApiError) -> Self {
        Self {
            error,
            is_connect: false,
            after: None,
        }
    }
}

/// A failed try, and the wait that Jira asked for, if it asked.
struct Failed {
    error: ApiError,
    after: Option<Duration>,
}

impl Failed {
    fn of(error: ApiError) -> Self {
        Self { error, after: None }
    }
}

fn map_transport(error: reqwest::Error) -> ApiError {
    if error.is_timeout() {
        ApiError::Timeout
    } else if error.is_redirect() || error.is_decode() {
        ApiError::BadReply
    } else {
        ApiError::Network
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local_client(gate_open: bool) -> Client {
        let endpoint =
            crate::endpoint::resolve("https://example.atlassian.net", Some("http://127.0.0.1:1"))
                .unwrap();
        assert!(endpoint.local);
        let gate: Gate = std::sync::Arc::new(move || gate_open);
        Client::new(
            endpoint,
            "tester@example.com".to_owned(),
            crate::secret::Secret::new("test-token".to_owned()),
            Timeouts::default(),
        )
        .unwrap()
        .with_gate(gate)
    }

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(future)
    }

    #[test]
    fn send_once_refuses_a_real_endpoint_without_any_network() {
        // No server exists: a refusal must come before any send (Held).
        let endpoint = crate::endpoint::resolve("https://example.atlassian.net", None).unwrap();
        assert!(!endpoint.local);
        let client = Client::new(
            endpoint,
            "tester@example.com".to_owned(),
            crate::secret::Secret::new("test-token".to_owned()),
            Timeouts::default(),
        )
        .unwrap();
        let failed = block_on(client.send_once(
            Method::POST,
            "/rest/api/3/issue/1/transitions",
            Some(&serde_json::json!({})),
            None,
        ))
        .unwrap_err();
        assert_eq!(failed.error, ApiError::Held);
        assert!(!failed.is_connect, "no network proved anything");
    }

    #[test]
    fn in_unit_tests_no_client_reaches_a_machine_by_its_name() {
        // This name always resolves. Without the refusing resolver, the listener gets a connection.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let site = format!(
            "https://localhost:{}",
            listener.local_addr().unwrap().port()
        );
        let client = Client::new(
            crate::endpoint::resolve(&site, None).unwrap(),
            "tester@example.com".to_owned(),
            crate::secret::Secret::new("test-token".to_owned()),
            Timeouts::default(),
        )
        .unwrap();
        for http in [&client.http, &client.direct] {
            let failed = block_on(async { http.get(&site).send().await }).unwrap_err();
            assert!(failed.is_connect());
            let reached = listener.accept().map(|_| ()).map_err(|error| error.kind());
            assert_eq!(reached, Err(std::io::ErrorKind::WouldBlock));
        }
    }

    #[test]
    fn send_once_checks_the_gate_before_sending() {
        let client = local_client(false);
        let failed =
            block_on(client.send_once(Method::GET, "/rest/api/3/myself", None, None)).unwrap_err();
        assert_eq!(failed.error, ApiError::Held);
        assert!(!failed.is_connect);
    }
}
