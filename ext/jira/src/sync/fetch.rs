//! The network half of a full sync. It reads everything and returns a finished
//! [`Batch`]. It never touches SQLite for writing. If anything fails, the caller gets an error
//! and has saved nothing.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::time::Duration;

use crate::account::ProjectInfo;
use crate::api::{ApiError, Client};
use crate::day::Day;
use crate::issue::{DateField, Issue};
use crate::store::save::{Batch, Known};
use crate::sync::cancel::Cancel;
use crate::sync::clock::{Clock, Mono, stamp};
use crate::sync::{Phase, Progress, SyncError, Where, jql, plan};

/// The most parent levels that are followed. A longer chain fails the sync: it is never cut.
pub const MAX_PARENT_ROUNDS: usize = 50;
/// A guard against a reply that never ends.
const MAX_PAGES: usize = 10_000;

/// What a fetch needs.
pub struct Params<'a> {
    /// The client, with the token.
    pub client: &'a Client,
    /// The project keys from the config.
    pub projects: &'a [String],
    /// The configured start date field.
    pub start_field: Option<&'a str>,
    /// What the store already holds.
    pub known: &'a Known,
    /// Saved issues whose start date must be looked up by ID: every saved issue (normal or
    /// context) when the start field changed since the last sync, else none. Issues that this
    /// sync returns or finds as parents are skipped.
    pub date_ids: &'a [String],
    /// The clock.
    pub clock: &'a Clock,
    /// A clock that cannot go backwards, to time the reads of a project.
    pub mono: &'a Mono,
    /// The stop signal.
    pub cancel: &'a Cancel,
    /// Called with the progress after each page and step.
    pub report: &'a dyn Fn(&Progress),
}

fn api(error: ApiError, place: Where) -> SyncError {
    SyncError::Api(error, place)
}

/// Looks `ids` up. `failed` IDs fail the sync: a guess about them could lose data.
async fn lookup(p: &Params<'_>, ids: &[String]) -> Result<crate::search::Fetched, SyncError> {
    let fetched = p
        .cancel
        .guard(p.client.issues_by_id(ids, p.start_field))
        .await?
        .map_err(|error| api(error, Where::Lookup))?;
    if !fetched.failed.is_empty() {
        return Err(SyncError::LookupFailed(fetched.failed.len()));
    }
    Ok(fetched)
}

async fn read_project(
    p: &Params<'_>,
    key: &str,
    cutoff: std::time::SystemTime,
    progress: &mut Progress,
    out: &mut Vec<Issue>,
) -> Result<(), SyncError> {
    let minutes = jql::window_minutes(cutoff, (p.clock)());
    let text = jql::full(key, minutes);
    let place = || Where::Search(key.to_owned());
    let mut token: Option<String> = None;
    let mut seen: HashSet<String> = HashSet::new();
    let began = (p.mono)();
    let margin = Duration::from_secs(jql::MARGIN_MINUTES * 60);
    for _ in 0..MAX_PAGES {
        let page = p
            .cancel
            .guard(p.client.search_page(&text, p.start_field, token.as_deref()))
            .await?
            .map_err(|error| api(error, place()))?;
        progress.issues += u32::try_from(page.issues.len()).unwrap_or(u32::MAX);
        out.extend(page.issues);
        (p.report)(progress);
        // The window slides while pages are read. Past the margin an issue could have been missed.
        if (p.mono)().saturating_sub(began) > margin {
            return Err(SyncError::TooSlow);
        }
        let Some(next) = page.next_page_token else {
            return Ok(());
        };
        // A token that comes back would loop for ever.
        if !seen.insert(next.clone()) {
            return Err(api(ApiError::BadReply, place()));
        }
        token = Some(next);
    }
    Err(api(ApiError::BadReply, place()))
}

