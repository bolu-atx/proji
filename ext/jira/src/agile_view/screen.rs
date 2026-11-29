//! The state of the chosen board and the board choice, in Rust's words (stories 7.2 and 7.3).
//!
//! A failure never hides saved data: with data, a problem is a banner above it. Only a board with no
//! saved data shows a state instead of the board. The first read of a board can take time, so a board
//! that was never read is never shown as an empty board.

use crate::agile_view::wire::{BoardPicker, BoardScreen, ProjectChoice, ScreenKind};
use crate::boards_view::{board_text, list_text};
use crate::store::boards::BoardState;
use crate::store::boards::read::BoardSummary;
use crate::store::boards::view::PickerData;
use crate::sync::clock::{Shown, readable_stamp};

/// What the first read says while it runs.
pub const SYNCING: &str =
    "proji is reading this board from Jira for the first time. This can take a while.";
/// The words for a board that is not saved.
pub const NOT_FOUND: &str = "This board is not saved. Choose another board.";
/// The words when no project is saved.
pub const NO_PROJECT: &str =
    "No project is saved yet. Run a sync to load your projects from Jira, then choose a board.";
/// The words when the project has no board.
pub const NO_BOARDS: &str =
    "Jira lists no board for this project, or the boards were not read yet.";
/// The words for a board that is not synced and has no saved data.
pub const NOT_WANTED: &str = "proji does not sync this board. Choose it to start syncing it.";

/// The state of one board. `None` is a board that is not saved.
pub fn screen(board: u32, summary: Option<&BoardSummary>, shown: &Shown) -> BoardScreen {
    let Some(summary) = summary else {
        return BoardScreen {
            kind: ScreenKind::NotFound,
            board,
            name: String::new(),
            project: None,
            wanted: false,
            text: NOT_FOUND.to_owned(),
            banner: None,
            age_text: String::new(),
            syncing_text: SYNCING.to_owned(),
        };
    };
    let sentence = board_text(summary, shown).unwrap_or_default();
    let age_text = summary.synced_at.as_deref().map_or_else(String::new, |at| {
        format!("Saved data from {}", readable_stamp(at, shown))
    });
    let (kind, text, banner) = if summary.state == BoardState::Unsupported {
        (ScreenKind::Unsupported, sentence, None)
    } else if summary.has_data {
        let problem = summary.problem.is_some()
            || summary.not_listed
            || matches!(
                summary.state,
                BoardState::NotPermitted | BoardState::NotAvailable
            );
        let banner = if problem {
            Some(sentence.clone())
        } else if !summary.wanted {
            Some("proji does not sync this board now. The saved data is kept.".to_owned())
        } else {
            None
        };
        (ScreenKind::Ready, sentence, banner)
    } else {
        match summary.state {
            BoardState::NotPermitted => (ScreenKind::NoPermission, sentence, None),
            BoardState::NotAvailable => (ScreenKind::NotAvailable, sentence, None),
            _ if summary.problem.as_deref() == Some("no_sprints") => {
                (ScreenKind::NoSprints, sentence, None)
            }
            _ if summary.problem.is_some() => (ScreenKind::Failed, sentence, None),
            _ if summary.wanted && sentence.is_empty() => (
                ScreenKind::NeverSynced,
                "Waiting for the first sync of this board.".to_owned(),
                None,
            ),
            _ if summary.wanted => (ScreenKind::NeverSynced, sentence, None),
            _ => (ScreenKind::NeverSynced, NOT_WANTED.to_owned(), None),
        }
    };
    BoardScreen {
        kind,
        board,
        name: summary.name.clone(),
        project: summary.project_key.clone(),
        wanted: summary.wanted,
        text,
        banner,
        age_text,
        syncing_text: SYNCING.to_owned(),
    }
}

