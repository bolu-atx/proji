//! Where requests go: the configured site, or a local test server.
//!
//! `JIRA_API_BASE` is for tests only. It must be a loopback address, so that no
//! token can ever go to another machine through it. A set but empty or bad
//! value is an error. The code never falls back to the real site.

use reqwest::Url;

/// The variable that points proji at a local test server.
pub const API_BASE_VAR: &str = "JIRA_API_BASE";

/// Where requests go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    base: String,
    /// True if a local test server replaces Jira.
    pub local: bool,
}

/// Why `JIRA_API_BASE` cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndpointError {
    /// The variable is set but empty.
    Empty,
    /// It is not an address proji can use (not UTF-8, no host, a path, a user).
    Invalid,
    /// The host is not a loopback IP address such as 127.0.0.1 or ::1.
    NotLoopback,
}

impl Endpoint {
    /// The address for `path`, such as `/rest/api/3/myself`.
    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    /// The origin, such as `https://example.atlassian.net`.
    pub fn base(&self) -> &str {
        &self.base
    }
}

/// Chooses the endpoint. `site` is the checked origin from the config.
/// `api_base` is the value of `JIRA_API_BASE`, if it is set.
pub fn resolve(site: &str, api_base: Option<&str>) -> Result<Endpoint, EndpointError> {
    let Some(value) = api_base else {
        return Ok(Endpoint {
            base: site.trim_end_matches('/').to_owned(),
            local: false,
        });
    };
    if value.is_empty() {
        return Err(EndpointError::Empty);
    }
    let url = Url::parse(value).map_err(|_| EndpointError::Invalid)?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(EndpointError::Invalid);
    }
    url.host_str().ok_or(EndpointError::Invalid)?;
    // The URL parser already turns `127.1` and `0x7f.1` into dotted form. A
    // name such as `localhost` is not accepted: a hosts file can point it away.
    let loopback = loopback_host(&url);
    if !loopback {
        return Err(EndpointError::NotLoopback);
    }
    if !url.username().is_empty()
        || url.password().is_some()
        || !(url.path().is_empty() || url.path() == "/")
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(EndpointError::Invalid);
    }
    Ok(Endpoint {
        base: url.origin().ascii_serialization(),
        local: true,
    })
}
fn loopback_host(url: &Url) -> bool {
    url.host_str().is_some_and(|host| {
        host.trim_start_matches('[')
            .trim_end_matches(']')
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
    })
}

/// Whether this full address goes to a loopback IP address. The write path checks the address it
/// is about to use with this, and does not only trust [`Endpoint::local`].
pub(crate) fn is_loopback(address: &str) -> bool {
    Url::parse(address).is_ok_and(|url| loopback_host(&url))
}