/// Looks up the parents that this sync did not return, level by level.
///
/// - A parent that is a returned issue, or a saved normal issue, is not looked up.
/// - Saved context issues are looked up again, to refresh them.
/// - Found issues are context issues. Their own parents are looked up in the next round. IDs
///   that were already looked up are not asked for again, so a loop ends.
/// - Not found means "not available". A failed lookup fails the sync. So does a parent with no ID.
async fn resolve_parents(
    p: &Params<'_>,
    issues: &[Issue],
    progress: &mut Progress,
) -> Result<(Vec<Issue>, Vec<String>), SyncError> {
    let synced: HashSet<&str> = issues.iter().map(|issue| issue.id.as_str()).collect();
    let skip = |id: &str| synced.contains(id) || p.known.normal.contains(id);
    let mut frontier: BTreeSet<String> = BTreeSet::new();
    for issue in issues {
        if let Some(parent) = plan::parent_of(issue)?
            && !skip(parent)
        {
            frontier.insert(parent.to_owned());
        }
    }
    for id in &p.known.context {
        if !skip(id) {
            frontier.insert(id.clone());
        }
    }
    let mut checked: HashSet<String> = HashSet::new();
    let mut context: BTreeMap<String, Issue> = BTreeMap::new();
    let mut unavailable: BTreeSet<String> = BTreeSet::new();
    let mut rounds = 0;
    while !frontier.is_empty() {
        rounds += 1;
        if rounds > MAX_PARENT_ROUNDS {
            return Err(SyncError::ChainTooDeep);
        }
        let ids: Vec<String> = std::mem::take(&mut frontier).into_iter().collect();
        checked.extend(ids.iter().cloned());
        progress.phase = Phase::Parents;
        (p.report)(progress);
        let fetched = lookup(p, &ids).await?;
        unavailable.extend(fetched.not_found);
        for found in fetched.found {
            if let Some(parent) = plan::parent_of(&found)?
                && !skip(parent)
                && !checked.contains(parent)
            {
                frontier.insert(parent.to_owned());
            }
            context.insert(found.id.clone(), found);
        }
        progress.context = u32::try_from(context.len()).unwrap_or(u32::MAX);
    }
    Ok((
        context.into_values().collect(),
        unavailable.into_iter().collect(),
    ))
}

/// After the start field changed (also when it was not set before): the start dates of EVERY saved
/// issue, normal or context, that this sync did not return, looked up by ID in batches. Only a known result is listed: a day, or an empty date. An issue Jira did not
/// find, or that has no readable date in the new field, is left out, and the save clears its old
/// date. A failed lookup fails the sync.
async fn resolve_start_dates(
    p: &Params<'_>,
    issues: &[Issue],
    context: &[Issue],
    progress: &mut Progress,
) -> Result<Vec<(String, Option<Day>)>, SyncError> {
    if p.start_field.is_none() {
        return Ok(Vec::new());
    }
    let have: HashSet<&str> = issues
        .iter()
        .chain(context.iter())
        .map(|issue| issue.id.as_str())
        .collect();
    let ids: Vec<String> = p
        .date_ids
        .iter()
        .filter(|id| !have.contains(id.as_str()))
        .cloned()
        .collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    progress.phase = Phase::Dates;
    (p.report)(progress);
    let fetched = lookup(p, &ids).await?;
    Ok(fetched
        .found
        .into_iter()
        .filter_map(|issue| match issue.start {
            DateField::Day(day) => Some((issue.id, Some(day))),
            DateField::Empty => Some((issue.id, None)),
            DateField::Absent | DateField::Invalid => None,
        })
        .collect())
}

/// Reads everything a full sync saves. The start time is taken before the first request.
pub async fn fetch(p: &Params<'_>) -> Result<Batch, SyncError> {
    let started = (p.clock)();
    let started_at = stamp(started);
    let mut progress = Progress::new(u32::try_from(p.projects.len()).unwrap_or(u32::MAX));
    progress.phase = Phase::Projects;
    (p.report)(&progress);

    let account = p
        .cancel
        .guard(p.client.myself())
        .await?
        .map_err(|error| api(error, Where::Account))?;
    // One database holds one account's data. Stop before the big reads.
    if p.known
        .account_id
        .as_deref()
        .is_some_and(|saved| saved != account.account_id)
    {
        return Err(SyncError::AccountChanged);
    }
    let mut projects: Vec<ProjectInfo> = Vec::new();
    for key in p.projects {
        let info = p
            .cancel
            .guard(p.client.project(key))
            .await?
            .map_err(|error| api(error, Where::Project(key.clone())))?;
        projects.push(info);
    }

    progress.phase = Phase::Issues;
    let cutoff = jql::cutoff(started);
    let mut all: Vec<Issue> = Vec::new();
    for key in p.projects {
        read_project(p, key, cutoff, &mut progress, &mut all).await?;
        progress.projects_done += 1;
        (p.report)(&progress);
    }
    let issues = plan::merge(all);
    progress.issues = u32::try_from(issues.len()).unwrap_or(u32::MAX);

    let (context, unavailable) = resolve_parents(p, &issues, &mut progress).await?;
    let start_dates = resolve_start_dates(p, &issues, &context, &mut progress).await?;
    progress.phase = Phase::Saving;
    (p.report)(&progress);
    Ok(Batch {
        started_at,
        finished_at: stamp((p.clock)()),
        account,
        start_field: p.start_field.map(str::to_owned),
        projects,
        issues,
        context,
        unavailable,
        start_dates,
    })
}
