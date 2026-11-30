//! The words of the Planning rows and the Sprint cards. Every word that depends
//! on data is made here, never in TSX.

use crate::agile::epics::Epic;
use crate::agile::index::Index;
use crate::agile::{AgileIssue, Assignee};

/// What an issue with no known status name says.
pub(crate) const NO_STATUS: &str = "No status";

/// The epic of an issue whose chain has no epic.
pub(crate) const NO_EPIC: &str = "No epic";

/// The epic of an issue whose chain is not known.
pub(crate) const UNKNOWN_EPIC: &str = "Epic not known";

/// An issue with no assignee.
pub(crate) const UNASSIGNED: &str = "Unassigned";

/// An issue whose assignee is not known.
pub(crate) const UNKNOWN_ASSIGNEE: &str = "Assignee not known";

/// A card or row whose issue is not saved.
pub(crate) const NOT_AVAILABLE: &str = "Not available";

/// The name a screen reader says for an issue that is not available.
pub(crate) const NOT_AVAILABLE_NAME: &str = "An issue that is not available";

/// The status name, or `No status` when it is not known.
pub(crate) fn status_text(issue: &AgileIssue) -> String {
    let name = issue
        .status_name
        .clone()
        .unwrap_or_else(|| NO_STATUS.to_owned());
    crate::agile::pending::status_words(issue, name)
}

/// The epic's title, `No epic` or `Epic not known`. It is what the row or card
/// shows.
pub(crate) fn epic_title(index: &Index, at: usize) -> String {
    match index.epic_of(at) {
        Epic::Named(id) => index
            .find(id)
            .map_or_else(|| UNKNOWN_EPIC.to_owned(), |(_, epic)| epic.title.clone()),
        Epic::None => NO_EPIC.to_owned(),
        Epic::Unknown => UNKNOWN_EPIC.to_owned(),
    }
}

/// The epic for an accessible name, with its key: `Epic: APP-100 Faster sync`,
/// `No epic` or `Epic not known`.
pub(crate) fn epic_name(index: &Index, at: usize) -> String {
    match index.epic_of(at) {
        Epic::Named(id) => index.find(id).map_or_else(
            || UNKNOWN_EPIC.to_owned(),
            |(_, epic)| format!("Epic: {} {}", epic.key, epic.title),
        ),
        Epic::None => NO_EPIC.to_owned(),
        Epic::Unknown => UNKNOWN_EPIC.to_owned(),
    }
}

/// The assignee as words: the name, `Unassigned` or `Assignee not known`.
pub(crate) fn assignee_text(assignee: &Assignee) -> String {
    match assignee {
        Assignee::Named(name) => name.clone(),
        Assignee::Unassigned => UNASSIGNED.to_owned(),
        Assignee::Unknown => UNKNOWN_ASSIGNEE.to_owned(),
    }
}

/// The assignee of an issue as words, with the words of an open change (`Bo (pending)`).
pub(crate) fn assignee_of(issue: &AgileIssue) -> String {
    crate::agile::pending::assignee_words(issue, assignee_text(&issue.assignee))
}

/// The beginning of a row's or a card's accessible name: key, title, status, the move words when
/// an open move shows, epic and points, each as a sentence. The move words are the same string as
/// the row's or card's `move_note`.
fn base_name(issue: &AgileIssue, epic: &str, points: Option<&str>) -> String {
    let mut name = format!(
        "{}, {}. Status: {}.",
        issue.key,
        issue.title,
        status_text(issue)
    );
    if let Some(note) = &issue.move_note {
        name.push_str(&format!(" {note}."));
    }
    if !epic.is_empty() {
        name.push_str(&format!(" {epic}."));
    }
    if let Some(points) = points {
        name.push_str(&format!(" {points}."));
    }
    name
}

/// The name a screen reader says for one Planning row.
pub(crate) fn row_name(issue: &AgileIssue, epic: &str, points: Option<&str>) -> String {
    let mut name = base_name(issue, epic, points);
    name.push_str(&issue.blockers.name_text());
    name
}

