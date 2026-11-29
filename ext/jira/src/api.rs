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

pub mod retry;

use std::time::Duration;

use reqwest::redirect::{Attempt, Policy};
use reqwest::{Method, Url, header};
use serde_json::Value;

use crate::endpoint::Endpoint;
use crate::secret::Secret;

pub use retry::{HOLD_LIMIT, Retry, Sleeper};

const MAX_BODY_BYTES: usize = 32 * 1024 * 1024;
const MAX_REDIRECTS: usize = 3;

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
    endpoint: Endpoint,
    email: String,
    token: Secret,
    retry: Option<Retry>,
    gate: Option<Gate>,
}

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
        let builder = reqwest::Client::builder()
            .user_agent("proji")
            .connect_timeout(timeouts.connect)
            .timeout(timeouts.total)
            .redirect(Policy::custom(redirect_rule))
            .no_proxy();
        let http = builder.build().map_err(|_| ApiError::ClientBuild)?;
        Ok(Self {
            http,
            endpoint,
            email,
            token,
            retry: None,
            gate: None,
        })
    }

    /// The same client with a retry policy. Only for requests that read data.
    #[must_use]
    pub fn with_retry(mut self, retry: Retry) -> Self {
        self.retry = Some(retry);
        self
    }

    /// The same client with a gate. While it is closed nothing is sent, and a request or a retry
    /// ends with [`ApiError::Held`].
    #[must_use]
    pub fn with_gate(mut self, gate: Gate) -> Self {
        self.gate = Some(gate);
        self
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

    /// `POST path` with a JSON body.
    pub async fn post(&self, path: &str, body: &Value) -> Result<Value, ApiError> {
        self.send(Method::POST, path, Some(body)).await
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
        let mut response = request
            .send()
            .await
            .map_err(|e| Failed::of(map_transport(e)))?;
        let status = response.status().as_u16();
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
