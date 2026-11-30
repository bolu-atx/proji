//! What to select after a read.

use crate::views::ViewRow;

/// The issue of a row ID: the part after the group for a row of the label grouping
/// (`<group>/<issue>`), else the ID itself.
pub fn issue_of(row: &str) -> &str {
    match row.rsplit_once('/') {
        Some((group, issue)) if group.starts_with("group:label:") => issue,
        _ => row,
    }
}

/// The selected row if it shows. Else `anchor` (the parent or group that hides it). Else the first
/// row of the same issue (the grouping or the layout changed). Else the row in the same place as
/// before, or the last one. With no place: the first row that is not dimmed. Else nothing.
pub fn pick(
    rows: &[ViewRow],
    selected: Option<&str>,
    anchor: Option<&str>,
    index: Option<u32>,
) -> Option<String> {
    let shows = |id: &str| rows.iter().any(|row| row.id == id);
    if let Some(id) = selected.filter(|id| shows(id)) {
        return Some(id.to_owned());
    }
    if let Some(id) = anchor.filter(|id| shows(id)) {
        return Some(id.to_owned());
    }
    if let Some(issue) = selected.map(issue_of)
        && let Some(row) = rows.iter().find(|row| row.issue_id == issue)
    {
        return Some(row.id.clone());
    }
    let last = rows.len().checked_sub(1)?;
    let at = match index {
        Some(place) => usize::try_from(place).unwrap_or(0).min(last),
        // Nothing was selected: the first row that is not a dimmed parent.
        None => rows.iter().position(|row| !row.dimmed).unwrap_or(0),
    };
    Some(rows[at].id.clone())
}
