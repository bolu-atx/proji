//! The ONE function that puts open changes on top of synced values (story 8.1 to 8.3, rule 7,
//! plus story 8.4 moves for boards only).
//! Every reader that shows a status, an assignee or labels calls [`Overlay::for_store`] and applies the
//! result: the list, tree, status groups, filters and choices, counts (`views::load`), the
//! timeline, `readIssues`, the relationships and the details pane. `pending::show` decides, per
//! change, what shows (`shown_status`, `shown_assignee`, `shown_label`). This module only collects the changes
//! of the current site and account and keeps a plain table.
//! Moves are collected as raw per-issue entries (`moves`); only Planning and Sprint read them
//! (through `ViewData::overlay` and `agile::pending::apply`), so the list, quick find and the
//! timeline never change for a move.
//! Parent changes (story 8.12) show only where a reader holds the parent in memory: see
//! `overlay/parent.rs`.
//!
//! Rules (each has a test):
//!
//! - **Values.** A change that is `Saved`, `Sending` or `Unclear` shows its own status name or
//!   person over the synced one. A `Done` change keeps showing its value until a read that started
//!   after the change is saved (`fresh_from`). `Rejected`, `NotSent`, `NotMade`, `ClosedUnknown`
//!   show the synced value.
//! - **Words.** A change that shows its own value sets a note in words: `Pending: ...` or
//!   `Unclear: ...`. A change that did not work keeps its message as a note until a person
//!   dismisses it. Rows and the details pane say it in words, not only with color.
//! - **Done must wait for Jira.** A status that is pending or unclear and leads to a `done`
//!   category keeps the SYNCED category. So the issue is not hidden from open lists, and no other
//!   issue it blocks looks unblocked, before Jira confirms. The blocked markers always use synced
//!   values only (they are worked out before this table is applied).
//! - **Labels.** Each label change adds or removes ONE label on top of the synced list, oldest
//!   change first. The other labels stay as synced.
//! - **Scope.** Only rows of the current site and account are read. Rows of another account are
//!   never loaded here.
//! - **A sync never changes a change.** This table is built from the outbox on each read. The
//!   per-issue read start is `issues.fetched_at` (the start of the sync that saved the row). A
//!   sync that started before a change was done never brings back the old value, because of
//!   `fresh_from`. Syncs run one at a time (the sync lock), so a later sync is never older than the
//!   stored one, except when the wall clock jumps back: then `fresh_from` is not reached and the new
//!   value keeps showing until a later read, which is the safe side.

mod parent;

pub use parent::ParentOver;

use std::collections::HashMap;
use std::sync::Arc;

use rusqlite::OptionalExtension;
use serde_json::{Map, Value};

use crate::detail_view::marks::Mark;
use crate::pending::{
    ChangeKind, PendingState, ShowFlag, shown_assignee, shown_label, shown_status,
};
use crate::relations::read::Known;
use crate::store::outbox::{Loaded, Outbox, Row};
use crate::store::read::{IssueRow, LinkEnd};
use crate::store::{Store, read};
use crate::sync::clock::parse_stamp;
use crate::views::load::Loaded as Issues;

/// Builds the table for a store. Set once with [`Store::set_overlay`].
pub type OverlaySource = Arc<dyn Fn(&Store) -> Option<Overlay> + Send + Sync>;

/// A status that a change shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusOver {
    /// The status ID that the change asks for: the Sprint board shows the card in its lane.
    pub id: Option<String>,
    /// The status name to show.
    pub name: Option<String>,
    /// The status category to show (after the rule for `done`).
    pub category: Option<String>,
    /// Words that say why it is not the synced value: `pending`, `unclear`, or
    /// `changed in Jira, waiting for the next sync`.
    pub label: &'static str,
}

/// An assignee that a change shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssigneeOver {
    /// The account ID, or `None` for unassigned.
    pub account: Option<String>,
    /// The display name.
    pub name: Option<String>,
    /// Words that say why it is not the synced value (see [`StatusOver::label`]).
    pub label: &'static str,
}

