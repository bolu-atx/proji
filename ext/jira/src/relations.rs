//! What the details pane shows about an issue's parents, children, blockers and other links
//! (story 4.2), ready to draw. Rust reads the saved data ([`read`]) and writes every text. TSX draws
//! the rows and keeps the focus. Nothing here uses the network.
//!
//! - **Order.** Parents (the whole path, the root first), Children, Blocked by, Blocks, Other links.
//!   A section with nothing in it is left out.
//! - **Blockers.** Every blocker rule is in `blockers.rs`: the type name, the order (open first, then
//!   unknown, then done) and the states. An unknown status is never called open or done: its entry
//!   says that it is not known (`state_text`) and has the unknown status icon.
//! - **Other links** are grouped by Jira's name for THEIR direction, as seen from this issue: the
//!   type's outward text if this issue is the source, the inward text if it is the target.
//! - **Saved data wins** over what a link said. An issue that is not saved says so, and shows when
//!   the link said it (`link_data_text`): that may be old.
//! - **Children** show the same done count as the list, with the same note that old closed children
//!   may not be saved. The count leaves out context issues.
//! - **Entries.** Each has a stable `entry_id` (an issue can be in more than one section), an
//!   accessible `name` and `open_key`, the key for "Open in Jira" if it is known.
//!
//! Reading costs a few index lookups and one short list for each section: see `read.rs`.

use std::collections::HashMap;

use nsh_core::prelude::*;

use crate::blockers::{
    BlockerIndex, EndRef, EndState, IssueInput, LinkInput, UNSAVED_ISSUE, cmp_ends, end_state_of,
    is_blocker_type,
};
use crate::store::{Store, StoreError};
use crate::sync::clock::{Shown, readable_stamp};
use crate::views::StatusKind;
use crate::views::load::id_order;
use crate::views::text::{COUNT_TIP, status_kind};

pub mod read;

use read::{Child, Known, Parent, Raw, RawLink};

/// What a row of the relationships is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum RelRowKind {
    /// The title of a section.
    Section,
    /// The title of a group in "Other links".
    Group,
    /// One issue.
    Entry,
}

/// One issue in the relationships, or the issue itself (`subject`).
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct RelEntry {
    /// The issue ID.
    pub id: String,
    /// Identifies this entry in the pane. An issue can be in more than one section.
    pub entry_id: String,
    /// The key, or words for an issue whose key is not known.
    pub key: String,
    /// The key, only if it is known: "Open in Jira" needs it.
    pub open_key: Option<String>,
    /// The title, or `Title not known`.
    pub title: String,
    /// The icon of its status category. Unknown if the category is not known.
    pub status_kind: StatusKind,
    /// The status name, or `Status not known`.
    pub status_name: String,
    /// For a blocker: `Open`, `Done` or `Not known whether it is done`. Not colour alone.
    pub state_text: Option<String>,
    /// True if the issue is saved here.
    pub saved: bool,
    /// For an issue that is not saved: why what is shown is limited.
    pub not_saved_text: Option<String>,
    /// For an issue that is not saved: when the link said what is shown. It may be old.
    pub link_data_text: Option<String>,
    /// The done count of its children, such as `2/4`.
    pub count_text: Option<String>,
    /// What the count means.
    pub count_tip: Option<String>,
    /// A note: a context issue, a parent that is not available.
    pub note: Option<String>,
    /// What a screen reader says.
    pub name: String,
}

/// One row: a section title, a group title or an entry.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct RelRow {
    /// Identifies the row in the pane's list.
    pub id: String,
    /// What the row is.
    pub kind: RelRowKind,
    /// The title of a section or group. Empty for an entry.
    pub text: String,
    /// A line after the title of a section: the path, the blocker summary.
    pub summary: Option<String>,
    /// The done count of a section.
    pub count_text: Option<String>,
    /// What the count means.
    pub count_tip: Option<String>,
    /// A warning about a section, such as a loop in the parents.
    pub note: Option<String>,
    /// The issue, for an entry.
    pub entry: Option<RelEntry>,
}

/// The relationships of one issue.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct RelationsView {
    /// The issue ID.
    pub issue_id: String,
    /// The revision of the saved data these were read at.
    pub revision: u32,
    /// The issue itself, as saved or as a link says: the pane's header when the issue is not a row of the list.
    pub subject: RelEntry,
    /// The rows in order. Empty if the issue has no relationships.
    pub rows: Vec<RelRow>,
    /// The nearest parent, for "Open the parent".
    pub parent_id: Option<String>,
    /// Every parent on the path, nearest first. Opening an issue in the list uses it to open the closed rows above it.
    pub ancestor_ids: Vec<String>,
    /// The first child, for "Open the first child".
    pub first_child_id: Option<String>,
    /// The first open blocker, for "Open the first open blocker".
    pub first_open_blocker_id: Option<String>,
    /// Said when the issue is shown but is not in the list's rows.
    pub outside_text: String,
}

