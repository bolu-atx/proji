//! What TSX gets about boards (story 7.1): the answers of `setBoardWanted` and `refreshBoard`, and
//! the words in the board reads. Rust writes every sentence that depends on data: states, ages,
//! reasons, limits and local times. TSX adds no logic. Times in the data stay UTC; the words use
//! this Mac's time zone (`Shown`). The sentences never hold a token, an email, a URL or a reply.

use nsh_core::prelude::*;

use crate::store::boards::BoardState;
use crate::store::boards::read::{BoardRaw, BoardSummary, BoardsRead, ListState, SprintRaw};
use crate::sync::boards::{CLOSED_SPRINTS, MAX_BOARD_ISSUES, MAX_OPEN_SPRINTS, MAX_WANTED};
use crate::sync::clock::{Shown, readable_stamp};

/// What a request to want or not want a board did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum WantedOutcome {
    /// The choice is saved.
    Set,
    /// No saved board has this ID.
    NoSuchBoard,
    /// The board type is not supported, so it cannot be wanted.
    Unsupported,
    /// The most wanted boards is reached.
    TooMany,
}

/// The answer to `setBoardWanted`.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct WantedResult {
    /// The board.
    pub board: u32,
    /// What happened.
    pub outcome: WantedOutcome,
    /// One ready sentence for a refusal. `None` if the choice is saved.
    pub text: Option<String>,
}

/// What a request to refresh a board did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum BoardRefreshOutcome {
    /// The board is read now.
    Started,
    /// Another sync or board read runs, or Jira asked proji to wait: the board is read after it.
    Queued,
    /// The board is not saved, not wanted, or not supported: nothing is read.
    NotWanted,
    /// The app is closing.
    Stopped,
}

/// The answer to `refreshBoard`. The result of the read comes later: read the board again when the
/// status changes.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct BoardRefresh {
    /// The board.
    pub board: u32,
    /// What happened.
    pub outcome: BoardRefreshOutcome,
    /// One ready sentence if nothing is read, or the read waits.
    pub text: Option<String>,
}

/// The sentence for a refusal to want a board.
pub fn wanted_text(outcome: WantedOutcome) -> Option<String> {
    match outcome {
        WantedOutcome::Set => None,
        WantedOutcome::NoSuchBoard => {
            Some("proji has no saved board with this ID. Sync, then try again.".to_owned())
        }
        WantedOutcome::Unsupported => Some(
            "This board type is not supported yet, so proji cannot sync it. Only scrum boards are synced."
                .to_owned(),
        ),
        WantedOutcome::TooMany => Some(format!(
            "At most {MAX_WANTED} boards are synced at once. Stop syncing one board first."
        )),
    }
}

/// The sentence for a refresh that reads nothing, or waits.
pub fn refresh_text(outcome: BoardRefreshOutcome) -> Option<String> {
    match outcome {
        BoardRefreshOutcome::Started => None,
        BoardRefreshOutcome::Queued => {
            Some("The board is read after the running sync, or after Jira's wait ends.".to_owned())
        }
        BoardRefreshOutcome::NotWanted => Some(
            "This board is not saved, not wanted, or not a scrum board, so proji did not read it."
                .to_owned(),
        ),
        BoardRefreshOutcome::Stopped => Some("proji is closing.".to_owned()),
    }
}

fn reason(code: &str) -> String {
    match code {
        "offline" => "Jira could not be reached".to_owned(),
        "status" => "Jira answered with an error".to_owned(),
        "reply" => "Jira sent a reply that proji does not understand".to_owned(),
        "moved" => "the board kept changing while proji read it".to_owned(),
        "contradiction" => "the lists of the board contradicted each other".to_owned(),
        "no_sprints" => {
            "Jira did not accept the request for sprints, so this board may not use them".to_owned()
        }
        "too_big" => {
            format!("the board is bigger than proji reads ({MAX_BOARD_ISSUES} issues on its lists)")
        }
        "too_many_sprints" => format!(
            "the board has more than {MAX_OPEN_SPRINTS} active and future sprints, which is more than proji reads"
        ),
        _ => "the read failed".to_owned(),
    }
}

/// The age of the saved data, as words.
fn data_age(summary: &BoardSummary, shown: &Shown) -> String {
    match &summary.synced_at {
        Some(at) => format!("Saved data from {} is kept.", readable_stamp(at, shown)),
        None => "No data is saved for this board yet.".to_owned(),
    }
}

