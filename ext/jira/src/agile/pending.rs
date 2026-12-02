//! Open changes on a board (story 8, point 8): the Planning rows and the Sprint cards SHOW a status or an
//! assignee that a person changed and Jira has not confirmed, with words (`In Progress (pending)`), and the
//! assignee filter agrees with the rows. Story 8.4 adds open moves and ranks, with words
//! (`Moving to Sprint 15 (pending)`, `May have moved to Backlog (unclear)`, `New order (pending)`).
//!
//! **Moves (story 8.10):** an issue with an open move to another place is IN that place: it leaves
//! its synced sprint or the backlog and goes to the end of the new one ([`relocate`]), in every board
//! view. It stays there while the result is unclear, and after `Done` until a newer read of this
//! board. After `Rejected`, `NotSent`, `NotMade` or a close it is back in its synced place. The synced
//! lists are kept (`Assembled::synced_members`, `synced_backlog`): the totals, the points, the
//! limits and the epic progress use them, and the screens say when they may not match the cards.
//!
//! **Status changes (story 8.10):** an open status change (pending, unclear, or done and waiting for the
//! next sync) shows the card in the lane of its new status (`AgileIssue::lane_status_id`). The status ID
//! and category stay the synced ones, so the counts, the limits and the blocked states use what Jira last
//! said, and the Sprint header says so. An assignee change never moves a card to another person. A reopened done issue, and a done issue with an open move, stay visible when completed
//! work is hidden (`hide.rs`). Reads the table that the engine builds from the outbox. Never writes.

use std::collections::HashMap;

use crate::agile::assemble::Assembled;
use crate::agile::{AgileIssue, Assignee, MoveWaiting};
use crate::overlay::{MoveOver, Overlay, move_still_showing};
use crate::pending::PendingState;
use crate::pending::place::Place;

