//! Open parent changes (story 8.12) in the table of `overlay.rs`.
//!
//! Only the readers that hold the parent in memory use them (agreed with the user on 2026-12-12):
//! the list and tree, the epic column and filter, the groups, the timeline (`apply_loaded`),
//! `readIssues` (`apply_rows`) and the board cards (`apply_board`). Epic progress and the children
//! in the relationships pane are read in SQL, so they keep the synced parent until Jira confirms.
//! The relationships pane says so in words (`parent_note`).

use std::collections::HashMap;

use super::{Overlay, label_for};
use crate::pending::{ShowFlag, shown_parent};
use crate::store::boards::read::BoardIssueRaw;
use crate::store::outbox::Row;

/// An open parent change that still shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParentOver {
    /// The parent ID to show, or `None` for no parent.
    pub id: Option<String>,
    /// The key of that parent, as it was when the change was made.
    pub key: Option<String>,
    /// `pending`, `unclear` or `changed in Jira, waiting for the next sync`.
    pub label: &'static str,
}

/// Puts one row's parent change in `parents` if it still shows. True if the row is a parent change
/// (so the caller adds its note).
pub(super) fn add(
    parents: &mut HashMap<String, ParentOver>,
    row: &Row,
    started: Option<i64>,
) -> Option<ShowFlag> {
    let change = &row.change;
    let shown = shown_parent(change, None, change.site(), change.account(), started)?;
    if shown.flag != ShowFlag::Synced {
        parents.insert(
            change.issue_id().to_owned(),
            ParentOver {
                id: shown.shown,
                key: row.extra.to_name.clone(),
                label: label_for(row, shown.flag),
            },
        );
    }
    Some(shown.flag)
}

impl Overlay {
    /// The Parent property of the details pane while a parent change shows: the new parent's key
    /// (or ID), or `None` for a clear, and why (`APP-50 (pending)`).
    pub fn parent_value(&self, issue_id: &str) -> Option<String> {
        let over = self.parent.get(issue_id)?;
        let shown = over.key.as_deref().or(over.id.as_deref()).unwrap_or("None");
        Some(format!("{shown} ({})", over.label))
    }

    /// The parent to show for an issue. A pending parent is a saved issue, so it is never marked as
    /// not available.
    pub fn parent_for(&self, id: &str, parent: &mut Option<String>, unavailable: &mut bool) {
        if let Some(over) = self.parent.get(id) {
            parent.clone_from(&over.id);
            *unavailable = false;
        }
    }

    /// Puts the open parent changes on the issues of a board read. Returns the new parents that the
    /// read does not hold, so the caller can read them too.
    pub fn apply_board(&self, issues: &mut [BoardIssueRaw]) -> Vec<String> {
        for issue in issues.iter_mut() {
            if let Some(over) = self.parent.get(&issue.id) {
                issue.parent_id.clone_from(&over.id);
            }
        }
        let mut missing: Vec<String> = self
            .parent
            .values()
            .filter_map(|over| over.id.clone())
            .filter(|id| !issues.iter().any(|issue| &issue.id == id))
            .collect();
        missing.sort();
        missing.dedup();
        missing
    }

    /// The words for the relationships pane, which shows the synced parents: `None` if the issue
    /// has no open parent change that shows.
    pub fn parent_note(&self, id: &str) -> Option<String> {
        let over = self.parent.get(id)?;
        let to = match (&over.id, &over.key) {
            (None, _) => "no parent".to_owned(),
            (Some(_), Some(key)) => key.clone(),
            (Some(_), None) => "another parent".to_owned(),
        };
        Some(format!(
            "Pending parent: {to} ({}). The parents below are what Jira last said, until a sync confirms the change.",
            over.label
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::boards::read::IssueSource;

    fn card(id: &str, parent: Option<&str>) -> BoardIssueRaw {
        BoardIssueRaw {
            id: id.to_owned(),
            key: format!("APP-{id}"),
            source: IssueSource::Synced,
            member: true,
            partial: false,
            unknown_fields: 0,
            project_key: Some("APP".to_owned()),
            summary: None,
            status_id: None,
            status_name: None,
            status_category: None,
            type_id: None,
            type_name: None,
            type_level: Some(0),
            type_subtask: Some(false),
            parent_id: parent.map(str::to_owned),
            labels: Vec::new(),
            assignee_account_id: None,
            assignee_name: None,
            created: None,
            updated: None,
            due_date: None,
            start_date: None,
            pr_state: None,
            pr_count: None,
            pr_open: None,
        }
    }

    fn table() -> Overlay {
        let mut table = Overlay::default();
        for (issue, to, key) in [("1", Some("50"), Some("APP-50")), ("2", None, None)] {
            table.parent.insert(
                issue.to_owned(),
                ParentOver {
                    id: to.map(str::to_owned),
                    key: key.map(str::to_owned),
                    label: "pending",
                },
            );
        }
        table
    }

    #[test]
    fn a_board_shows_the_new_parent_and_names_the_one_it_must_read() {
        let mut issues = vec![
            card("1", Some("40")),
            card("2", Some("40")),
            card("40", None),
        ];
        let missing = table().apply_board(&mut issues);
        assert_eq!(issues[0].parent_id.as_deref(), Some("50"));
        assert_eq!(issues[1].parent_id, None);
        assert_eq!(issues[2].parent_id, None);
        assert_eq!(missing, ["50"]);
        issues.push(card("50", None));
        assert!(table().apply_board(&mut issues).is_empty());
    }

    #[test]
    fn a_pending_parent_is_never_unavailable_and_the_pane_says_it_in_words() {
        let (mut parent, mut unavailable) = (Some("40".to_owned()), true);
        table().parent_for("1", &mut parent, &mut unavailable);
        assert_eq!((parent.as_deref(), unavailable), (Some("50"), false));
        let (mut kept, mut gone) = (Some("40".to_owned()), true);
        table().parent_for("3", &mut kept, &mut gone);
        assert_eq!((kept.as_deref(), gone), (Some("40"), true));
        assert!(
            table()
                .parent_note("1")
                .unwrap()
                .starts_with("Pending parent: APP-50 (pending).")
        );
        assert!(
            table()
                .parent_note("2")
                .unwrap()
                .starts_with("Pending parent: no parent")
        );
        assert!(table().parent_note("3").is_none());
    }

    #[test]
    fn the_details_pane_names_the_pending_parent_or_none() {
        assert_eq!(
            table().parent_value("1").as_deref(),
            Some("APP-50 (pending)")
        );
        assert_eq!(table().parent_value("2").as_deref(), Some("None (pending)"));
        assert!(table().parent_value("3").is_none());
    }
}
