//! Pure rules for the issues one sync read. No network and no SQL.

use std::collections::HashMap;

use chrono::DateTime;

use crate::issue::{Field, Issue, IssueRef};
use crate::sync::SyncError;

/// True if `new` is at least as new as `old`, by `updated`. If either time cannot be read, the
/// copy that was fetched last wins.
fn newer_or_same(new: &Issue, old: &Issue) -> bool {
    let parse = |issue: &Issue| {
        issue
            .updated
            .as_deref()
            .and_then(|text| DateTime::parse_from_rfc3339(text).ok())
    };
    match (parse(new), parse(old)) {
        (Some(new), Some(old)) => new >= old,
        _ => true,
    }
}

/// One issue for each ID, in the order of first appearance. The same ID can come on several pages
/// and from several projects (an issue changes while the sync reads, or moves). The copy with the
/// newest `updated` wins. If they tie, the one fetched last wins. A move keeps the ID, so the key
/// and project of the winner are saved.
pub fn merge(issues: Vec<Issue>) -> Vec<Issue> {
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut out: Vec<Issue> = Vec::new();
    for issue in issues {
        match at.get(&issue.id) {
            Some(&index) => {
                if newer_or_same(&issue, &out[index]) {
                    out[index] = issue;
                }
            }
            None => {
                at.insert(issue.id.clone(), out.len());
                out.push(issue);
            }
        }
    }
    out
}

/// The ID of an issue's parent. `Ok(None)` for no parent: Jira leaves `parent` out, or sends
/// `null`, when an issue has none (not checked against a real site: see `docs/relationships.md`).
/// A parent that is not readable, or has no ID, is an error: it fails the whole sync, because a
/// guess could hang an issue under the wrong parent or lose its parent.
pub fn parent_of(issue: &Issue) -> Result<Option<&str>, SyncError> {
    match &issue.parent {
        Field::Absent | Field::Null => Ok(None),
        Field::Value(IssueRef { id: Some(id), .. }) if !id.is_empty() => Ok(Some(id.as_str())),
        Field::Value(_) | Field::Invalid => Err(SyncError::BadParent),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::issue::{DateField, Field, Issue};

    pub(crate) fn issue(id: &str, key: &str, updated: Option<&str>) -> Issue {
        Issue {
            id: id.to_owned(),
            key: key.to_owned(),
            project_id: None,
            project_key: None,
            summary: None,
            status: None,
            issue_type: None,
            parent: Field::Absent,
            links: Field::Absent,
            labels: Vec::new(),
            assignee: None,
            reporter: None,
            unknown: 0,
            created: None,
            updated: updated.map(str::to_owned),
            due: DateField::Absent,
            start: DateField::Absent,
            priority: Field::Absent,
            versions: Field::Absent,
            pulls: crate::pull_summary::PullField::Absent,
        }
    }

    #[test]
    fn the_newest_copy_wins_and_a_tie_goes_to_the_last_fetched() {
        let merged = merge(vec![
            issue("1", "A-1", Some("2026-11-01T10:00:00Z")),
            issue("2", "A-2", Some("2026-11-01T10:00:00Z")),
            issue("1", "A-1-old", Some("2026-11-01T09:00:00Z")),
            issue("2", "A-2-tie", Some("2026-11-01T10:00:00Z")),
            issue("1", "B-9", Some("2026-11-01T11:00:00Z")),
        ]);
        let keys: Vec<&str> = merged.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(keys, ["B-9", "A-2-tie"]);
    }

    #[test]
    fn an_unreadable_time_lets_the_last_fetched_win() {
        let merged = merge(vec![
            issue("1", "first", Some("2026-11-01T10:00:00Z")),
            issue("1", "second", None),
        ]);
        assert_eq!(merged[0].key, "second");
    }

    #[test]
    fn a_parent_rule_for_each_state() {
        let mut one = issue("1", "A-1", None);
        assert_eq!(parent_of(&one), Ok(None));
        one.parent = Field::Null;
        assert_eq!(parent_of(&one), Ok(None));
        one.parent = Field::Invalid;
        assert_eq!(parent_of(&one), Err(SyncError::BadParent));
        one.parent = Field::Value(IssueRef {
            id: None,
            key: Some("A-9".to_owned()),
            summary: None,
            status: None,
            issue_type: None,
        });
        assert_eq!(parent_of(&one), Err(SyncError::BadParent));
    }
}
