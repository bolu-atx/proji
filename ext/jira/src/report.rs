//! What `Setup.check()` returns to TSX. Everything here is ready to draw: Rust
//! writes the texts and TSX adds no logic. Nothing here holds a token.

use nsh_core::prelude::*;

/// A stable code for each kind of setup problem. TSX can pick an icon or a
/// help link from it. Never match on the title or the fix text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum ProblemCode {
    /// There is no config file.
    ConfigMissing,
    /// The config file, a folder variable or `JIRA_API_BASE` is wrong.
    ConfigInvalid,
    /// No source has a token.
    NoToken,
    /// A token source is set but gave no usable token.
    TokenSourceFailed,
    /// Jira answered 401.
    Unauthorized,
    /// Jira answered 403.
    Forbidden,
    /// A project is not found, or the account may not see it.
    ProjectNotFound,
    /// Jira did not answer in time.
    Timeout,
    /// Jira could not be reached.
    NoNetwork,
    /// Jira sent an answer that proji does not expect.
    UnexpectedReply,
    /// No field has the ID in `start_date_field`.
    StartFieldMissing,
    /// The field in `start_date_field` does not hold a date.
    StartFieldWrongType,
    /// Onboarding: the site that was typed cannot be used.
    SiteInvalid,
    /// Onboarding: the email that was typed cannot be used.
    EmailInvalid,
    /// Onboarding: there is no usable token to send.
    TokenInvalid,
    /// Onboarding: Jira did not answer like a Jira Cloud site at that address.
    SiteNotFound,
    /// Onboarding: there is no connection for these inputs, because a step was skipped or an input
    /// changed after connecting.
    NotConnected,
    /// Onboarding: a file would be replaced, and the person has not agreed.
    ConfirmNeeded,
    /// Onboarding: a file changed after the person agreed to replace it.
    FileChanged,
    /// Onboarding: the files could not be saved.
    SaveFailed,
    /// The data folder cannot be used.
    StoreFolder,
    /// The database file is not a proji database. It is left as it is.
    StoreNotOurs,
    /// The database file cannot be read. It is left as it is.
    StoreDamaged,
    /// The database file is from a newer proji. It is left as it is.
    StoreNewer,
    /// A database file is a link, not a regular file, or owned by another user. It is not used.
    StoreUnsafe,
    /// Another database problem.
    StoreFailed,
    /// The token belongs to another Jira account than the saved data.
    AccountChanged,
    /// The site or test server changed since proji opened its database.
    SettingsChanged,
    /// Jira sent data that proji refuses to save, such as a parent with no ID.
    SyncBadData,
    /// A lookup of parents or dates failed, so nothing was saved.
    SyncLookupFailed,
    /// The parent chain is longer than proji follows.
    SyncChainTooDeep,
    /// Reading one project took longer than the margin of the 90-day window, so nothing was saved.
    SyncTooSlow,
    /// The sync was stopped before it saved anything.
    SyncStopped,
    /// A sync is already running.
    SyncRunning,
    /// Jira asked proji to slow down (429, or 503 with `Retry-After`). proji waits.
    RateLimited,
}

/// One problem. It says what is wrong and how to fix it.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct Problem {
    /// The stable code.
    pub code: ProblemCode,
    /// A short title.
    pub title: String,
    /// One sentence that says how to fix it.
    pub fix: String,
    /// The setting it is about, such as `email`, `projects` or
    /// `JIRA_API_TOKEN`. It is never the value of a setting.
    pub setting: Option<String>,
    /// The project key it is about, if one.
    pub project: Option<String>,
}

/// The result of one check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum CheckState {
    /// The check passed.
    Passed,
    /// The check found a problem.
    Failed,
    /// The check did not run, because an earlier step failed.
    NotChecked,
}

impl CheckState {
    /// The word to show for the state: `Passed`, `Problem` or `Not checked`.
    pub fn text(self) -> &'static str {
        match self {
            CheckState::Passed => "Passed",
            CheckState::Failed => "Problem",
            CheckState::NotChecked => "Not checked",
        }
    }
}

/// One labelled line of the setup, such as the site or the email. Ready to draw.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct Detail {
    /// What the line is about, such as `Site`.
    pub label: String,
    /// Its value. It is never a token.
    pub value: String,
}

/// The account that the token belongs to.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct AccountReport {
    /// The Jira account ID.
    pub account_id: String,
    /// The display name.
    pub display_name: Option<String>,
}

/// The check of one project.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ProjectReport {
    /// The key from the config file.
    pub key: String,
    /// The text to show for the project: its name and key, such as `App Platform (APP)`, or
    /// the key alone before the name is known.
    pub title: String,
    /// The text to show for the result: `Passed`, `Problem` or `Not checked`.
    pub status: String,
    /// The project ID, once found.
    pub id: Option<String>,
    /// The project name, once found.
    pub name: Option<String>,
    /// Whether the project passed.
    pub state: CheckState,
    /// What is wrong, if the project failed.
    pub problem: Option<Problem>,
}

