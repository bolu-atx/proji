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
}

/// One problem. It says what is wrong and how to fix it.
#[derive(Debug, Clone, PartialEq, JsObject)]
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
    /// Where the token came from: `env`, `command` or `keychain`. Never the
    /// token itself.
    pub token_source: Option<String>,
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
