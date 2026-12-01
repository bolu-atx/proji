//! The read of older done work below the epics of a board (story 7.9): what the issue sync leaves
//! out because it became done too long ago. Only the epic progress uses it.
//!
//! - **No request for one issue or epic.** One search names up to [`MAX_PARENTS`] parents and asks for
//!   three fields. First the issues right below the epics. Then the ones below those issues: the saved
//!   ones and the ones that the first search found. Jira's normal levels go no deeper.
//! - **No gap.** The search takes what became done up to [`OVERLAP`] AFTER the limit of the issue
//!   sync. So an issue that gets too old for the sync is already here, also if the next read fails
//!   (`store/boards/below.rs` checks that the set still meets the sync, and that no other issue
//!   came below the epic). What it cannot see: an issue that moves after the read and then gets too
//!   old for the sync, or an older done issue that moves, until the next read that works. On a site
//!   with no type levels, work more than two levels below the top issue is not read. Jira counts the minutes from
//!   each request, so the window only grows while pages are read: nothing is missed.
//! - **All or nothing.** Every page of every search must work. An issue below a parent that was not
//!   asked for, or with no parent, is a bad reply.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::time::{Duration, SystemTime};

use super::boards::ReadFail;
use super::cancel::Cancel;
use super::clock::Clock;
use super::{jql, plan};
use crate::api::{ApiError, Client};
use crate::search::quote;
use crate::store::boards::older::{OlderDone, Roots};

/// The most parents in one search.
pub const MAX_PARENTS: usize = 100;
/// How much both searches cover. `store/boards/below.rs` uses the same day.
pub const OVERLAP: Duration = Duration::from_secs(24 * 3600);
/// The only fields that the progress needs.
const FIELDS: [&str; 3] = ["parent", "issuetype", "status"];
/// A guard against a reply that never ends.
const MAX_PAGES: usize = 10_000;

/// What one read covers.
pub struct Scope<'a> {
    /// The configured project keys.
    pub projects: &'a [String],
    /// When the issue sync that this read follows started.
    pub synced: SystemTime,
    /// The days that a closed issue stays in the issue sync.
    pub days: u32,
}

/// The JQL for one group of parents. Rounding down makes the window larger, never smaller.
fn text(scope: &Scope<'_>, parents: &[String], now: SystemTime) -> String {
    let until = jql::cutoff(scope.synced, scope.days) + OVERLAP;
    let minutes = now
        .duration_since(until)
        .map_or(0, |age| age.as_secs() / 60);
    let projects: Vec<String> = scope.projects.iter().map(|key| quote(key)).collect();
    format!(
        "project in ({}) AND parent in ({}) AND statusCategory = Done \
         AND statusCategoryChangedDate < {} ORDER BY created ASC, key ASC",
        projects.join(", "),
        parents.join(", "),
        quote(&format!("-{minutes}m"))
    )
}

/// Every older done issue right below `parents`.
async fn below(
    client: &Client,
    cancel: &Cancel,
    clock: &Clock,
    scope: &Scope<'_>,
    parents: &BTreeSet<u64>,
    found: &mut BTreeMap<String, OlderDone>,
) -> Result<(), ReadFail> {
    let bad = || ReadFail::Api(ApiError::BadReply);
    let parents: Vec<String> = parents.iter().map(u64::to_string).collect();
    for group in parents.chunks(MAX_PARENTS) {
        // The same text for every page: the paging token belongs to it.
        let query = text(scope, group, clock());
        let asked: HashSet<&str> = group.iter().map(String::as_str).collect();
        let mut seen: HashSet<String> = HashSet::new();
        let mut token: Option<String> = None;
        let mut ended = false;
        for _ in 0..MAX_PAGES {
            let page = cancel
                .guard(client.search_fields(&query, &FIELDS, token.as_deref()))
                .await
                .map_err(|_| ReadFail::Stopped)?
                .map_err(ReadFail::Api)?;
            for issue in page.issues {
                let parent = plan::parent_of(&issue).ok().flatten();
                let parent = parent.filter(|id| asked.contains(id)).ok_or_else(bad)?;
                let category = issue.status.as_ref().and_then(|one| one.category.clone());
                let one = OlderDone {
                    id: issue.id.clone(),
                    parent: parent.to_owned(),
                    level: issue
                        .issue_type
                        .as_ref()
                        .and_then(|one| one.hierarchy_level),
                    category,
                };
                found.insert(one.id.clone(), one);
            }
            let Some(next) = page.next_page_token else {
                ended = true;
                break;
            };
            // A token that comes back would loop for ever.
            if !seen.insert(next.clone()) {
                return Err(bad());
            }
            token = Some(next);
        }
        if !ended {
            return Err(bad());
        }
    }
    Ok(())
}

/// The IDs as numbers: only those can be in the JQL.
fn numbers<'a>(ids: impl Iterator<Item = &'a String>) -> Result<BTreeSet<u64>, ReadFail> {
    ids.map(|id| id.parse().ok())
        .collect::<Option<_>>()
        .ok_or(ReadFail::Api(ApiError::BadReply))
}

/// A complete read.
pub struct Older {
    /// Every older done issue that it found.
    pub issues: Vec<OlderDone>,
    /// Every parent that it asked about.
    pub parents: Vec<String>,
}

/// Reads everything for one board. See the module text.
pub async fn read_older(
    client: &Client,
    cancel: &Cancel,
    clock: &Clock,
    scope: &Scope<'_>,
    roots: &Roots,
) -> Result<Older, ReadFail> {
    let mut found = BTreeMap::new();
    let epics = numbers(roots.epics.iter())?;
    below(client, cancel, clock, scope, &epics, &mut found).await?;
    // An epic below an epic has its own progress.
    let direct = found.values().filter(|one| one.level != Some(1));
    let mut parents = numbers(roots.children.iter().chain(direct.map(|one| &one.id)))?;
    parents.retain(|id| !epics.contains(id));
    below(client, cancel, clock, scope, &parents, &mut found).await?;
    Ok(Older {
        issues: found.into_values().collect(),
        parents: epics.union(&parents).map(u64::to_string).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_search_reaches_a_day_past_the_limit_of_the_sync_and_never_less() {
        let synced = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let projects = ["APP".to_owned(), "OPS".to_owned()];
        let ask = |days: u32, later: u64| {
            let scope = Scope {
                projects: &projects,
                synced,
                days,
            };
            let parents = ["1".to_owned(), "2".to_owned()];
            text(&scope, &parents, synced + Duration::from_secs(later))
        };
        assert_eq!(
            ask(90, 0),
            "project in (\"APP\", \"OPS\") AND parent in (1, 2) AND statusCategory = Done \
             AND statusCategoryChangedDate < \"-128160m\" ORDER BY created ASC, key ASC"
        );
        // Part of a minute is dropped: a smaller number of minutes is a larger window.
        assert!(ask(90, 59).contains("\"-128160m\""));
        assert!(ask(90, 60).contains("\"-128161m\""));
        assert!(ask(7, 0).contains("\"-8640m\""));
        assert!(ask(365, 0).contains("\"-524160m\""));
    }
}
