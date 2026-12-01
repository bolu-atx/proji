//! The assignee that a person sees for an issue: the saved one, with the open changes on top (story
//! 8.10). A queued change is based on it. The last sync alone is not enough: after a change that
//! Jira made, the screens already show the new person, and the saved one is still the old one.
//! Read only.

use rusqlite::OptionalExtension;

use crate::store::{Store, StoreError};

/// The bit of `unknown_fields` that says that the assignee is not known.
const ASSIGNEE_UNKNOWN: i64 = 1;

/// Who the issue is shown as assigned to, by account ID. `Some(None)` is "unassigned". `None` means
/// that it is NOT KNOWN, which is never the same: the issue is not saved, Jira did not give the
/// assignee, or only a name is saved. Blocking.
pub fn assignee(store: &Store, issue_id: &str) -> Result<Option<Option<String>>, StoreError> {
    if let Some(overlay) = store.overlay()
        && let Some(over) = overlay.assignee.get(issue_id)
    {
        return Ok(Some(over.account.clone()));
    }
    let saved: Option<(Option<String>, Option<String>, i64)> = store.read(|tx| {
        Ok(tx
            .query_row(
                "SELECT assignee_account_id, assignee_name, unknown_fields FROM issues
                 WHERE id = ?1
                 UNION ALL
                 SELECT assignee_account_id, assignee_name, unknown_fields FROM board_issues
                 WHERE id = ?1
                 LIMIT 1",
                [issue_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?)
    })?;
    Ok(match saved {
        Some((_, _, unknown)) if unknown & ASSIGNEE_UNKNOWN != 0 => None,
        Some((None, Some(_), _)) | None => None,
        Some((account, _, _)) => Some(account),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A saved issue with this account, name and `unknown_fields`.
    fn saved(account: Option<&str>, name: Option<&str>, unknown: i64) -> Option<Option<String>> {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path(), "jira-x.sqlite").unwrap();
        store
            .write(|tx| {
                tx.execute(
                    "INSERT INTO board_issues (id, key, fetched_at, assignee_account_id,
                         assignee_name, unknown_fields) VALUES ('10', 'APP-10', 'x', ?1, ?2, ?3)",
                    rusqlite::params![account, name, unknown],
                )?;
                Ok(())
            })
            .unwrap();
        assignee(&store, "10").unwrap()
    }

    #[test]
    fn unassigned_is_known_only_when_jira_said_so() {
        assert_eq!(saved(None, None, 0), Some(None));
        // The other bits are about other fields.
        assert_eq!(saved(None, None, 2 + 4 + 8), Some(None));
        assert_eq!(saved(None, None, 1), None);
        assert_eq!(saved(Some("acc-1"), Some("Ana"), 1 + 2), None);
    }

    #[test]
    fn a_person_is_known_only_with_an_account_id() {
        let ana = Some(Some("acc-1".to_owned()));
        assert_eq!(saved(Some("acc-1"), Some("Ana"), 0), ana);
        assert_eq!(saved(Some("acc-1"), None, 0), ana);
        assert_eq!(saved(None, Some("Ana"), 0), None);
    }

    #[test]
    fn an_issue_that_is_not_saved_is_not_known() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path(), "jira-x.sqlite").unwrap();
        assert_eq!(assignee(&store, "10").unwrap(), None);
    }
}