/// The answer to a read of relationships.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct RelationsRead {
    /// The issue ID that was asked for.
    pub issue_id: String,
    /// The relationships, or none if the saved issues are not open.
    pub relations: Option<RelationsView>,
    /// Why there are none.
    pub text: Option<String>,
}

/// Said when the issue shown is not in the list.
pub const OUTSIDE: &str = "This issue is not in the list you are looking at. Change the view or the filters to see it there.";

/// The sentence of a read when the saved issues are not open.
pub fn closed_text() -> String {
    "The saved issues are not open.".to_owned()
}

fn plural(count: usize, word: &str) -> String {
    if count == 1 {
        format!("1 {word}")
    } else {
        format!("{count} {word}s")
    }
}

fn entry(entry_id: String, known: &Known, blocker: bool, shown: &Shown) -> RelEntry {
    let key = known
        .key
        .clone()
        .unwrap_or_else(|| UNSAVED_ISSUE.to_owned());
    let title = known
        .summary
        .clone()
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "Title not known".to_owned());
    let category = known.status_category.as_deref();
    let status_name = known
        .status_name
        .clone()
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "Status not known".to_owned());
    let state_text = blocker.then(|| {
        match end_state_of(category) {
            EndState::Open => "Open",
            EndState::Done => "Done",
            EndState::Unknown => "Not known whether it is done",
        }
        .to_owned()
    });
    let not_saved_text = (!known.saved).then(|| {
        if known.key.is_some() || known.summary.is_some() || known.status_name.is_some() {
            "Not saved here. Only what a link says is known.".to_owned()
        } else {
            "Not saved here. Only its ID is known.".to_owned()
        }
    });
    let link_data_text = if known.saved {
        None
    } else {
        known.link_fetched_at.as_deref().map(|at| {
            format!(
                "What the link says is from {}. It may be old.",
                readable_stamp(at, shown)
            )
        })
    };
    let note = known.context.then(|| "Saved only as a parent.".to_owned());
    build_name(RelEntry {
        id: known.id.clone(),
        entry_id,
        open_key: known.key.clone(),
        key,
        title,
        status_kind: status_kind(category),
        status_name,
        state_text,
        saved: known.saved,
        not_saved_text,
        link_data_text,
        count_text: None,
        count_tip: None,
        note,
        name: String::new(),
    })
}

/// Writes the accessible name from the other fields, so that it can never disagree with them.
fn build_name(mut entry: RelEntry) -> RelEntry {
    let mut name = format!(
        "{}, {}. Status: {}.",
        entry.key, entry.title, entry.status_name
    );
    let mut add = |text: &Option<String>| {
        if let Some(text) = text {
            name.push(' ');
            name.push_str(text.trim_end_matches('.'));
            name.push('.');
        }
    };
    add(&entry.state_text);
    if let Some(count) = &entry.count_text {
        add(&Some(format!("{count} done")));
    }
    add(&entry.not_saved_text);
    add(&entry.link_data_text);
    add(&entry.note);
    entry.name = name;
    entry
}

fn section(id: &str, text: &str) -> RelRow {
    RelRow {
        id: format!("section:{id}"),
        kind: RelRowKind::Section,
        text: text.to_owned(),
        summary: None,
        count_text: None,
        count_tip: None,
        note: None,
        entry: None,
    }
}

fn entry_row(entry: RelEntry) -> RelRow {
    RelRow {
        id: entry.entry_id.clone(),
        kind: RelRowKind::Entry,
        text: String::new(),
        summary: None,
        count_text: None,
        count_tip: None,
        note: None,
        entry: Some(entry),
    }
}

fn parent_rows(raw: &Raw, shown: &Shown) -> Vec<RelRow> {
    // A loop back to the issue itself leaves no parent to show, but the
    // section still says where the path stops.
    if raw.parents.is_empty() && !raw.looped {
        return Vec::new();
    }
    let mut head = section("parents", "Parents");
    // The root first: `APP-100 > APP-142`.
    let ordered: Vec<&Parent> = raw.parents.iter().rev().collect();
    if !ordered.is_empty() {
        head.summary = Some(
            ordered
                .iter()
                .map(|p| {
                    p.known
                        .key
                        .clone()
                        .unwrap_or_else(|| UNSAVED_ISSUE.to_owned())
                })
                .collect::<Vec<_>>()
                .join(" > "),
        );
    }
    head.note = if raw.looped {
        Some("The parents form a loop, so the path stops before it repeats.".to_owned())
    } else if raw.too_deep {
        Some("The path is too long, so it stops here. Some parents are not shown.".to_owned())
    } else {
        None
    };
    let mut rows = vec![head];
    for parent in ordered {
        let mut item = entry(
            format!("parents:{}", parent.known.id),
            &parent.known,
            false,
            shown,
        );
        if parent.unavailable {
            item.key = "Parent not available".to_owned();
            item.note =
                Some("Jira says that this parent is not available to this account.".to_owned());
            item = build_name(item);
        }
        rows.push(entry_row(item));
    }
    rows
}

