//! Hiding completed work in Planning (story 7.8).
//!
//! - Completed is Jira's done category of the last sync. A category that is not known, and an issue
//!   that is not available, are never hidden. An open change hides nothing: it keeps the category. A
//!   done issue with an open change to a status that is known not to be done (a reopening) is shown.
//! - The two choices work apart. An epic is an issue at the epic level, or one that the sidebar lists
//!   (a board with no levels). Only "epics" hides it, by its OWN status. Only "issues" hides the rest.
//! - Hiding comes after the counts: the counts, the points and the epic progress never change.

use std::collections::HashSet;

use crate::agile::AgileIssue;
use crate::agile::index::Index;
use crate::agile::planning::EpicItem;
use crate::views::StatusKind;
use crate::views::text::status_kind;

/// What a person chose to hide.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hide {
    /// The completed issues that are not epics.
    pub issues: bool,
    /// The completed epics.
    pub epics: bool,
    /// The epics that the filter names (`epic:<ID>`). They stay in the sidebar, to turn the filter off.
    pub chosen: Vec<String>,
}

/// Done for hiding: a reopened issue, and one with an open move (story 8.10), stay visible.
fn done(issue: &AgileIssue) -> bool {
    status_kind(issue.status_category.as_deref()) == StatusKind::Done
        && !issue.reopened
        && !issue.move_waiting
}

/// The rule for rows.
pub(crate) struct Rows {
    issues: bool,
    epics: bool,
    listed: HashSet<String>,
}

impl Rows {
    /// `epics` are all the epics of the board, before any is hidden.
    pub(crate) fn new(hide: &Hide, epics: &[EpicItem]) -> Rows {
        Rows {
            issues: hide.issues,
            epics: hide.epics,
            listed: epics
                .iter()
                .filter_map(|epic| Some(epic.id.strip_prefix("epic:")?.to_owned()))
                .collect(),
        }
    }

    /// True if the row of this issue is hidden.
    pub(crate) fn hides(&self, issue: &AgileIssue) -> bool {
        let epic = issue.type_level == Some(1) || self.listed.contains(&issue.id);
        done(issue) && if epic { self.epics } else { self.issues }
    }
}

/// Takes the hidden epics out of the sidebar, and says how many there were.
pub(crate) fn epics(hide: &Hide, index: &Index, epics: &mut Vec<EpicItem>) -> usize {
    if !hide.epics {
        return 0;
    }
    let all = epics.len();
    epics.retain(|epic| {
        let own = epic
            .id
            .strip_prefix("epic:")
            .and_then(|id| index.find(id))
            .is_some_and(|(_, issue)| done(issue));
        !own || hide.chosen.contains(&epic.id)
    });
    all - epics.len()
}

/// The line at the end of an open section: `1 completed issue is hidden.`
pub(crate) fn rows_note(hidden: usize) -> String {
    match hidden {
        1 => "1 completed issue is hidden.".to_owned(),
        some => format!("{some} completed issues are hidden."),
    }
}

/// For a section's header: `3 completed hidden`. Empty for none.
pub(crate) fn rows_text(hidden: usize) -> String {
    match hidden {
        0 => String::new(),
        some => format!("{some} completed hidden"),
    }
}

/// `1 completed epic hidden`, if there is one.
pub(crate) fn epics_text(hidden: usize) -> Option<String> {
    match hidden {
        0 => None,
        1 => Some("1 completed epic hidden".to_owned()),
        some => Some(format!("{some} completed epics hidden")),
    }
}

#[cfg(test)]
#[path = "hide_tests.rs"]
mod tests;
