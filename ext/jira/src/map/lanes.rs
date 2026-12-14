//! The epic lanes of the relation map (story 10.3). Each epic is one lane; issues without an epic go in a
//! last lane, `No epic`. Lanes come in key order of their epic. A person opens and folds lanes; by
//! default every lane of the group is open, and in the project scope only the lane of the selected
//! issue is. A folded lane is one summary row: its issues are not on the map, and they do not count
//! for the node limit.

use crate::views::epic::EpicIndex;

/// The ID of the lane of issues without an epic.
pub const NO_EPIC: &str = "none";
/// The ID of the one lane of the blocker order (no lanes show).
pub const ALL: &str = "all";

/// One lane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lane {
    /// `epic:<issue ID>`, `none` or `all`.
    pub id: String,
    /// The epic, as a place in `Loaded::nodes`.
    pub epic: Option<usize>,
    /// The lane is open.
    pub open: bool,
    /// Its issues in scope, done ones too, without the epic.
    pub issues: usize,
    /// How many of them are blocked.
    pub blocked: usize,
    /// How many of them are done.
    pub done: usize,
}

/// The epic whose lane an issue goes in (an epic goes in its own lane), as a place in
/// `Loaded::nodes`, or `None` for `No epic`.
pub fn epic_of(index: &EpicIndex, at: usize) -> Option<usize> {
    if index.is_epic.get(at).copied().unwrap_or(false) {
        return Some(at);
    }
    index.epics.get(at)?.as_ref()?.first().copied()
}

/// The ID of the lane of an epic (`None`: `No epic`), with the epic's issue ID.
pub fn lane_id(epic_id: Option<&str>) -> String {
    epic_id.map_or_else(|| NO_EPIC.to_owned(), |id| format!("epic:{id}"))
}

/// Whether a lane is open: a person's choice first, else open in the group scope, and in the project
/// scope only when it holds the selected issue.
pub fn is_open(
    id: &str,
    opened: &[String],
    folded: &[String],
    group: bool,
    center: Option<&str>,
) -> bool {
    if folded.iter().any(|f| f == id) {
        return false;
    }
    if opened.iter().any(|o| o == id) {
        return true;
    }
    group || center == Some(id)
}

/// The lanes of the epics `epics` (each `None` is `No epic`, which goes last; the others are in the
/// order given, which is key order), with their counts from `members`: the issues in scope as
/// (lane epic, is blocked, is done). The epic of a lane is not a member of it.
pub fn lanes(
    epics: &[Option<usize>],
    ids: impl Fn(usize) -> String,
    members: &[(Option<usize>, bool, bool)],
    open: impl Fn(&str) -> bool,
) -> Vec<Lane> {
    let mut list: Vec<Option<usize>> = epics.iter().copied().filter(Option::is_some).collect();
    list.dedup();
    if epics.iter().any(Option::is_none) {
        list.push(None);
    }
    list.into_iter()
        .map(|epic| {
            let id = lane_id(epic.map(&ids).as_deref());
            let mine = members.iter().filter(|m| m.0 == epic);
            let (mut issues, mut blocked, mut done) = (0, 0, 0);
            for &(_, is_blocked, is_done) in mine {
                issues += 1;
                blocked += usize::from(is_blocked);
                done += usize::from(is_done);
            }
            Lane {
                open: open(&id),
                id,
                epic,
                issues,
                blocked,
                done,
            }
        })
        .collect()
}
