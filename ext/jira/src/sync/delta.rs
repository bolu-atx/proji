//! The network half of a delta sync (story 3.1): only the issues that changed since the last sync.
//!
//! Every delta reads the account (the account check stays in every sync) and, for each configured
//! project, the pages of `project = KEY AND (the scope of a full sync) AND updated >= "-Nm"`, see
//! `jql.rs` for N and its margin. It does not read the projects again, and it removes nothing: no
//! issue and no context issue. It looks up only NEW missing parents, and refreshes no context issue.
//! A delta saves the changed issues with their parents, links and dates (a cleared date too) and the
//! new sync time in one transaction. What it cannot see (a change that Jira's search shows only after
//! the overlap, a removal, an issue that left the scope) a full sync corrects.

use std::time::{Duration, SystemTime};

use crate::issue::Issue;
use crate::store::save::Batch;
use crate::sync::clock::stamp;
use crate::sync::fetch::{Params, check_account, read_pages, resolve_parents};
use crate::sync::kind::Kind;
use crate::sync::{Phase, Progress, SyncError, jql, plan};

/// Reads everything a delta saves. `since` is when the last successful sync started.
pub async fn fetch_delta(p: &Params<'_>, since: SystemTime) -> Result<Batch, SyncError> {
    let started = (p.clock)();
    let started_at = stamp(started);
    let mut progress = Progress::new(u32::try_from(p.projects.len()).unwrap_or(u32::MAX));
    progress.phase = Phase::Projects;
    (p.report)(&progress);

    let account = check_account(p).await?;

    progress.phase = Phase::Issues;
    let cutoff = jql::cutoff(started, p.closed_days);
    let margin = Duration::from_secs(jql::DELTA_MARGIN_MINUTES * 60);
    let mut all: Vec<Issue> = Vec::new();
    for key in p.projects {
        // The minutes are worked out from the same two fixed instants for each project, at the
        // moment its read starts, and stay the same for every page of that project.
        let now = (p.clock)();
        let text = jql::delta(
            key,
            jql::window_minutes(cutoff, now),
            jql::delta_window_minutes(since, now),
        );
        read_pages(p, key, &text, margin, &mut progress, &mut all).await?;
        progress.projects_done += 1;
        (p.report)(&progress);
    }
    let issues = plan::merge(all);
    progress.issues = u32::try_from(issues.len()).unwrap_or(u32::MAX);

    let roots: Vec<&Issue> = issues.iter().collect();
    let (context, unavailable) = resolve_parents(p, Kind::Delta, &roots, &mut progress).await?;
    progress.phase = Phase::Saving;
    (p.report)(&progress);
    Ok(Batch {
        kind: Kind::Delta,
        started_at,
        finished_at: stamp((p.clock)()),
        account,
        start_field: p.start_field.map(str::to_owned),
        projects: Vec::new(),
        config_projects: Vec::new(),
        issues,
        context,
        unavailable,
        start_dates: Vec::new(),
        gone: Vec::new(),
        // A delta never asks for the priority order.
        priority_order: None,
        pull_field: None,
    })
}
