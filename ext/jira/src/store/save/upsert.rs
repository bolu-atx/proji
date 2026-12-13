//! The statement that writes one saved issue, for `issues` and for `board_issues`. A field that a
//! reply does not give keeps the saved value or is marked as not known (`unknown_fields`).

use rusqlite::{Transaction, named_params};

use crate::issue::{DateField, Field, Issue, IssueRef};
use crate::store::StoreError;

/// True if the summary that a sync read (the field's CACHED value, story 6.11) replaces the saved one.
/// A summary that a details read saved (`pr_updated`, the time of that read) is replaced only by a
/// value whose `lastUpdated` is later: a stale cache never undoes a fresher read. "Not known" never
/// erases a known summary. Written with `issues.`, which [`POOL_UPSERT`] renames.
macro_rules! pulls_take {
    () => {
        "(:pr_mode = 1 AND ((issues.pr_updated IS NULL AND (:pr_state <> 'unknown'
            OR issues.pr_state IS NULL OR issues.pr_state IN ('none', 'unknown')))
        OR (:pr_state <> 'unknown' AND :pr_last > issues.pr_updated)))"
    };
}

const UPSERT: &str = concat!(
    "
INSERT INTO issues (id, key, project_id, project_key, summary, status_name, status_category,
    type_id, type_name, type_level, type_subtask, parent_id, labels, assignee_account_id,
    assignee_name, created, updated, due_date, start_date, start_field, is_context, fetched_at,
    priority_id, priority_name, fix_versions, status_id, unknown_fields, reporter_account_id,
    reporter_name, pr_state, pr_count, pr_open)
VALUES (:id, :key, :project_id, :project_key, :summary, :status_name, :status_category,
    :type_id, :type_name, :type_level, :type_subtask, :parent_id, :labels, :assignee_account_id,
    :assignee_name, :created, :updated, :due_value, :start_value,
    CASE WHEN :start_mode = 1 THEN :start_field END, :context, :fetched_at,
    :priority_id, :priority_name, :fix_versions, :status_id, :unknown, :reporter_account_id,
    :reporter_name, :pr_state, :pr_count, :pr_open)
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
        | CASE WHEN :due_mode = 1 THEN 0 ELSE issues.unknown_fields & 4 END
        | CASE WHEN excluded.unknown_fields & 8 THEN issues.unknown_fields & 8 ELSE 0 END,
    reporter_account_id = CASE WHEN excluded.unknown_fields & 8 THEN issues.reporter_account_id
        ELSE excluded.reporter_account_id END,
    reporter_name = CASE WHEN excluded.unknown_fields & 8 THEN issues.reporter_name
        ELSE excluded.reporter_name END,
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
        ELSE issues.fix_versions END,
    pr_state = CASE WHEN ",
    pulls_take!(),
    " THEN excluded.pr_state ELSE issues.pr_state END,
    pr_count = CASE WHEN ",
    pulls_take!(),
    " THEN excluded.pr_count ELSE issues.pr_count END,
    pr_open = CASE WHEN ",
    pulls_take!(),
    " THEN excluded.pr_open ELSE issues.pr_open END,
    pr_updated = CASE WHEN ",
    pulls_take!(),
    " THEN NULL ELSE issues.pr_updated END"
);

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

pub(super) fn upsert_issue(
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
    let pulls = crate::pull_summary::columns(issue.pulls);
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
        ":reporter_account_id": issue.reporter.as_ref().and_then(|p| p.account_id.clone()),
        ":reporter_name": issue.reporter.as_ref().and_then(|p| p.display_name.clone()),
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
        ":pr_mode": i64::from(pulls.is_some()),
        ":pr_state": pulls.map(|saved| saved.state),
        ":pr_count": pulls.and_then(|saved| saved.count),
        ":pr_open": pulls.and_then(|saved| saved.open),
        ":pr_last": pulls.and_then(|saved| saved.updated),
    })?;
    Ok(changed)
}
