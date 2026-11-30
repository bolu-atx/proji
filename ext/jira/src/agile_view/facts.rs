//! What the details pane and the keys know about one issue of a board: its key, title, status and
//! dates, and where the copy comes from. They come from the BEST saved copy (a normal issue, then a
//! context issue, then a board-only one), so a board never shows another copy than the other views.
//!
//! An issue that only the board holds has no saved details. The pane then shows this data and a
//! sentence that says so (the details rule is not changed: nothing is fetched for it).

use std::collections::HashMap;

use crate::agile::assemble::rank;
use crate::agile_view::wire::IssueFacts;
use crate::issue::unknown;
use crate::store::boards::read::{BoardIssueRaw, IssueSource};
use crate::views::text::{Ctx, date, status_kind};

/// What a board-only issue says about itself.
pub const BOARD_ONLY: &str = "Only the board has this issue. Its details are not saved, so only what the board data holds shows here.";

/// The saved copies of the issues of one board read.
#[derive(Debug, Clone, Default)]
pub struct Copies {
    issues: Vec<BoardIssueRaw>,
    by_id: HashMap<String, usize>,
}

impl Copies {
    /// Keeps the best copy of each issue.
    pub fn new(raw: &[BoardIssueRaw]) -> Copies {
        let mut issues: Vec<BoardIssueRaw> = Vec::new();
        let mut by_id: HashMap<String, usize> = HashMap::new();
        for issue in raw {
            match by_id.get(&issue.id) {
                Some(&at) if rank(issues[at].source) <= rank(issue.source) => {}
                Some(&at) => issues[at] = issue.clone(),
                None => {
                    by_id.insert(issue.id.clone(), issues.len());
                    issues.push(issue.clone());
                }
            }
        }
        Copies { issues, by_id }
    }

    /// The facts of one issue. `None` for an issue that is not saved.
    pub fn facts(&self, id: &str, ctx: &Ctx) -> Option<IssueFacts> {
        let issue = self.issues.get(*self.by_id.get(id)?)?;
        let parent_key = issue
            .parent_id
            .as_ref()
            .and_then(|parent| self.by_id.get(parent))
            .map(|&at| self.issues[at].key.clone())
            .unwrap_or_default();
        Some(IssueFacts {
            key: issue.key.clone(),
            title: issue.summary.clone().unwrap_or_default(),
            status_kind: status_kind(issue.status_category.as_deref()),
            status_name: issue
                .status_name
                .clone()
                .unwrap_or_else(|| "No status".to_owned()),
            parent_key,
            date_text: date(issue.created.as_deref(), ctx),
            updated_text: date(issue.updated.as_deref(), ctx),
            due_text: due(issue, ctx),
            labels_text: labels(issue),
            note: (issue.source == IssueSource::Board).then(|| BOARD_ONLY.to_owned()),
        })
    }
}

/// Whether a field is not known: the reply did not give it, or only a child named the issue.
fn not_known(issue: &BoardIssueRaw, bit: u8) -> bool {
    issue.partial || issue.unknown_fields & u32::from(bit) != 0
}

/// The due date: empty for none, `Unknown` if it is not known or cannot be read.
fn due(issue: &BoardIssueRaw, ctx: &Ctx) -> String {
    let day = date(issue.due_date.as_deref(), ctx);
    if day.is_empty() && (issue.due_date.is_some() || not_known(issue, unknown::DUE)) {
        "Unknown".to_owned()
    } else {
        day
    }
}

/// The labels in one line: empty for none, `Unknown` if they are not known.
fn labels(issue: &BoardIssueRaw) -> String {
    if issue.labels.is_empty() && not_known(issue, unknown::LABELS) {
        "Unknown".to_owned()
    } else {
        issue.labels.join(", ")
    }
}