/// The labels that changes add or remove on one issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelsOver {
    /// Each label and whether it shows as added (`true`) or removed, oldest change first.
    pub edits: Vec<(String, bool)>,
    /// Words for the newest of these changes (see [`StatusOver::label`]).
    pub label: &'static str,
}

/// One issue of one move change, as the board views need it. The final words need the board's
/// sprint names, so this keeps the raw place and times: `agile::pending` makes the sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveOver {
    /// The board ID text of the move (`MoveChange.board`).
    pub board: String,
    /// Where the issue goes: `backlog` or `sprint-<ID>`.
    pub to_place: String,
    /// Where the issue was: one place per issue, in the move's order.
    pub from_place: String,
    /// The state of this issue's part.
    pub state: PendingState,
    /// When the request ended, seconds. `None` on an `Unclear` part means no check can prove it.
    pub request_ended: Option<i64>,
    /// Reads that started at or after this are newer than the change. Set for `Done`.
    pub fresh_from: Option<i64>,
    /// The short reason when the part ended without moving, if not dismissed.
    pub message: Option<String>,
    /// True if the change has no message left: a person dismissed it, or it never had one. Then
    /// nothing can be dismissed, so an ended part shows no words (as for a status change).
    pub dismissed: bool,
    /// The order of the change among the loaded rows: oldest first. The newest entry wins, except
    /// that an unclear entry is never hidden by a newer pending one.
    pub seq: usize,
}

/// What the open changes put on the issues. Empty when there is nothing to show.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Overlay {
    /// Status values by issue ID. The synced category stays when the change leads to `done`.
    pub status: HashMap<String, StatusOver>,
    /// Assignee values by issue ID.
    pub assignee: HashMap<String, AssigneeOver>,
    /// Label edits by issue ID.
    pub labels: HashMap<String, LabelsOver>,
    /// Parent changes by issue ID (story 8.12). Only the readers in `overlay/parent.rs` use them.
    pub parent: HashMap<String, ParentOver>,
    /// The words for each issue that has a change that shows or a message that stays.
    pub notes: HashMap<String, String>,
    /// Move entries by issue ID, oldest change first. Boards read only this; the list, quick
    /// find and the timeline never read it, so their order cannot change for a move.
    pub moves: HashMap<String, Vec<MoveOver>>,
}

/// Seconds since 1970 of a saved `YYYY-MM-DDTHH:MM:SSZ`, or `None`.
fn secs(text: &str) -> Option<i64> {
    let at = parse_stamp(text)?;
    let d = at.duration_since(std::time::UNIX_EPOCH).ok()?;
    i64::try_from(d.as_secs()).ok()
}

/// When the read that made the saved values of an issue started: `fetched_at` of the normal issue, else
/// of the board's copy, in the order that other readers use.
pub fn read_started(store: &Store, issue_id: &str) -> Option<i64> {
    let text: Option<String> = store
        .read(|tx| {
            Ok(tx
                .query_row(
                    "SELECT fetched_at FROM issues WHERE id = ?1
                     UNION ALL
                     SELECT fetched_at FROM board_issues WHERE id = ?1
                     LIMIT 1",
                    [issue_id],
                    |row| row.get(0),
                )
                .optional()?)
        })
        .ok()?;
    secs(&text?)
}

/// When the board read that gave THIS board its saved data started: `boards.synced_at`, the UTC
/// stamp saved by `store/boards/data.rs` from the stamp taken before the reads
/// (`sync/engine/boards.rs` `board_one`). `None` when the board has no saved data or the stamp
/// cannot be read: the safe side is to keep showing.
pub fn board_started(store: &Store, board: u64) -> Option<i64> {
    let board = i64::try_from(board).ok()?;
    let text: Option<String> = store
        .read(|tx| {
            Ok(tx
                .query_row(
                    "SELECT synced_at FROM boards WHERE id = ?1",
                    [board],
                    |row| row.get(0),
                )
                .optional()?)
        })
        .ok()?;
    secs(&text?)
}

