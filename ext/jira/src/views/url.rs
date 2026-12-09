//! "Open in Jira": the address of an issue, and the words about what happened.

use std::ffi::OsString;
use std::path::Path;

use nsh_core::prelude::*;

use crate::config;
use crate::endpoint::API_BASE_VAR;
use crate::folders::{self, Kind};
use crate::problem;

/// What a person did with an issue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum IssueAction {
    /// Opened it in Jira.
    OpenInJira,
    /// Copied its key.
    CopyKey,
    /// Copied its Jira address.
    CopyLink,
    /// Opened its first saved pull request on GitHub (open and draft first, then the newest).
    OpenPull,
    /// There was no pull request to open.
    NoPull,
}

/// The browse address of `key` on `site`. The key is encoded, so that no key can change the
/// path, add a query or leave the site.
pub fn issue_url(site: &str, key: &str) -> Result<String, String> {
    if key.is_empty() {
        return Err("There is no issue to open.".to_owned());
    }
    let mut out = format!("{}/browse/", site.trim_end_matches('/'));
    for byte in key.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    Ok(out)
}

/// The site from the settings file. Blocking: call it inside `blocking(...)`.
pub fn site_with(
    env: &dyn Fn(&str) -> Option<OsString>,
    home: Option<&Path>,
) -> Result<String, String> {
    let dir = folders::locate(Kind::Config, env, home).map_err(|e| problem::folder(&e).title)?;
    let config = config::load(&dir.path, env(API_BASE_VAR).is_some())
        .map_err(|e| problem::config(&e).title)?;
    Ok(config.site)
}

/// The words about the result of an action.
pub fn result_text(action: IssueAction, key: &str, ok: bool) -> String {
    match (action, ok) {
        (IssueAction::OpenInJira, true) => format!("Opened {key} in Jira."),
        (IssueAction::OpenInJira, false) => format!("Could not open {key} in Jira."),
        (IssueAction::CopyKey, true) => format!("Copied {key}."),
        (IssueAction::CopyKey, false) => format!("Could not copy {key}."),
        (IssueAction::CopyLink, true) => format!("Copied the link to {key}."),
        (IssueAction::CopyLink, false) => format!("Could not copy the link to {key}."),
        (IssueAction::OpenPull, true) => format!("Opened the pull request of {key}."),
        (IssueAction::OpenPull, false) => format!("Could not open the pull request of {key}."),
        (IssueAction::NoPull, _) => format!("{key} has no pull request."),
    }
}

/// Words and addresses for the actions of the list.
#[module]
pub struct Views;

#[module]
impl Views {
    /// The words to show after an action: what happened to the issue `key`.
    pub fn result_text(action: IssueAction, key: String, ok: bool) -> String {
        result_text(action, &key, ok)
    }

    /// The Jira address of the issue `key`, built from the site in the settings file. It reads
    /// the file and makes no request. It rejects with a sentence if the file cannot be used.
    pub async fn issue_url(key: String) -> Result<String, String> {
        blocking(move || {
            let home = std::env::home_dir();
            let site = site_with(&|name| std::env::var_os(name), home.as_deref())?;
            crate::views::url::issue_url(&site, &key)
        })
        .await
        .map_err(|_| "The task stopped before it finished.".to_owned())?
    }
}
