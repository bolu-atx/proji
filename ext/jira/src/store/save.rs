//! The one write of a sync: all results, the start time and a new revision, in ONE transaction.
//!
//! [`save`] gets a finished [`Batch`] (all network work and parsing are done) and either commits
//! everything or nothing. A hook runs after each [`Step`]. If it fails, the transaction rolls
//! back: the sync uses it to stop at the end of a step when the app quits, and tests use it to fail
//! at every step. The rules for dates, parents, links and context issues are in `docs/`
//! (`relationships.md`, `timeline.md`) and in the comments of each step below.

use std::collections::HashSet;

use rusqlite::{OptionalExtension, Transaction, named_params};

use crate::account::{Account, ProjectInfo};
use crate::day::Day;
use crate::issue::{DateField, Direction, Field, Issue, IssueRef, Link};
use crate::store::read::StoredState;
use crate::store::{Store, StoreError};

/// What one sync saves. Every list is plain data.
#[derive(Debug, Clone)]
pub struct Batch {
    /// When the sync started (UTC, `YYYY-MM-DDTHH:MM:SSZ`), taken before the first request.
    pub started_at: String,
    /// When the network work ended.
    pub finished_at: String,
    /// The account the token belongs to.
    pub account: Account,
    /// The configured start date field, if any.
    pub start_field: Option<String>,
    /// The configured projects, as Jira described them.
    pub projects: Vec<ProjectInfo>,
    /// The issues the search returned. One entry for each ID.
    pub issues: Vec<Issue>,
    /// Parents (and parents of parents) found by ID. Not in `issues`.
    pub context: Vec<Issue>,
    /// IDs of parents that Jira said are not available.
    pub unavailable: Vec<String>,
    /// Start dates found by ID for issues that were not returned, after the start field changed:
    /// `Some(day)` or `None` for a date that is empty in Jira. Only known results are listed.
    pub start_dates: Vec<(String, Option<Day>)>,
}

/// One step of the save. The hook runs after the step's work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Check that the file holds the same account.
    Account,
    /// Save the projects.
    Projects,
    /// Save the issues the search returned.
    Issues,
    /// Save the context issues.
    Context,
    /// Fix start dates from another field.
    StartDates,
    /// Save and remove links.
    Links,
    /// Save the parents that are not available.
    Parents,
    /// Remove what nothing needs anymore.
    Cleanup,
    /// Save the sync state and the new revision.
    SyncState,
    /// Everything is written. Only the commit is left.
    BeforeCommit,
}

/// Every step, in order.
pub const STEPS: [Step; 10] = [
    Step::Account,
    Step::Projects,
    Step::Issues,
    Step::Context,
    Step::StartDates,
    Step::Links,
    Step::Parents,
    Step::Cleanup,
    Step::SyncState,
    Step::BeforeCommit,
];

/// What a save did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    /// The new revision.
    pub revision: i64,
    /// Issues the sync returned.
    pub issues: usize,
    /// Context issues saved after the sync.
    pub context: usize,
    /// Link entries that could not be read.
    pub unreadable_links: usize,
    /// Issues whose link list was not complete.
    pub incomplete_link_lists: usize,
    /// The sync state as written, for the status after the commit.
    pub state: StoredState,
}

const UPSERT: &str = "
INSERT INTO issues (id, key, project_id, project_key, summary, status_name, status_category,
    type_id, type_name, type_level, type_subtask, parent_id, labels, assignee_account_id,
    assignee_name, created, updated, due_date, start_date, start_field, is_context, fetched_at)
VALUES (:id, :key, :project_id, :project_key, :summary, :status_name, :status_category,
    :type_id, :type_name, :type_level, :type_subtask, :parent_id, :labels, :assignee_account_id,
    :assignee_name, :created, :updated, :due_value, :start_value,
    CASE WHEN :start_mode = 1 THEN :start_field END, :context, :fetched_at)
