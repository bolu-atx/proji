//! What the settings calls return to TSX. Every text is written in Rust. Nothing here holds a token,
//! a typed token, or any part of a file.

use nsh_core::prelude::*;

use crate::onboarding::view::Link;
use crate::report::Problem;

/// The fixed texts of the Settings view.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SettingsCopy {
    /// The title of the view.
    pub title: String,
    /// What the person must know before a token is saved.
    pub plain_text_warning: String,
    /// That a token expires, and what then.
    pub expiry_note: String,
    /// That a save writes `config.toml` again.
    pub rewrite_note: String,
    /// Why the site and the email cannot be changed here.
    pub identity_note: String,
    /// Where to create a token, and Atlassian's help.
    pub token_links: Vec<Link>,
    /// That a token still works at Atlassian until it is revoked there.
    pub revoke_note: String,
    /// The page where a token is revoked.
    pub revoke_link: Link,
    /// That Settings works from saved data and makes no request by itself.
    pub offline_note: String,
}

/// What is set now.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SettingsView {
    /// Why the settings cannot be read, if so. The other fields are then empty.
    pub problem: Option<Problem>,
    /// True if a test server replaces Jira: nothing can be saved.
    pub local_test: bool,
    /// The site, as `https://host`.
    pub site: String,
    /// The account email.
    pub email: String,
    /// The account's name from the saved issues, if any.
    pub account: Option<String>,
    /// Where the token comes from, as a sentence. Never the token.
    pub token_source: String,
    /// Why the token cannot be replaced here, or `None` if it can.
    pub token_blocked: Option<String>,
    /// The project keys.
    pub projects: Vec<String>,
    /// The ID of the start date field, if one is set.
    pub start_field: Option<String>,
    /// The days that a closed issue is kept.
    pub closed_days: u32,
    /// The usual choices, in days.
    pub closed_choices: Vec<u32>,
    /// The least days.
    pub closed_min: u32,
    /// The most days.
    pub closed_max: u32,
    /// The days when the setting is not set.
    pub closed_default: u32,
    /// The path of `config.toml`.
    pub config_path: String,
    /// The path of `credentials.json`.
    pub credentials_path: String,
    /// The path of the folder of the saved issues.
    pub data_path: String,
    /// Why nothing can be changed or saved, or `None`.
    pub blocked: Option<String>,
    /// Why Disconnect cannot be used, or `None`.
    pub disconnect_blocked: Option<String>,
}

/// A change of settings that the person made.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SettingsChange {
    /// The project keys.
    pub projects: Vec<String>,
    /// The ID of the start date field, or none.
    pub start_field: Option<String>,
    /// The days that a closed issue is kept.
    pub closed_days: u32,
}

/// One project that the account can see.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ChoiceProject {
    /// The key.
    pub key: String,
    /// The text of the row, `Name (KEY)`.
    pub title: String,
}

/// One date field of the site. A name can repeat, so the row shows the ID too.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ChoiceField {
    /// The ID, such as `customfield_10015`.
    pub id: String,
    /// The text of the row: the name and the ID.
    pub title: String,
}

/// The projects and date fields that Jira offers.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct JiraChoices {
    /// True if a newer call or a close made this answer out of date. Ignore the rest.
    pub stale: bool,
    /// True if both lists were read.
    pub ok: bool,
    /// What went wrong.
    pub problem: Option<Problem>,
    /// The projects.
    pub projects: Vec<ChoiceProject>,
    /// The date fields.
    pub fields: Vec<ChoiceField>,
    /// A line about the lists, for example that the project list was cut off.
    pub note: String,
}

/// The answer to "check this change".
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ChangeReview {
    /// True if a newer call or a close made this answer out of date. Ignore the rest.
    pub stale: bool,
    /// True if Jira accepted the settings and they can be saved.
    pub ok: bool,
    /// What went wrong.
    pub problem: Option<Problem>,
    /// True if the settings differ from the saved ones.
    pub changed: bool,
    /// What will change, one sentence each.
    pub lines: Vec<String>,
    /// True if the next sync will be a full one.
    pub full_sync: bool,
    /// What a full sync may remove, if anything. A number only when it is exact.
    pub removal: Option<String>,
    /// The sentence that says `config.toml` is written again.
    pub rewrite: String,
    /// The number of this review. Save needs it.
    pub review_id: u32,
}

/// The answer to "save".
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SaveOutcome {
    /// True if a newer call or a close made this answer out of date. Ignore the rest.
    pub stale: bool,
    /// True if the files were written and read back.
    pub ok: bool,
    /// What went wrong. It says which file changed, if one did.
    pub problem: Option<Problem>,
    /// What happened, one sentence.
    pub text: String,
}

/// The answer to "check this token".
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct TokenCheck {
    /// True if a newer call or a close made this answer out of date. Ignore the rest.
    pub stale: bool,
    /// True if Jira accepted the token for the saved site and the saved account.
    pub ok: bool,
    /// What went wrong.
    pub problem: Option<Problem>,
    /// What happened, one sentence.
    pub text: String,
}

/// One line of the Disconnect plan.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct PlanLine {
    /// What it is.
    pub what: String,
    /// The real path, if it is a file.
    pub path: Option<String>,
}

/// What Disconnect will remove and what stays.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct DisconnectPlan {
    /// Why it cannot be done now, or `None`.
    pub blocked: Option<String>,
    /// What the person must read before the yes: unsent work that stays on this Mac, or that proji
    /// cannot look at. Empty if there is none. It never blocks.
    pub warnings: Vec<String>,
    /// The short fingerprint of `warnings`. The call `disconnect` sends it back: the yes is for these
    /// warnings. Empty if `blocked`.
    pub fingerprint: String,
    /// What will be removed, in this order.
    pub removes: Vec<PlanLine>,
    /// What stays.
    pub stays: Vec<PlanLine>,
}

/// The answer to "disconnect".
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct DisconnectOutcome {
    /// True if the connection is gone and the app may show onboarding.
    pub done: bool,
    /// What went wrong.
    pub problem: Option<Problem>,
    /// What was removed, in order.
    pub removed: Vec<PlanLine>,
    /// What is left, when it did not finish.
    pub left: Vec<PlanLine>,
    /// What happened, one sentence.
    pub text: String,
    /// What stays, and the note about revoking the token.
    pub notes: Vec<String>,
    /// The new plan, when the warnings were not the ones that the person said yes to. Nothing was
    /// removed. The panel shows this plan instead of the old one.
    pub plan: Option<DisconnectPlan>,
}
