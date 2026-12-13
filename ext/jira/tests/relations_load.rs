//! Story 4.2: opening an issue that is not saved but that a saved link names. Its details may be
//! fetched and saved, under exactly the rules of 4.1. NONE OF THESE TESTS HAS BEEN RUN.

mod common;

use jira::detail_view::RefreshOutcome;
use jira::store::Store;
use jira::store::details;
use jira::sync::engine::details::Mode;

use common::details::*;
use common::fake_jira::*;
use common::world::*;

fn count(store: &Store, sql: &str) -> i64 {
    store
        .read(|tx| Ok(tx.query_row(sql, [], |r| r.get(0))?))
        .unwrap()
}

/// Saves a link from 11 to the issue "777", which is not a saved issue.
fn link_to_777(store: &Store) {
    store
        .write(|tx| {
            tx.execute(
                "INSERT INTO links (id, type_id, type_name, inward, outward, source_id, target_id)
                 VALUES ('LX', '1', 'Relates', 'relates to', 'relates to', '11', '777')",
                [],
            )?;
            tx.execute(
                "INSERT INTO link_targets (id, key, summary, fetched_at)
                 VALUES ('777', 'OPS-777', 'From a link', '2027-01-15T10:00:00Z')",
                [],
            )?;
            Ok(())
        })
        .unwrap();
}

/// A world with three saved issues and a saved link from 11 to "777". The fake serves 777, as it would
/// for an issue of another project.
fn linked(options: jira::sync::engine::Options) -> (World, jira::sync::open::Opened) {
    let (w, opened) = synced(options);
    w.fake
        .with(|s| s.issues.push(FakeIssue::new("777", "OPS-777", "OPS")));
    link_to_777(opened.engine.store());
    (w, opened)
}

#[test]
fn an_issue_that_a_saved_link_names_is_fetched_and_its_details_are_saved() {
    let (w, opened) = linked(options());
    let before = issue_requests(&w);
    let answer = refresh(&opened.engine, "777", Mode::Explicit);
    assert_eq!(answer.outcome, RefreshOutcome::Updated, "{:?}", answer.text);
    assert_eq!(issue_requests(&w), before + 1, "one request");
    let store = opened.engine.store();
    assert!(details::read(store, "777").unwrap().is_some());
    assert_eq!(
        count(store, "SELECT count(*) FROM issues WHERE id = '777'"),
        0,
        "still no issue row"
    );
}

#[test]
fn an_issue_that_nothing_names_is_still_not_fetched() {
    let (w, opened) = linked(options());
    w.fake
        .with(|s| s.issues.push(FakeIssue::new("888", "OPS-888", "OPS")));
    let requests = w.server.requests().len();
    let answer = refresh(&opened.engine, "888", Mode::Explicit);
    assert_eq!(answer.outcome, RefreshOutcome::NotSaved);
    assert_eq!(w.server.requests().len(), requests, "no request");
}

#[test]
fn the_300_ms_wait_and_the_freshness_rule_apply_to_a_linked_issue_too() {
    let (options, log) = recording_options();
    let (w, opened) = linked(options);
    log.lock().unwrap().clear();
    let first = refresh(&opened.engine, "777", Mode::Auto);
    assert_eq!(first.outcome, RefreshOutcome::Updated);
    assert_eq!(
        log.lock().unwrap().as_slice(),
        [jira::sync::engine::details::AUTO_WAIT],
        "the 300 ms wait"
    );
    let requests = issue_requests(&w);
    let second = refresh(&opened.engine, "777", Mode::Auto);
    assert_eq!(
        second.outcome,
        RefreshOutcome::Fresh,
        "fresh details send nothing"
    );
    assert_eq!(issue_requests(&w), requests);
}

#[test]
fn a_save_for_a_link_end_needs_the_same_account_and_never_touches_issue_rows_or_the_revision() {
    let (_w, opened) = linked(options());
    let store = opened.engine.store();
    let before = common::batch::dump(store);
    let detail = jira::detail::IssueDetail {
        id: "777".to_owned(),
        key: "OPS-777".to_owned(),
        updated: None,
        props: serde_json::Map::new(),
        description: jira::detail::Doc::None,
        comments: Vec::new(),
        pull_requests: jira::pull_requests::PullRequests::NotRead,
        pull_summary: jira::pull_summary::PullField::Absent,
    };
    let wrong = details::save(
        store,
        "other-account",
        "2027-01-15T10:00:00Z",
        &detail,
        &mut |_| Ok(()),
    );
    assert!(matches!(
        wrong,
        Err(jira::store::StoreError::AccountMismatch)
    ));
    assert_eq!(count(store, "SELECT count(*) FROM details"), 0);
    let saved = details::save(store, "acc-1", "2027-01-15T10:00:00Z", &detail, &mut |_| {
        Ok(())
    })
    .unwrap();
    assert_eq!(saved, details::Saved::Saved);
    assert_eq!(
        common::batch::dump(store),
        before,
        "sync_state, issues and links are the same"
    );
}

#[test]
fn the_details_stay_while_the_link_stays_and_go_when_a_full_sync_removes_the_link() {
    let (_w, opened) = linked(options());
    refresh(&opened.engine, "777", Mode::Explicit);
    let store = opened.engine.store();
    let ask = "SELECT count(*) FROM details WHERE issue_id = '777'";
    store
        .write(|tx| {
            details::remove_orphans(tx)?;
            Ok(())
        })
        .unwrap();
    assert_eq!(count(store, ask), 1, "the link still names it");
    // A full sync removes a link that no list has any more, and runs the same cleanup in its save.
    store
        .write(|tx| {
            tx.execute("DELETE FROM links WHERE id = 'LX'", [])?;
            details::remove_orphans(tx)?;
            Ok(())
        })
        .unwrap();
    assert_eq!(count(store, ask), 0);
}