ON CONFLICT (id) DO UPDATE SET
    key = excluded.key,
    project_id = CASE WHEN :has_project THEN excluded.project_id ELSE issues.project_id END,
    project_key = CASE WHEN :has_project THEN excluded.project_key ELSE issues.project_key END,
    summary = COALESCE(excluded.summary, issues.summary),
    status_name = CASE WHEN :has_status THEN excluded.status_name ELSE issues.status_name END,
    status_category = CASE WHEN :has_status THEN excluded.status_category
        ELSE issues.status_category END,
    type_id = CASE WHEN :has_type THEN excluded.type_id ELSE issues.type_id END,
    type_name = CASE WHEN :has_type THEN excluded.type_name ELSE issues.type_name END,
    type_level = CASE WHEN :has_type THEN excluded.type_level ELSE issues.type_level END,
    type_subtask = CASE WHEN :has_type THEN excluded.type_subtask ELSE issues.type_subtask END,
    parent_id = excluded.parent_id,
    labels = excluded.labels,
    assignee_account_id = excluded.assignee_account_id,
    assignee_name = excluded.assignee_name,
    created = COALESCE(excluded.created, issues.created),
    updated = COALESCE(excluded.updated, issues.updated),
    due_date = CASE WHEN :due_mode = 1 THEN :due_value ELSE issues.due_date END,
    start_date = CASE WHEN :start_mode = 1 THEN :start_value
        WHEN issues.start_field IS :start_field THEN issues.start_date END,
    start_field = CASE WHEN :start_mode = 1 THEN :start_field
        WHEN issues.start_field IS :start_field THEN issues.start_field END,
    is_context = CASE WHEN :context = 0 THEN 0 ELSE issues.is_context END,
    fetched_at = excluded.fetched_at";

/// `(mode, value)`: mode 1 sets the date (the value may be empty), mode 0 keeps the saved one.
fn date_args(field: &DateField) -> (i64, Option<String>) {
    match field {
        DateField::Day(day) => (1, Some(day.to_string())),
        DateField::Empty => (1, None),
        DateField::Absent | DateField::Invalid => (0, None),
    }
}

/// The ID of the parent that Jira named, or the rule that the parent clears.
fn parent_id_of(issue: &Issue) -> Result<Option<String>, StoreError> {
    match &issue.parent {
        Field::Absent | Field::Null => Ok(None),
        Field::Value(IssueRef { id: Some(id), .. }) => Ok(Some(id.clone())),
        Field::Value(_) | Field::Invalid => Err(StoreError::BadData {
            what: "an issue has a parent that is not readable or has no ID".to_owned(),
        }),
    }
}

fn upsert_issue(
    tx: &Transaction<'_>,
    issue: &Issue,
    context: bool,
    start_field: Option<&str>,
    fetched_at: &str,
) -> Result<(), StoreError> {
    let (due_mode, due_value) = date_args(&issue.due);
    let (start_mode, start_value) = date_args(&issue.start);
    let labels = serde_json::to_string(&issue.labels).unwrap_or_else(|_| "[]".to_owned());
    let parent_id = parent_id_of(issue)?;
    let status = issue.status.as_ref();
    let kind = issue.issue_type.as_ref();
    let mut statement = tx.prepare_cached(UPSERT)?;
    statement.execute(named_params! {
        ":id": issue.id,
        ":key": issue.key,
        ":project_id": issue.project_id,
        ":project_key": issue.project_key,
        ":has_project": issue.project_id.is_some() || issue.project_key.is_some(),
        ":summary": issue.summary,
        ":has_status": status.is_some(),
        ":status_name": status.and_then(|s| s.name.clone()),
        ":status_category": status.and_then(|s| s.category.clone()),
        ":has_type": kind.is_some(),
        ":type_id": kind.and_then(|k| k.id.clone()),
        ":type_name": kind.and_then(|k| k.name.clone()),
        ":type_level": kind.and_then(|k| k.hierarchy_level),
        ":type_subtask": kind.and_then(|k| k.subtask),
        ":parent_id": parent_id,
        ":labels": labels,
        ":assignee_account_id": issue.assignee.as_ref().and_then(|p| p.account_id.clone()),
        ":assignee_name": issue.assignee.as_ref().and_then(|p| p.display_name.clone()),
        ":created": issue.created,
        ":updated": issue.updated,
        ":due_mode": due_mode,
        ":due_value": due_value,
        ":start_mode": start_mode,
        ":start_value": start_value,
        ":start_field": start_field,
        ":context": i64::from(context),
        ":fetched_at": fetched_at,
    })?;
    Ok(())
}

/// One link as one issue reports it, with the issue at its other end.
struct Storable {
    id: String,
    type_id: Option<String>,
    type_name: String,
    inward: String,
    outward: String,
    source: String,
    target: String,
    /// The ID of the issue at the other end.
    other_id: String,
    other: IssueRef,
}

