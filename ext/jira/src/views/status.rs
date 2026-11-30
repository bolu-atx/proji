//! The ID and the order of a status group (stories 2.5 and 4.3).
//!
//! Groups go to do, in progress, done, unknown, then by name. Two statuses with the same name and
//! another category are two groups.

use crate::views::StatusKind;

/// The ID of a group.
pub fn group_id(category: Option<&str>, name: Option<&str>) -> String {
    format!(
        "status:{}:{}",
        category.unwrap_or("unknown"),
        name.unwrap_or("No status")
    )
}

pub(crate) fn rank(kind: StatusKind) -> u8 {
    match kind {
        StatusKind::Todo => 0,
        StatusKind::Progress => 1,
        StatusKind::Done => 2,
        StatusKind::Unknown => 3,
    }
}
