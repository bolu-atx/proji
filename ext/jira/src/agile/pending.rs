//! Open changes on a board (story 8, point 8): the Planning rows and the Sprint cards SHOW a status or an
//! assignee that a person changed and Jira has not confirmed, with words (`In Progress (pending)`), and the
//! assignee filter agrees with the rows.
//!
//! What it does NOT do, on purpose: a card never moves to another lane for a pending, unclear or waiting
//! status. The status ID and the status category stay the synced ones, so the lanes, the column limits, the
//! totals, the points, the epic progress and the blocked states use what Jira last said. The change is only
//! words on the row. Reads the table that the engine builds from the outbox. Never writes. Written, not run.

use crate::agile::assemble::Assembled;
use crate::agile::{AgileIssue, Assignee};
use crate::overlay::Overlay;

/// Puts the open changes on the issues of one board read, for the words and the assignee filter only.
pub(crate) fn apply(assembled: &mut Assembled, overlay: &Overlay) {
    for issue in &mut assembled.issues {
        if let Some(over) = overlay.status.get(&issue.id)
            && let Some(name) = &over.name
        {
            // The ID and the category are NOT changed: see the module text.
            issue.status_name = Some(name.clone());
            issue.status_note = Some(over.label.to_owned());
        }
        if let Some(over) = overlay.assignee.get(&issue.id) {
            issue.assignee_note = Some(over.label.to_owned());
            match (&over.account, &over.name) {
                (None, _) => {
                    issue.assignee = Assignee::Unassigned;
                    assembled.assignee_ids.remove(&issue.id);
                }
                (Some(account), name) => {
                    assembled
                        .assignee_ids
                        .insert(issue.id.clone(), account.clone());
                    issue.assignee = name.clone().map_or(Assignee::Unknown, Assignee::Named);
                }
            }
        }
    }
}

/// The status name for a row, with the words of an open change.
pub(crate) fn status_words(issue: &AgileIssue, name: String) -> String {
    match &issue.status_note {
        Some(note) => format!("{name} ({note})"),
        None => name,
    }
}

/// The assignee for a row or card, with the words of an open change.
pub(crate) fn assignee_words(issue: &AgileIssue, text: String) -> String {
    match &issue.assignee_note {
        Some(note) => format!("{text} ({note})"),
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agile::test_data::{board, issue};
    use crate::agile::text::{assignee_of, status_text};
    use crate::overlay::{AssigneeOver, StatusOver};
    use std::collections::HashMap;

    fn assembled(issues: Vec<AgileIssue>) -> Assembled {
        Assembled {
            settings: board(Vec::new()),
            sprints: Vec::new(),
            members: Vec::new(),
            backlog: Vec::new(),
            issues,
            assignee_ids: HashMap::new(),
        }
    }

    fn table() -> Overlay {
        let mut table = Overlay::default();
        table.status.insert(
            "1".to_owned(),
            StatusOver {
                name: Some("Done".to_owned()),
                category: Some("done".to_owned()),
                label: "pending",
            },
        );
        table.assignee.insert(
            "1".to_owned(),
            AssigneeOver {
                account: Some("acc-2".to_owned()),
                name: Some("Bo".to_owned()),
                label: "unclear",
            },
        );
        table
    }

    #[test]
    fn a_pending_status_changes_the_words_and_never_the_lane_keys() {
        let mut one = assembled(vec![issue("1"), issue("2")]);
        apply(&mut one, &table());
        let first = &one.issues[0];
        assert_eq!(status_text(first), "Done (pending)");
        assert_eq!(first.status_id.as_deref(), Some("1"), "the lane key stays");
        assert_eq!(first.status_category.as_deref(), Some("new"));
        assert_eq!(
            status_text(&one.issues[1]),
            "To do",
            "another issue is untouched"
        );
    }

    #[test]
    fn a_pending_assignee_shows_with_words_and_feeds_the_filter() {
        let mut one = assembled(vec![issue("1")]);
        apply(&mut one, &table());
        assert_eq!(assignee_of(&one.issues[0]), "Bo (unclear)");
        assert_eq!(one.assignee_ids.get("1").map(String::as_str), Some("acc-2"));
    }

    #[test]
    fn a_pending_unassign_removes_the_person_from_the_filter_table() {
        let mut one = assembled(vec![issue("1")]);
        one.assignee_ids.insert("1".to_owned(), "acc-1".to_owned());
        let mut table = Overlay::default();
        table.assignee.insert(
            "1".to_owned(),
            AssigneeOver {
                account: None,
                name: None,
                label: "pending",
            },
        );
        apply(&mut one, &table);
        assert_eq!(assignee_of(&one.issues[0]), "Unassigned (pending)");
        assert!(one.assignee_ids.is_empty());
    }
}
