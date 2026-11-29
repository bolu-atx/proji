//! What `Onboarding` returns to TSX. Everything is ready to draw: Rust writes every text and
//! TSX adds no logic. Nothing here holds a token, a typed value that is not a normalized site
//! address, or any part of a file.

use nsh_core::prelude::*;

use crate::report::Problem;

/// A link. TSX opens only these exact addresses.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct Link {
    /// What the link says.
    pub label: String,
    /// The `https` address.
    pub url: String,
}

/// The fixed texts of the screens and the two links.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct OnboardingCopy {
    /// The title of the first screen.
    pub welcome_title: String,
    /// One short sentence about proji.
    pub welcome_lead: String,
    /// The title of the steps that explain how to get a token.
    pub steps_title: String,
    /// The steps, in order.
    pub steps: Vec<String>,
    /// The two links: where to create a token, and Atlassian's help.
    pub links: Vec<Link>,
    /// A warning that the token expires.
    pub expiry_note: String,
    /// Where and how proji stores the token.
    pub storage_note: String,
    /// The label of the site field.
    pub site_label: String,
    /// The help text of the site field.
    pub site_help: String,
    /// The placeholder of the site field.
    pub site_placeholder: String,
    /// The label of the email field.
    pub email_label: String,
    /// The help text of the email field.
    pub email_help: String,
    /// The placeholder of the email field.
    pub email_placeholder: String,
    /// The label of the token field.
    pub token_label: String,
    /// The help text of the token field.
    pub token_help: String,
    /// The help text of the token field when Rust already holds a token.
    pub token_held_help: String,
    /// The title of the confirm screen.
    pub confirm_title: String,
    /// The title of the project screen.
    pub projects_title: String,
    /// The lead of the project screen.
    pub projects_lead: String,
    /// The label of the project filter.
    pub filter_label: String,
    /// The placeholder of the project filter.
    pub filter_placeholder: String,
    /// The title of the review screen.
    pub review_title: String,
    /// What "going back" and "cancel" do.
    pub cancel_note: String,
}

/// Why onboarding is or is not needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum StatusReason {
    /// There are no settings, or only the example values.
    NotSetUp,
    /// The settings are real and there is no token.
    NeedsToken,
    /// There are settings and a token source.
    Ready,
    /// `config.toml` or its folder is broken. proji did not change it.
    BrokenConfig,
    /// `credentials.json` is broken. proji did not change it.
    BrokenToken,
}

/// Whether to show onboarding, and why.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct Status {
    /// True if the app should show onboarding now.
    pub needed: bool,
    /// The reason.
    pub reason: StatusReason,
    /// A short title.
    pub title: String,
    /// What is the case and what to do.
    pub message: String,
    /// True if a test server replaces Jira (`JIRA_API_BASE`): onboarding then saves nothing.
    pub local_test: bool,
    /// True if there are real files that "start again" would replace (after asking).
    pub can_start_over: bool,
    /// The site from `config.toml`, if it is real. Fill the site field with it.
    pub site: Option<String>,
    /// The email from `config.toml`, if it is real.
    pub email: Option<String>,
}

/// The site field, read by Rust.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SiteView {
    /// True if the site can be used.
    pub ok: bool,
    /// The address that will be used, `https://...`.
    pub address: Option<String>,
    /// One line for the field: which address proji will use, or what is wrong.
    pub text: String,
    /// A warning, for an address that is not an `atlassian.net` address.
    pub notice: Option<String>,
}

/// The check of the first screen.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct FormCheck {
    /// True if the next screen can open.
    pub ok: bool,
    /// The site.
    pub site: SiteView,
    /// What is wrong with the email, if anything.
    pub email_error: Option<String>,
    /// What is wrong with the token, if anything.
    pub token_error: Option<String>,
    /// Why the button is disabled, or `None`.
    pub blocked: Option<String>,
    /// The question of the confirm screen, once the form is ok.
    pub confirm: Option<String>,
}

/// The answer to "connect".
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ConnectResult {
    /// True if a newer attempt or a close made this answer out of date. Ignore the rest.
    pub stale: bool,
    /// True if Jira accepted the email and token.
    pub ok: bool,
    /// What went wrong.
    pub problem: Option<Problem>,
    /// The line to show on success, such as "Signed in as Ada Lovelace".
    pub welcome: Option<String>,
}

/// One project in the list.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ProjectRow {
    /// The key.
    pub key: String,
    /// The name.
    pub name: String,
    /// The text of the row, `Name (KEY)`.
    pub title: String,
    /// True if it is selected.
    pub selected: bool,
}

/// The project list as it shows now, with the filter applied by Rust.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ProjectsView {
    /// True if the list is out of date. Ignore the rest.
    pub stale: bool,
    /// True if the list was read.
    pub ok: bool,
    /// What went wrong.
    pub problem: Option<Problem>,
    /// The rows that match the filter (at most 200).
    pub rows: Vec<ProjectRow>,
    /// A line about the list: how many match, and if it is cut off.
    pub summary: String,
    /// A line about the selection, such as "2 selected".
    pub selected_text: String,
    /// How many are selected.
    pub selected_count: u32,
    /// True if at least one project is selected.
    pub can_continue: bool,
    /// What to show when there are no rows, or `None`.
    pub empty: Option<String>,
    /// Why the next screen cannot open yet, or `None`.
    pub blocked: Option<String>,
}

/// A file that onboarding writes.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct FileLine {
    /// The file name.
    pub name: String,
    /// The full path.
    pub path: String,
    /// What will happen or happened: `new`, `replace`, `unchanged`, `refused` or `not touched`.
    pub action: String,
    /// One sentence about it. It never shows what is in the file.
    pub note: String,
}

/// What will be saved, and what needs a yes first.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ReviewState {
    /// True if the files can be saved (after a yes, if one is needed).
    pub ok: bool,
    /// What went wrong.
    pub problem: Option<Problem>,
    /// The two files.
    pub files: Vec<FileLine>,
    /// True if a real file would be replaced. TSX shows a checkbox row for the question.
    pub needs_confirmation: bool,
    /// The question for the checkbox.
    pub confirm_text: Option<String>,
    /// Why the save button is disabled until the box is ticked, or `None`.
    pub yes_needed: Option<String>,
    /// More sentences to show, such as what is kept and which token source comes first.
    pub notes: Vec<String>,
    /// True if a test server is in use: nothing will be saved.
    pub local_test: bool,
}

/// The result of the save.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SaveResult {
    /// True if the save ended well (also in a test, where nothing is saved).
    pub ok: bool,
    /// What went wrong.
    pub problem: Option<Problem>,
    /// True if the files were written.
    pub saved: bool,
    /// True if nothing was saved because a test server is in use.
    pub local_test: bool,
    /// The title of the last screen.
    pub title: String,
    /// What was saved, or why nothing was.
    pub summary: String,
    /// The files and what happened to each.
    pub files: Vec<FileLine>,
    /// More sentences to show.
    pub notes: Vec<String>,
}
