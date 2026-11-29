//! The ONE function that puts open changes on top of synced values (story 8.1 to 8.3, rule 7).
//! Every reader that shows a status or an assignee calls [`Overlay::for_store`] and applies the
//! result: the list, tree, status groups, filters and choices, counts (`views::load`), the
//! timeline, `readIssues`, the relationships and the details pane. `pending::show` decides, per
//! change, what shows (`shown_status`, `shown_assignee`). This module only collects the changes
//! of the current site and account and keeps a plain table.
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
//! - **Scope.** Only rows of the current site and account are read. Rows of another account are
//!   never loaded here.
//! - **A sync never changes a change.** This table is built from the outbox on each read. The
//!   per-issue read start is `issues.fetched_at` (the start of the sync that saved the row). A
//!   sync that started before a change was done never brings back the old value, because of
//!   `fresh_from`. Syncs run one at a time (the sync lock), so a later sync is never older than the
//!   stored one, except when the wall clock jumps back: then `fresh_from` is not reached and the new
//!   value keeps showing until a later read, which is the safe side.

use std::collections::HashMap;
use std::sync::Arc;

use rusqlite::OptionalExtension;

use crate::pending::{PendingState, ShowFlag, shown_assignee, shown_status};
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

/// What the open changes put on the issues. Empty when there is nothing to show.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Overlay {
    /// Status values by issue ID. The synced category stays when the change leads to `done`.
    pub status: HashMap<String, StatusOver>,
    /// Assignee values by issue ID.
    pub assignee: HashMap<String, AssigneeOver>,
    /// The words for each issue that has a change that shows or a message that stays.
    pub notes: HashMap<String, String>,
}

/// Seconds since 1970 of a saved `YYYY-MM-DDTHH:MM:SSZ`, or `None`.
fn secs(text: &str) -> Option<i64> {
    let at = parse_stamp(text)?;
    let d = at.duration_since(std::time::UNIX_EPOCH).ok()?;
    i64::try_from(d.as_secs()).ok()
}

/// When the read that made the saved values of an issue started: `issues.fetched_at`.
pub fn read_started(store: &Store, issue_id: &str) -> Option<i64> {
    let text: Option<String> = store
        .read(|tx| {
            Ok(tx
                .query_row(
                    "SELECT fetched_at FROM issues WHERE id = ?1",
                    [issue_id],
                    |row| row.get(0),
                )
                .optional()?)
        })
        .ok()?;
    secs(&text?)
}

/// True while a `Done` change must keep showing: the issue is saved, and no read newer than the
/// change is saved yet. An issue that is not saved shows nothing, so its old change may go.
pub fn needed_for_display(store: &Store, row: &Row) -> bool {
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
        self.status.is_empty() && self.assignee.is_empty() && self.notes.is_empty()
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

    /// Applies the table to the loaded issues of the views, the filters, the choices, the counts
    /// and the timeline. The blocked markers are NOT recalculated: they stay from synced values.
    pub fn apply_loaded(&self, loaded: &mut Issues) {
        for node in &mut loaded.nodes {
            self.status_for(&node.id, &mut node.status_name, &mut node.status_category);
            self.assignee_for(&node.id, &mut node.assignee_id, &mut node.assignee_name);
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

    /// Applies the table to the details pane of one issue: the Status and Assignee properties say
    /// the pending value and, in words, why (`In Progress (pending)`).
    pub fn apply_details(&self, issue_id: &str, details: &mut crate::detail_view::DetailsView) {
        for property in &mut details.properties {
            match property.id.as_str() {
                "status" => {
                    if let Some(over) = self.status.get(issue_id).filter(|o| o.name.is_some()) {
                        property.value =
                            format!("{} ({})", over.name.clone().unwrap_or_default(), over.label);
                        property.known = true;
                    }
                }
                "assignee" => {
                    if let Some(over) = self.assignee.get(issue_id) {
                        let name = over.name.clone().unwrap_or_else(|| "Unassigned".to_owned());
                        property.value = format!("{name} ({})", over.label);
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
