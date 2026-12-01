//! What TSX gets about changes to Jira (stories 8.1 to 8.3): ready words, ready rows, screen reader
//! names. TSX draws it. No sentence here holds Jira's reply, comment text, a name, an email or a
//! token. Written, not run.

use nsh_core::prelude::*;

use crate::pending::{PendingState, Words};
use crate::store::outbox::Message;

/// How a change request ended, for the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum AnswerKind {
    /// It is saved and waits for its turn (story 8.10). Nothing was sent yet.
    Queued,
    /// The change was made.
    Done,
    /// Jira clearly said no. Nothing changed.
    Rejected,
    /// Nothing was sent (not allowed, held, bad input, could not be saved).
    NotSent,
    /// It was sent, and it is not known whether Jira made it.
    Unclear,
    /// Nothing was sent. The person must confirm first (`title` and `whatToDo` say what).
    NeedsConfirmation,
    /// A check showed that Jira did not make the change.
    NotMade,
    /// The change was closed with its result not known.
    Closed,
}

/// Which yes a `needsConfirmation` answer needs. TSX never compares words: this field says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum QuestionKind {
    /// The comment cannot be checked later: posting again needs that accepted.
    Unchecked,
    /// An earlier post of the same comment is unclear: posting again needs that warning accepted.
    Repost,
    /// Closing an unclear change without a check needs its warning accepted.
    Close,
}

/// The answer to a request to change something.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct WriteAnswer {
    /// How it ended.
    pub kind: AnswerKind,
    /// The one question this answer asks, if any. Set only with `needsConfirmation`, and only where
    /// that exact question is needed: every other answer has `None`.
    pub question: Option<QuestionKind>,
    /// The local ID of the change, if one was saved. Use it to check or close the change.
    pub local_id: Option<String>,
    /// The issue it was for.
    pub issue_id: String,
    /// A short title.
    pub title: String,
    /// What to do next.
    pub what_to_do: String,
    /// The name for screen readers.
    pub screen_name: String,
    /// True if changes to Jira are not available at all here (a real site, or no usable outbox).
    pub unavailable: bool,
}

/// Which field a change writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum FieldView {
    /// A status change.
    Status,
    /// An assignee change.
    Assignee,
    /// A comment.
    Comment,
    /// A move or rank.
    Move,
    /// One label added or removed.
    Labels,
}

/// What a change has come to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum StateView {
    /// Waits for its turn. It can still be cancelled.
    Queued,
    /// Written down, not sent yet.
    Saved,
    /// Sent, waiting for the answer.
    Sending,
    /// Not known whether Jira made it.
    Unclear,
    /// Made.
    Done,
    /// Jira said no.
    Rejected,
    /// Nothing was sent.
    NotSent,
    /// Checked later: Jira did not make it.
    NotMade,
    /// Closed with the result not known.
    ClosedUnknown,
    /// A move whose issues ended differently.
    Partial,
    /// A saved row that this version cannot read. It is kept and never sent.
    Unreadable,
}

/// A message that stays until a person dismisses it.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct MessageView {
    /// A short title.
    pub title: String,
    /// What to do next.
    pub what_to_do: String,
    /// The name for screen readers.
    pub screen_name: String,
}

impl From<&Message> for MessageView {
    fn from(message: &Message) -> Self {
        Self {
            title: message.title.clone(),
            what_to_do: message.what_to_do.clone(),
            screen_name: message.screen_name.clone(),
        }
    }
}

/// One change, ready to draw.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct ChangeInfo {
    /// The local ID.
    pub local_id: String,
    /// The issue.
    pub issue_id: String,
    /// The field.
    pub field: FieldView,
    /// The state.
    pub state: StateView,
    /// The state in words: `Pending: waiting for Jira`, `Unclear: ...`. Words, not only color.
    pub state_text: String,
    /// The name for screen readers.
    pub screen_name: String,
    /// What the change asks for, as a name (the new status or person). `None` for a comment.
    pub shown_text: Option<String>,
    /// The message of a change that did not work, if not dismissed.
    pub message: Option<MessageView>,
    /// True if a person may ask for a check now (the change is unclear).
    pub can_check: bool,
    /// True if a person may close the change after a warning (the change is unclear).
    pub can_close: bool,
    /// True if a person may cancel the change (it is queued).
    pub can_cancel: bool,
}

