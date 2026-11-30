//! What to select after a read.

use crate::views::ViewRow;

/// What a row ID of the label grouping begins with: `label-row:<issue>:<group>`. No group ID and no
/// issue ID begins like it, and the issue ID has no colon, so a label can hold any character.
pub const LABEL_ROW: &str = "label-row:";

/// The issue of a row ID: the one that a row of the label grouping names, else the ID itself.
pub fn issue_of(row: &str) -> &str {
    row.strip_prefix(LABEL_ROW)
        .and_then(|rest| rest.split_once(':'))
        .map_or(row, |(issue, _)| issue)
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
