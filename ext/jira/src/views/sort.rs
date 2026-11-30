//! The sort of the list (story 4.3). Rust owns it: TSX sends a key and a direction.
//!
//! - Created, updated, priority, key, due date or assignee, each ascending or reversed. The default
//!   is created, oldest first.
//! - **Unknown values go last in both directions** (an issue with no creation date, no priority).
//! - The key sorts by project, then by the NUMBER: `APP-9` comes before `APP-10`.
//! - The priority never sorts by name or ID. It follows the site's order, saved by the full sync
//!   (`priorities`). A priority that is not in that order goes after the known ones, by name (the
//!   direction applies to the name too), and an issue with no priority goes last.
//! - Equal values break the tie by issue ID as a number, always ascending, so the order is the same
//!   on every read.
//! - Only the order is made here. The layouts use it among issues that share a parent (tree) or a
//!   group (status).

use std::cmp::Ordering;

use nsh_core::prelude::*;

use crate::day::Day;
use crate::issue::unknown;
use crate::views::load::{Node, id_order};

/// What the list is sorted by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum SortKey {
    /// When the issue was created. Ascending is oldest first.
    Created,
    /// When the issue last changed. Ascending is oldest first.
    Updated,
    /// The site's priority order. Ascending is the highest priority first.
    Priority,
    /// The issue key, by project and then by number. Ascending is the lowest first.
    Key,
    /// The due date. Ascending is the earliest first. No date goes after every date, and a date that
    /// is not known after that, in both directions.
    Due,
    /// The assignee's name. Ascending is A to Z. Nobody goes after every name, and an assignee that
    /// is not known after that, in both directions.
    Assignee,
}

/// Every key, in the order the menu shows them.
pub const KEYS: [SortKey; 6] = [
    SortKey::Updated,
    SortKey::Created,
    SortKey::Priority,
    SortKey::Key,
    SortKey::Due,
    SortKey::Assignee,
];

/// The name of a key.
pub fn name(key: SortKey) -> &'static str {
    match key {
        SortKey::Created => "Created",
        SortKey::Updated => "Updated",
        SortKey::Priority => "Priority",
        SortKey::Key => "Key",
        SortKey::Due => "Due date",
        SortKey::Assignee => "Assignee",
    }
}

/// What a direction means for a key.
fn direction(key: SortKey, reverse: bool) -> &'static str {
    match (key, reverse) {
        (SortKey::Created | SortKey::Updated, false) => "oldest first",
        (SortKey::Created | SortKey::Updated, true) => "newest first",
        (SortKey::Priority, false) => "highest first",
        (SortKey::Priority, true) => "lowest first",
        (SortKey::Key, false) => "lowest first",
        (SortKey::Key, true) => "highest first",
        (SortKey::Due, false) => "earliest first",
        (SortKey::Due, true) => "latest first",
        (SortKey::Assignee, false) => "A to Z",
        (SortKey::Assignee, true) => "Z to A",
    }
}

/// `Created, oldest first`.
pub fn text(key: SortKey, reverse: bool) -> String {
    format!("{}, {}", name(key), direction(key, reverse))
}

/// One sort the menu offers.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct SortOption {
    /// The key.
    pub key: SortKey,
    /// Its name, such as `Updated`.
    pub text: String,
}

/// The sort that the list has now, and the ones it offers. All words are Rust's.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct SortInfo {
    /// The key that sorts the rows on screen.
    pub key: SortKey,
    /// True if the direction is reversed.
    pub reverse: bool,
    /// The sort in words, such as `Created, oldest first`.
    pub text: String,
    /// The name a screen reader says for the sort control.
    pub name: String,
    /// Every key.
    pub options: Vec<SortOption>,
}

/// The sort information for a read.
pub fn info(key: SortKey, reverse: bool) -> SortInfo {
    let words = text(key, reverse);
    SortInfo {
        key,
        reverse,
        name: format!("Sort. Now: {words}"),
        text: words,
        options: KEYS
            .iter()
            .map(|&key| SortOption {
                key,
                text: name(key).to_owned(),
            })
            .collect(),
    }
}

/// `APP-10` as `("APP", 10)`. A key that does not look like that sorts by its whole text after the
/// numbered keys of its project.
pub(crate) fn key_parts(key: &str) -> (&str, u64) {
    match key.rsplit_once('-') {
        Some((project, number))
            if !number.is_empty() && number.bytes().all(|c| c.is_ascii_digit()) =>
        {
            (project, number.parse().unwrap_or(u64::MAX))
        }
        _ => (key, u64::MAX),
    }
}

/// 0: the value is known and ranks. 1: only the name is known (priority). 2: unknown, always last.
fn tier(node: &Node, key: SortKey) -> u8 {
    match key {
        SortKey::Created => u8::from(node.created.is_none()) * 2,
        SortKey::Updated => u8::from(node.updated.is_none()) * 2,
        SortKey::Key => 0,
        SortKey::Priority => match (node.priority_pos, node.priority_name.is_some()) {
            (Some(_), _) => 0,
            (None, true) => 1,
            (None, false) => 2,
        },
        SortKey::Due => match (node.unknown & unknown::DUE != 0, &node.due) {
            (true, _) => 2,
            (false, None) => 1,
            // A date that cannot be read is not known.
            (false, Some(due)) => u8::from(due.get(..10).and_then(Day::parse).is_none()) * 2,
        },
        SortKey::Assignee => match (&node.assignee_name, &node.assignee_id) {
            _ if node.unknown & unknown::ASSIGNEE != 0 => 2,
            (Some(_), _) => 0,
            (None, None) => 1,
            (None, Some(_)) => 2,
        },
    }
}

fn within(a: &Node, b: &Node, key: SortKey) -> Ordering {
    match key {
        SortKey::Created => a.created.cmp(&b.created),
        SortKey::Updated => a.updated.cmp(&b.updated),
        SortKey::Key => key_parts(&a.key)
            .cmp(&key_parts(&b.key))
            .then_with(|| a.key.cmp(&b.key)),
        SortKey::Priority => match (a.priority_pos, b.priority_pos) {
            (Some(x), Some(y)) => x.cmp(&y),
            _ => (a.priority_name.as_deref().map(str::to_lowercase))
                .cmp(&b.priority_name.as_deref().map(str::to_lowercase))
                .then_with(|| a.priority_name.cmp(&b.priority_name)),
        },
        SortKey::Due => a.due.cmp(&b.due),
        SortKey::Assignee => (a.assignee_name.as_deref().map(str::to_lowercase))
            .cmp(&b.assignee_name.as_deref().map(str::to_lowercase))
            .then_with(|| a.assignee_name.cmp(&b.assignee_name)),
    }
}

/// How two issues compare in this sort.
pub fn compare(a: &Node, b: &Node, key: SortKey, reverse: bool) -> Ordering {
    tier(a, key)
        .cmp(&tier(b, key))
        .then_with(|| {
            let order = within(a, b, key);
            if reverse { order.reverse() } else { order }
        })
        .then_with(|| id_order(&a.id, &b.id))
}

/// The place of each node in the sort, so that sorting children is a sort of small numbers.
pub fn ranks(nodes: &[Node], key: SortKey, reverse: bool) -> Vec<usize> {
    let mut order: Vec<usize> = (0..nodes.len()).collect();
    order.sort_by(|&a, &b| compare(&nodes[a], &nodes[b], key, reverse));
    let mut rank = vec![0; nodes.len()];
    for (place, &index) in order.iter().enumerate() {
        rank[index] = place;
    }
    rank
}