/// The changes of one issue, or all open ones.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct ChangesRead {
    /// The issue, or `None` for all open changes.
    pub issue_id: Option<String>,
    /// The changes, oldest first.
    pub changes: Vec<ChangeInfo>,
    /// Why changes cannot be read, in words, if so. Reading issues still works.
    pub problem: Option<String>,
}

/// One change of status that the issue may take.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct AllowedChangeRow {
    /// The change ID.
    pub id: String,
    /// The change name.
    pub name: String,
    /// The status it leads to.
    pub to_id: String,
    /// The name of that status.
    pub to_name: String,
    /// Its category key, if known.
    pub to_category: Option<String>,
    /// True if proji can make this change.
    pub can_choose: bool,
    /// True if it can only be done in Jira.
    pub open_in_jira: bool,
    /// Why it cannot be chosen, in words.
    pub reason: Option<String>,
}

/// The changes of status an issue may take, read just now.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct AllowedChanges {
    /// The issue.
    pub issue_id: String,
    /// The number of this list. Send it back with the choice.
    pub list: u32,
    /// The status ID that this read shows, if known.
    pub current_status_id: Option<String>,
    /// The changes.
    pub changes: Vec<AllowedChangeRow>,
    /// Why the list could not be read, or why nothing can be chosen, in words.
    pub text: Option<String>,
}

/// One person who may take the issue.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct PersonRow {
    /// The account ID.
    pub account_id: String,
    /// The name to draw. Two people with the same name get a short mark from their account IDs.
    pub label: String,
    /// The name for screen readers.
    pub screen_name: String,
    /// False for a person who is not active.
    pub selectable: bool,
    /// True if another person on this page has the same display name.
    pub same_name: bool,
}

/// One page of people who can take an issue.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct PeoplePage {
    /// The issue.
    pub issue_id: String,
    /// The query text.
    pub query: String,
    /// Where this page starts.
    pub start_at: u32,
    /// The people. Empty when `stale` is true.
    pub people: Vec<PersonRow>,
    /// True if another page may follow.
    pub has_more: bool,
    /// Where the next page starts.
    pub next_start: u32,
    /// True if a newer search began: this answer is dropped.
    pub stale: bool,
    /// Why the search failed, in words.
    pub text: Option<String>,
}

/// One label that can be chosen for an issue.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct LabelRow {
    /// The label.
    pub label: String,
    /// True if the issue shows it now: choosing the row removes it.
    pub on: bool,
    /// True for the typed text as a label that no saved issue has.
    pub new: bool,
    /// The words at the end of the row: `Add`, `Remove` or `Add as a new label`.
    pub action: String,
    /// What choosing the row does, for screen readers.
    pub screen_name: String,
}

/// The labels to choose from, for one issue and one search. It needs no network.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct LabelChoices {
    /// The issue.
    pub issue_id: String,
    /// The search text.
    pub query: String,
    /// The rows, in the order to draw them. With no search text: the issue's labels, then the
    /// others. With text: an exact match, the labels to add, the new label, then the issue's
    /// other labels that match, so that Return never removes a label that was only partly typed.
    pub rows: Vec<LabelRow>,
    /// True if more labels match than the rows show.
    pub more: bool,
    /// Why the typed text cannot be a new label, in words.
    pub new_problem: Option<String>,
    /// Why the labels could not be read, in words.
    pub text: Option<String>,
}

/// A saved draft.
#[derive(Clone, PartialEq, Eq, JsObject)]
pub struct DraftRead {
    /// The issue.
    pub issue_id: String,
    /// The text, or empty.
    pub text: String,
    /// The edit number of the text.
    pub edit_no: u32,
    /// Why the draft could not be read, in words.
    pub problem: Option<String>,
}

