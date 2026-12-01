//! The checks of a move on a real site (story 8.9): the board, the target, and where the issue is.
//! Pure: it decides from what Jira said right before the request. Anything that is missing or
//! different means no.

use crate::boards::{Sprint, SprintState};
use crate::pending::Place;
use crate::pending::moves::PlaceList;
use crate::permission::{MoveTo, Project, Refusal};

/// What Jira said about the board just now. It exists only if every read worked and every list is
/// complete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveFacts {
    /// The project that the board itself names, if it names one.
    pub location: Option<Project>,
    /// Every project that Jira lists for the board.
    pub projects: Vec<Project>,
    /// Every sprint that Jira lists for the board as active or future.
    pub sprints: Vec<Sprint>,
    /// The issues of the backlog and of each of these sprints.
    pub lists: Vec<PlaceList>,
}

/// A move of one issue, and what Jira said.
#[derive(Debug, Clone, Copy)]
pub(super) struct MoveNow<'a> {
    pub(super) board: u64,
    /// Where the person saw the issue.
    pub(super) from: Place,
    pub(super) to: Place,
    /// `None` if a read failed or a list is not complete.
    pub(super) facts: Option<&'a MoveFacts>,
}

impl MoveNow<'_> {
    /// Where the issue may go, if every check passes. `allowed` is the project of the permission.
    pub(super) fn check(&self, allowed: &Project, issue_id: &str) -> Result<MoveTo, Refusal> {
        let facts = self.facts.ok_or(Refusal::BoardUnknown)?;
        if facts.location.as_ref() != Some(allowed) || facts.projects != [allowed.clone()] {
            return Err(Refusal::OtherBoard);
        }
        if self.from == self.to {
            return Err(Refusal::BadIssue);
        }
        // The target, and a sprint that is not open in either place.
        let sprint = |id: u64| {
            let open =
                |one: &&Sprint| matches!(one.state, SprintState::Active | SprintState::Future);
            let mut same = facts.sprints.iter().filter(|one| one.id == id);
            same.next().filter(open).filter(|_| same.next().is_none())
        };
        let to = match self.to {
            Place::Backlog => MoveTo::Backlog(self.board),
            Place::Sprint(id) => {
                let made_by = sprint(id).and_then(|one| one.origin_board_id);
                if made_by != Some(self.board) {
                    return Err(Refusal::BadTarget);
                }
                MoveTo::Sprint(id)
            }
        };
        if let Place::Sprint(id) = self.from
            && sprint(id).is_none()
        {
            return Err(Refusal::NotThere);
        }
        // Each place has exactly one list, and only the list of `from` has the issue.
        let sprints = facts.sprints.iter().map(|one| Place::Sprint(one.id));
        for place in std::iter::once(Place::Backlog).chain(sprints) {
            let mut lists = facts.lists.iter().filter(|list| list.place == place);
            let (Some(list), None) = (lists.next(), lists.next()) else {
                return Err(Refusal::BoardUnknown);
            };
            let here = list.issues.iter().any(|id| id == issue_id);
            if here != (place == self.from) {
                return Err(Refusal::NotThere);
            }
        }
        Ok(to)
    }
}
