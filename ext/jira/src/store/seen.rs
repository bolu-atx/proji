//! The assignee that a person sees for an issue (story 8.10). A queued change is based on it. Read
//! only.
//!
//! - **Open changes first.** After a change that Jira made, the screens already show the new person,
//!   and the saved row has the old one until the next sync. The caller reads the open changes and
//!   gives them here: a failed read must never count as "no open changes".
//! - **Then the saved row,** which the lists, boards and timeline show.
//! - **The details pane has its own copy,** and a refresh of it does not change the row. If that copy
//!   is newer and names someone else, two screens can show two people, and nothing says which one
//!   the person looked at. Then nothing is queued ([`Seen::Differs`]), until the next sync of the
//!   issue. An older copy does not count: the pane reads it again.

use rusqlite::OptionalExtension;
use serde_json::Value;

use crate::overlay;
use crate::store::outbox::Loaded;
use crate::store::{Store, StoreError};

/// The bit of `unknown_fields` that says that the assignee is not known.
const ASSIGNEE_UNKNOWN: i64 = 1;

/// Who the issue is shown as assigned to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    /// This account ID, or `None` for "unassigned".
    Known(Option<String>),
    /// NOT KNOWN, which is never "unassigned": the issue is not saved, Jira did not give the
    /// assignee, or only a name is saved.
    NotKnown,
    /// The details show someone else than the lists.
    Differs,
}

/// The assignee in the saved details, if it is known.
fn in_details(props: &str) -> Option<Option<String>> {
    let props: Value = serde_json::from_str(props).ok()?;
    match props.get("assignee")? {
        Value::Null => Some(None),
        person => Some(Some(person.get("accountId")?.as_str()?.to_owned())),
    }
}

/// Who the issue is shown as assigned to. `open` is every change of this site and account. Blocking.
pub fn assignee(store: &Store, open: &Loaded, issue_id: &str) -> Result<Seen, StoreError> {
    let table = overlay::build(open, &|id| overlay::read_started(store, id));
    if let Some(over) = table.assignee.get(issue_id) {
        return Ok(Seen::Known(over.account.clone()));
    }
    type Row = (Option<String>, Option<String>, i64, String);
    let (row, details): (Option<Row>, Option<(String, String)>) = store.read(|tx| {
        let row = tx
            .query_row(
                "SELECT assignee_account_id, assignee_name, unknown_fields, fetched_at FROM issues
                 WHERE id = ?1
                 UNION ALL
                 SELECT assignee_account_id, assignee_name, unknown_fields, fetched_at
                 FROM board_issues WHERE id = ?1
                 LIMIT 1",
                [issue_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;
        let details = tx
            .query_row(
                "SELECT fetched_at, props FROM details WHERE issue_id = ?1",
                [issue_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        Ok((row, details))
    })?;
    let (account, fetched_at) = match row {
        Some((_, _, unknown, _)) if unknown & ASSIGNEE_UNKNOWN != 0 => return Ok(Seen::NotKnown),
        Some((None, Some(_), _, _)) | None => return Ok(Seen::NotKnown),
        Some((account, _, _, fetched_at)) => (account, fetched_at),
    };
    // Both stamps have the same form (`clock::stamp`), so their order as text is their order in time.
    if let Some((read_at, props)) = details
        && read_at >= fetched_at
        && in_details(&props).is_some_and(|shown| shown != account)
    {
        return Ok(Seen::Differs);
    }
    Ok(Seen::Known(account))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROW_AT: &str = "2027-01-01T10:00:00Z";

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path(), "jira-x.sqlite").unwrap();
        (dir, store)
    }

    fn save(store: &Store, account: Option<&str>, name: Option<&str>, unknown: i64) {
        store
            .write(|tx| {
                tx.execute(
                    "INSERT INTO board_issues (id, key, fetched_at, assignee_account_id,
                         assignee_name, unknown_fields) VALUES ('10', 'APP-10', ?4, ?1, ?2, ?3)",
                    rusqlite::params![account, name, unknown, ROW_AT],
                )?;
                Ok(())
            })
            .unwrap();
    }

    fn seen(store: &Store) -> Seen {
        assignee(store, &Loaded::default(), "10").unwrap()
    }

    /// A saved issue with this account, name and `unknown_fields`.
    fn saved(account: Option<&str>, name: Option<&str>, unknown: i64) -> Seen {
        let (_dir, store) = store();
        save(&store, account, name, unknown);
        seen(&store)
    }

    fn known(account: &str) -> Seen {
        Seen::Known(Some(account.to_owned()))
    }

    #[test]
    fn unassigned_is_known_only_when_jira_said_so() {
        assert_eq!(saved(None, None, 0), Seen::Known(None));
        // The other bits are about other fields.
        assert_eq!(saved(None, None, 2 + 4 + 8), Seen::Known(None));
        assert_eq!(saved(None, None, 1), Seen::NotKnown);
        assert_eq!(saved(Some("acc-1"), Some("Ana"), 1 + 2), Seen::NotKnown);
    }

    #[test]
    fn a_person_is_known_only_with_an_account_id() {
        assert_eq!(saved(Some("acc-1"), Some("Ana"), 0), known("acc-1"));
        assert_eq!(saved(Some("acc-1"), None, 0), known("acc-1"));
        assert_eq!(saved(None, Some("Ana"), 0), Seen::NotKnown);
    }

    #[test]
    fn an_issue_that_is_not_saved_is_not_known() {
        assert_eq!(seen(&store().1), Seen::NotKnown);
    }

    #[test]
    fn newer_details_with_another_person_are_never_guessed_away() {
        let with = |read_at: &str, props: &str| {
            let (_dir, store) = store();
            save(&store, Some("acc-ana"), Some("Ana"), 0);
            store
                .write(|tx| {
                    tx.execute(
                        "INSERT INTO details (issue_id, key, fetched_at, props, description_kind)
                         VALUES ('10', 'APP-10', ?1, ?2, 'none')",
                        [read_at, props],
                    )?;
                    Ok(())
                })
                .unwrap();
            seen(&store)
        };
        let bo = r#"{"assignee":{"accountId":"acc-bo","displayName":"Bo"}}"#;
        let newer = "2027-01-01T10:05:00Z";
        assert_eq!(with(newer, bo), Seen::Differs);
        assert_eq!(with(newer, r#"{"assignee":null}"#), Seen::Differs);
        // From the same second, nothing says which one is newer.
        assert_eq!(with(ROW_AT, bo), Seen::Differs);
        // Older details are read again by the pane, and the same person is no problem.
        assert_eq!(with("2027-01-01T09:00:00Z", bo), known("acc-ana"));
        let ana = r#"{"assignee":{"accountId":"acc-ana"}}"#;
        assert_eq!(with(newer, ana), known("acc-ana"));
        // Details that do not say who it is show nobody else.
        for unknown in ["{}", r#"{"assignee":{"displayName":"Bo"}}"#, "not JSON"] {
            assert_eq!(with(newer, unknown), known("acc-ana"), "{unknown}");
        }
    }
}
