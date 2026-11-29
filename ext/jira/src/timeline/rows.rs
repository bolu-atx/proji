//! Which rows the timeline shows.
//!
//! The input lists every saved issue in tree order and marks the rows that are open. The timeline
//! draws only open rows. One filter shows only the issues with no dates of their own, with their
//! parents kept (dimmed when the parent does have dates).

use crate::timeline::TimelineIssue;

/// Which rows to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RowFilter {
    /// Every open row, in tree order.
    #[default]
    All,
    /// Only the open issues with no dates of their own, and their parents, in tree order.
    WithoutDates,
}

/// One row to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowRef {
    /// The issue's index in the input list. It identifies the row, together with its issue ID.
    pub index: usize,
    /// True when the row is kept only as a parent and does not match the filter.
    pub dimmed: bool,
}

/// True when the issue has neither a start nor a due day of its own. A calculated range does not
/// count: it comes from the children.
fn has_no_dates(issue: &TimelineIssue) -> bool {
    issue.start.is_none() && issue.due.is_none()
}

/// Marks the matching rows and every parent above them. Each parent is marked at most once, so
/// the walk is linear in the issues even when many rows match, and a loop of parents stops at the
/// first parent that is already marked.
fn keep_with_parents(issues: &[TimelineIssue]) -> Vec<bool> {
    let total = issues.len();
    let mut matches = vec![false; total];
    let mut keep = vec![false; total];
    for (at, issue) in issues.iter().enumerate() {
        matches[at] = has_no_dates(issue);
        keep[at] = matches[at];
    }
    for at in 0..total {
        if !matches[at] {
            continue;
        }
        let mut parent = issues[at].parent.filter(|&parent| parent != at);
        let mut steps = 0usize;
        while let Some(above) = parent {
            if above >= total || keep[above] {
                break;
            }
            keep[above] = true;
            parent = issues[above].parent.filter(|&next| next != above);
            steps += 1;
            if steps > total {
                break;
            }
        }
    }
    keep
}

/// The position in `rows` of each issue, or `u32::MAX` when the issue is not a row. It is made
/// once, when the timeline is built, so a frame never walks every issue to place a link.
pub fn positions(rows: &[RowRef], issue_count: usize) -> Vec<u32> {
    let mut positions = vec![u32::MAX; issue_count];
    for (at, row) in rows.iter().enumerate() {
        if row.index < issue_count {
            positions[row.index] = u32::try_from(at).unwrap_or(u32::MAX);
        }
    }
    positions
}

/// The open rows the filter shows, in the input's order (tree order).
pub fn build(issues: &[TimelineIssue], filter: RowFilter) -> Vec<RowRef> {
    match filter {
        RowFilter::All => (0..issues.len())
            .filter(|&at| issues[at].open)
            .map(|index| RowRef {
                index,
                dimmed: false,
            })
            .collect(),
        RowFilter::WithoutDates => {
            let keep = keep_with_parents(issues);
            (0..issues.len())
                .filter(|&at| issues[at].open)
                .filter(|&at| keep[at])
                .map(|index| RowRef {
                    index,
                    dimmed: !has_no_dates(&issues[index]),
                })
                .collect()
        }
    }
}

#[cfg(test)]
#[path = "rows_tests.rs"]
mod tests;