/// Never prints the draft's text.
impl std::fmt::Debug for DraftRead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DraftRead")
            .field("issue_id", &self.issue_id)
            .field("edit_no", &self.edit_no)
            .field("problem", &self.problem)
            .finish_non_exhaustive()
    }
}

/// What a save of a draft did.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct DraftSaved {
    /// The issue.
    pub issue_id: String,
    /// True if the text is saved.
    pub saved: bool,
    /// The edit number that is saved now.
    pub edit_no: u32,
    /// True if a newer edit was saved already.
    pub stale: bool,
    /// True if the text is over the limit.
    pub too_long: bool,
    /// The words for a problem, if any.
    pub text: Option<String>,
}

/// Whether changes to Jira can be made here. A screen says so before a person types a comment.
/// It decides nothing about sending: the checks before every request are in the write engine.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct ChangesAvailable {
    /// True for a local test server, or a real site with a permission, with a usable outbox.
    pub available: bool,
    /// When not available: why, in words. `None` when available.
    pub text: Option<String>,
    /// While changes go to a real site (story 8.6): which site and project, for each change menu.
    pub note: Option<String>,
    /// The same in short, for the title bar.
    pub badge: Option<String>,
}

/// The changes were updated: read them again.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct ChangesEvent {
    /// A number that grows with each update.
    pub revision: u32,
}

/// The sentence for a state, in words.
pub fn state_text(state: StateView) -> &'static str {
    match state {
        StateView::Queued => "Pending: waiting for its turn",
        StateView::Saved => "Pending: waiting to be sent to Jira",
        StateView::Sending => "Pending: sent, waiting for Jira",
        StateView::Unclear => "Unclear: not known whether Jira made this change",
        StateView::Done => "Done",
        StateView::Rejected => "Jira said no. Nothing changed",
        StateView::NotSent => "Not sent. Nothing changed",
        StateView::NotMade => "Checked: Jira did not make this change",
        StateView::ClosedUnknown => "Closed: the result was never known",
        StateView::Partial => "Some issues changed and some did not",
        StateView::Unreadable => "This saved change cannot be read. It is kept and never sent",
    }
}

/// The view state of a core state.
pub fn state_view(state: PendingState) -> StateView {
    match state {
        PendingState::Queued => StateView::Queued,
        PendingState::Saved => StateView::Saved,
        PendingState::Sending => StateView::Sending,
        PendingState::Unclear => StateView::Unclear,
        PendingState::Done => StateView::Done,
        PendingState::Rejected => StateView::Rejected,
        PendingState::NotSent => StateView::NotSent,
        PendingState::NotMade => StateView::NotMade,
        PendingState::ClosedUnknown => StateView::ClosedUnknown,
        PendingState::Partial => StateView::Partial,
    }
}

/// The ready words for things that only this module says.
pub mod say {
    use super::Words;
    use crate::permission::Refusal;
    use crate::writes::labels::LabelProblem;

    /// Changes to a real site are not possible.
    pub fn live_unavailable() -> Words {
        Words {
            title: "Changes to Jira are not available yet",
            what_to_do: "proji does not change issues on a real Jira site unless you allow it in Settings. Open the issue in Jira to change it.",
            screen_name: "Changes to Jira are not available yet",
        }
    }

    /// The permission for changes on this site cannot be read.
    pub fn permission_unreadable() -> Words {
        Words {
            title: "The permission for changes cannot be read",
            what_to_do: "Nothing was sent. Turn changes on again in Settings.",
            screen_name: "The permission for changes cannot be read",
        }
    }

    /// A move or a rank on a real site.
    pub fn moves_real() -> Words {
        Words {
            title: "This move cannot be sent to Jira",
            what_to_do: "On a real site, proji moves at most 50 issues at a time between sprints and the backlog. It never reorders issues there. Nothing was sent. Choose fewer issues, or use Jira.",
            screen_name: "This move cannot be sent to Jira",
        }
    }

    /// Some issues of a move are seen in their new place, and some are not known.
    pub fn moves_partly_confirmed() -> Words {
        Words {
            title: "Not every issue is confirmed",
            what_to_do: "proji could not see every issue in its new place. Check the change before trying again.",
            screen_name: "Not every issue is confirmed",
        }
    }

