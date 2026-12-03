//! What TSX gets about an issue's details: the saved properties, description and comments, ready to
//! draw. Rust writes every text that depends on data (dates, "Updated at ...", the comment count,
//! author names, the notes about content that cannot be shown, and the sentence for each outcome of
//! a refresh). TSX adds no logic.
//!
//! The description and each comment are saved as raw ADF JSON. [`build`] converts them to Markdown
//! (`adf.rs`) every time details are read, so a fix of the converter also applies to saved details.
//! It does real work, so call it inside `blocking(...)`, never on the engine thread.
//!
//! Relationships (story 4.2) are NOT a field of [`DetailsView`]: they come from their own read
//! (`relations.rs`, `Session.readRelations`), so that they show when the details were never fetched.

use nsh_core::prelude::*;
use serde_json::Value;

use crate::adf::adf_to_markdown;
use crate::store::details::{Body, BodyKind, SavedDetail};
use crate::sync::clock::{Shown, readable, readable_stamp};
use crate::views::text::{Ctx, date, year_of_days};

pub mod marks;

use marks::Mark;

use crate::pull_requests::{PullRequest, PullRequests, PullState};

/// What a body is, for the pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum BodyState {
    /// `markdown` has text to show.
    Text,
    /// Nothing to show: Jira says there is none, or the document is empty. `note` says so.
    Empty,
    /// Jira did not send it, or it could not be read. `note` says so.
    Unknown,
    /// It is past the size limit and was not saved. `note` says so.
    Large,
}

/// The state of a pull request, for its mark (story 4.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum PullStateView {
    /// Open for review.
    Open,
    /// A draft.
    Draft,
    /// Merged.
    Merged,
    /// Closed without a merge.
    Declined,
    /// Not known.
    Unknown,
}

/// One GitHub pull request of the issue (story 4.6).
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct PullRequestView {
    /// Its page on GitHub, always `https://github.com/...`. Also what identifies the row.
    pub url: String,
    /// Its title.
    pub title: String,
    /// Its state, for the mark.
    pub state: PullStateView,
    /// `Open`, `Draft`, `Merged`, `Declined` or `Unknown`: the state in words, never only a color.
    pub state_text: String,
    /// `example/app #2`: the repository and the number.
    pub place_text: String,
    /// `Updated Dec 3`, or `None` if Jira did not say.
    pub date_text: Option<String>,
    /// The name for screen readers.
    pub screen_name: String,
}

/// A description or the body of one comment.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct BodyView {
    /// What it is.
    pub state: BodyState,
    /// The Markdown to show. Empty unless `state` is `text`. Show it with the one rich text component:
    /// the converter's output is only safe with its options (see `adf.rs`).
    pub markdown: String,
    /// A sentence about what is missing or not shown, if any: no description, not known, too large,
    /// or some content that proji cannot show.
    pub note: Option<String>,
}

/// One labelled property.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct Property {
    /// A stable name such as `priority`.
    pub id: String,
    /// The label to show.
    pub label: String,
    /// The value to show. For an unknown property it is `Unknown`.
    pub value: String,
    /// False if Jira did not send the property: it is not the same as an empty one.
    pub known: bool,
    /// The mark beside the value: for the status, a priority, and people.
    pub mark: Option<Mark>,
}

/// One comment.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct CommentView {
    /// The comment ID.
    pub id: String,
    /// The author's name, or `Unknown person`.
    pub author: String,
    /// The author's circle.
    pub mark: Mark,
    /// When it was written, in local time, or `Date unknown`.
    pub date_text: String,
    /// The text.
    pub body: BodyView,
}