/// True while a `Done` part must keep showing on a board: the board's saved read started before
/// the part's `fresh_from`. A missing or unreadable stamp, or no `fresh_from`, keeps the words.
/// A failed or partial read never moves `synced_at`, and another board's read writes another
/// row, so neither can end the words.
pub fn move_still_showing(board_started: Option<i64>, fresh_from: Option<i64>) -> bool {
    match (board_started, fresh_from) {
        (Some(started), Some(fresh)) => started < fresh,
        _ => true,
    }
}

/// True while a `Done` change must keep showing: the issue is saved, and no read newer than the
/// change is saved yet. An issue that is not saved shows nothing, so its old change may go.
/// For a move the board's `synced_at` decides, never the issue row: a move is kept until the
/// board that it belongs to reads again after it.
pub fn needed_for_display(store: &Store, row: &Row) -> bool {
    if let ChangeKind::Move(moved) = row.change.kind() {
        let Ok(board) = moved.board.parse::<u64>() else {
            return row
                .change
                .parts()
                .iter()
                .any(|part| part.state == PendingState::Done && part.fresh_from.is_some());
        };
        let started = board_started(store, board);
        return row.change.parts().iter().any(|part| {
            part.state == PendingState::Done && move_still_showing(started, part.fresh_from)
        });
    }
    row.change.parts().iter().any(|part| {
        part.state == PendingState::Done
            && part.fresh_from.is_some_and(|fresh| {
                read_started(store, row.change.issue_id()).is_some_and(|started| started < fresh)
            })
    })
}

fn label_for(row: &Row, flag: ShowFlag) -> &'static str {
    match (row.change.state(), flag) {
        (PendingState::Done, _) => "changed in Jira, waiting for the next sync",
        (_, ShowFlag::Unclear) => "unclear",
        _ => "pending",
    }
}

fn note_for(row: &Row, flag: ShowFlag) -> Option<String> {
    let state = row.change.state();
    match (state, flag) {
        (PendingState::Done, ShowFlag::Pending) => {
            Some("Changed in Jira. Waiting for the next sync to confirm.".to_owned())
        }
        (_, ShowFlag::Pending) => Some("Pending: waiting for Jira.".to_owned()),
        (_, ShowFlag::Unclear) => {
            Some("Unclear: not known whether Jira made this change.".to_owned())
        }
        _ => match (&row.message, row.dismissed) {
            (Some(message), false) => Some(format!("{}.", message.title.trim_end_matches('.'))),
            _ => None,
        },
    }
}

fn add_note(notes: &mut HashMap<String, String>, issue: &str, note: String) {
    notes
        .entry(issue.to_owned())
        .and_modify(|old| {
            if !old.contains(&note) {
                old.push(' ');
                old.push_str(&note);
            }
        })
        .or_insert(note);
}