/// Puts the open changes on the issues of one board read, for the words and the assignee filter only.
/// `board` is the board being drawn: moves for another board never show here. `board_started` is
/// when the read that gave this board its saved data started (`boards.synced_at`, from the same
/// snapshot as the rows): only a read of THIS board that started after a `Done` part's request
/// ended may end its words. A missing stamp keeps the words. Lanes, groups, limits and totals keep
/// synced values.
pub(crate) fn apply(
    assembled: &mut Assembled,
    overlay: &Overlay,
    board: u32,
    board_started: Option<i64>,
) {
    for issue in &mut assembled.issues {
        // The label filter and the labels field use the shown ones.
        overlay.labels_for(&issue.id, &mut issue.labels);
        issue.labels_note = overlay
            .labels
            .get(&issue.id)
            .map(|over| over.label.to_owned());
        let status = overlay.status.get(&issue.id);
        issue.reopened = status
            .and_then(|over| over.category.as_deref())
            .is_some_and(|category| matches!(category, "new" | "indeterminate"));
        if let Some(over) = status
            && let Some(name) = &over.name
        {
            // The ID and the category are NOT changed: see the module text. The lane follows the
            // change (story 8.10).
            issue.lane_status_id.clone_from(&over.id);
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
    let names = sprint_names(assembled);
    // The safety rule of `planning_move` needs EVERY issue the overlay names for this board, not
    // only the saved ones: an unavailable member still has a move, and its group's order is then
    // unknown (`Assembled::move_waiting`). The per-issue flags below stay for the words.
    let mut moves = MoveWaiting::default();
    for (id, entries) in &overlay.moves {
        let found = waiting(entries, board, board_started);
        if found.open {
            moves.ids.insert(id.clone());
        }
        if found.unclear {
            moves.unclear.insert(id.clone());
        }
        moves.targets.extend(found.to);
        moves.unclear_targets.extend(found.unclear_to);
    }
    // The same entries give each SAVED issue its words and its per-issue flags.
    for issue in &mut assembled.issues {
        if let Some(entries) = overlay.moves.get(&issue.id) {
            issue.move_note = pick(entries, board, board_started, &names);
            let found = waiting(entries, board, board_started);
            issue.move_waiting = found.open;
            issue.move_waiting_to = found.to;
        }
    }
    assembled.move_waiting = moves;
    relocate(assembled, overlay, board, board_started);
}

/// The place an issue's open move shows it in, if that is another place than where it came from:
/// the entry that the words use (an unclear one first, then the newest open one, then a `Done` one
/// that still shows). A move of order only moves nothing.
fn shown_place(entries: &[MoveOver], board: u32, board_started: Option<i64>) -> Option<Place> {
    let wanted = board.to_string();
    let mut unclear = None;
    let mut open = None;
    let mut done = None;
    for entry in entries.iter().filter(|entry| entry.board == wanted) {
        match entry.state {
            PendingState::Unclear | PendingState::Partial => unclear = Some(entry),
            PendingState::Queued | PendingState::Saved | PendingState::Sending => {
                open = Some(entry)
            }
            PendingState::Done if move_still_showing(board_started, entry.fresh_from) => {
                done = Some(entry);
            }
            _ => {}
        }
    }
    let entry = unclear.or(open).or(done)?;
    if entry.from_place == entry.to_place {
        return None;
    }
    Place::parse(&entry.to_place)
}

/// Puts each issue with an open move in its new place: out of every list of this board, and at
/// the end of the new one. A target that this board does not show as a sprint (a closed or unknown
/// one) moves nothing. The synced lists are kept first, for the totals.
fn relocate(assembled: &mut Assembled, overlay: &Overlay, board: u32, board_started: Option<i64>) {
    assembled.synced_members = assembled.members.clone();
    assembled.synced_backlog = assembled.backlog.clone();
    let mut ids: Vec<&String> = overlay.moves.keys().collect();
    // The same order every time, whatever the map's order.
    ids.sort();
    for id in ids {
        let Some(to) = shown_place(&overlay.moves[id], board, board_started) else {
            continue;
        };
        let target = match to {
            Place::Backlog => None,
            // Only a sprint that Planning shows as a group: a target that was closed since (or
            // is unknown) would make the issue vanish from every group.
            Place::Sprint(sprint) => {
                let open = |one: &crate::boards::Sprint| {
                    one.id == sprint
                        && matches!(
                            one.state,
                            crate::boards::SprintState::Active | crate::boards::SprintState::Future
                        )
                };
                match assembled.sprints.iter().position(open) {
                    Some(at) => Some(at),
                    None => continue,
                }
            }
        };
        let on_board = assembled.backlog.contains(id)
            || assembled.members.iter().any(|list| list.contains(id));
        if !on_board {
            continue;
        }
        assembled.backlog.retain(|one| one != id);
        for list in &mut assembled.members {
            list.retain(|one| one != id);
        }
        match target {
            None => assembled.backlog.push(id.clone()),
            Some(at) => assembled.members[at].push(id.clone()),
        }
    }
}

/// What one issue's open moves on this board say about the order: `open` for any move that is
/// still open, `unclear` when one of them has an unclear result, and the places they go to.
#[derive(Default)]
struct Waiting {
    open: bool,
    unclear: bool,
    to: Vec<String>,
    unclear_to: Vec<String>,
}

/// Whether ANY move of the issue on this board is still open, and where those moves go. True for
/// `Saved`, `Sending`, `Unclear` and `Partial` entries, and for `Done` ones that still show (their
/// board read started before the request ended). Ended parts (`Rejected`, `NotSent`, `NotMade`,
/// closed) never count. Set apart from the words that `pick` chooses: it guards the order, not
/// the sentence.
fn waiting(entries: &[MoveOver], board: u32, board_started: Option<i64>) -> Waiting {
    let wanted = board.to_string();
    let mut got = Waiting::default();
    for entry in entries {
        if entry.board != wanted {
            continue;
        }
        let open = match entry.state {
            PendingState::Queued
            | PendingState::Saved
            | PendingState::Sending
            | PendingState::Unclear
            | PendingState::Partial => true,
            PendingState::Done => move_still_showing(board_started, entry.fresh_from),
            PendingState::Rejected
            | PendingState::NotSent
            | PendingState::NotMade
            | PendingState::ClosedUnknown => false,
        };
        if !open {
            continue;
        }
        got.open = true;
        // `Partial` is shown with the unclear words (`words_of`): its result is not known either.
        let unclear = matches!(entry.state, PendingState::Unclear | PendingState::Partial);
        got.unclear |= unclear;
        if !got.to.contains(&entry.to_place) {
            got.to.push(entry.to_place.clone());
        }
        if unclear && !got.unclear_to.contains(&entry.to_place) {
            got.unclear_to.push(entry.to_place.clone());
        }
    }
    got
}

/// The sprint names of one board read, by sprint ID. Unknown sprints are not in the map: the
/// words then say "another sprint", never a raw ID.
fn sprint_names(assembled: &Assembled) -> HashMap<u64, String> {
    assembled
        .sprints
        .iter()
        .map(|sprint| (sprint.id, sprint.name.clone()))
        .collect()
}

/// The destination in words: the sprint name, `Backlog`, or `another sprint` when the sprint is
/// not known. Never a raw ID.
fn dest_name(to_place: &str, names: &HashMap<u64, String>) -> String {
    match Place::parse(to_place) {
        Some(Place::Backlog) => "Backlog".to_owned(),
        Some(Place::Sprint(id)) => names
            .get(&id)
            .cloned()
            .unwrap_or_else(|| "another sprint".to_owned()),
        None => "another sprint".to_owned(),
    }
}

/// The words for one move entry, from its part state. A move of order only says that the order
/// waits: the place proves nothing for it.
fn words_of(entry: &MoveOver, dest: &str) -> String {
    let rank_only = entry.from_place == entry.to_place;
    match entry.state {
        PendingState::Queued | PendingState::Saved | PendingState::Sending => {
            if rank_only {
                "New order (pending)".to_owned()
            } else {
                format!("Moving to {dest} (pending)")
            }
        }
        PendingState::Unclear => {
            if rank_only {
                "May have new order (unclear)".to_owned()
            } else {
                format!("May have moved to {dest} (unclear)")
            }
        }
        PendingState::Done => {
            if rank_only {
                "New order, waiting for the next sync".to_owned()
            } else {
                format!("Moved to {dest}, waiting for the next sync")
            }
        }
        PendingState::Rejected | PendingState::NotSent | PendingState::NotMade => {
            entry.message.clone().unwrap_or_else(|| {
                crate::pending::move_words::issue_words(entry.state)
                    .title
                    .to_owned()
            })
        }
        PendingState::ClosedUnknown => entry
            .message
            .clone()
            .unwrap_or_else(|| crate::pending::words::closed_unknown().title.to_owned()),
        PendingState::Partial => {
            if rank_only {
                "May have new order (unclear)".to_owned()
            } else {
                format!("May have moved to {dest} (unclear)")
            }
        }
    }
}

/// Picks the words for one issue. Oldest entries first in `entries`; the newest open one wins, but
/// an unclear one is never hidden by a newer pending one. A `Done` part shows only while its
/// board read started before its `fresh_from`. A part that ended without moving shows its short
/// reason until dismissed. Anything else shows nothing: the row stays in its old place.
fn pick(
    entries: &[MoveOver],
    board: u32,
    board_started: Option<i64>,
    names: &HashMap<u64, String>,
) -> Option<String> {
    let wanted = board.to_string();
    let mut unclear: Option<&MoveOver> = None;
    let mut open: Option<&MoveOver> = None;
    let mut terminal: Option<&MoveOver> = None;
    for entry in entries {
        if entry.board != wanted {
            continue;
        }
        match entry.state {
            PendingState::Unclear => unclear = Some(entry),
            PendingState::Queued | PendingState::Saved | PendingState::Sending => {
                open = Some(entry);
            }
            PendingState::Done => {
                if move_still_showing(board_started, entry.fresh_from) {
                    open = Some(entry);
                }
            }
            PendingState::Rejected
            | PendingState::NotSent
            | PendingState::NotMade
            | PendingState::ClosedUnknown => {
                // With no message of its own (a mixed change), it shows the result of its part.
                if !entry.dismissed {
                    terminal = Some(entry);
                }
            }
            PendingState::Partial => unclear = Some(entry),
        }
    }
    // Entries arrive oldest first, so each assignment above keeps the newest of its kind.
    let chosen = unclear.or(open).or(terminal)?;
    Some(words_of(chosen, &dest_name(&chosen.to_place, names)))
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
    use crate::pending::change::fixtures::{moved_kind, owner};
    use crate::pending::{ChangeKind, MoveChange, PendingChange};

    fn assembled(issues: Vec<AgileIssue>) -> Assembled {
        Assembled {
            settings: board(Vec::new()),
            sprints: Vec::new(),
            members: Vec::new(),
            backlog: Vec::new(),
            issues,
            assignee_ids: HashMap::new(),
            people: HashMap::new(),
            move_waiting: crate::agile::MoveWaiting::default(),
            synced_members: Vec::new(),
            synced_backlog: Vec::new(),
        }
    }

    fn table() -> Overlay {
        let mut table = Overlay::default();
        table.status.insert(
            "1".to_owned(),
            StatusOver {
                id: None,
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

    fn move_entry(board: &str, from: &str, to: &str, state: PendingState, seq: usize) -> MoveOver {
        MoveOver {
            board: board.to_owned(),
            to_place: to.to_owned(),
            from_place: from.to_owned(),
            state,
            request_ended: None,
            fresh_from: None,
            message: None,
            dismissed: false,
            seq,
        }
    }

    #[test]
    fn a_pending_status_changes_the_words_and_never_the_lane_keys() {
        let mut one = assembled(vec![issue("1"), issue("2")]);
        apply(&mut one, &table(), 7, None);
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
        apply(&mut one, &table(), 7, None);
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
        apply(&mut one, &table, 7, None);
        assert_eq!(assignee_of(&one.issues[0]), "Unassigned (pending)");
        assert!(one.assignee_ids.is_empty());
    }

    #[test]
    fn a_saved_move_is_only_words_with_the_sprint_name() {
        let mut one = assembled(vec![issue("1")]);
        one.sprints = vec![crate::agile::test_data::sprint(
            15,
            "Sprint 15",
            crate::boards::SprintState::Active,
            None,
            None,
        )];
        let mut table = Overlay::default();
        table.moves.insert(
            "1".to_owned(),
            vec![move_entry(
                "7",
                "backlog",
                "sprint-15",
                PendingState::Saved,
                0,
            )],
        );
        apply(&mut one, &table, 7, None);
        assert_eq!(
            one.issues[0].move_note.as_deref(),
            Some("Moving to Sprint 15 (pending)")
        );
    }

    #[test]
    fn a_saved_move_marks_the_issue_as_waiting_with_its_target() {
        // Apart from the words: `Saved` waits, `Rejected` never does.
        let mut one = assembled(vec![issue("1"), issue("2")]);
        let mut table = Overlay::default();
        table.moves.insert(
            "1".to_owned(),
            vec![move_entry(
                "7",
                "backlog",
                "sprint-15",
                PendingState::Saved,
                0,
            )],
        );
        table.moves.insert(
            "2".to_owned(),
            vec![move_entry(
                "7",
                "backlog",
                "sprint-15",
                PendingState::Rejected,
                1,
            )],
        );
        apply(&mut one, &table, 7, None);
        assert!(one.issues[0].move_waiting);
        assert_eq!(one.issues[0].move_waiting_to, vec!["sprint-15".to_owned()]);
        assert!(!one.issues[1].move_waiting);
        assert!(one.issues[1].move_waiting_to.is_empty());
    }

    #[test]
    fn an_unknown_sprint_never_shows_a_raw_id() {
        let mut one = assembled(vec![issue("1")]);
        let mut table = Overlay::default();
        table.moves.insert(
            "1".to_owned(),
            vec![move_entry(
                "7",
                "backlog",
                "sprint-99",
                PendingState::Sending,
                0,
            )],
        );
        apply(&mut one, &table, 7, None);
        assert_eq!(
            one.issues[0].move_note.as_deref(),
            Some("Moving to another sprint (pending)")
        );
    }

    #[test]
    fn an_unclear_rank_says_that_the_order_may_have_changed() {
        let mut one = assembled(vec![issue("1")]);
        let mut table = Overlay::default();
        table.moves.insert(
            "1".to_owned(),
            vec![move_entry(
                "7",
                "sprint-1",
                "sprint-1",
                PendingState::Unclear,
                0,
            )],
        );
        apply(&mut one, &table, 7, None);
        assert_eq!(
            one.issues[0].move_note.as_deref(),
            Some("May have new order (unclear)")
        );
    }

    #[test]
    fn an_unclear_move_is_never_hidden_by_a_newer_pending_one() {
        let mut one = assembled(vec![issue("1")]);
        let mut table = Overlay::default();
        table.moves.insert(
            "1".to_owned(),
            vec![
                move_entry("7", "backlog", "sprint-1", PendingState::Unclear, 0),
                move_entry("7", "backlog", "sprint-2", PendingState::Saved, 1),
            ],
        );
        apply(&mut one, &table, 7, None);
        assert!(
            one.issues[0]
                .move_note
                .as_deref()
                .is_some_and(|note| note.contains("(unclear)")),
            "unclear wins, got {:?}",
            one.issues[0].move_note
        );
    }

    #[test]
    fn a_done_move_ends_only_when_this_boards_read_started_after_it() {
        let mut one = assembled(vec![issue("1")]);
        let mut entry = move_entry("7", "backlog", "sprint-1", PendingState::Done, 0);
        entry.fresh_from = Some(200);
        let mut table = Overlay::default();
        table.moves.insert("1".to_owned(), vec![entry]);
        // A read that started before the request ended keeps the words.
        apply(&mut one, &table, 7, Some(100));
        assert!(one.issues[0].move_note.is_some());
        // The same second does not count as after.
        apply(&mut one, &table, 7, Some(199));
        assert!(one.issues[0].move_note.is_some());
        // A read of another board never ends the words.
        let _ = moved_kind(&["1"], "sprint-1");
        apply(&mut one, &table, 8, Some(500));
        assert!(
            one.issues[0].move_note.is_none(),
            "another board shows nothing"
        );
        // A later good read of this board ends them.
        apply(&mut one, &table, 7, Some(200));
        assert!(one.issues[0].move_note.is_none());
        // A missing stamp keeps the words.
        apply(&mut one, &table, 7, None);
        assert!(one.issues[0].move_note.is_some());
    }

    #[test]
    fn a_rejected_move_keeps_its_reason_until_dismissed() {
        let mut one = assembled(vec![issue("1")]);
        let mut entry = move_entry("7", "backlog", "sprint-1", PendingState::Rejected, 0);
        entry.message = Some("Jira said no".to_owned());
        let mut table = Overlay::default();
        table.moves.insert("1".to_owned(), vec![entry]);
        apply(&mut one, &table, 7, Some(500));
        assert_eq!(one.issues[0].move_note.as_deref(), Some("Jira said no"));
        let mut dismissed = table.moves["1"][0].clone();
        dismissed.dismissed = true;
        dismissed.message = None;
        let mut table = Overlay::default();
        table.moves.insert("1".to_owned(), vec![dismissed]);
        apply(&mut one, &table, 7, Some(500));
        assert!(one.issues[0].move_note.is_none());
    }

    #[test]
    fn move_words_do_not_change_the_lane_keys() {
        let mut one = assembled(vec![issue("1")]);
        one.sprints = vec![crate::agile::test_data::sprint(
            1,
            "Sprint 1",
            crate::boards::SprintState::Active,
            None,
            None,
        )];
        let mut table = Overlay::default();
        table.moves.insert(
            "1".to_owned(),
            vec![move_entry(
                "7",
                "backlog",
                "sprint-1",
                PendingState::Saved,
                0,
            )],
        );
        let before = one.issues[0].status_id.clone();
        apply(&mut one, &table, 7, None);
        assert_eq!(one.issues[0].status_id, before);
        assert_eq!(one.issues[0].status_category.as_deref(), Some("new"));
    }

    #[test]
    fn a_move_and_a_status_change_on_one_issue_show_both() {
        let mut one = assembled(vec![issue("1")]);
        let mut table = table();
        table.moves.insert(
            "1".to_owned(),
            vec![move_entry(
                "7",
                "backlog",
                "sprint-1",
                PendingState::Saved,
                0,
            )],
        );
        apply(&mut one, &table, 7, None);
        assert_eq!(status_text(&one.issues[0]), "Done (pending)");
        assert_eq!(
            one.issues[0].move_note.as_deref(),
            Some("Moving to another sprint (pending)")
        );
    }

    #[test]
    fn a_done_rank_says_its_order_waits_for_the_next_sync() {
        let mut one = assembled(vec![issue("1")]);
        let mut entry = move_entry("7", "sprint-1", "sprint-1", PendingState::Done, 0);
        entry.fresh_from = Some(200);
        let mut table = Overlay::default();
        table.moves.insert("1".to_owned(), vec![entry]);
        apply(&mut one, &table, 7, Some(100));
        assert_eq!(
            one.issues[0].move_note.as_deref(),
            Some("New order, waiting for the next sync")
        );
    }

    #[test]
    fn a_done_place_move_names_its_destination_while_it_waits() {
        let mut one = assembled(vec![issue("1")]);
        one.sprints = vec![crate::agile::test_data::sprint(
            15,
            "Sprint 15",
            crate::boards::SprintState::Active,
            None,
            None,
        )];
        let mut entry = move_entry("7", "backlog", "sprint-15", PendingState::Done, 0);
        entry.fresh_from = Some(200);
        let mut table = Overlay::default();
        table.moves.insert("1".to_owned(), vec![entry]);
        apply(&mut one, &table, 7, Some(100));
        assert_eq!(
            one.issues[0].move_note.as_deref(),
            Some("Moved to Sprint 15, waiting for the next sync")
        );
    }

    #[test]
    fn terminal_parts_show_their_reason_and_unclear_needs_no_stamp() {
        let mut one = assembled(vec![issue("1")]);
        // Unclear shows even when the request end is not known: no check can prove anything, and
        // the row must never say the move is undone.
        let mut unclear = move_entry("7", "backlog", "sprint-1", PendingState::Unclear, 0);
        unclear.request_ended = None;
        let mut not_made = move_entry("7", "backlog", "sprint-1", PendingState::NotMade, 1);
        not_made.message = Some("Change was not made".to_owned());
        let mut table = Overlay::default();
        table
            .moves
            .insert("1".to_owned(), vec![unclear, not_made.clone()]);
        apply(&mut one, &table, 7, Some(900));
        assert!(
            one.issues[0]
                .move_note
                .as_deref()
                .is_some_and(|note| note.contains("(unclear)")),
            "unclear wins over a terminal reason, got {:?}",
            one.issues[0].move_note
        );
        let mut table = Overlay::default();
        table.moves.insert("1".to_owned(), vec![not_made]);
        apply(&mut one, &table, 7, Some(900));
        assert_eq!(
            one.issues[0].move_note.as_deref(),
            Some("Change was not made")
        );
    }

    #[test]
    fn a_move_change_restores_with_one_part_per_issue() {
        let kind = moved_kind(&["1", "2"], "sprint-1");
        let change = PendingChange::new(owner("m"), kind).expect("a two-issue move restores");
        assert_eq!(change.parts().len(), 2);
        let ChangeKind::Move(moved) = change.kind() else {
            panic!("not a move");
        };
        let _: &MoveChange = moved;
    }
}