/// The board choice, with a sentence for every board and for the list.
pub fn picker(data: PickerData, shown: &Shown, project: Option<&str>) -> BoardPicker {
    let mut boards = Vec::new();
    let mut text = None;
    if let Some(mut listed) = data.listed {
        text = list_text(listed.list_state, listed.listed_at.as_deref(), shown);
        for board in &mut listed.boards {
            board.text = board_text(board, shown);
        }
        boards = listed.boards;
    }
    let mut wanted = data.wanted;
    for board in &mut wanted {
        board.text = board_text(board, shown);
    }
    BoardPicker {
        revision: data.revision,
        project: project
            .filter(|key| data.projects.iter().any(|(saved, _)| saved == key))
            .map(str::to_owned),
        projects: data
            .projects
            .into_iter()
            .map(|(key, name)| ProjectChoice {
                name: name
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| key.clone()),
                key,
            })
            .collect(),
        boards,
        list_text: text,
        wanted,
        limit: crate::sync::boards::MAX_WANTED as u32,
        no_project_text: NO_PROJECT.to_owned(),
        no_boards_text: NO_BOARDS.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::clock::fixed_zone;
    use std::time::{Duration, SystemTime};

    fn shown() -> Shown {
        Shown {
            now: SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000),
            mono: Duration::ZERO,
            zone: fixed_zone(0),
        }
    }

    fn summary() -> BoardSummary {
        BoardSummary {
            id: 7,
            name: "App board".to_owned(),
            kind: "scrum".to_owned(),
            project_key: Some("APP".to_owned()),
            project_name: Some("App".to_owned()),
            wanted: true,
            state: BoardState::Ready,
            not_listed: false,
            has_data: false,
            synced_at: None,
            problem: None,
            problem_at: None,
            text: None,
        }
    }

    fn kind(summary: &BoardSummary) -> ScreenKind {
        screen(7, Some(summary), &shown()).kind
    }

    #[test]
    fn a_board_that_is_not_saved_says_so() {
        let found = screen(9, None, &shown());
        assert_eq!(found.kind, ScreenKind::NotFound);
        assert_eq!(found.text, NOT_FOUND);
    }

    #[test]
    fn a_board_never_read_is_never_an_empty_board() {
        let mut board = summary();
        assert_eq!(kind(&board), ScreenKind::NeverSynced);
        board.wanted = false;
        let state = screen(7, Some(&board), &shown());
        assert_eq!(state.kind, ScreenKind::NeverSynced);
        assert_eq!(state.text, NOT_WANTED);
    }

    #[test]
    fn each_refusal_without_data_has_its_own_state() {
        let mut board = summary();
        board.state = BoardState::NotPermitted;
        assert_eq!(kind(&board), ScreenKind::NoPermission);
        board.state = BoardState::NotAvailable;
        assert_eq!(kind(&board), ScreenKind::NotAvailable);
        board.state = BoardState::Unsupported;
        board.kind = "kanban".to_owned();
        assert_eq!(kind(&board), ScreenKind::Unsupported);
    }

    #[test]
    fn a_failed_first_read_is_a_state_and_a_failure_with_data_is_a_banner() {
        let mut board = summary();
        board.problem = Some("offline".to_owned());
        board.problem_at = Some("2027-01-15T07:00:00Z".to_owned());
        let state = screen(7, Some(&board), &shown());
        assert_eq!(state.kind, ScreenKind::Failed);
        assert!(state.text.contains("Jira could not be reached"));
        board.has_data = true;
        board.synced_at = Some("2027-01-14T07:00:00Z".to_owned());
        let state = screen(7, Some(&board), &shown());
        assert_eq!(state.kind, ScreenKind::Ready, "saved data stays");
        assert!(state.banner.unwrap().contains("Jira could not be reached"));
        assert!(state.age_text.starts_with("Saved data from"));
    }

    #[test]
    fn a_board_with_no_sprints_is_a_normal_state_and_never_a_scrum_check() {
        let mut board = summary();
        board.kind = "simple".to_owned();
        board.problem = Some("no_sprints".to_owned());
        board.problem_at = Some("2027-01-15T07:00:00Z".to_owned());
        assert_eq!(kind(&board), ScreenKind::NoSprints);
        board.has_data = true;
        board.synced_at = Some("2027-01-14T07:00:00Z".to_owned());
        let state = screen(7, Some(&board), &shown());
        assert_eq!(state.kind, ScreenKind::Ready, "old data stays");
        assert!(state.banner.is_some());
    }

    #[test]
    fn a_simple_board_is_shown_like_any_supported_board() {
        let mut board = summary();
        board.kind = "simple".to_owned();
        board.has_data = true;
        board.synced_at = Some("2027-01-14T07:00:00Z".to_owned());
        assert_eq!(kind(&board), ScreenKind::Ready);
    }

    #[test]
    fn a_refusal_with_data_keeps_the_data() {
        let mut board = summary();
        board.has_data = true;
        board.synced_at = Some("2027-01-14T07:00:00Z".to_owned());
        board.state = BoardState::NotPermitted;
        let state = screen(7, Some(&board), &shown());
        assert_eq!(state.kind, ScreenKind::Ready);
        assert!(state.banner.unwrap().contains("403"));
    }
}