/// Builds the table from the rows of one site and account. `read_started` gives, for an issue ID,
/// when the read that made its synced values started. Pure: it reads nothing itself.
pub fn build(loaded: &Loaded, read_started: &dyn Fn(&str) -> Option<i64>) -> Overlay {
    let mut table = Overlay::default();
    // Oldest first: the newest change that shows its own value wins. A newer change that shows the
    // synced value (such as a rejected one) never hides an older `Done` that Jira did not confirm yet.
    for row in &loaded.rows {
        let change = &row.change;
        let issue = change.issue_id().to_owned();
        let started = read_started(&issue);
        let (site, account) = (change.site(), change.account());
        if let Some(shown) = shown_status(change, "", site, account, started) {
            if shown.flag != ShowFlag::Synced {
                table.status.insert(
                    issue.clone(),
                    StatusOver {
                        id: match change.kind() {
                            ChangeKind::Status(status) => Some(status.to_status.clone()),
                            _ => None,
                        },
                        name: row.extra.to_name.clone(),
                        category: row.extra.to_category.clone(),
                        label: label_for(row, shown.flag),
                    },
                );
            }
            if let Some(note) = note_for(row, shown.flag) {
                add_note(&mut table.notes, &issue, note);
            }
        }
        if let Some(shown) = shown_assignee(change, None, site, account, started) {
            if shown.flag != ShowFlag::Synced {
                let account_id = shown.shown.clone();
                table.assignee.insert(
                    issue.clone(),
                    AssigneeOver {
                        account: account_id,
                        name: row.extra.to_name.clone(),
                        label: label_for(row, shown.flag),
                    },
                );
            }
            if let Some(note) = note_for(row, shown.flag) {
                add_note(&mut table.notes, &issue, note);
            }
        }
        if let Some(flag) = parent::add(&mut table.parent, row, started)
            && let Some(note) = note_for(row, flag)
        {
            add_note(&mut table.notes, &issue, note);
        }
        // The synced value of one label is not needed: only a change that still shows is kept.
        if let Some(shown) = shown_label(change, false, site, account, started)
            && let ChangeKind::Label(edit) = change.kind()
        {
            if shown.flag != ShowFlag::Synced {
                let word = label_for(row, shown.flag);
                let over = table.labels.entry(issue.clone()).or_insert(LabelsOver {
                    edits: Vec::new(),
                    label: word,
                });
                over.edits.push((edit.label.clone(), edit.add));
                over.label = word;
            }
            if let Some(note) = note_for(row, shown.flag) {
                add_note(&mut table.notes, &issue, note);
            }
        }
    }
    for (seq, row) in loaded.rows.iter().enumerate() {
        if let ChangeKind::Move(moved) = row.change.kind() {
            // A move row that cannot be read is in `unreadable` below: only its first issue is known,
            // and that issue gets the note. It never hides the board or the words of other issues.
            let board = moved.board.clone();
            // A change keeps ONE message for all its groups: the last one saved. It fits an issue
            // only if every issue ended the same way. Otherwise each issue shows its own result.
            let parts = row.change.parts();
            let same_end = parts.windows(2).all(|pair| pair[0].state == pair[1].state);
            for (index, issue) in moved.issues.iter().enumerate() {
                let Some(part) = row.change.parts().get(index) else {
                    continue;
                };
                let message = row
                    .message
                    .as_ref()
                    .filter(|_| same_end && !row.dismissed)
                    .map(|message| message.title.clone());
                table
                    .moves
                    .entry(issue.clone())
                    .or_default()
                    .push(MoveOver {
                        board: board.clone(),
                        to_place: moved.to_place.clone(),
                        from_place: moved
                            .from_place
                            .get(index)
                            .cloned()
                            .unwrap_or_else(|| moved.to_place.clone()),
                        state: part.state,
                        request_ended: part.request_ended,
                        fresh_from: part.fresh_from,
                        message,
                        dismissed: row.dismissed || row.message.is_none(),
                        seq,
                    });
            }
        }
    }
    for lost in &loaded.unreadable {
        add_note(
            &mut table.notes,
            &lost.issue_id,
            "A saved change for this issue cannot be read. It is kept and never sent.".to_owned(),
        );
    }
    table
}

impl Overlay {
    /// Reads the open changes of this store's site and account and builds the table. `None` when
    /// there is no source, nothing to show, or the outbox cannot be read: reading issues never
    /// fails because of it.
    pub fn for_store(store: &Store) -> Option<Overlay> {
        store.overlay()
    }

    /// True if nothing changes.
    pub fn is_empty(&self) -> bool {
        self.status.is_empty()
            && self.assignee.is_empty()
            && self.labels.is_empty()
            && self.parent.is_empty()
            && self.notes.is_empty()
            && self.moves.is_empty()
    }

    /// The status to show for an issue: name and category. A pending or unclear change that leads
    /// to a `done` category keeps the synced category.
    pub fn status_for(&self, id: &str, name: &mut Option<String>, category: &mut Option<String>) {
        let Some(over) = self.status.get(id) else {
            return;
        };
        if over.name.is_some() {
            name.clone_from(&over.name);
        }
        match over.category.as_deref() {
            Some("done") | None => {}
            Some(new) => *category = Some(new.to_owned()),
        }
    }

    /// The assignee to show for an issue.
    pub fn assignee_for(&self, id: &str, account: &mut Option<String>, name: &mut Option<String>) {
        if let Some(over) = self.assignee.get(id) {
            account.clone_from(&over.account);
            name.clone_from(&over.name);
        }
    }

