//! Deterministic fake batches. Parent choices are restricted to roots to prevent cycles.
use crate::{fixture::IssueRow, store::StoredIssue};
use std::collections::HashMap;

pub struct Batch {
    pub changed: Vec<StoredIssue>,
    pub removed: Vec<String>,
}

pub fn prepare(rows: &[StoredIssue], seed: u32, round: u32, size: usize) -> Batch {
    let mut changed = Vec::new();
    let mut removed = Vec::new();
    if rows.is_empty() {
        return Batch { changed, removed };
    }
    let offset = (seed as usize * 31 + round as usize * 17) % rows.len();
    for n in 0..size.min(rows.len()) {
        let mut row = rows[(offset + n) % rows.len()].clone();
        match (round as usize + n) % 8 {
            0 => row.issue.title = format!("Background {round}: {}", row.issue.key),
            1 => {
                let done = row.issue.status_category != "done";
                row.issue.status = if done { "Done" } else { "To Do" }.into();
                row.issue.status_category = if done { "done" } else { "todo" }.into();
            }
            2 => row.position = -(round as f64 * 10000.0 + n as f64),
            3 => {
                row.issue.parent_id = None;
                row.issue.level = 0;
            }
            4 => {
                // A subtree moves together with this issue; choose a different existing root,
                // only when this issue is not itself a root. Roots cannot become descendants.
                if row.issue.parent_id.is_some() {
                    row.issue.parent_id = rows
                        .iter()
                        .find(|r| r.issue.parent_id.is_none() && r.issue.id != row.issue.id)
                        .map(|r| r.issue.id.clone());
                }
            }
            5 => {
                removed.push(row.issue.id.clone());
                continue;
            }
            6 | 7 => {
                let parent = (1_000_000_u64 + u64::from(round) * 10000 + n as u64).to_string();
                row.issue.id = parent.clone();
                row.issue.key = format!("NEW-{round}-{n}");
                row.issue.parent_id = None;
                row.issue.level = 0;
                row.issue.title = format!("Added parent {round}-{n}");
                let mut child = row.clone();
                child.issue.id = format!("{parent}1");
                child.issue.key.push_str("-child");
                child.issue.parent_id = Some(parent);
                child.issue.level = 1;
                changed.push(child);
            }
            _ => unreachable!(),
        }
        changed.push(row);
    }
    // Removing a parent leaves its children at the top level, like an unavailable Jira parent.
    // Batch preparation, including this relationship repair, finishes before the transaction.
    for row in rows {
        if row
            .issue
            .parent_id
            .as_ref()
            .is_some_and(|id| removed.contains(id))
            && !removed.contains(&row.issue.id)
        {
            let mut row = changed
                .iter()
                .find(|r| r.issue.id == row.issue.id)
                .cloned()
                .unwrap_or_else(|| row.clone());
            row.issue.parent_id = None;
            row.issue.level = 0;
            changed.retain(|r| r.issue.id != row.issue.id);
            changed.push(row);
        }
    }
    changed.retain(|r| !removed.contains(&r.issue.id));
    // A row moved under a root that this batch removes becomes a root too.
    for row in &mut changed {
        if row
            .issue
            .parent_id
            .as_ref()
            .is_some_and(|id| removed.contains(id))
        {
            row.issue.parent_id = None;
            row.issue.level = 0;
        }
    }
    Batch { changed, removed }
}

/// The user's "Update 100", as one change of the writer's current rows: only the title, status and
/// status category of issues that still exist change. Parents, positions and removals stay as the
/// database has them, so an old copy of a row can never undo a newer batch or make a cycle.
pub fn edits(rows: &[StoredIssue], edits: &[IssueRow]) -> Batch {
    let by_id: HashMap<&str, &IssueRow> = edits.iter().map(|e| (e.id.as_str(), e)).collect();
    let changed = rows
        .iter()
        .filter_map(|row| {
            let edit = by_id.get(row.issue.id.as_str())?;
            let mut row = row.clone();
            row.issue.title = edit.title.clone();
            row.issue.status = edit.status.clone();
            row.issue.status_category = edit.status_category.clone();
            Some(row)
        })
        .collect();
    Batch {
        changed,
        removed: Vec::new(),
    }
}
