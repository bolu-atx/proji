//! The network half of removal (story 3.3). It runs only in a full sync that read every page of every
//! project. It decides which saved issues go. `store/remove.rs` carries it out.
//!
//! A candidate is a saved normal issue that this sync did not return, also one in a project that is
//! not in the settings any more. A search never confirms a removal (it can lag), so each candidate is
//! looked up by ID (`bulkfetch`, 100 at a time, with `statuscategorychangedate`):
//!
//! | Jira says | Result |
//! | --- | --- |
//! | in `issueErrors`, or the entry cannot be understood | keep, unchanged |
//! | neither found nor an error, in a reply that accounts only for the IDs asked | not available: goes |
//! | found, in a project that is not one of this sync's projects | outside the scope: goes |
//! | found, category Done, and a readable change date older than the widest search window | goes |
//! | found, in scope (the search lagged, or the issue moved between pages) | keep, saved fresh |
//! | found, but project, category or date is missing or unreadable | keep, saved fresh |
//! | found, but its parent is unreadable | keep, unchanged, whatever the rows above say |
//!
//! A reply with an ID that was not asked for, or one that names an ID twice, is a bad reply: the sync
//! fails. So does a request that fails as a whole. Either way nothing is saved. An issue that goes is
//! still saved as a context issue if a saved issue needs it as a parent (the save decides, after all
//! other changes, see `store/remove.rs`). An issue that is not available cannot stay, so its children
//! follow the `parent_unavailable` rule.

use std::collections::HashSet;
use std::time::SystemTime;

use crate::issue::Issue;
use crate::search::Changed;
use crate::sync::fetch::{Params, api};
use crate::sync::{Phase, Progress, SyncError, Where, plan};

/// What one full sync found out about its candidates.
#[derive(Debug, Default)]
pub struct Reconciled {
    /// Candidates that are in scope, or whose scope is unclear but whose copy is safe to save. They
    /// are saved as normal issues, with the fresh data.
    pub fresh: Vec<Issue>,
    /// Candidates that go and that Jira found: their fresh data.
    pub demoted: Vec<Issue>,
    /// Every ID that goes: found out of scope, and not available.
    pub gone: Vec<String>,
    /// The part of `gone` that Jira says is not available.
    pub unavailable: Vec<String>,
}

/// What a found candidate is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Clearly outside the scope.
    Out,
    /// In scope.
    In,
    /// The project, the category or the date is missing or unreadable.
    Unclear,
}

/// The scope of a full sync, for [`judge`].
pub struct Scope {
    /// The IDs of the projects that this sync read.
    pub project_ids: HashSet<String>,
    /// A closed issue whose category changed before this time is outside every search window.
    pub oldest_done: SystemTime,
}

/// Says whether a found issue is in the scope. See the table in the module text.
pub fn judge(issue: &Issue, changed: Changed, scope: &Scope) -> Verdict {
    match issue.project_id.as_deref() {
        None => return Verdict::Unclear,
        Some(id) if !scope.project_ids.contains(id) => return Verdict::Out,
        Some(_) => {}
    }
    match issue.status.as_ref().and_then(|s| s.category.as_deref()) {
        None => Verdict::Unclear,
        Some("done") => match changed {
            Changed::At(at) if at < scope.oldest_done => Verdict::Out,
            Changed::At(_) => Verdict::In,
            Changed::Absent | Changed::Invalid => Verdict::Unclear,
        },
        // Open, whatever the category is called: the search takes every category but Done.
        Some(_) => Verdict::In,
    }
}