/// The saved details of one issue, ready to draw.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct DetailsView {
    /// The issue ID these details belong to.
    pub issue_id: String,
    /// `Updated at 10:32`: when these details were fetched, in local time.
    pub updated_text: String,
    /// The properties, in the order to show.
    pub properties: Vec<Property>,
    /// The description.
    pub description: BodyView,
    /// `No comments`, `1 comment` or `3 comments`.
    pub comments_title: String,
    /// Every comment, oldest first.
    pub comments: Vec<CommentView>,
    /// `1 pull request` or `2 pull requests`, or `None` when there are none or they were not read.
    pub pull_requests_title: Option<String>,
    /// The GitHub pull requests: open and draft first, then the newest.
    pub pull_requests: Vec<PullRequestView>,
    /// Why they are not shown, when Jira could not give them.
    pub pull_requests_note: Option<String>,
}

/// The answer to a read of saved details.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct DetailsRead {
    /// The issue ID that was asked for.
    pub issue_id: String,
    /// The saved details, or none.
    pub details: Option<DetailsView>,
    /// Why there are none, or `None` if there are.
    pub text: Option<String>,
}

/// How a refresh ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum RefreshOutcome {
    /// New details are saved. `details` has them.
    Updated,
    /// The saved details are fresh enough: no request was sent.
    Fresh,
    /// Another request replaced this one: drop this result.
    Superseded,
    /// The session was closed.
    Stopped,
    /// Jira could not be reached. Saved details are kept.
    Offline,
    /// Jira says that the account may not see the issue, or that it does not exist. Saved details
    /// are kept.
    NotAvailable,
    /// Jira asked proji to wait. No request goes out until the time in `text`.
    Waiting,
    /// Automatic updates are paused. An explicit refresh may still try.
    Paused,
    /// Anything else that went wrong. `text` says what.
    Failed,
    /// No sync has finished yet, so there is no account to check: no request was sent.
    NoAccount,
    /// The issue is not a saved issue and no saved link names it.
    NotSaved,
}

/// The answer to a refresh.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct DetailsRefresh {
    /// The issue ID that this answer is for.
    pub issue_id: String,
    /// How it ended.
    pub outcome: RefreshOutcome,
    /// One sentence for TSX to show, if there is something to say.
    pub text: Option<String>,
    /// The fresh details, for `updated`.
    pub details: Option<DetailsView>,
}

fn plural(count: usize, word: &str) -> String {
    if count == 1 {
        format!("1 {word}")
    } else {
        format!("{count} {word}s")
    }
}

fn day_text(value: &Value, ctx: &Ctx) -> Option<String> {
    let text = date(value.as_str(), ctx);
    (!text.is_empty()).then_some(text)
}

fn person_text(value: &Value) -> Option<String> {
    value
        .get("displayName")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

fn list_text(value: &Value) -> Option<String> {
    let list = value.as_array()?;
    Some(
        list.iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", "),
    )
}

fn properties(saved: &SavedDetail, shown: &Shown) -> Vec<Property> {
    let ctx = Ctx {
        year: year_of_days(
            shown
                .now
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| i64::try_from(d.as_secs() / 86_400).unwrap_or(0)),
        ),
    };
    let props = &saved.props;
    let make = |id: &str, label: &str, empty: &str, show: &dyn Fn(&Value) -> Option<String>| {
        let (value, known) = match props.get(id) {
            None => ("Unknown".to_owned(), false),
            Some(Value::Null) => (empty.to_owned(), true),
            Some(value) => match show(value) {
                Some(text) if !text.is_empty() => (text, true),
                Some(_) => (empty.to_owned(), true),
                None => ("Unknown".to_owned(), false),
            },
        };
        let text_of = |key: &str| props.get(key).and_then(Value::as_str);
        let mark = match id {
            "status" => Some(Mark::status(text_of("statusCategory"))),
            // No priority has no dot: there is nothing to rank.
            "priority" if props.get(id) == Some(&Value::Null) => None,
            "priority" => Some(Mark::priority(text_of("priorityId"), &saved.priority_order)),
            "assignee" | "reporter" => Some(Mark::saved_person(props.get(id))),
            _ => None,
        };
        Property {
            mark,
            id: id.to_owned(),
            label: label.to_owned(),
            value,
            known,
        }
    };
    let plain = |value: &Value| value.as_str().map(str::to_owned);
    let stamp = |value: &Value| value.as_str().map(|at| readable_stamp(at, shown));
    let mut out = vec![
        make("type", "Type", "None", &plain),
        make("status", "Status", "None", &plain),
        make("priority", "Priority", "None", &plain),
        make("assignee", "Assignee", "Unassigned", &person_text),
        make("reporter", "Reporter", "None", &person_text),
        make("labels", "Labels", "None", &list_text),
        make("versions", "Fix versions", "None", &list_text),
        make("created", "Created", "None", &stamp),
        make("updated", "Updated", "None", &stamp),
        make("due", "Due", "None", &|v| day_text(v, &ctx)),
    ];
    // Shown only when the fetch asked for them: an unknown start date would be noise.
    if props.contains_key("start") {
        out.push(make("start", "Start", "None", &|v| day_text(v, &ctx)));
    }
    if props.contains_key("parent") {
        out.push(make("parent", "Parent", "None", &plain));
    }
    out
}

