//! The fake issues, from the `proji-fixture` crate, in the shape TSX reads.

use nsh_core::prelude::*;
use proji_fixture::Issue;

/// One fake issue.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct IssueRow {
    /// A numeric string. It is not the key.
    pub id: String,
    /// The key, such as `APP-120`.
    pub key: String,
    /// The project's key.
    pub project: String,
    /// The ID of the parent, or nothing for an issue with no parent.
    pub parent_id: Option<String>,
    /// How deep the issue is in the tree: 0 at the top.
    pub level: u32,
    /// The type's name, such as `Story`.
    pub issue_type: String,
    /// The status's name, such as `In Progress`.
    pub status: String,
    /// The status category: `todo`, `progress` or `done`.
    pub status_category: String,
    /// The title. Some are long.
    pub title: String,
}

impl From<Issue> for IssueRow {
    fn from(issue: Issue) -> Self {
        Self {
            id: issue.id,
            key: issue.key,
            project: issue.project,
            parent_id: issue.parent_id,
            level: u32::from(issue.level),
            issue_type: issue.issue_type,
            status: issue.status,
            status_category: issue.status_category.name().to_owned(),
            title: issue.title,
        }
    }
}

/// The fake issues. The same seed always gives the same issues.
#[module]
pub struct Fixture;

#[module]
impl Fixture {
    /// Makes 5,000 fake issues from `seed`: several projects and statuses, long titles, 5 levels
    /// and one parent with 500 children. A parent comes before its children.
    pub fn issues(seed: u32) -> Vec<IssueRow> {
        proji_fixture::generate(u64::from(seed))
            .into_iter()
            .map(IssueRow::from)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gives_the_fixture_issues_with_their_fields() {
        let rows = Fixture::issues(1);
        assert_eq!(rows.len(), proji_fixture::ISSUE_COUNT);
        let first = &rows[0];
        assert_eq!(
            (
                first.id.as_str(),
                first.key.as_str(),
                first.parent_id.as_deref()
            ),
            ("10000", "APP-100", None)
        );
        assert!(rows.iter().any(|r| r.status_category == "done"));
        assert!(
            rows.iter()
                .all(|r| r.level <= u32::from(proji_fixture::DEEPEST_LEVEL))
        );
    }

    #[test]
    fn the_same_seed_gives_the_same_rows() {
        assert_eq!(Fixture::issues(7), Fixture::issues(7));
    }
}