    /// Some issues of a move are done, and the others are known not to have moved.
    pub fn moves_mixed() -> Words {
        Words {
            title: "Some issues did not move",
            what_to_do: "The result of each issue is known. Refresh the board to see where each one is.",
            screen_name: "Some issues did not move",
        }
    }

    /// Why a change may not go to a real site.
    pub fn real_refused(refusal: Refusal) -> Words {
        let words = |title: &'static str, what_to_do: &'static str| Words {
            title,
            what_to_do,
            screen_name: title,
        };
        match refusal {
            Refusal::NoPermission => words(
                "Changes are not allowed on this site",
                "Nothing was sent. To allow changes, open Settings. Or open the issue in Jira.",
            ),
            Refusal::OtherSite => words(
                "Changes are allowed on another site",
                "Nothing was sent. Check the permission in Settings.",
            ),
            Refusal::AccountUnknown => words(
                "Jira did not say who is signed in",
                "Nothing was sent. Try again.",
            ),
            Refusal::OtherAccount => words(
                "Changes are allowed for another account",
                "Nothing was sent. Check the permission in Settings.",
            ),
            Refusal::ProjectUnknown => words(
                "The issue's project is not known",
                "Nothing was sent. Sync and try again, or open the issue in Jira.",
            ),
            Refusal::OtherProject => words(
                "Changes are not allowed in this project",
                "Nothing was sent. Settings says which project can change. Open the issue in Jira.",
            ),
            Refusal::NotAllowed => words(
                "This change is not allowed",
                "Nothing was sent. Settings says which changes are allowed.",
            ),
            Refusal::Held => words(
                "Sync is holding requests",
                "Nothing was sent. Wait until the hold ends, then try again.",
            ),
            Refusal::Changed => words("The settings changed", "Nothing was sent. Try again."),
            Refusal::BoardUnknown => words(
                "Jira did not give all of the board",
                "Nothing was sent. Try again, or move the issue in Jira.",
            ),
            Refusal::NotThere => words(
                "An issue is not where you saw it",
                "Nothing was sent. Refresh the board, then try again.",
            ),
            Refusal::BadTarget => words(
                "This sprint is not open on this board",
                "Nothing was sent. Refresh the board, then choose an active or future sprint.",
            ),
            Refusal::NotReal | Refusal::BadIssue => words(
                "This change cannot be sent",
                "Nothing was sent. Open the issue in Jira.",
            ),
        }
    }

    /// The outbox file cannot be used.
    pub fn outbox_unavailable() -> Words {
        Words {
            title: "Changes are not available",
            what_to_do: "The file that keeps your changes cannot be used. Reading issues still works. The file was left as it is.",
            screen_name: "Changes are not available",
        }
    }

    /// The change is in the queue.
    pub fn queued() -> Words {
        Words {
            title: "Saved. It will be sent soon",
            what_to_do: "You can keep working. Until it is sent, you can cancel it.",
            screen_name: "Saved. It will be sent soon",
        }
    }

    /// A person cancelled a queued change.
    pub fn queue_cancelled() -> Words {
        Words {
            title: "Cancelled",
            what_to_do: "Nothing was sent.",
            screen_name: "Cancelled",
        }
    }

    /// The change is not queued any more.
    pub fn too_late_to_cancel() -> Words {
        Words {
            title: "It is too late to cancel",
            what_to_do: "This change is not waiting any more. Read the changes to see its result.",
            screen_name: "It is too late to cancel",
        }
    }

    /// The cancel could not be saved.
    pub fn cancel_failed() -> Words {
        Words {
            title: "The change could not be cancelled",
            what_to_do: "It may still be sent. Try to cancel it again.",
            screen_name: "The change could not be cancelled",
        }
    }

    /// A queued change waited too long.
    pub fn queue_too_old() -> Words {
        Words {
            title: "It waited too long",
            what_to_do: "It could not be sent within 10 minutes, so nothing was sent. Look at the issue, then try again.",
            screen_name: "It waited too long",
        }
    }

