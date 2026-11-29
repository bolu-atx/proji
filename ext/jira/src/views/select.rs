//! What to select after a read.

use crate::views::ViewRow;

/// The selected row if it shows. Else `anchor` (the parent or group that hides it). Else the row
/// in the same place as before, or the last one. With no place: the first row that is not dimmed. Else nothing.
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
    let last = rows.len().checked_sub(1)?;
    let at = match index {
        Some(place) => usize::try_from(place).unwrap_or(0).min(last),
        // Nothing was selected: the first row that is not a dimmed parent.
        None => rows.iter().position(|row| !row.dimmed).unwrap_or(0),
    };
    Some(rows[at].id.clone())
}