/// The name a screen reader says for one Sprint card, with its assignee.
pub(crate) fn card_name(
    issue: &AgileIssue,
    epic: &str,
    points: Option<&str>,
    assignee: &str,
) -> String {
    let mut name = base_name(issue, epic, points);
    name.push_str(&format!(" Assignee: {assignee}."));
    name.push_str(&issue.blockers.name_text());
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::agile::test_data::{board, issue, times};
    use crate::views::blocks::Block;

    #[test]
    fn an_assignee_has_three_states() {
        assert_eq!(
            assignee_text(&Assignee::Named("Bo".to_owned())),
            "Bo".to_owned()
        );
        assert_eq!(assignee_text(&Assignee::Unassigned), UNASSIGNED);
        assert_eq!(assignee_text(&Assignee::Unknown), UNKNOWN_ASSIGNEE);
    }

    #[test]
    fn a_row_says_what_it_knows_in_its_name() {
        let issues = vec![issue("1")];
        let (settings, time) = (board(Vec::new()), times());
        let built = Index::new(&settings, &issues, &time);
        assert_eq!(epic_title(&built, 0), NO_EPIC);
        assert_eq!(epic_name(&built, 0), NO_EPIC);
        let name = row_name(&issues[0], &epic_name(&built, 0), Some("3 Story Points"));
        assert_eq!(
            name,
            "APP-1, Issue 1. Status: To do. No epic. 3 Story Points."
        );
        let card = card_name(&issues[0], &epic_name(&built, 0), None, "Unassigned");
        assert_eq!(
            card,
            "APP-1, Issue 1. Status: To do. No epic. Assignee: Unassigned."
        );
    }

    #[test]
    fn a_known_epic_shows_its_title_and_its_key() {
        let mut epic = issue("2");
        epic.type_level = Some(1);
        epic.title = "Faster sync".to_owned();
        let mut child = issue("1");
        child.parent = Some("2".to_owned());
        let issues = vec![child, epic];
        let (settings, time) = (board(Vec::new()), times());
        let built = Index::new(&settings, &issues, &time);
        assert_eq!(epic_title(&built, 0), "Faster sync");
        assert_eq!(epic_name(&built, 0), "Epic: APP-2 Faster sync");
        // The epic's own epic is above it: No epic.
        assert_eq!(epic_title(&built, 1), NO_EPIC);
    }

    #[test]
    fn an_unknown_chain_says_so_and_never_no_epic() {
        let mut child = issue("1");
        child.parent = Some("404".to_owned());
        let issues = vec![child];
        let (settings, time) = (board(Vec::new()), times());
        let built = Index::new(&settings, &issues, &time);
        assert_eq!(epic_title(&built, 0), UNKNOWN_EPIC);
        assert_eq!(epic_name(&built, 0), UNKNOWN_EPIC);
    }

    #[test]
    fn a_move_note_is_in_the_row_and_the_card_name() {
        let mut app = issue("1");
        app.move_note = Some("Moving to Sprint 15 (pending)".to_owned());
        let name = row_name(&app, NO_EPIC, None);
        assert!(
            name.contains("Moving to Sprint 15 (pending)."),
            "row name holds the same words: {name}"
        );
        let card = card_name(&app, NO_EPIC, None, "Unassigned");
        assert!(
            card.contains("Moving to Sprint 15 (pending)."),
            "card name holds the same words: {card}"
        );
        // Without a move there are no extra words.
        let plain = issue("1");
        assert!(!row_name(&plain, NO_EPIC, None).contains("(pending)"));
    }

    #[test]
    fn blockers_add_their_own_words_to_the_name() {
        let mut app = issue("1");
        app.blockers = Block {
            blocked: Some(crate::views::blocks::Marker {
                label: "1".to_owned(),
                tip: "1 open blocker. Blocked by APP-2".to_owned(),
            }),
            unknown: None,
            blocking: None,
        };
        let name = row_name(&app, NO_EPIC, None);
        assert!(name.ends_with("1 open blocker. Blocked by APP-2."));
    }
}