    /// Puts the label edits of an issue on its synced list.
    pub fn labels_for(&self, id: &str, labels: &mut Vec<String>) {
        let Some(over) = self.labels.get(id) else {
            return;
        };
        for (label, add) in &over.edits {
            if !*add {
                labels.retain(|old| old != label);
            } else if !labels.contains(label) {
                labels.push(label.clone());
            }
        }
    }

    /// Puts the label edits on the saved properties of an issue's details, before they are drawn.
    /// A list that is not known stays not known.
    pub fn apply_detail_labels(&self, issue_id: &str, props: &mut Map<String, Value>) {
        if !self.labels.contains_key(issue_id) {
            return;
        }
        let Some(saved) = props.get("labels").and_then(Value::as_array) else {
            return;
        };
        let mut labels: Vec<String> = saved
            .iter()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect();
        self.labels_for(issue_id, &mut labels);
        props.insert("labels".to_owned(), Value::from(labels));
    }

    /// Applies the table to the loaded issues of the views, the filters, the choices, the counts
    /// and the timeline. The blocked markers are NOT recalculated: they stay from synced values.
    pub fn apply_loaded(&self, loaded: &mut Issues) {
        for node in &mut loaded.nodes {
            self.status_for(&node.id, &mut node.status_name, &mut node.status_category);
            self.assignee_for(&node.id, &mut node.assignee_id, &mut node.assignee_name);
            // A pending assignee is known. A list of labels that is not known stays not known.
            if self.assignee.contains_key(&node.id) {
                node.unknown &= !crate::issue::unknown::ASSIGNEE;
            }
            self.labels_for(&node.id, &mut node.labels);
            self.parent_for(&node.id, &mut node.parent_id, &mut node.parent_unavailable);
            node.pending = self.notes.get(&node.id).cloned();
        }
    }

    /// Applies the table to the rows of `readIssues`.
    pub fn apply_rows(&self, issues: &mut [IssueRow], links: &mut [crate::store::read::LinkRow]) {
        for row in issues {
            self.status_for(&row.id, &mut row.status_name, &mut row.status_category);
            self.assignee_for(
                &row.id,
                &mut row.assignee_account_id,
                &mut row.assignee_name,
            );
            self.labels_for(&row.id, &mut row.labels);
            self.parent_for(&row.id, &mut row.parent_id, &mut row.parent_unavailable);
        }
        for link in links {
            for end in [&mut link.source, &mut link.target] {
                self.apply_end(end);
            }
        }
    }

    fn apply_end(&self, end: &mut LinkEnd) {
        if end.saved {
            self.status_for(&end.id, &mut end.status_name, &mut end.status_category);
        }
    }

    /// Applies the table to the details pane of one issue: the Status, Assignee, Labels and Parent
    /// properties say the pending value and, in words, why (`In Progress (pending)`). The label
    /// list itself comes from [`Overlay::apply_detail_labels`], before the pane was built.
    pub fn apply_details(&self, issue_id: &str, details: &mut crate::detail_view::DetailsView) {
        for property in &mut details.properties {
            match property.id.as_str() {
                "status" => {
                    if let Some(over) = self.status.get(issue_id).filter(|o| o.name.is_some()) {
                        property.value =
                            format!("{} ({})", over.name.clone().unwrap_or_default(), over.label);
                        property.known = true;
                        // As in `status_for`: "done" waits for Jira, and no category changes nothing.
                        if over.category.as_deref().is_some_and(|new| new != "done") {
                            property.mark = Some(Mark::status(over.category.as_deref()));
                        }
                    }
                }
                "assignee" => {
                    if let Some(over) = self.assignee.get(issue_id) {
                        // The words and the mark change together: never one person's name with
                        // another's initials. An account with no name is someone, not nobody.
                        let account = over.account.as_deref();
                        let (name, mark) = match (account, over.name.as_deref()) {
                            (None, _) => ("Unassigned", Mark::nobody()),
                            (_, name) => (
                                name.unwrap_or("Unknown person"),
                                Mark::person(account, name),
                            ),
                        };
                        property.value = format!("{name} ({})", over.label);
                        property.known = true;
                        property.mark = Some(mark);
                    }
                }
                "labels" => {
                    if let Some(over) = self.labels.get(issue_id) {
                        property.value = format!("{} ({})", property.value, over.label);
                    }
                }
                "parent" => {
                    if let Some(value) = self.parent_value(issue_id) {
                        property.value = value;
                        property.known = true;
                    }
                }
                _ => {}
            }
        }
    }

