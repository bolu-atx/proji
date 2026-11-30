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
use crate::priorities::PriorityInfo;
use crate::store::read::StoredState;
use crate::store::{Store, StoreError, boards, change, remove};
use crate::sync::kind::Kind;

/// What one sync saves. Every list is plain data.
#[derive(Debug, Clone)]
pub struct Batch {
    /// A full sync or a delta. A delta removes nothing and does not touch the project rows or the
    /// full sync state.
    pub kind: Kind,
    /// When the sync started (UTC, `YYYY-MM-DDTHH:MM:SSZ`), taken before the first request.
    pub started_at: String,
    /// When the network work ended.
    pub finished_at: String,
    /// The account the token belongs to.
    pub account: Account,
    /// The configured start date field, if any.
    pub start_field: Option<String>,
    /// The configured projects, as Jira described them. Empty in a delta.
    pub projects: Vec<ProjectInfo>,
    /// The project keys of the settings, as written. A full sync saves them as its scope.
    pub config_projects: Vec<String>,
    /// The issues the search returned. One entry for each ID.
    pub issues: Vec<Issue>,
    /// Parents (and parents of parents) found by ID. Not in `issues`.
    pub context: Vec<Issue>,
    /// IDs of parents that Jira said are not available.
    pub unavailable: Vec<String>,
    /// Start dates found by ID for issues that were not returned, after the start field changed:
    /// `Some(day)` or `None` for a date that is empty in Jira. Only known results are listed.
    pub start_dates: Vec<(String, Option<Day>)>,
    /// Saved normal issues that a full sync found are no longer in scope, or not available. Each
    /// one becomes a context issue (with its fresh data from `context`, if Jira sent any) and stays
    /// only if a saved issue needs it as a parent. One that is also in `unavailable` never stays.
    pub gone: Vec<String>,
    /// The site's priority order, first priority first, from a full sync that could read it.
    /// `None` keeps the saved order (the read was refused, or this is a delta, which never asks).
    pub priority_order: Option<Vec<PriorityInfo>>,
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
    /// Turn the issues that went out of scope into context issues.
    Gone,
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
pub const STEPS: [Step; 11] = [
    Step::Account,
    Step::Projects,
    Step::Issues,
    Step::Context,
    Step::Gone,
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
    /// The revision after the save. A delta that changed nothing keeps the old one.
    pub revision: i64,
    /// False only for a delta that changed nothing that a screen shows.
    pub changed: bool,
    /// For a full sync: how many saved issues are no longer normal issues because they went out of
    /// scope or are not available (each may stay as a context issue). `None` for a delta.
    pub removed: Option<usize>,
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
    assignee_name, created, updated, due_date, start_date, start_field, is_context, fetched_at,
    priority_id, priority_name, fix_versions, status_id, unknown_fields)
VALUES (:id, :key, :project_id, :project_key, :summary, :status_name, :status_category,
    :type_id, :type_name, :type_level, :type_subtask, :parent_id, :labels, :assignee_account_id,
    :assignee_name, :created, :updated, :due_value, :start_value,
    CASE WHEN :start_mode = 1 THEN :start_field END, :context, :fetched_at,
    :priority_id, :priority_name, :fix_versions, :status_id, :unknown)
ON CONFLICT (id) DO UPDATE SET
    key = excluded.key,
    project_id = CASE WHEN :has_project THEN excluded.project_id ELSE issues.project_id END,
    project_key = CASE WHEN :has_project THEN excluded.project_key ELSE issues.project_key END,
    summary = COALESCE(excluded.summary, issues.summary),
    status_name = CASE WHEN :has_status THEN excluded.status_name ELSE issues.status_name END,
    status_category = CASE WHEN :has_status THEN excluded.status_category
        ELSE issues.status_category END,
    status_id = CASE WHEN :has_status_id THEN excluded.status_id
        WHEN :has_status AND (excluded.status_name IS NOT issues.status_name
            OR excluded.status_category IS NOT issues.status_category) THEN NULL
        ELSE issues.status_id END,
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
    unknown_fields = (excluded.unknown_fields & 3)
        | CASE WHEN :due_mode = 1 THEN 0 ELSE issues.unknown_fields & 4 END,
    start_date = CASE WHEN :start_mode = 1 THEN :start_value
        WHEN issues.start_field IS :start_field THEN issues.start_date END,
    start_field = CASE WHEN :start_mode = 1 THEN :start_field
        WHEN issues.start_field IS :start_field THEN issues.start_field END,
    is_context = CASE WHEN :context = 0 THEN 0 ELSE issues.is_context END,
    fetched_at = excluded.fetched_at,
    priority_id = CASE WHEN :priority_mode = 1 THEN excluded.priority_id ELSE issues.priority_id END,
    priority_name = CASE WHEN :priority_mode = 1 THEN excluded.priority_name
        ELSE issues.priority_name END,
    fix_versions = CASE WHEN :versions_mode = 1 THEN excluded.fix_versions
        ELSE issues.fix_versions END";

/// `(mode, value)`: mode 1 sets the date (the value may be empty), mode 0 keeps the saved one.
fn date_args(field: &DateField) -> (i64, Option<String>) {
    match field {
        DateField::Day(day) => (1, Some(day.to_string())),
        DateField::Empty => (1, None),
        DateField::Absent | DateField::Invalid => (0, None),
    }
}

/// `(mode, id, name)` of the priority: mode 1 sets it (`None`s clear it), mode 0 keeps the saved one.
fn priority_args(field: &Field<crate::issue::Priority>) -> (i64, Option<String>, Option<String>) {
    match field {
        Field::Value(priority) => (1, priority.id.clone(), priority.name.clone()),
        Field::Null => (1, None, None),
        Field::Absent | Field::Invalid => (0, None, None),
    }
}

/// `(mode, json)` of the fix versions: `null` and an empty list both save `[]`.
fn versions_args(field: &Field<Vec<crate::issue::Version>>) -> (i64, Option<String>) {
    let json = |list: &[crate::issue::Version]| {
        let items: Vec<serde_json::Value> = list
            .iter()
            .map(|v| serde_json::json!({"id": v.id, "name": v.name}))
            .collect();
        serde_json::to_string(&items).unwrap_or_else(|_| "[]".to_owned())
    };
    match field {
        Field::Value(list) => (1, Some(json(list))),
        Field::Null => (1, Some("[]".to_owned())),
        Field::Absent | Field::Invalid => (0, None),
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

/// The same statement for `board_issues` (story 7.1), which has the same columns. A row is replaced
/// only by data that is not older: a board list never overwrites a newer copy. Data with no
/// time (a comparison with NULL is not true) never replaces a copy that has one.
pub(crate) static POOL_UPSERT: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    format!(
        "{} WHERE board_issues.updated IS NULL OR excluded.updated >= board_issues.updated",
        UPSERT
            .replace("INSERT INTO issues", "INSERT INTO board_issues")
            .replace("issues.", "board_issues.")
    )
});

fn upsert_issue(
    tx: &Transaction<'_>,
    issue: &Issue,
    context: bool,
    start_field: Option<&str>,
    fetched_at: &str,
) -> Result<(), StoreError> {
    upsert_with(tx, UPSERT, issue, context, start_field, fetched_at)?;
    Ok(())
}

/// Runs `sql` (`UPSERT` or `POOL_UPSERT`) for one issue. Returns the rows changed: 0 if the guard
/// of `POOL_UPSERT` kept the older copy.
pub(crate) fn upsert_with(
    tx: &Transaction<'_>,
    sql: &str,
    issue: &Issue,
    context: bool,
    start_field: Option<&str>,
    fetched_at: &str,
) -> Result<usize, StoreError> {
    let (due_mode, due_value) = date_args(&issue.due);
    let (start_mode, start_value) = date_args(&issue.start);
    let (priority_mode, priority_id, priority_name) = priority_args(&issue.priority);
    let (versions_mode, fix_versions) = versions_args(&issue.versions);
    let labels = serde_json::to_string(&issue.labels).unwrap_or_else(|_| "[]".to_owned());
    let parent_id = parent_id_of(issue)?;
    let status = issue.status.as_ref();
    let kind = issue.issue_type.as_ref();
    let mut statement = tx.prepare_cached(sql)?;
    let changed = statement.execute(named_params! {
        ":id": issue.id,
        ":key": issue.key,
        ":project_id": issue.project_id,
        ":project_key": issue.project_key,
        ":has_project": issue.project_id.is_some() || issue.project_key.is_some(),
        ":summary": issue.summary,
        ":has_status": status.is_some(),
        ":has_status_id": status.is_some_and(|s| s.id.is_some()),
        ":status_id": status.and_then(|s| s.id.clone()),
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
        ":unknown": issue.unknown | if due_mode == 1 { 0 } else { crate::issue::unknown::DUE },
        ":start_mode": start_mode,
        ":start_value": start_value,
        ":start_field": start_field,
        ":context": i64::from(context),
        ":fetched_at": fetched_at,
        ":priority_mode": priority_mode,
        ":priority_id": priority_id,
        ":priority_name": priority_name,
        ":versions_mode": versions_mode,
        ":fix_versions": fix_versions,
    })?;
    Ok(changed)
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
    let returned = seen.clone();
    for issue in &batch.context {
        if !seen.insert(issue.id.as_str()) {
            return Err(bad("a context issue is also a returned issue"));
        }
    }
    if batch.account.account_id.is_empty() {
        return Err(bad("the account has no ID"));
    }
    let mut gone: HashSet<&str> = HashSet::new();
    for id in &batch.gone {
        // An issue that this sync returned is in scope. It can never be removed.
        if returned.contains(id.as_str()) || !gone.insert(id.as_str()) {
            return Err(bad(
                "an issue to remove is also returned, or is listed twice",
            ));
        }
    }
    if batch.kind == Kind::Delta && !batch.gone.is_empty() {
        return Err(bad("a delta sync cannot remove issues"));
    }
    if batch.kind == Kind::Delta && batch.priority_order.is_some() {
        return Err(bad("a delta sync does not read the priority order"));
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
        let delta = batch.kind == Kind::Delta;
        // A delta that changes nothing keeps the revision (see `store/change.rs`).
        let before = if delta {
            Some(change::fingerprint(tx)?)
        } else {
            None
        };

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
        // A full sync describes every project of the settings. A row of a project that left the
        // settings goes, so the sidebar and the project lists show only the settings' projects.
        // (Its issues leave by the removal rules, and its boards by the rules of the board list.)
        if !delta && !batch.projects.is_empty() {
            let keep: Vec<&str> = batch.projects.iter().map(|p| p.id.as_str()).collect();
            let keep = serde_json::to_string(&keep).unwrap_or_else(|_| "[]".to_owned());
            tx.execute(
                "DELETE FROM projects WHERE id NOT IN (SELECT value FROM json_each(?1))",
                [keep],
            )?;
        }
        // The priority order is replaced as a whole, in this transaction. No order (the read was
        // refused, or a delta) keeps the saved one.
        if let Some(order) = &batch.priority_order {
            tx.execute("DELETE FROM priorities", [])?;
            for (position, priority) in order.iter().enumerate() {
                tx.execute(
                    "INSERT OR REPLACE INTO priorities (id, name, position) VALUES (?1, ?2, ?3)",
                    rusqlite::params![priority.id, priority.name, position as i64],
                )?;
            }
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

        // The issues that went out of scope are context issues from here on. Whether one stays is
        // decided below, after every other change of this save.
        let removed = (!delta)
            .then(|| remove::count_normal(tx, &batch.gone))
            .transpose()?;
        remove::mark_gone(tx, &batch.gone)?;
        hook(Step::Gone)?;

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
        // deleted here (never a normal row, except one that just went out of scope: it was turned
        // into a context issue above, and it cannot stay). Its own context parents go in the cleanup
        // below if nothing else needs them, because the chain is followed from normal issues only.
        // A delta removes nothing: it never saved the parents that it finds unavailable.
        if !delta {
            let gone: HashSet<&str> = batch.gone.iter().map(String::as_str).collect();
            let released: Vec<String> = batch
                .unavailable
                .iter()
                .filter(|id| gone.contains(id.as_str()))
                .cloned()
                .collect();
            remove::release_links(tx, &released)?;
            // Jira says a removed issue is not available: it goes, also from the board data. Its
            // place in each board's list stays, marked, until that board's next sync. A parent that
            // is unavailable but still needed by a board keeps its data as a board issue.
            boards::forget_gone(tx, &released)?;
            let others: Vec<String> = batch
                .unavailable
                .iter()
                .filter(|id| !gone.contains(id.as_str()))
                .cloned()
                .collect();
            boards::move_to_pool(tx, &boards::needed_among(tx, &others)?)?;
            for id in &batch.unavailable {
                tx.execute("DELETE FROM issues WHERE id = ?1 AND is_context = 1", [id])?;
            }
        }
        hook(Step::Parents)?;

        // The only rows that are ever removed: context issues that no issue needs (reached from a
        // normal issue through `parent_id`, so a loop of unneeded ones goes too), and the notes
        // and link details that nothing refers to. A delta removes no issue.
        if !delta {
            // Also for context issues that never were normal issues: a link to a saved issue stays,
            // so it needs their last key and title.
            let unneeded = remove::unneeded_context(tx)?;
            // A saved board still needs some of them: they become board issues, in no other view.
            let kept = boards::needed_among(tx, &unneeded)?;
            remove::release_links(tx, &unneeded)?;
            boards::move_to_pool(tx, &kept)?;
            remove::delete_issues(tx, &unneeded)?;
            // The details of an issue that left the store go in the same save (story 4.1).
            super::details::remove_orphans(tx)?;
        }
        // An issue that is saved as an issue is not also a board issue. Board issues that no board
        // needs go in a full sync only, never in a delta.
        boards::tidy_pool(tx, !delta)?;
        tx.execute_batch(
            "DELETE FROM parent_unavailable
                 WHERE parent_id NOT IN (SELECT parent_id FROM issues WHERE parent_id IS NOT NULL);
             DELETE FROM link_targets WHERE id NOT IN
                 (SELECT source_id FROM links UNION SELECT target_id FROM links);",
        )?;
        hook(Step::Cleanup)?;

        // The counts are the saved totals, never the size of this sync's reply (a delta returns
        // only a few issues).
        let count = |context: i64| -> Result<i64, StoreError> {
            Ok(tx.query_row(
                "SELECT count(*) FROM issues WHERE is_context = ?1",
                [context],
                |row| row.get(0),
            )?)
        };
        let (issues, context) = (count(0)?, count(1)?);
        let (previous, old_projects, old_full_at, old_full_projects): (
            i64,
            Option<i64>,
            Option<String>,
            Option<String>,
        ) = tx.query_row(
            "SELECT revision, project_count, last_full_finished_at, full_projects
             FROM sync_state WHERE id = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )?;
        // Only a full sync describes the projects and the scope of the full sync. A full sync also
        // deletes the rows of projects that left the settings (docs/architecture.md, story 3.3).
        let (projects, full_at, full_projects) = if delta {
            (old_projects, old_full_at, old_full_projects)
        } else {
            let mut keys = batch.config_projects.clone();
            keys.sort();
            (
                Some(batch.projects.len() as i64),
                Some(batch.finished_at.clone()),
                Some(serde_json::to_string(&keys).unwrap_or_else(|_| "[]".to_owned())),
            )
        };
        let changed = match before {
            Some(before) => before != change::fingerprint(tx)?,
            None => true,
        };
        let revision = previous + i64::from(changed);
        tx.execute(
            "UPDATE sync_state SET revision = ?1, account_id = ?2, account_name = ?3,
                 start_field = ?4, last_started_at = ?5, last_finished_at = ?6,
                 issue_count = ?7, context_count = ?8, project_count = ?9,
                 unreadable_links = ?10, incomplete_link_lists = ?11,
                 last_full_finished_at = ?12, full_projects = ?13
             WHERE id = 1",
            rusqlite::params![
                revision,
                batch.account.account_id,
                batch.account.display_name,
                field,
                at,
                batch.finished_at,
                issues,
                context,
                projects,
                plan.unreadable as i64,
                plan.incomplete_lists as i64,
                full_at,
                full_projects
            ],
        )?;
        hook(Step::SyncState)?;
        hook(Step::BeforeCommit)?;
        Ok(Saved {
            revision,
            changed,
            removed,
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
                issue_count: Some(issues),
                context_count: Some(context),
                project_count: projects,
                unreadable_links: plan.unreadable as i64,
                incomplete_link_lists: plan.incomplete_lists as i64,
                last_full_finished_at: full_at,
                full_projects: full_projects.and_then(|text| serde_json::from_str(&text).ok()),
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
    /// IDs of parents that Jira said are not available at the last look.
    pub unavailable: HashSet<String>,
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
        let mut marks = tx.prepare("SELECT parent_id FROM parent_unavailable")?;
        for row in marks.query_map([], |row| row.get::<_, String>(0))? {
            known.unavailable.insert(row?);
        }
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