/// The check of the start date field.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct StartFieldReport {
    /// The field ID from the config file.
    pub id: String,
    /// The text to show for the field, such as `Start date field: Start date (customfield_10015)`.
    pub title: String,
    /// The text to show for the result: `Passed`, `Problem` or `Not checked`.
    pub status: String,
    /// The field name, once found.
    pub name: Option<String>,
    /// Whether the field passed.
    pub state: CheckState,
    /// What is wrong, if the field failed.
    pub problem: Option<Problem>,
}

/// The result of the whole setup check.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct Report {
    /// True if there is no problem.
    pub ok: bool,
    /// One sentence for the top of the screen.
    pub summary: String,
    /// The Jira host from the config file, such as `example.atlassian.net`.
    pub site: Option<String>,
    /// The account email from the config file.
    pub email: Option<String>,
    /// Where the token came from: `env`, `command` or `file`. Never the
    /// token itself.
    pub token_source: Option<String>,
    /// The site, the email and the token source as labelled lines, ready to draw. A line is left
    /// out when its value is not known. It has no account ID and no token.
    pub details: Vec<Detail>,
    /// The account that the token belongs to, if Jira accepted the token.
    pub account: Option<AccountReport>,
    /// One entry for each project key, in config order.
    pub projects: Vec<ProjectReport>,
    /// The start date field check. Null if the config sets no start field:
    /// the timeline then uses due dates only.
    pub start_field: Option<StartFieldReport>,
    /// Every problem, in the order of the steps. Use it for a problem list.
    pub problems: Vec<Problem>,
}

impl ProjectReport {
    /// A project's result, with the texts to show.
    pub fn new(
        key: String,
        id: Option<String>,
        name: Option<String>,
        state: CheckState,
        problem: Option<Problem>,
    ) -> Self {
        let title = match name.as_deref() {
            Some(name) if !name.is_empty() => format!("{name} ({key})"),
            _ => key.clone(),
        };
        Self {
            key,
            title,
            status: state.text().to_owned(),
            id,
            name,
            state,
            problem,
        }
    }
}

impl StartFieldReport {
    /// The start date field's result, with the texts to show.
    pub fn new(
        id: String,
        name: Option<String>,
        state: CheckState,
        problem: Option<Problem>,
    ) -> Self {
        let title = match name.as_deref() {
            Some(name) if !name.is_empty() => format!("Start date field: {name} ({id})"),
            _ => format!("Start date field: {id}"),
        };
        Self {
            id,
            title,
            status: state.text().to_owned(),
            name,
            state,
            problem,
        }
    }
}

/// The lines for the site, the email and the token source. A line with no value is left out.
pub fn details(site: Option<&str>, email: Option<&str>, token_source: Option<&str>) -> Vec<Detail> {
    let token = token_source.map(|name| match name {
        "env" => "the JIRA_API_TOKEN setting",
        "command" => "the token_command setting",
        "file" => "credentials.json",
        other => other,
    });
    [("Site", site), ("Email", email), ("Token from", token)]
        .into_iter()
        .filter_map(|(label, value)| {
            value.map(|value| Detail {
                label: label.to_owned(),
                value: value.to_owned(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_shows_its_name_and_key_or_the_key_alone() {
        let named = ProjectReport::new(
            "APP".into(),
            None,
            Some("App Platform".into()),
            CheckState::Passed,
            None,
        );
        assert_eq!(
            (named.title.as_str(), named.status.as_str()),
            ("App Platform (APP)", "Passed")
        );
        let unnamed = ProjectReport::new("NOPE".into(), None, None, CheckState::Failed, None);
        assert_eq!(
            (unnamed.title.as_str(), unnamed.status.as_str()),
            ("NOPE", "Problem")
        );
        let empty = ProjectReport::new(
            "X".into(),
            None,
            Some(String::new()),
            CheckState::NotChecked,
            None,
        );
        assert_eq!(
            (empty.title.as_str(), empty.status.as_str()),
            ("X", "Not checked")
        );
    }

    #[test]
    fn the_start_field_shows_its_name_and_id_or_the_id_alone() {
        let named = StartFieldReport::new(
            "customfield_1".into(),
            Some("Start date".into()),
            CheckState::Passed,
            None,
        );
        assert_eq!(named.title, "Start date field: Start date (customfield_1)");
        let unnamed = StartFieldReport::new("customfield_9".into(), None, CheckState::Failed, None);
        assert_eq!(unnamed.title, "Start date field: customfield_9");
        assert_eq!(unnamed.status, "Problem");
    }

    #[test]
    fn details_name_the_token_source_in_words_and_skip_unknown_values() {
        let all = details(Some("x.net"), Some("a@b.c"), Some("env"));
        let lines: Vec<(&str, &str)> = all
            .iter()
            .map(|d| (d.label.as_str(), d.value.as_str()))
            .collect();
        assert_eq!(
            lines,
            [
                ("Site", "x.net"),
                ("Email", "a@b.c"),
                ("Token from", "the JIRA_API_TOKEN setting")
            ]
        );
        assert_eq!(details(None, None, None), []);
        let file = details(None, None, Some("file"));
        assert_eq!(file[0].value, "credentials.json");
        assert_eq!(
            details(None, None, Some("command"))[0].value,
            "the token_command setting"
        );
    }
}