    /// Applies the table to one issue of the relationships.
    pub fn apply_known(&self, known: &mut Known) {
        if known.saved {
            self.status_for(
                &known.id,
                &mut known.status_name,
                &mut known.status_category,
            );
        }
    }
}

/// The source that the engine sets on its store: the outbox of one site, read for the account of
/// the saved issues.
pub fn source(outbox: Arc<Outbox>, site: String) -> OverlaySource {
    Arc::new(move |store| {
        let account = read::state(store).ok()?.account_id?;
        let loaded = outbox.load(&site, &account).ok()?;
        if loaded.rows.is_empty() && loaded.unreadable.is_empty() {
            return None;
        }
        let table = build(&loaded, &|id| read_started(store, id));
        (!table.is_empty()).then_some(table)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pending::change::fixtures::*;
    use crate::pending::groups::IssueResult;
    use crate::pending::{PendingChange, mark_sending, settle_group};
    use crate::store::outbox::{Extra, Message, Unreadable};

    fn row_of(change: PendingChange, message: Option<Message>) -> Row {
        Row {
            change,
            extra: Extra::default(),
            message,
            dismissed: false,
            created_at: 1,
            finished_at: None,
            auto_boot: None,
            last_check_at: None,
            draft_edit: None,
        }
    }

    fn loaded(rows: Vec<Row>) -> Loaded {
        Loaded {
            rows,
            unreadable: Vec::new(),
        }
    }

    #[test]
    fn a_saved_move_collects_one_entry_per_issue_in_order() {
        let change = moved("m", &["1", "2"], "sprint-3");
        let table = build(&loaded(vec![row_of(change, None)]), &|_| None);
        let first = &table.moves["1"];
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].to_place, "sprint-3");
        assert_eq!(first[0].from_place, "backlog");
        assert_eq!(first[0].state, PendingState::Saved);
        assert_eq!(table.moves["2"][0].seq, 0);
        assert!(table.status.is_empty() && table.assignee.is_empty());
    }

    #[test]
    fn mixed_parts_keep_their_own_state_and_counts() {
        let change = moved("m", &["1", "2"], "sprint-3");
        let sending = mark_sending(&change, 0..2).unwrap();
        let settled = settle_group(
            &sending,
            0..2,
            &[IssueResult::Done, IssueResult::Rejected],
            100,
        )
        .unwrap();
        let table = build(&loaded(vec![row_of(settled, None)]), &|_| None);
        assert_eq!(table.moves["1"][0].state, PendingState::Done);
        assert_eq!(table.moves["2"][0].state, PendingState::Rejected);
    }

    #[test]
    fn a_newer_change_for_one_issue_is_a_second_entry() {
        let first = moved("a", &["1"], "sprint-3");
        let second = moved("b", &["1"], "sprint-5");
        let table = build(
            &loaded(vec![row_of(first, None), row_of(second, None)]),
            &|_| None,
        );
        let entries = &table.moves["1"];
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[1].seq, 1);
        assert!(entries[0].seq < entries[1].seq);
    }

    #[test]
    fn the_mark_in_the_pane_changes_together_with_the_words() {
        use crate::detail_view::marks::MarkKind;
        use crate::detail_view::{BodyState, BodyView, DetailsView, Property};
        use crate::views::StatusKind;
        let property = |id: &str, value: &str, mark: Mark| Property {
            id: id.to_owned(),
            label: id.to_owned(),
            value: value.to_owned(),
            known: true,
            mark: Some(mark),
        };
        let ada = Mark::person(Some("acc-1"), Some("Ada Example"));
        // A pending "done" waits for Jira and an unknown category changes nothing: both keep To do.
        for (account, name, words, kind, initials, category, kept) in [
            (
                Some("acc-2"),
                Some("Sam Sample"),
                "Sam Sample (pending)",
                MarkKind::Person,
                "SS",
                Some("done"),
                StatusKind::Todo,
            ),
            (
                Some("acc-2"),
                None,
                "Unknown person (pending)",
                MarkKind::UnknownPerson,
                "",
                Some("indeterminate"),
                StatusKind::Progress,
            ),
            (
                None,
                None,
                "Unassigned (pending)",
                MarkKind::Nobody,
                "",
                None,
                StatusKind::Todo,
            ),
        ] {
            let mut table = Overlay::default();
            let over = AssigneeOver {
                account: account.map(str::to_owned),
                name: name.map(str::to_owned),
                label: "pending",
            };
            table.assignee.insert("1".to_owned(), over);
            let over = StatusOver {
                id: None,
                name: Some("Next".to_owned()),
                category: category.map(str::to_owned),
                label: "pending",
            };
            table.status.insert("1".to_owned(), over);
            // The same rule as `status_for`, which the header uses.
            let (mut name, mut header) = (None, Some("new".to_owned()));
            table.status_for("1", &mut name, &mut header);
            assert_eq!(Mark::status(header.as_deref()).status, kept);
            let mut details = DetailsView {
                issue_id: "1".to_owned(),
                updated_text: String::new(),
                properties: vec![
                    property("status", "To Do", Mark::status(Some("new"))),
                    property("assignee", "Ada Example", ada.clone()),
                ],
                description: BodyView {
                    state: BodyState::Empty,
                    markdown: String::new(),
                    note: None,
                },
                comments_title: String::new(),
                comments: Vec::new(),
                pull_requests_title: None,
                pull_requests: Vec::new(),
                pull_requests_note: None,
            };
            table.apply_details("1", &mut details);
            let [status, assignee] = &details.properties[..] else {
                panic!("two properties");
            };
            assert_eq!(status.value, "Next (pending)");
            assert_eq!(status.mark.as_ref().unwrap().status, kept);
            let mark = assignee.mark.as_ref().unwrap();
            assert_eq!(assignee.value, words);
            assert_eq!((mark.kind, mark.initials.as_str()), (kind, initials));
        }
    }

    #[test]
    fn a_status_change_never_makes_a_move_entry() {
        let change = status("s", "9", "1", "2");
        let table = build(&loaded(vec![row_of(change, None)]), &|_| None);
        assert!(table.moves.is_empty());
        assert!(table.status.contains_key("9"));
    }

    #[test]
    fn an_unreadable_move_warns_on_its_first_issue_and_makes_no_entry() {
        let mut full = loaded(Vec::new());
        full.unreadable.push(Unreadable {
            local_id: "u".to_owned(),
            issue_id: "1".to_owned(),
            field: "move".to_owned(),
        });
        let table = build(&full, &|_| None);
        assert!(table.moves.is_empty());
        assert!(table.notes["1"].contains("cannot be read"));
    }

    #[test]
    fn an_unreadable_status_still_warns_on_the_list() {
        let mut full = loaded(Vec::new());
        full.unreadable.push(Unreadable {
            local_id: "u".to_owned(),
            issue_id: "1".to_owned(),
            field: "status".to_owned(),
        });
        let table = build(&full, &|_| None);
        assert!(!table.notes.is_empty());
    }

    #[test]
    fn a_move_with_no_in_scope_rows_is_empty() {
        let table = build(&loaded(Vec::new()), &|_| None);
        assert!(table.is_empty());
    }

    #[test]
    fn a_done_move_is_needed_while_no_board_read_is_newer() {
        // Without a store this only checks the pure helper: a missing stamp keeps showing, an
        // older read keeps showing, and the same second does not count as after.
        assert!(move_still_showing(None, Some(200)));
        assert!(move_still_showing(Some(100), Some(200)));
        assert!(move_still_showing(Some(199), Some(200)));
        assert!(!move_still_showing(Some(200), Some(200)));
        assert!(!move_still_showing(Some(500), Some(200)));
        assert!(move_still_showing(Some(500), None));
    }
}