fn note(state: BodyState, text: &str) -> BodyView {
    BodyView {
        state,
        markdown: String::new(),
        note: Some(text.to_owned()),
    }
}

/// Converts one saved body. `empty` is the sentence for a body that Jira says is not there.
fn body(saved: &Body, what: &str, empty: &str) -> BodyView {
    match saved.kind {
        BodyKind::None => note(BodyState::Empty, empty),
        BodyKind::Unknown => note(BodyState::Unknown, &format!("The {what} is not known.")),
        BodyKind::Large => note(
            BodyState::Large,
            &format!("The {what} is too large to show here. Open the issue in Jira to read it."),
        ),
        BodyKind::Doc => {
            let Some(value) = saved
                .raw
                .as_deref()
                .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
            else {
                return note(
                    BodyState::Unknown,
                    &format!("The {what} could not be read."),
                );
            };
            let converted = adf_to_markdown(&value);
            let missing = converted.unsupported.then(|| {
                "Some content cannot be shown in proji. Open the issue in Jira to see all of it."
                    .to_owned()
            });
            if converted.text.trim().is_empty() {
                // An empty document says that there is nothing, unless something was left out.
                match missing {
                    Some(text) => note(BodyState::Empty, &text),
                    None => note(BodyState::Empty, empty),
                }
            } else {
                BodyView {
                    state: BodyState::Text,
                    markdown: converted.text,
                    note: missing,
                }
            }
        }
    }
}

/// The details of one issue, ready to draw. Converts every document: blocking.
pub fn build(saved: &SavedDetail, shown: &Shown) -> DetailsView {
    let comments: Vec<CommentView> = saved
        .comments
        .iter()
        .map(|comment| CommentView {
            id: comment.id.clone(),
            mark: Mark::person(comment.author_id.as_deref(), comment.author_name.as_deref()),
            author: comment
                .author_name
                .clone()
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| "Unknown person".to_owned()),
            date_text: comment
                .created
                .as_deref()
                .map_or_else(|| "Date unknown".to_owned(), |at| readable_stamp(at, shown)),
            body: body(&comment.body, "comment", "This comment has no text."),
        })
        .collect();
    DetailsView {
        issue_id: saved.issue_id.clone(),
        updated_text: format!("Updated at {}", readable_stamp(&saved.fetched_at, shown)),
        properties: properties(saved, shown),
        description: body(&saved.description, "description", "No description."),
        comments_title: if comments.is_empty() {
            "No comments".to_owned()
        } else {
            plural(comments.len(), "comment")
        },
        comments,
        pull_requests_title: match &saved.pull_requests {
            PullRequests::Read(pulls) if !pulls.is_empty() => {
                Some(plural(pulls.len(), "pull request"))
            }
            _ => None,
        },
        pull_requests: match &saved.pull_requests {
            PullRequests::Read(pulls) => pulls.iter().map(|pull| pull_view(pull, shown)).collect(),
            _ => Vec::new(),
        },
        pull_requests_note: matches!(saved.pull_requests, PullRequests::Unavailable)
            .then(|| "Pull requests could not be read from Jira.".to_owned()),
    }
}