    /// The clocks cannot prove how long a queued change waited.
    pub fn queue_clock() -> Words {
        Words {
            title: "The clock of this Mac changed",
            what_to_do: "proji cannot tell how long this change waited, so nothing was sent. Try again.",
            screen_name: "The clock of this Mac changed",
        }
    }

    /// The settings, the token or the permission changed after the change was queued.
    pub fn queue_changed() -> Words {
        Words {
            title: "The settings or permission changed",
            what_to_do: "This change was made before that, so nothing was sent. Try again.",
            screen_name: "The settings or permission changed",
        }
    }

    /// The sign-in is paused.
    pub fn queue_paused() -> Words {
        Words {
            title: "Sync is paused",
            what_to_do: "Nothing was sent. Fix the sign-in, sync once, then try again.",
            screen_name: "Sync is paused",
        }
    }

    /// The session closed first.
    pub fn queue_closed() -> Words {
        Words {
            title: "proji closed before this was sent",
            what_to_do: "Nothing was sent. Make the change again if you still need it.",
            screen_name: "proji closed before this was sent",
        }
    }

    /// The owner of a queued change is gone.
    pub fn queue_abandoned() -> Words {
        Words {
            title: "proji stopped before this was sent",
            what_to_do: "Nothing was sent. Make the change again if you still need it.",
            screen_name: "proji stopped before this was sent",
        }
    }

    /// A claimed change was stopped before its request.
    pub fn queue_stopped() -> Words {
        Words {
            title: "It was stopped before it was sent",
            what_to_do: "Nothing was sent. Make the change again if you still need it.",
            screen_name: "It was stopped before it was sent",
        }
    }

    /// Jira shows another value than the change was based on.
    pub fn value_changed() -> Words {
        Words {
            title: "The issue changed in Jira",
            what_to_do: "Someone changed it after you last saw it, so nothing was sent. Look at it, then try again.",
            screen_name: "The issue changed in Jira",
        }
    }

    /// The saved files cannot be checked.
    pub fn settings_unknown() -> Words {
        Words {
            title: "The settings cannot be checked",
            what_to_do: "Nothing was sent. Check the settings, then try again.",
            screen_name: "The settings cannot be checked",
        }
    }

    /// Another window or process sends a change.
    pub fn busy() -> Words {
        Words {
            title: "Another change is being sent",
            what_to_do: "Wait a moment, then try again. Nothing was sent.",
            screen_name: "Another change is being sent",
        }
    }

    /// No account is known yet.
    pub fn no_account() -> Words {
        Words {
            title: "No account is saved yet",
            what_to_do: "Sync the issues once, then try again. Nothing was sent.",
            screen_name: "No account saved",
        }
    }

    /// The change could not be saved, so nothing went out.
    pub fn save_failed() -> Words {
        Words {
            title: "The change could not be saved",
            what_to_do: "Nothing was sent. Try again.",
            screen_name: "Change not saved",
        }
    }

    /// The request ended and its result could not be saved.
    pub fn result_not_saved() -> Words {
        Words {
            title: "Not known whether the change was made",
            what_to_do: "The change was sent, but its result could not be saved. Check the issue in Jira before trying again. proji will not send it again.",
            screen_name: "Result not saved, not known whether made",
        }
    }

    /// The gate closed just before the request.
    pub fn gate_closed() -> Words {
        Words {
            title: "Sync is holding requests",
            what_to_do: "Nothing was sent. Wait until the hold ends, then try again.",
            screen_name: "Requests are on hold",
        }
    }

    /// The list of changes is too old, or has another number.
    pub fn list_old() -> Words {
        Words {
            title: "The list of changes is out of date",
            what_to_do: "Open the list again and choose again. Nothing was sent.",
            screen_name: "List out of date",
        }
    }

    /// The chosen change is not in the list, or cannot be done by proji.
    pub fn open_in_jira() -> Words {
        Words {
            title: "Open the issue in Jira",
            what_to_do: "This change needs more fields, is not available now, or is not clear. proji cannot make it. Nothing was sent.",
            screen_name: "Open the issue in Jira",
        }
    }