fn child_rows(raw: &Raw, shown: &Shown) -> Vec<RelRow> {
    // Every saved child shows, also one that the parents path shows (a
    // loop): hiding it would lose a real child, and an issue can be in
    // two sections (docs/relationships.md).
    if raw.children.is_empty() {
        return Vec::new();
    }
    // The order of the list's default sort: oldest first, no date last, then by ID.
    let mut children: Vec<&Child> = raw.children.iter().collect();
    children.sort_by(|a, b| {
        a.created
            .is_none()
            .cmp(&b.created.is_none())
            .then_with(|| a.created.cmp(&b.created))
            .then_with(|| id_order(&a.known.id, &b.known.id))
    });
    let counted: Vec<&&Child> = children.iter().filter(|c| !c.known.context).collect();
    let done = counted
        .iter()
        .filter(|c| c.known.status_category.as_deref() == Some("done"))
        .count();
    let mut head = section("children", "Children");
    if !counted.is_empty() {
        head.count_text = Some(format!("{done}/{}", counted.len()));
        head.count_tip = Some(COUNT_TIP.to_owned());
    }
    let mut rows = vec![head];
    for child in children {
        let mut item = entry(
            format!("children:{}", child.known.id),
            &child.known,
            false,
            shown,
        );
        if child.below_total > 0 {
            item.count_text = Some(format!("{}/{}", child.below_done, child.below_total));
            item.count_tip = Some(COUNT_TIP.to_owned());
            item = build_name(item);
        }
        rows.push(entry_row(item));
    }
    rows
}

/// Blocked by and Blocks, and the first open blocker.
fn blocker_rows(raw: &Raw, shown: &Shown) -> (Vec<RelRow>, Option<String>) {
    let blockers: Vec<&RawLink> = raw
        .links
        .iter()
        .filter(|link| is_blocker_type(&link.type_name))
        .collect();
    if blockers.is_empty() {
        return (Vec::new(), None);
    }
    let input = |known: &Known| IssueInput {
        id: known.id.clone(),
        key: known.key.clone(),
        status_category: known.status_category.clone(),
        start: None,
        due: None,
    };
    let mut known: HashMap<&str, &Known> = HashMap::new();
    let mut issues = vec![input(&raw.subject)];
    for link in &blockers {
        if known.insert(link.other.id.as_str(), &link.other).is_none() {
            issues.push(input(&link.other));
        }
    }
    let links: Vec<LinkInput> = blockers
        .iter()
        .map(|link| {
            let (source, target) = if link.outgoing {
                (raw.subject.id.clone(), link.other.id.clone())
            } else {
                (link.other.id.clone(), raw.subject.id.clone())
            };
            LinkInput {
                id: link.id.clone(),
                type_name: link.type_name.clone(),
                source,
                target,
            }
        })
        .collect();
    let index = BlockerIndex::build(&issues, &links);
    let Some(report) = index.report(&raw.subject.id) else {
        return (Vec::new(), None);
    };
    let rows_of = |prefix: &str, ends: &[EndRef]| -> Vec<RelRow> {
        ends.iter()
            .filter_map(|end| known.get(end.id.as_str()))
            .map(|other| entry_row(entry(format!("{prefix}:{}", other.id), other, true, shown)))
            .collect()
    };
    let mut rows = Vec::new();
    if !report.all_blockers.is_empty() {
        let mut head = section("blocked-by", "Blocked by");
        head.summary = Some(if !report.open.is_empty() {
            report.open_count_text()
        } else if !report.unknown.is_empty() {
            report.unknown_text().trim_end_matches('.').to_owned()
        } else {
            "All blockers are done".to_owned()
        });
        rows.push(head);
        rows.extend(rows_of("blocked-by", &report.all_blockers));
    }
    if !report.all_blocked.is_empty() {
        let mut head = section("blocks", "Blocks");
        head.summary = Some(format!(
            "Blocks {}",
            plural(report.all_blocked.len(), "issue")
        ));
        rows.push(head);
        rows.extend(rows_of("blocks", &report.all_blocked));
    }
    let first_open = report.open.first().map(|end| end.id.clone());
    (rows, first_open)
}