/// One pull request, ready to draw.
fn pull_view(pull: &PullRequest, shown: &Shown) -> PullRequestView {
    let (state, state_text) = match pull.state {
        PullState::Open => (PullStateView::Open, "Open"),
        PullState::Draft => (PullStateView::Draft, "Draft"),
        PullState::Merged => (PullStateView::Merged, "Merged"),
        PullState::Declined => (PullStateView::Declined, "Declined"),
        PullState::Unknown => (PullStateView::Unknown, "Unknown"),
    };
    let place_text = [pull.repository.as_str(), pull.number.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let date_text = pull
        .updated
        .as_deref()
        .map(|at| format!("Updated {}", readable_stamp(at, shown)));
    PullRequestView {
        url: pull.url.clone(),
        screen_name: format!(
            "Pull request: {}. {state_text}. {place_text}. Opens on GitHub.",
            pull.title
        ),
        title: pull.title.clone(),
        state,
        state_text: state_text.to_owned(),
        place_text,
        date_text,
    }
}

/// The sentence of a read that found nothing.
pub fn not_saved_text() -> String {
    "The details of this issue are not saved yet.".to_owned()
}

/// What follows an outcome that keeps saved details: they stay on screen.
fn keeps(saved_at: Option<&str>, shown: &Shown) -> String {
    match saved_at {
        Some(at) => format!(
            " Showing the details saved at {}.",
            readable_stamp(at, shown)
        ),
        None => " The details are not saved yet.".to_owned(),
    }
}

/// Jira could not be reached.
pub fn offline_text(saved_at: Option<&str>, shown: &Shown) -> String {
    format!("Jira cannot be reached.{}", keeps(saved_at, shown))
}

/// The account may not see the issue, or it does not exist.
pub fn not_available_text(saved_at: Option<&str>, shown: &Shown) -> String {
    format!(
        "Jira does not show this issue to this account, or it no longer exists.{}",
        keeps(saved_at, shown)
    )
}

/// Jira asked proji to wait until `until` (a wall-clock time).
pub fn waiting_text(until: std::time::SystemTime, shown: &Shown) -> String {
    format!(
        "Jira asked proji to slow down. proji tries again at {}.",
        readable(until, shown.now, &shown.zone)
    )
}

/// Automatic updates are paused.
pub fn paused_text(why: &str, saved_at: Option<&str>, shown: &Shown) -> String {
    format!(
        "Automatic updates are paused: {why}. Use Sync now to try again.{}",
        keeps(saved_at, shown)
    )
}

/// No sync has finished yet.
pub fn no_account_text() -> String {
    "Details load after the first sync has finished.".to_owned()
}

/// The issue is not a saved issue.
pub fn issue_not_saved_text() -> String {
    "This issue is not saved here, and no saved issue links to it, so its details cannot be saved."
        .to_owned()
}

/// Jira sent a reply that proji does not understand.
pub fn bad_reply_text(saved_at: Option<&str>, shown: &Shown) -> String {
    format!(
        "Jira sent details that proji does not understand. Nothing was saved.{}",
        keeps(saved_at, shown)
    )
}

/// Jira answered with an error status.
pub fn status_text(status: u16, saved_at: Option<&str>, shown: &Shown) -> String {
    format!(
        "Jira answered with the error {status}. Nothing was saved.{}",
        keeps(saved_at, shown)
    )
}

/// The details could not be saved to the database.
pub fn save_failed_text(saved_at: Option<&str>, shown: &Shown) -> String {
    format!(
        "The details could not be saved. Nothing was changed.{}",
        keeps(saved_at, shown)
    )
}

#[cfg(test)]
mod tests;
