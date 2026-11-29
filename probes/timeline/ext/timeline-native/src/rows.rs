//! The rows a `List` shows: what the name column draws and what a screen reader reads. The name is
//! built here, from the data, so it never depends on what the date lane draws.

use nsh_core::prelude::JsObject;
use proji_fixture::{Issue, StatusCategory};

use crate::dates::Display;

/// One open row of the tree, ready to draw.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct Row {
    /// The issue's numeric ID. It is the row's key, not the key shown to people.
    pub id: String,
    /// The issue key, such as `APP-120`.
    pub key: String,
    /// The title.
    pub title: String,
    /// How deep the issue is: 0 at the top. The indent is TSX's.
    pub level: u32,
    /// The status's name.
    pub status: String,
    /// The status category: `todo`, `progress` or `done`.
    pub status_category: String,
    /// Whether the row opens and closes. The arrow is TSX's.
    pub has_children: bool,
    /// The ID of the parent, when the issue has one.
    pub parent_id: Option<String>,
    /// What a screen reader reads for this row: key, title, level, status, dates and warnings. It
    /// contains everything the lane draws and does not depend on it.
    pub accessible_name: String,
}

/// The row of one issue. `has_children` comes from the tree, not from the issue.
pub fn row(issue: &Issue, display: &Display, today: crate::day::Day, has_children: bool) -> Row {
    Row {
        id: issue.id.clone(),
        key: issue.key.clone(),
        title: issue.title.clone(),
        level: u32::from(issue.level),
        status: issue.status.clone(),
        status_category: issue.status_category.name().to_owned(),
        has_children,
        parent_id: issue.parent_id.clone(),
        accessible_name: accessible_name(issue, display, today),
    }
}

/// What a screen reader reads: `APP-120 Store by ID, level 2, In Progress, start 2026-01-05, due
/// 2026-02-10, overdue`.
pub fn accessible_name(issue: &Issue, display: &Display, today: crate::day::Day) -> String {
    use std::fmt::Write as _;
    let mut name = format!(
        "{} {}, level {}, {}",
        issue.key,
        issue.title,
        issue.level + 1,
        issue.status
    );
    if let Some((start, due)) = display.invalid() {
        let _ = write!(
            name,
            ", start after due: start {} is after due {}",
            start.format(),
            due.format()
        );
    } else {
        if let Some(start) = display.start {
            let _ = write!(name, ", start {}", start.format());
        }
        if let Some(due) = display.due {
            let _ = write!(name, ", due {}", due.format());
        }
        if !display.has_own() {
            match display.calculated {
                Some((begin, end)) => {
                    let _ = write!(
                        name,
                        ", calculated from children, {} to {}",
                        begin.format(),
                        end.format()
                    );
                }
                None => name.push_str(", no dates"),
            }
        }
    }
    if display.overdue(today, issue.status_category == StatusCategory::Done) {
        name.push_str(", overdue");
    }
    if display.children_outside {
        name.push_str(", a descendant is outside its dates");
    }
    name
}