/// A link can be stored once only if it has an ID and the other issue has an ID. Anything
/// else is unreadable.
fn storable(holder: &Issue, link: &Link) -> Option<Storable> {
    let id = link.id.clone().filter(|id| !id.is_empty())?;
    let other = link.other.id.clone().filter(|id| !id.is_empty())?;
    let (source, target) = match link.direction {
        Direction::Outward => (holder.id.clone(), other.clone()),
        Direction::Inward => (other.clone(), holder.id.clone()),
    };
    Some(Storable {
        id,
        type_id: link.type_id.clone(),
        type_name: link.type_name.clone(),
        inward: link.inward.clone(),
        outward: link.outward.clone(),
        source,
        target,
        other_id: other,
        other: link.other.clone(),
    })
}

/// What the links of this sync say. See [`plan_links`].
struct LinkPlan {
    /// Every readable link, from any list.
    upserts: Vec<Storable>,
    /// Issues whose list was read completely.
    complete: HashSet<String>,
    /// IDs of every readable link in any list of this sync.
    mentioned: HashSet<String>,
    unreadable: usize,
    incomplete_lists: usize,
}

/// Reads the link lists of every issue fetched in this sync (returned issues and context issues).
///
/// - A list is **complete** only if it is `issuelinks` and every entry could be stored. Absent,
///   null, invalid and partly unreadable lists are incomplete: what can be read is saved, and nothing
///   is removed because of them. They are counted as warnings.
/// - A link without an ID, or whose other issue has no ID, cannot be stored once: it is unreadable.
fn plan_links<'a>(issues: impl Iterator<Item = &'a Issue>) -> LinkPlan {
    let mut plan = LinkPlan {
        upserts: Vec::new(),
        complete: HashSet::new(),
        mentioned: HashSet::new(),
        unreadable: 0,
        incomplete_lists: 0,
    };
    for issue in issues {
        match &issue.links {
            // No `issuelinks` at all: unknown, not empty. Nothing is removed because of it, and
            // it is a warning (docs/relationships.md).
            Field::Absent | Field::Null | Field::Invalid => plan.incomplete_lists += 1,
            Field::Value(links) => {
                let mut unreadable = links.unreadable;
                for link in &links.items {
                    match storable(issue, link) {
                        Some(found) => {
                            plan.mentioned.insert(found.id.clone());
                            plan.upserts.push(found);
                        }
                        None => unreadable += 1,
                    }
                }
                plan.unreadable += unreadable;
                if unreadable == 0 {
                    plan.complete.insert(issue.id.clone());
                } else {
                    plan.incomplete_lists += 1;
                }
            }
        }
    }
    plan
}

fn save_links(tx: &Transaction<'_>, plan: &LinkPlan, fetched_at: &str) -> Result<(), StoreError> {
    // A saved link goes only if an issue at one of its ends was read completely in this sync
    // and no list of this sync (complete or not) still has it. If the lists disagree, it stays.
    let existing: Vec<(String, String, String)> = {
        let mut statement = tx.prepare("SELECT id, source_id, target_id FROM links")?;
        statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?
    };
    for (id, source, target) in existing {
        let witnessed = plan.complete.contains(&source) || plan.complete.contains(&target);
        if witnessed && !plan.mentioned.contains(&id) {
            tx.execute("DELETE FROM links WHERE id = ?1", [&id])?;
        }
    }
    let mut link = tx.prepare_cached(
        "INSERT INTO links (id, type_id, type_name, inward, outward, source_id, target_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (id) DO UPDATE SET type_id = excluded.type_id,
             type_name = excluded.type_name, inward = excluded.inward,
             outward = excluded.outward, source_id = excluded.source_id,
             target_id = excluded.target_id",
    )?;
    let mut target = tx.prepare_cached(
        "INSERT INTO link_targets (id, key, summary, status_name, status_category, type_name,
             fetched_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (id) DO UPDATE SET
             key = COALESCE(excluded.key, link_targets.key),
             summary = COALESCE(excluded.summary, link_targets.summary),
             status_name = COALESCE(excluded.status_name, link_targets.status_name),
             status_category = COALESCE(excluded.status_category, link_targets.status_category),
             type_name = COALESCE(excluded.type_name, link_targets.type_name),
             fetched_at = excluded.fetched_at",
    )?;
    for found in &plan.upserts {
        link.execute(rusqlite::params![
            found.id,
            found.type_id,
            found.type_name,
            found.inward,
            found.outward,
            found.source,
            found.target
        ])?;
        target.execute(rusqlite::params![
            found.other_id,
            found.other.key,
            found.other.summary,
            found.other.status.as_ref().and_then(|s| s.name.clone()),
            found.other.status.as_ref().and_then(|s| s.category.clone()),
            found.other.issue_type.as_ref().and_then(|t| t.name.clone()),
            fetched_at
        ])?;
    }
    Ok(())
}