fn link_rows(raw: &Raw, shown: &Shown) -> Vec<RelRow> {
    let mut groups: Vec<(String, Vec<&RawLink>)> = Vec::new();
    for link in raw.links.iter().filter(|l| !is_blocker_type(&l.type_name)) {
        let text = if link.outgoing {
            &link.outward
        } else {
            &link.inward
        };
        let name = if text.trim().is_empty() {
            link.type_name.trim().to_owned()
        } else {
            text.trim().to_owned()
        };
        match groups.iter_mut().find(|(group, _)| *group == name) {
            Some((_, list)) => list.push(link),
            None => groups.push((name, vec![link])),
        }
    }
    if groups.is_empty() {
        return Vec::new();
    }
    groups.sort_by_key(|(name, _)| name.to_lowercase());
    let mut rows = vec![section("links", "Other links")];
    for (name, mut list) in groups {
        list.sort_by(|a, b| {
            let end = |l: &RawLink| EndRef {
                id: l.other.id.clone(),
                key: l.other.key.clone(),
            };
            cmp_ends(&end(a), &end(b)).then_with(|| a.id.cmp(&b.id))
        });
        rows.push(RelRow {
            id: format!("group:links:{name}"),
            kind: RelRowKind::Group,
            text: name,
            summary: None,
            count_text: None,
            count_tip: None,
            note: None,
            entry: None,
        });
        for link in list {
            rows.push(entry_row(entry(
                format!("link:{}", link.id),
                &link.other,
                false,
                shown,
            )));
        }
    }
    rows
}

/// The view of what [`read::read`] returned. Pure.
pub fn build(raw: &Raw, shown: &Shown) -> RelationsView {
    let mut rows = parent_rows(raw, shown);
    rows.extend(child_rows(raw, shown));
    let (blockers, first_open) = blocker_rows(raw, shown);
    rows.extend(blockers);
    rows.extend(link_rows(raw, shown));
    let first_child_id = rows
        .iter()
        .skip_while(|row| row.id != "section:children")
        .nth(1)
        .and_then(|row| row.entry.as_ref())
        .filter(|entry| entry.entry_id.starts_with("children:"))
        .map(|entry| entry.id.clone());
    RelationsView {
        issue_id: raw.subject.id.clone(),
        revision: u32::try_from(raw.revision).unwrap_or(u32::MAX),
        subject: entry("subject".to_owned(), &raw.subject, false, shown),
        rows,
        parent_id: raw.parents.first().map(|p| p.known.id.clone()),
        ancestor_ids: raw.parents.iter().map(|p| p.known.id.clone()).collect(),
        first_child_id,
        first_open_blocker_id: first_open,
        outside_text: OUTSIDE.to_owned(),
    }
}

/// Reads and builds the relationships of one issue. Blocking: SQLite. Never touches the network.
pub fn view(store: &Store, issue_id: &str, shown: &Shown) -> Result<RelationsView, StoreError> {
    let mut raw = read::read(store, issue_id)?;
    let overlay = store.overlay();
    if let Some(overlay) = &overlay {
        overlay.apply_known(&mut raw.subject);
        for parent in &mut raw.parents {
            overlay.apply_known(&mut parent.known);
        }
        for child in &mut raw.children {
            overlay.apply_known(&mut child.known);
        }
        for link in &mut raw.links {
            overlay.apply_known(&mut link.other);
        }
    }
    let mut view = build(&raw, shown);
    // Story 8.12: the parents here are read in SQL, so an open parent change shows as words only.
    if let Some(note) = overlay.and_then(|o| o.parent_note(issue_id)) {
        match view.rows.iter_mut().find(|row| row.id == "section:parents") {
            Some(head) => {
                head.note = Some(match head.note.take() {
                    Some(old) => format!("{old} {note}"),
                    None => note,
                });
            }
            None => {
                let mut head = section("parents", "Parents");
                head.note = Some(note);
                view.rows.insert(0, head);
            }
        }
    }
    Ok(view)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(id: &str, key: Option<&str>, category: Option<&str>) -> Known {
        Known {
            id: id.to_owned(),
            saved: true,
            key: key.map(str::to_owned),
            summary: Some(format!("Title of {id}")),
            status_category: category.map(str::to_owned),
            ..Known::default()
        }
    }

    #[test]
    fn an_unsaved_unknown_issue_is_never_open_or_done() {
        let mut other = known("9", None, None);
        other.saved = false;
        other.summary = None;
        let shown = Shown {
            now: std::time::SystemTime::UNIX_EPOCH,
            mono: std::time::Duration::ZERO,
            zone: crate::sync::clock::fixed_zone(0),
        };
        let item = entry("x".to_owned(), &other, true, &shown);
        assert_eq!(item.status_kind, StatusKind::Unknown);
        assert_eq!(
            item.state_text.as_deref(),
            Some("Not known whether it is done")
        );
        assert_eq!(item.key, UNSAVED_ISSUE);
        assert!(item.open_key.is_none());
        assert!(item.name.contains("Only its ID is known."), "{}", item.name);
    }
}