/// The sentence for one board, or `None` if there is nothing to add.
pub fn board_text(summary: &BoardSummary, shown: &Shown) -> Option<String> {
    let gone = if summary.not_listed {
        " Jira no longer lists this board."
    } else {
        ""
    };
    match summary.state {
        BoardState::Unsupported => {
            return Some(format!(
                "This is a {} board. proji supports only boards with sprints for now.",
                summary.kind
            ));
        }
        BoardState::NotPermitted => {
            return Some(format!(
                "Jira refused access to this board (403). The account may not have a Jira Software licence.{gone} {}",
                data_age(summary, shown)
            ));
        }
        BoardState::NotAvailable => {
            return Some(format!(
                "Jira says this board is not available (404). It may be hidden or deleted, or Jira Software may be off.{gone} {}",
                data_age(summary, shown)
            ));
        }
        BoardState::Unknown | BoardState::Ready => {}
    }
    if summary.not_listed {
        return Some(format!(
            "Jira no longer lists this board. {}",
            data_age(summary, shown)
        ));
    }
    if let (Some(code), Some(at)) = (&summary.problem, &summary.problem_at) {
        return Some(format!(
            "The last try at {} failed: {}. {}",
            readable_stamp(at, shown),
            reason(code),
            data_age(summary, shown)
        ));
    }
    match (&summary.synced_at, summary.wanted) {
        (Some(at), _) => Some(format!("Synced at {}.", readable_stamp(at, shown))),
        (None, true) => Some("Waiting for the first sync of this board.".to_owned()),
        (None, false) => None,
    }
}

/// The sentence for a project's list of boards, if there is something to say.
pub fn list_text(state: ListState, listed_at: Option<&str>, shown: &Shown) -> Option<String> {
    let kept = listed_at.map_or_else(
        || "No boards were saved from it.".to_owned(),
        |at| {
            format!(
                "The boards saved on {} are kept.",
                readable_stamp(at, shown)
            )
        },
    );
    match state {
        ListState::Unknown => Some("The boards of this project were not read yet.".to_owned()),
        ListState::Listed => None,
        ListState::NotPermitted => Some(format!(
            "Jira refused the list of boards (403). The account may not have a Jira Software licence. {kept}"
        )),
        ListState::NotAvailable => Some(format!(
            "Jira says the boards of this project are not available (404). Jira Software may be off. {kept}"
        )),
        ListState::Failed => Some(format!("The last read of the boards failed. {kept}")),
    }
}

/// Writes the words of a project's board list.
pub fn describe_list(read: &mut BoardsRead, shown: &Shown) {
    read.list_text = list_text(read.list_state, read.listed_at.as_deref(), shown);
    for board in &mut read.boards {
        board.text = board_text(board, shown);
    }
}

fn dates(sprint: &SprintRaw) -> String {
    match (&sprint.start_text, &sprint.end_text, &sprint.complete_text) {
        (None, None, None) => "This sprint has no dates.".to_owned(),
        (start, end, complete) => {
            let mut parts: Vec<String> = Vec::new();
            if let Some(start) = start {
                parts.push(format!("starts {start}"));
            }
            if let Some(end) = end {
                parts.push(format!("ends {end}"));
            }
            if let Some(complete) = complete {
                parts.push(format!("completed {complete}"));
            }
            let text = parts.join(", ");
            let mut chars = text.chars();
            let first = chars.next().map(|c| c.to_uppercase().to_string());
            format!("{}{}.", first.unwrap_or_default(), chars.as_str())
        }
    }
}

/// Writes the words of a board's raw structure.
pub fn describe_raw(raw: &mut BoardRaw, shown: &Shown) {
    if let Some(board) = &mut raw.board {
        board.text = board_text(board, shown);
    }
    raw.closed_text = raw.closed_more.then(|| {
        format!(
            "Only the newest {CLOSED_SPRINTS} closed sprints are synced. Older ones are not shown."
        )
    });
    for sprint in &mut raw.sprints {
        let at = |stamp: &Option<String>| stamp.as_ref().map(|stamp| readable_stamp(stamp, shown));
        sprint.start_text = at(&sprint.start);
        sprint.end_text = at(&sprint.end);
        sprint.complete_text = at(&sprint.complete);
        sprint.dates_text = dates(sprint);
    }
    let saved: std::collections::HashSet<&str> =
        raw.issues.iter().map(|issue| issue.id.as_str()).collect();
    for list in &mut raw.lists {
        for member in &mut list.members {
            member.text = if member.unavailable {
                Some(
                    "Jira says this issue is not available. Its place stays until the board syncs again."
                        .to_owned(),
                )
            } else if !saved.contains(member.issue_id.as_str()) {
                Some("This issue is not saved. Sync the board again.".to_owned())
            } else {
                None
            };
        }
    }
}