fn check_batch(batch: &Batch) -> Result<(), StoreError> {
    let bad = |what: &str| StoreError::BadData {
        what: what.to_owned(),
    };
    let mut seen: HashSet<&str> = HashSet::new();
    for issue in &batch.issues {
        if !seen.insert(issue.id.as_str()) {
            return Err(bad("two issues have the same ID"));
        }
    }
    for issue in &batch.context {
        if !seen.insert(issue.id.as_str()) {
            return Err(bad("a context issue is also a returned issue"));
        }
    }
    if batch.account.account_id.is_empty() {
        return Err(bad("the account has no ID"));
    }
    Ok(())
}

/// Saves `batch` in one transaction. `hook` runs after each step, and may stop the save: the
/// transaction then rolls back and nothing changes (the data, the revision and the sync time).
pub fn save(
    store: &Store,
    batch: &Batch,
    hook: &mut dyn FnMut(Step) -> Result<(), StoreError>,
) -> Result<Saved, StoreError> {
    check_batch(batch)?;
    store.write(|tx| {
        let at = batch.started_at.as_str();
        let field = batch.start_field.as_deref();

        // Account. One file holds one account's data. A different account on the same site is
        // refused, because two accounts see different issues and "My issues" would mix them.
        let stored: Option<String> = tx.query_row(
            "SELECT account_id FROM sync_state WHERE id = 1",
            [],
            |row| row.get(0),
        )?;
        if stored.is_some_and(|stored| stored != batch.account.account_id) {
            return Err(StoreError::AccountMismatch);
        }
        hook(Step::Account)?;

        for project in &batch.projects {
            tx.execute(
                "INSERT INTO projects (id, key, name, last_synced_at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (id) DO UPDATE SET key = excluded.key, name = excluded.name,
                     last_synced_at = excluded.last_synced_at",
                rusqlite::params![project.id, project.key, project.name, at],
            )?;
        }
        hook(Step::Projects)?;

        // A returned issue is a normal issue. If it was a context issue, it becomes normal.
        for issue in &batch.issues {
            upsert_issue(tx, issue, false, field, at)?;
        }
        hook(Step::Issues)?;

        // A context issue never turns a normal issue into a context issue: a normal issue that
        // this sync did not return stays normal. Its data is refreshed.
        for issue in &batch.context {
            upsert_issue(tx, issue, true, field, at)?;
        }
        hook(Step::Context)?;

        // Start dates from another field. A date that was found by ID is replaced by that known
        // result. Every date that still comes from another field is cleared: a date from the old
        // field is never shown as a date of the new one, and the dates of two fields never mix.
        for (id, day) in &batch.start_dates {
            tx.execute(
                "UPDATE issues SET start_date = ?2, start_field = ?3 WHERE id = ?1",
                rusqlite::params![id, day.map(|d| d.to_string()), field],
            )?;
        }
        tx.execute(
            "UPDATE issues SET start_date = NULL, start_field = NULL
             WHERE start_field IS NOT NULL AND start_field IS NOT ?1",
            [field],
        )?;
        hook(Step::StartDates)?;

        let plan = plan_links(batch.issues.iter().chain(batch.context.iter()));
        save_links(tx, &plan, at)?;
        hook(Step::Links)?;

        for id in batch
            .issues
            .iter()
            .chain(batch.context.iter())
            .map(|i| &i.id)
        {
            tx.execute("DELETE FROM parent_unavailable WHERE parent_id = ?1", [id])?;
        }
        for id in &batch.unavailable {
            tx.execute(
                "INSERT INTO parent_unavailable (parent_id, checked_at) VALUES (?1, ?2)
                 ON CONFLICT (parent_id) DO UPDATE SET checked_at = excluded.checked_at",
                rusqlite::params![id, at],
            )?;
        }
        // A parent that Jira says is not available: a saved CONTEXT row for it is stale, so it is
        // deleted here (never a normal row). Its own context parents go in the cleanup below if
        // nothing else needs them, because the chain is followed from normal issues only.
        for id in &batch.unavailable {
            tx.execute("DELETE FROM issues WHERE id = ?1 AND is_context = 1", [id])?;
        }
        hook(Step::Parents)?;

        // The only rows that are ever removed: context issues that no issue needs (reached from a
        // normal issue through `parent_id`, so a loop of unneeded ones goes too), and the notes
        // and link details that nothing refers to.
        tx.execute_batch(
            "WITH RECURSIVE needed (id) AS (
                 SELECT parent_id FROM issues WHERE is_context = 0 AND parent_id IS NOT NULL
                 UNION
                 SELECT i.parent_id FROM issues i JOIN needed n ON i.id = n.id
                 WHERE i.parent_id IS NOT NULL)
             DELETE FROM issues WHERE is_context = 1 AND id NOT IN (SELECT id FROM needed);
             DELETE FROM parent_unavailable
                 WHERE parent_id NOT IN (SELECT parent_id FROM issues WHERE parent_id IS NOT NULL);
             DELETE FROM link_targets WHERE id NOT IN
                 (SELECT source_id FROM links UNION SELECT target_id FROM links);",
        )?;
        hook(Step::Cleanup)?;

        let context: i64 = tx.query_row(
            "SELECT count(*) FROM issues WHERE is_context = 1",
            [],
            |row| row.get(0),
        )?;
        // The projects of THIS sync. Rows of projects that left the settings stay in `projects`.
        let projects = batch.projects.len() as i64;
        let previous: i64 =
            tx.query_row("SELECT revision FROM sync_state WHERE id = 1", [], |row| {
                row.get(0)
            })?;
        let revision = previous + 1;
        tx.execute(
            "UPDATE sync_state SET revision = ?1, account_id = ?2, account_name = ?3,
                 start_field = ?4, last_started_at = ?5, last_finished_at = ?6,
                 issue_count = ?7, context_count = ?8, project_count = ?9,
                 unreadable_links = ?10, incomplete_link_lists = ?11
             WHERE id = 1",
            rusqlite::params![
                revision,
                batch.account.account_id,
                batch.account.display_name,
                field,
                at,
                batch.finished_at,
                batch.issues.len() as i64,
                context,
                projects,
                plan.unreadable as i64,
                plan.incomplete_lists as i64
            ],
        )?;
        hook(Step::SyncState)?;
        hook(Step::BeforeCommit)?;
        Ok(Saved {
            revision,
            issues: batch.issues.len(),
            context: usize::try_from(context).unwrap_or(0),
            unreadable_links: plan.unreadable,
            incomplete_link_lists: plan.incomplete_lists,
            // What was written, so nobody has to read it back after the commit.
            state: StoredState {
                revision,
                account_id: Some(batch.account.account_id.clone()),
                account_name: batch.account.display_name.clone(),
                start_field: batch.start_field.clone(),
                last_started_at: Some(batch.started_at.clone()),
                last_finished_at: Some(batch.finished_at.clone()),
                issue_count: Some(batch.issues.len() as i64),
                context_count: Some(context),
                project_count: Some(projects),
                unreadable_links: plan.unreadable as i64,
                incomplete_link_lists: plan.incomplete_lists as i64,
            },
        })
    })
}

/// What the sync needs to know about the saved data before it plans lookups.
#[derive(Debug, Clone, Default)]
pub struct Known {
    /// IDs of saved normal issues.
    pub normal: HashSet<String>,
    /// IDs of saved context issues, to refresh.
    pub context: Vec<String>,
    /// The saved account ID, if there was a sync.
    pub account_id: Option<String>,
    /// The saved start field.
    pub start_field: Option<String>,
    /// True if a sync finished before.
    pub synced_before: bool,
}

/// Reads [`Known`] from the saved data.
pub fn known(store: &Store) -> Result<Known, StoreError> {
    store.read(|tx| {
        let mut known = Known::default();
        let mut statement = tx.prepare("SELECT id, is_context FROM issues")?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })?;
        for row in rows {
            let (id, context) = row?;
            if context == 1 {
                known.context.push(id);
            } else {
                known.normal.insert(id);
            }
        }
        known.context.sort();
        let (account, field, started): (Option<String>, Option<String>, Option<String>) = tx
            .query_row(
                "SELECT account_id, start_field, last_started_at FROM sync_state WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?
            .unwrap_or((None, None, None));
        known.account_id = account;
        known.start_field = field;
        known.synced_before = started.is_some();
        Ok(known)
    })
}