/// Looks up the saved normal issues that `returned` does not hold, and sorts them. A failed request
/// fails the sync.
pub async fn reconcile(
    p: &Params<'_>,
    returned: &[Issue],
    scope: &Scope,
    progress: &mut Progress,
) -> Result<Reconciled, SyncError> {
    let back: HashSet<&str> = returned.iter().map(|issue| issue.id.as_str()).collect();
    let mut candidates: Vec<String> = p
        .known
        .normal
        .iter()
        .filter(|id| !back.contains(id.as_str()))
        .cloned()
        .collect();
    candidates.sort();
    let mut out = Reconciled::default();
    if candidates.is_empty() {
        return Ok(out);
    }
    progress.phase = Phase::Checking;
    (p.report)(progress);
    let checked = p
        .cancel
        .guard(p.client.issues_to_check(&candidates, p.start_field))
        .await?
        .map_err(|error| api(error, Where::Lookup))?;
    // Not found, and not an error: not available.
    for id in checked.not_found {
        out.unavailable.push(id.clone());
        out.gone.push(id);
    }
    for (issue, changed) in checked.found {
        // An unreadable parent keeps the saved issue exactly as it is, whatever its scope. It does not
        // fail the sync: the same candidate would come back, so every later full sync would fail too.
        if plan::parent_of(&issue).is_err() {
            continue;
        }
        match judge(&issue, changed, scope) {
            Verdict::Out => {
                out.gone.push(issue.id.clone());
                out.demoted.push(issue);
            }
            Verdict::In | Verdict::Unclear => out.fresh.push(issue),
        }
    }
    // `checked.failed` is left out on purpose: those issues are kept as they are.
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::issue::{DateField, Field, Issue, Status};
    use std::time::Duration;

    fn issue(project: Option<&str>, category: Option<&str>) -> Issue {
        Issue {
            id: "1".to_owned(),
            key: "A-1".to_owned(),
            project_id: project.map(str::to_owned),
            project_key: None,
            summary: None,
            status: category.map(|c| Status {
                id: None,
                name: None,
                category: Some(c.to_owned()),
            }),
            issue_type: None,
            parent: Field::Absent,
            links: Field::Absent,
            labels: Vec::new(),
            assignee: None,
            reporter: None,
            unknown: 0,
            created: None,
            updated: None,
            due: DateField::Absent,
            start: DateField::Absent,
            priority: Field::Absent,
            versions: Field::Absent,
            pulls: crate::pull_summary::PullField::Absent,
        }
    }

    fn scope() -> Scope {
        Scope {
            project_ids: ["10".to_owned()].into_iter().collect(),
            oldest_done: SystemTime::UNIX_EPOCH + Duration::from_secs(1000),
        }
    }

    fn at(secs: u64) -> Changed {
        Changed::At(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
    }

    #[test]
    fn a_project_that_this_sync_did_not_read_is_out_whatever_the_status() {
        for category in [Some("new"), Some("done"), None] {
            assert_eq!(
                judge(&issue(Some("99"), category), at(5000), &scope()),
                Verdict::Out
            );
        }
    }

    #[test]
    fn an_open_issue_in_a_read_project_is_in_scope() {
        for category in ["new", "indeterminate", "undefined"] {
            assert_eq!(
                judge(
                    &issue(Some("10"), Some(category)),
                    Changed::Absent,
                    &scope()
                ),
                Verdict::In
            );
        }
    }

    #[test]
    fn a_closed_issue_is_out_only_if_it_is_older_than_the_widest_window() {
        let done = issue(Some("10"), Some("done"));
        assert_eq!(judge(&done, at(999), &scope()), Verdict::Out);
        assert_eq!(
            judge(&done, at(1000), &scope()),
            Verdict::In,
            "exactly at the limit stays"
        );
        assert_eq!(judge(&done, at(2000), &scope()), Verdict::In);
    }

    #[test]
    fn a_missing_or_unreadable_project_category_or_date_is_unclear_and_never_out() {
        let done = issue(Some("10"), Some("done"));
        assert_eq!(judge(&done, Changed::Absent, &scope()), Verdict::Unclear);
        assert_eq!(judge(&done, Changed::Invalid, &scope()), Verdict::Unclear);
        assert_eq!(
            judge(&issue(None, Some("done")), at(1), &scope()),
            Verdict::Unclear
        );
        assert_eq!(
            judge(&issue(Some("10"), None), at(1), &scope()),
            Verdict::Unclear
        );
    }
}
