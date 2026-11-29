//! Turns what a person types into the one Jira address that proji will use.
//!
//! The address is where the token is sent, so the rules are strict and the result is always shown
//! to the person before any request (the confirm step). Only `https`. A short name always becomes
//! `<name>.atlassian.net`. No address is accepted that has a user name, a path, a query, a port, an
//! IP address, a non-ASCII character or a reserved example name.

use crate::config::normalize_site;

/// Suffixes of names that are reserved for examples and tests (RFC 2606, RFC 6761). No real site
/// has one, so a token must never be sent there.
pub const RESERVED_SUFFIXES: [&str; 4] = [".invalid", ".example", ".test", ".localhost"];
/// Reserved example domains, and their subdomains.
pub const RESERVED_DOMAINS: [&str; 3] = ["example.com", "example.net", "example.org"];

/// How the person wrote the site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Written {
    /// `your-company`.
    Short,
    /// `your-company.atlassian.net`.
    Host,
    /// `https://...`.
    Full,
}

/// A site that can be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// `https://host`: no path, no port, no user.
    pub address: String,
    /// The host name.
    pub host: String,
    /// How it was written.
    pub written: Written,
}

impl Resolved {
    /// True for an `atlassian.net` host. Jira Cloud sites are there.
    pub fn is_atlassian(&self) -> bool {
        self.host.ends_with(".atlassian.net")
    }
}

/// Why a site cannot be used. None repeats what was typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SiteError {
    /// Nothing was typed.
    Empty,
    /// Another scheme than `https`.
    NotHttps,
    /// A short name or host with a character that is not allowed, or a form that is not allowed.
    BadName,
    /// A full address with a user name, path, query, port, IP address, or no host name.
    BadAddress,
    /// A name that is reserved for examples.
    Reserved,
}

fn valid_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 63
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// True for a reserved example name.
pub fn is_reserved(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    RESERVED_SUFFIXES
        .iter()
        .any(|suffix| host.ends_with(suffix) || host == suffix[1..])
        || RESERVED_DOMAINS
            .iter()
            .any(|domain| host == *domain || host.ends_with(&format!(".{domain}")))
}

/// Resolves what was typed. Never contacts anything.
pub fn resolve(input: &str) -> Result<Resolved, SiteError> {
    let text = input.trim();
    if text.is_empty() {
        return Err(SiteError::Empty);
    }
    // Control characters would be dropped silently by the URL parser, and non-ASCII text could
    // hide another host (look-alike letters, full-width dots).
    if !text.is_ascii() || text.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(if text.contains("://") {
            SiteError::BadAddress
        } else {
            SiteError::BadName
        });
    }
    let (host, written) = if let Some((scheme, _)) = text.split_once("://") {
        if !scheme.eq_ignore_ascii_case("https") {
            return Err(SiteError::NotHttps);
        }
        let origin = normalize_site(text, false).map_err(|_| SiteError::BadAddress)?;
        let url = reqwest::Url::parse(&origin).map_err(|_| SiteError::BadAddress)?;
        if url.port().is_some() {
            return Err(SiteError::BadAddress);
        }
        let host = url.host_str().ok_or(SiteError::BadAddress)?.to_owned();
        // A name with at least two labels. An IP address (v4 or v6) is not a name.
        let labels: Vec<&str> = host.split('.').collect();
        if host.starts_with('[')
            || labels.len() < 2
            || labels.iter().any(|label| !valid_label(label))
            || labels
                .last()
                .is_some_and(|tld| tld.bytes().all(|b| b.is_ascii_digit()))
        {
            return Err(SiteError::BadAddress);
        }
        (host, Written::Full)
    } else {
        let lower = text.to_ascii_lowercase();
        match lower.strip_suffix(".atlassian.net") {
            Some(label) if valid_label(label) => (lower.clone(), Written::Host),
            Some(_) => return Err(SiteError::BadName),
            None if valid_label(&lower) => (format!("{lower}.atlassian.net"), Written::Short),
            None => return Err(SiteError::BadName),
        }
    };
    if is_reserved(&host) {
        return Err(SiteError::Reserved);
    }
    Ok(Resolved {
        address: format!("https://{host}"),
        host,
        written,
    })
}
