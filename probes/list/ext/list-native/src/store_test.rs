//! The storage invariants, independent of NSH and the UI.
#![cfg(test)]
use crate::{
    changes,
    store::{self, Store},
};

#[test]
fn wal_has_separate_connections_and_reads_old_data_during_write() {
    let mut store = Store::new(1).unwrap();
    assert_eq!(
        store
            .writer
            .query_row("PRAGMA journal_mode", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "wal"
    );
    let before = store.read(None).unwrap();
    let tx = store.writer.transaction().unwrap();
    tx.execute("UPDATE issues SET title='uncommitted'", [])
        .unwrap();
    tx.execute("UPDATE state SET revision=revision+1", [])
        .unwrap();
    // This finishes while the writer transaction is still open. Sharing a connection would
    // either see the uncommitted title or fail to start this independent read transaction.
    assert_eq!(store::read(&store.reader, None).unwrap(), before);
    tx.rollback().unwrap();
    assert_eq!(store.read(None).unwrap(), before);
}

#[test]
fn rollback_keeps_data_and_revision_and_delta_collapses_repeated_changes() {
    let mut store = Store::new(1).unwrap();
    let before = store.read(None).unwrap();
    let mut row = before.issues[0].clone();
    row.issue.title = "rollback".into();
    assert_eq!(
        store.save(&[row.clone()], &[], true).unwrap_err(),
        "injected rollback"
    );
    assert_eq!(store.read(None).unwrap(), before);
    for n in 0..5 {
        row.issue.title = format!("edit {n}");
        store.save(&[row.clone()], &[], false).unwrap();
    }
    let removed = before.issues[1].issue.id.clone();
    store
        .save(&[], std::slice::from_ref(&removed), false)
        .unwrap();
    let delta = store.read(Some(before.revision)).unwrap();
    assert_eq!(delta.issues, vec![row]);
    assert_eq!(delta.removed, vec![removed]);
    assert_eq!(delta.revision, before.revision + 6);
}

#[test]
fn common_queries_have_indexes() {
    let store = Store::new(1).unwrap();
    let delta_plan = store
        .writer
        .prepare(&format!("EXPLAIN QUERY PLAN {}", store::DELTA))
        .unwrap()
        .query_map([1], |r| r.get::<_, String>(3))
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap()
        .join(" ");
    assert!(
        delta_plan.contains("SEARCH issues USING INDEX issue_revision"),
        "{delta_plan}"
    );
    for (query, index) in [
        (store::ALL, "issue_order"),
        ("SELECT id FROM issues WHERE revision>1", "issue_revision"),
        (
            "SELECT id FROM removed WHERE revision>1",
            "removed_revision",
        ),
        (
            "SELECT id FROM issues WHERE parent_id='10000'",
            "issue_parent",
        ),
        (
            "SELECT id FROM issues WHERE id='10000'",
            "sqlite_autoindex_issues_1",
        ),
    ] {
        let plan = store
            .writer
            .prepare(&format!("EXPLAIN QUERY PLAN {query}"))
            .unwrap()
            .query_map([], |r| r.get::<_, String>(3))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap()
            .join(" ");
        assert!(plan.contains(index), "{query}: {plan}");
        assert!(!plan.contains("USE TEMP B-TREE"), "{plan}");
    }
}

#[test]
fn seeded_batches_cover_each_change_and_never_cycle() {
    let mut a = Store::new(7).unwrap();
    let mut b = Store::new(7).unwrap();
    let initial = a.read(None).unwrap();
    let mut saw = [false; 6];
    for round in 1..=16 {
        let old = a.read(None).unwrap();
        let batch = changes::prepare(&old.issues, 7, round, 100);
        for row in &batch.changed {
            if let Some(before) = old.issues.iter().find(|r| r.issue.id == row.issue.id) {
                saw[0] |= before.issue.title != row.issue.title;
                saw[1] |= before.issue.status != row.issue.status;
                saw[2] |= before.position != row.position;
                saw[3] |= before.issue.parent_id != row.issue.parent_id;
            } else {
                saw[4] = true;
            }
        }
        saw[5] |= !batch.removed.is_empty();
        a.save(&batch.changed, &batch.removed, false).unwrap();
        let other = changes::prepare(&b.read(None).unwrap().issues, 7, round, 100);
        b.save(&other.changed, &other.removed, false).unwrap();
        let now = a.read(None).unwrap();
        assert_eq!(now, b.read(None).unwrap());
        let parents = now
            .issues
            .iter()
            .map(|r| (r.issue.id.as_str(), r.issue.parent_id.as_deref()))
            .collect::<std::collections::HashMap<_, _>>();
        for id in parents.keys() {
            let mut seen = std::collections::HashSet::new();
            let mut next = Some(*id);
            while let Some(id) = next {
                assert!(seen.insert(id), "cycle at {id}");
                next = parents.get(id).copied().flatten();
            }
        }
    }
    assert!(saw.into_iter().all(|v| v));
    assert_ne!(initial, a.read(None).unwrap());
}

#[test]
fn single_issue_read_is_current_and_handles_missing_id() {
    let store = Store::new(1).unwrap();
    let first = store.read(None).unwrap().issues[0].clone();
    assert_eq!(
        store::issue(&store.reader, &first.issue.id).unwrap(),
        Some(first)
    );
    assert_eq!(store::issue(&store.reader, "absent").unwrap(), None);
}
