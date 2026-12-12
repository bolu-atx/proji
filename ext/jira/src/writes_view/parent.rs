//! What TSX gets for the parent picker (story 8.12): the rows and the words. Rust decides which
//! issues can be a parent and in which order; TSX draws them.

use nsh_core::prelude::*;

/// One row of the parent picker: an issue that can be the parent, or "No parent".
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct ParentRow {
    /// The issue ID of the parent. `None` for the row that clears the parent.
    pub parent_id: Option<String>,
    /// The key of the parent, or `No parent`.
    pub key: String,
    /// The title of the parent, if known.
    pub summary: Option<String>,
    /// True if the issue shows this parent now (also with an open change): choosing it changes
    /// nothing.
    pub current: bool,
    /// What choosing the row does, for screen readers.
    pub screen_name: String,
}

/// The parents to choose from, for one issue and one search. It needs no network.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct ParentChoices {
    /// The issue.
    pub issue_id: String,
    /// The search text.
    pub query: String,
    /// The rows in the order to draw them: "No parent" first when the issue has a parent, then the
    /// saved issues one level above it that match, by key.
    pub rows: Vec<ParentRow>,
    /// True if more issues match than the rows show.
    pub more: bool,
    /// Why this issue cannot get another parent here (a subtask, a level that is not known), in
    /// words. Then there are no rows, and reading again does not help.
    pub blocked: Option<String>,
    /// Why the saved issues could not be read, in words.
    pub text: Option<String>,
}

/// The ready words about parents. `say` has them too.
pub mod words {
    use crate::pending::Words;

    /// A check found the parent as the change asked for. That does not prove who made it so.
    pub fn parent_check_done() -> Words {
        Words {
            title: "Jira shows what you asked for",
            what_to_do: "The check read the parent of the issue. It cannot tell who changed it.",
            screen_name: "Jira shows what you asked for",
        }
    }

    /// The issue is a subtask: Jira's edit does not move it.
    pub fn parent_subtask() -> Words {
        Words {
            title: "A subtask keeps its parent here",
            what_to_do: "Jira moves a subtask to another parent only with its Move screen. Open the issue in Jira to move it. Nothing was sent.",
            screen_name: "A subtask keeps its parent here",
        }
    }

    /// The level of the issue type is not known, so no parent level is known either.
    pub fn parent_level_unknown() -> Words {
        Words {
            title: "The level of this issue is not known",
            what_to_do: "Jira did not say where this issue type is in the hierarchy, so proji cannot tell which issues can be its parent. Open the issue in Jira to change it. Nothing was sent.",
            screen_name: "The level of this issue is not known",
        }
    }

    /// The chosen issue is not a saved issue one level above, or it is the issue or below it.
    pub fn parent_not_allowed() -> Words {
        Words {
            title: "This issue cannot be the parent",
            what_to_do: "A parent must be a saved issue one level above this one, and not the issue itself or an issue below it. Nothing was sent.",
            screen_name: "This issue cannot be the parent",
        }
    }

    /// The issue is not saved here.
    pub fn parent_issue_unknown() -> Words {
        Words {
            title: "This issue is not saved here",
            what_to_do: "Sync, then try again. Nothing was sent.",
            screen_name: "This issue is not saved here",
        }
    }
}
