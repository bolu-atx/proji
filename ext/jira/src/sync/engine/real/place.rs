//! The checks of a move on a real site (story 8.9): the target, where the issues are, and their
//! projects. [`MoveNow::check`] decides from what [`read_facts`] read right before the request.
//! Anything that is missing or different means no. Jira itself decides the rest, such as which
//! boards and projects can share a sprint.

use std::collections::HashMap;

use crate::api::Client;
use crate::boards::issues::IssueList;
use crate::boards::{Sprint, SprintState};
use crate::pending::Place;
use crate::pending::moves::PlaceList;
use crate::permission::{MoveTo, Project, Refusal};
use crate::sync::boards::{MAX_OPEN_SPRINTS, ReadFail, reread};
use crate::sync::cancel::Cancel;

/// What Jira said about the board just now. It exists only if every read worked and every list is
/// complete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveFacts {
    /// Every sprint that Jira lists for the board as active or future.
    pub sprints: Vec<Sprint>,
    /// The issues of the backlog and of each of these sprints.
    pub lists: Vec<PlaceList>,
    /// The project of each of these issues, from the same lists, if Jira named its ID and key.
    pub projects: HashMap<String, Project>,
}

/// One complete list, read now and never from the cache.
async fn read_issues(
    client: &Client,
    cancel: &Cancel,
    board: u64,
    place: Place,
) -> Result<IssueList, ReadFail> {
    let moved = |list: &IssueList| list.moved;
    match place {
        Place::Backlog => reread(cancel, || client.backlog_issues(board, None), moved).await,
        Place::Sprint(id) => reread(cancel, || client.sprint_issues(board, id, None), moved).await,
    }
}

fn ids_of(place: Place, list: IssueList) -> PlaceList {
    let issues = list.issues.into_iter().map(|one| one.issue.id).collect();
    PlaceList { place, issues }
}

/// The IDs of one complete list, to see where the issues are after a move.
pub(super) async fn read_list(
    client: &Client,
    cancel: &Cancel,
    board: u64,
    place: Place,
) -> Result<PlaceList, ReadFail> {
    let list = read_issues(client, cancel, board, place).await?;
    Ok(ids_of(place, list))
}

/// Reads the open sprints, then the backlog and each of these sprints. Any read that fails, or a
/// list that keeps moving, means that there are no facts. No request is for one issue.
pub(super) async fn read_facts(
    client: &Client,
    cancel: &Cancel,
    board: u64,
) -> Result<MoveFacts, ReadFail> {
    let open = reread(cancel, || client.open_sprints(board), |list| list.moved).await?;
    if open.sprints.len() > MAX_OPEN_SPRINTS {
        return Err(ReadFail::TooManySprints);
    }
    let sprints = open.sprints.iter().map(|one| Place::Sprint(one.id));
    let mut lists = Vec::new();
    let mut projects = HashMap::new();
    for place in std::iter::once(Place::Backlog).chain(sprints) {
        let list = read_issues(client, cancel, board, place).await?;
        for one in &list.issues {
            let named = one
                .issue
                .project_id
                .clone()
                .zip(one.issue.project_key.clone());
            if let Some((id, key)) = named {
                projects.insert(one.issue.id.clone(), Project { id, key });
            }
        }
        lists.push(ids_of(place, list));
    }
    Ok(MoveFacts {
        sprints: open.sprints,
        lists,
        projects,
    })
}

/// A move, and what Jira said.
#[derive(Debug, Clone, Copy)]
pub(super) struct MoveNow<'a> {
    pub(super) board: u64,
    /// Where the person saw each issue, in the order of the issues.
    pub(super) from: &'a [Place],
    pub(super) to: Place,
    /// `None` if a read failed or a list is not complete.
    pub(super) facts: Option<&'a MoveFacts>,
}

impl MoveNow<'_> {
    /// Where the issues may go, if every check passes for every one of them. `allowed` is the project
    /// of the permission.
    pub(super) fn check(&self, allowed: &Project, issues: &[String]) -> Result<MoveTo, Refusal> {
        let facts = self.facts.ok_or(Refusal::BoardUnknown)?;
        if self.from.len() != issues.len() || self.from.contains(&self.to) {
            return Err(Refusal::BadIssue);
        }
        let open = |id: u64| {
            let mut same = facts.sprints.iter().filter(|one| one.id == id);
            let state = same.next().map(|one| &one.state);
            matches!(state, Some(SprintState::Active | SprintState::Future))
                && same.next().is_none()
        };
        let to = match self.to {
            Place::Backlog => MoveTo::Backlog(self.board),
            Place::Sprint(id) if open(id) => MoveTo::Sprint(id),
            Place::Sprint(_) => return Err(Refusal::BadTarget),
        };
        // Each place has exactly one list.
        let sprints = facts.sprints.iter().map(|one| Place::Sprint(one.id));
        let places: Vec<Place> = std::iter::once(Place::Backlog).chain(sprints).collect();
        for place in &places {
            if facts
                .lists
                .iter()
                .filter(|list| list.place == *place)
                .count()
                != 1
            {
                return Err(Refusal::BoardUnknown);
            }
        }
        for (issue, from) in issues.iter().zip(self.from) {
            match facts.projects.get(issue) {
                Some(project) if project == allowed => {}
                Some(_) => return Err(Refusal::OtherProject),
                None => return Err(Refusal::ProjectUnknown),
            }
            if matches!(from, Place::Sprint(id) if !open(*id)) {
                return Err(Refusal::NotThere);
            }
            // Only the list of `from` has the issue.
            let here = |list: &&PlaceList| list.issues.contains(issue);
            let found: Vec<Place> = facts.lists.iter().filter(here).map(|l| l.place).collect();
            if found != [*from] {
                return Err(Refusal::NotThere);
            }
        }
        Ok(to)
    }
}