    /// The old value is not known.
    pub fn old_unknown() -> Words {
        Words {
            title: "The current value is not known",
            what_to_do: "proji could not read the issue just now, so it sent nothing. A change whose result cannot be checked is never sent. Try again.",
            screen_name: "Current value not known",
        }
    }

    /// The new value equals the old one.
    pub fn nothing_to_change() -> Words {
        Words {
            title: "Nothing to change",
            what_to_do: "The issue already has this value. Nothing was sent.",
            screen_name: "Nothing to change",
        }
    }

    /// The person cannot be chosen.
    pub fn person_not_allowed() -> Words {
        Words {
            title: "This person cannot be chosen",
            what_to_do: "Search again and choose an active person from the list. Nothing was sent.",
            screen_name: "Person cannot be chosen",
        }
    }

    /// A newer draft is saved (by another window or another copy of the app).
    pub fn draft_stale() -> Words {
        Words {
            title: "A newer draft is saved",
            what_to_do: "Another window saved a newer text of this comment. Read it, or keep this text instead. Nothing was posted.",
            screen_name: "A newer draft is saved",
        }
    }

    /// The draft is empty or too long.
    pub fn draft_unusable() -> Words {
        Words {
            title: "The comment cannot be posted",
            what_to_do: "Write some text, and keep it under 30,000 characters. Nothing was sent.",
            screen_name: "Comment cannot be posted",
        }
    }

    /// The draft was posted, deleted or edited after the post began.
    pub fn draft_changed() -> Words {
        Words {
            title: "The draft changed",
            what_to_do: "The draft was posted or edited in the meantime. Look at the comments and the draft before you post again. Nothing was sent.",
            screen_name: "Draft changed, not posted",
        }
    }

    /// The comment list could not be read before posting.
    pub fn comments_unchecked() -> Words {
        Words {
            title: "proji cannot check this comment later",
            what_to_do: "The comments of this issue could not be read. If you post and the answer is lost, proji cannot prove whether the comment was posted. Post anyway only if you accept that. Nothing was sent.",
            screen_name: "Cannot check this comment later, confirm to post",
        }
    }

    /// The people search or a read failed.
    pub fn read_failed() -> Words {
        Words {
            title: "Jira could not be read",
            what_to_do: "Check the connection and try again. Nothing was sent.",
            screen_name: "Jira could not be read",
        }
    }

    /// No such change.
    pub fn no_such_change() -> Words {
        Words {
            title: "This change is not open",
            what_to_do: "Read the changes again.",
            screen_name: "Change not open",
        }
    }

    /// A check proved nothing.
    pub fn check_proved_nothing() -> Words {
        Words {
            title: "Still not known",
            what_to_do: "The check could not tell. Look at the issue in Jira, or close this change.",
            screen_name: "Check proved nothing",
        }
    }

    /// A check found the label as the change asked for. That does not prove who made it so.
    pub fn label_check_done() -> Words {
        Words {
            title: "Jira shows what you asked for",
            what_to_do: "The check read the labels of the issue. It cannot tell who changed them.",
            screen_name: "Jira shows what you asked for",
        }
    }

    /// The typed text cannot be a label.
    pub fn label_not_allowed(problem: LabelProblem) -> Words {
        let what_to_do = match problem {
            LabelProblem::Empty => "A label needs some text. Nothing was sent.",
            LabelProblem::Space => {
                "Jira labels cannot have spaces. Use - or _ instead. Nothing was sent."
            }
            LabelProblem::Control => {
                "The label has a character that cannot be seen. Type it again. Nothing was sent."
            }
            LabelProblem::TooLong => "A label can have at most 255 characters. Nothing was sent.",
        };
        Words {
            title: "This label cannot be used",
            what_to_do,
            screen_name: "Label cannot be used",
        }
    }

    /// A check proved the change was made.
    pub fn check_done() -> Words {
        Words {
            title: "The change was made",
            what_to_do: "The check found the change in Jira.",
            screen_name: "Change was made",
        }
    }
}
