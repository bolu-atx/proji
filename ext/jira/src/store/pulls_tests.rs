//! The saved pull request summary (story 6.11) in the store: made-up rows.

use super::*;
use crate::pull_summary::{Overall, Summary};
use crate::store::boards::move_to_pool;

type Row = (Option<String>, Option<i64>, Option<i64>, Option<i64>);

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), "jira-x.sqlite").unwrap();
    (dir, store)
}

fn row(store: &Store, table: &str) -> Row {
    store
        .read(|tx| {
            Ok(tx.query_row(
                &format!(
                    "SELECT pr_state, pr_count, pr_open, pr_updated FROM {table} WHERE id = '10'"
                ),
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )?)
        })
        .unwrap()
}

fn add_issue(store: &Store, context: bool) {
    store
        .write(|tx| {
            tx.execute(
                "INSERT INTO issues (id, key, fetched_at, is_context, updated, pr_state, pr_count,
                     pr_open, pr_updated)
                 VALUES ('10', 'APP-10', '2027-01-01T10:00:00Z', ?1, '2027-01-01T09:00:00Z',
                     'open', 2, 1, 5000)",
                [i64::from(context)],
            )?;
            Ok(())
        })
        .unwrap();
}

fn open_pulls(count: u32) -> PullField {
    PullField::Some(Summary {
        count,
        state: Overall::Open,
        open: true,
        updated: None,
    })
}

#[test]
fn a_context_issue_that_becomes_a_board_issue_keeps_its_marker() {
    let (_dir, store) = store();
    add_issue(&store, true);
    store
        .write(|tx| move_to_pool(tx, &["10".to_owned()]))
        .unwrap();
    assert_eq!(
        row(&store, "board_issues"),
        (Some("open".into()), Some(2), Some(1), Some(5000))
    );
}

#[test]
fn an_older_details_read_never_replaces_a_newer_one() {
    let (_dir, store) = store();
    add_issue(&store, false);
    let set = |field, at| {
        store
            .write(|tx| set_summary(tx, "10", field, Some(at)))
            .unwrap()
    };
    assert!(!set(open_pulls(3), 4000), "older than the saved read");
    assert_eq!(row(&store, "issues").1, Some(2));
    assert!(set(open_pulls(3), 6000));
    assert_eq!(
        row(&store, "issues"),
        (Some("open".into()), Some(3), Some(1), Some(6000))
    );
    // The same answer later shows nothing new, but its time is kept.
    assert!(!set(open_pulls(3), 7000));
    assert_eq!(row(&store, "issues").3, Some(7000));
}
