//! The network half of a sync. It reads everything and returns a finished [`Batch`]. It never touches
//! SQLite for writing. If anything fails, the caller gets an error and has saved nothing. This file
//! holds the full sync and the pieces that the delta (`delta.rs`) shares.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::time::Duration;

use crate::account::ProjectInfo;
use crate::api::{ApiError, Client};
use crate::issue::Issue;
use crate::store::save::{Batch, Known};
use crate::sync::cancel::Cancel;
use crate::sync::clock::{Clock, Mono, stamp};
use crate::sync::kind::Kind;
use crate::sync::removal::{self, Scope};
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
    /// The days a closed issue stays in scope (`closed_issue_days`).
    pub closed_days: u32,
    /// What the store already holds.
    pub known: &'a Known,
    /// The clock.
    pub clock: &'a Clock,
    /// A clock that cannot go backwards, to time the reads of a project.
    pub mono: &'a Mono,
    /// The stop signal.
    pub cancel: &'a Cancel,
    /// Called with the progress after each page and step.
    pub report: &'a dyn Fn(&Progress),
}

pub(crate) fn api(error: ApiError, place: Where) -> SyncError {
    SyncError::Api(error, place)
}

/// Looks `ids` up. `failed` IDs fail the sync: a guess about them could lose data.
pub(crate) async fn lookup(
    p: &Params<'_>,
    ids: &[String],
) -> Result<crate::search::Fetched, SyncError> {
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

/// Reads every page of one JQL. `margin` is the longest that the whole read may take: the window of a
/// relative time slides while the pages are read, and past the margin an issue could be missed.
pub(crate) async fn read_pages(
    p: &Params<'_>,
    key: &str,
    text: &str,
    margin: Duration,
    progress: &mut Progress,
    out: &mut Vec<Issue>,
) -> Result<(), SyncError> {
    let place = || Where::Search(key.to_owned());
    let mut token: Option<String> = None;
    let mut seen: HashSet<String> = HashSet::new();
    let began = (p.mono)();
    for _ in 0..MAX_PAGES {
        let page = p
            .cancel
            .guard(p.client.search_page(text, p.start_field, token.as_deref()))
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
/// - `roots` are the issues whose parents are needed: the returned issues, the fresh copies of
///   issues that were not returned, and the copies of issues that went out of scope (one of them may
///   stay as a context issue).
/// - A parent that a root is, or a saved normal issue, is not looked up. In a delta, neither is a
///   saved context issue or a parent that Jira said is not available: only NEW parents are looked up.
/// - In a full sync, saved context issues are looked up again, to refresh them. A delta refreshes none.
/// - Found issues are context issues. Their own parents are looked up in the next round. IDs
///   that were already looked up are not asked for again, so a loop ends.
/// - Not found means "not available". A failed lookup fails the sync. So does a parent with no ID.
pub(crate) async fn resolve_parents(
    p: &Params<'_>,
    kind: Kind,
    roots: &[&Issue],
    progress: &mut Progress,
) -> Result<(Vec<Issue>, Vec<String>), SyncError> {
    let synced: HashSet<&str> = roots.iter().map(|issue| issue.id.as_str()).collect();
    let saved_context: HashSet<&str> = p.known.context.iter().map(String::as_str).collect();
    let skip = |id: &str| {
        synced.contains(id)
            || p.known.normal.contains(id)
            || (kind == Kind::Delta
                && (saved_context.contains(id) || p.known.unavailable.contains(id)))
    };
    let mut frontier: BTreeSet<String> = BTreeSet::new();
    for issue in roots {
        if let Some(parent) = plan::parent_of(issue)?
            && !skip(parent)
        {
            frontier.insert(parent.to_owned());
        }
    }
    if kind == Kind::Full {
        for id in &p.known.context {
            if !skip(id) {
                frontier.insert(id.clone());
            }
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

/// The account check, which every sync starts with. One database holds one account's data, so a
/// different account stops the sync before the big reads.
pub(crate) async fn check_account(p: &Params<'_>) -> Result<crate::account::Account, SyncError> {
    let account = p
        .cancel
        .guard(p.client.myself())
        .await?
        .map_err(|error| api(error, Where::Account))?;
    if p.known
        .account_id
        .as_deref()
        .is_some_and(|saved| saved != account.account_id)
    {
        return Err(SyncError::AccountChanged);
    }
    Ok(account)
}

/// The site's priority order. A refusal (403 or 404) is not a failure: the order is then unknown
/// and the saved order stays. Any other failure fails the sync, as every other request does.
async fn read_priorities(
    p: &Params<'_>,
) -> Result<Option<Vec<crate::priorities::PriorityInfo>>, SyncError> {
    match p.cancel.guard(p.client.priorities()).await? {
        Ok(list) => Ok(Some(list)),
        Err(ApiError::Forbidden | ApiError::NotFound) => Ok(None),
        Err(error) => Err(api(error, Where::Priorities)),
    }
}

/// Reads everything a full sync saves. The start time is taken before the first request.
///
/// Order: the account, the projects, every page of every project, then the lookup of the saved issues
/// that were not returned (`removal.rs`), then the missing parents, then the batch. Nothing is
/// saved here.
pub async fn fetch(p: &Params<'_>) -> Result<Batch, SyncError> {
    let started = (p.clock)();
    let started_at = stamp(started);
    let mut progress = Progress::new(u32::try_from(p.projects.len()).unwrap_or(u32::MAX));
    progress.phase = Phase::Projects;
    (p.report)(&progress);

    let account = check_account(p).await?;
    let mut projects: Vec<ProjectInfo> = Vec::new();
    for key in p.projects {
        let info = p
            .cancel
            .guard(p.client.project(key))
            .await?
            .map_err(|error| api(error, Where::Project(key.clone())))?;
        projects.push(info);
    }

    let priority_order = read_priorities(p).await?;

    progress.phase = Phase::Issues;
    let cutoff = jql::cutoff(started, p.closed_days);
    let margin = Duration::from_secs(jql::MARGIN_MINUTES * 60);
    let mut all: Vec<Issue> = Vec::new();
    for key in p.projects {
        let text = jql::full(key, jql::window_minutes(cutoff, (p.clock)()));
        read_pages(p, key, &text, margin, &mut progress, &mut all).await?;
        progress.projects_done += 1;
        (p.report)(&progress);
    }
    let mut issues = plan::merge(all);
    progress.issues = u32::try_from(issues.len()).unwrap_or(u32::MAX);

    // Every page of every project was read: now the saved issues that were not returned may go.
    let scope = Scope {
        project_ids: projects.iter().map(|info| info.id.clone()).collect(),
        oldest_done: started - jql::removal_age(p.closed_days),
    };
    let found = removal::reconcile(p, &issues, &scope, &mut progress).await?;
    issues.extend(found.fresh);

    let roots: Vec<&Issue> = issues.iter().chain(found.demoted.iter()).collect();
    let (mut context, mut unavailable) =
        resolve_parents(p, Kind::Full, &roots, &mut progress).await?;
    context.extend(found.demoted);
    unavailable.extend(found.unavailable);
    progress.phase = Phase::Saving;
    (p.report)(&progress);
    Ok(Batch {
        kind: Kind::Full,
        started_at,
        finished_at: stamp((p.clock)()),
        account,
        start_field: p.start_field.map(str::to_owned),
        projects,
        config_projects: crate::sync::kind::scope_of(p.projects, p.closed_days),
        issues,
        context,
        unavailable,
        start_dates: Vec::new(),
        gone: found.gone,
        priority_order,
        pull_field: None,
    })
}
