//! Story 4.3: the sync saves each issue's priority and fix versions, and the site's priority order.
//! The engine, the client and the store run against a fake Jira on a local socket. NONE of these
//! tests has been run.

mod common;

use jira::store::{Store, read};
use jira::sync::engine::Start;

use common::fake_jira::*;
use common::world::*;

fn order(store: &Store) -> Vec<(String, Option<String>, i64)> {
    store
        .read(|tx| {
            let mut statement =
                tx.prepare("SELECT id, name, position FROM priorities ORDER BY position")?;
            let rows = statement
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(rows)
        })
        .unwrap()
}

/// `(priority_id, priority_name, fix_versions)` of one saved issue.
fn cols(store: &Store, id: &str) -> (Option<String>, Option<String>, Option<String>) {
    store
        .read(|tx| {
            Ok(tx.query_row(
                "SELECT priority_id, priority_name, fix_versions FROM issues WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?)
        })
        .unwrap()
}

fn site(priorities: &[(&str, &str)]) -> World {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        s.priorities = Some(
            priorities
                .iter()
                .map(|(i, n)| ((*i).to_owned(), (*n).to_owned()))
                .collect(),
        );
    });
    w
}

const FIVE: [(&str, &str); 5] = [
    ("1", "Highest"),
    ("2", "High"),
    ("3", "Medium"),
    ("4", "Low"),
    ("5", "Lowest"),
];

#[test]
fn a_full_sync_saves_the_order_of_the_site_and_reads_every_page() {
    let w = site(&FIVE);
    w.fake.with(|s| {
        s.priority_page_size = 2;
        s.issues = many("APP", 1, 2);
        s.issues[0] = s.issues[0].clone().priority("2", "High");
    });
    let opened = w.open(options());
    assert_eq!(sync(&opened.engine), Start::Started);
    // The order is the order of the reply, not the order of the IDs or of the names.
    let saved = order(opened.engine.store());
    let ids: Vec<&str> = saved.iter().map(|p| p.0.as_str()).collect();
    assert_eq!(ids, ["1", "2", "3", "4", "5"]);
    assert_eq!(saved[4], ("5".to_owned(), Some("Lowest".to_owned()), 4));
    // Three pages of two, each asking for a full page: the offsets move by what was received.
    let requests = w.fake.with(|s| s.priority_requests.clone());
    assert_eq!(
        requests,
        [
            "startAt=0&maxResults=100",
            "startAt=2&maxResults=100",
            "startAt=4&maxResults=100"
        ]
    );
    assert_eq!(
        cols(opened.engine.store(), "1"),
        (Some("2".into()), Some("High".into()), None),
        "the priority of the issue; no versions field in the reply"
    );
}

#[test]
fn the_site_order_can_be_reversed_by_the_site_and_the_new_order_replaces_the_old_one() {
    let w = site(&[("10", "Zeta"), ("2", "Alpha")]);
    w.fake.with(|s| s.issues = many("APP", 1, 1));
    let opened = w.open(options());
    sync(&opened.engine);
    let first: Vec<String> = order(opened.engine.store())
        .into_iter()
        .map(|p| p.0)
        .collect();
    assert_eq!(first, ["10", "2"], "never by ID and never by name");
    w.fake
        .with(|s| s.priorities = Some(vec![("2".into(), "Alpha".into())]));
    sync(&opened.engine);
    let second: Vec<String> = order(opened.engine.store())
        .into_iter()
        .map(|p| p.0)
        .collect();
    assert_eq!(
        second,
        ["2"],
        "the whole order is replaced, nothing stays from the old one"
    );
}

#[test]
fn a_refused_read_keeps_the_last_saved_order_and_the_sync_still_works() {
    for status in [403u16, 404] {
        let w = site(&FIVE);
        w.fake.with(|s| s.issues = many("APP", 1, 2));
        let opened = w.open(options());
        sync(&opened.engine);
        let before = order(opened.engine.store());
        assert_eq!(before.len(), 5);
        w.fake.with(|s| {
            s.priorities_status = Some(status);
            s.issues[1] = s.issues[1].clone().priority("4", "Low");
            s.issues[1].updated = NOW_SECS - 30;
        });
        assert_eq!(sync(&opened.engine), Start::Started);
        assert!(
            opened.engine.status().last_failure.is_none(),
            "{status}: a refusal is not a failure"
        );
        assert_eq!(
            order(opened.engine.store()),
            before,
            "{status}: the order stays"
        );
        assert_eq!(
            cols(opened.engine.store(), "2").0.as_deref(),
            Some("4"),
            "{status}: the issues were saved"
        );
    }
}

#[test]
fn a_site_that_never_gave_an_order_has_none_saved() {
    // `priorities` is None: the fake answers 404 for the route.
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| s.issues = many("APP", 1, 1));
    let opened = w.open(options());
    sync(&opened.engine);
    assert!(opened.engine.status().last_failure.is_none());
    assert!(order(opened.engine.store()).is_empty());
}

#[test]
fn any_other_failure_of_the_order_read_fails_the_sync_and_saves_nothing() {
    for status in [500u16, 401] {
        let w = site(&FIVE);
        w.fake.with(|s| {
            s.priorities_status = Some(status);
            s.issues = many("APP", 1, 2);
        });
        let opened = w.open(options());
        sync(&opened.engine);
        assert!(
            opened.engine.status().last_failure.is_some(),
            "{status} must fail the sync"
        );
        assert_eq!(
            read::snapshot(opened.engine.store()).unwrap().issues.len(),
            0
        );
        assert!(order(opened.engine.store()).is_empty());
    }
}

#[test]
fn a_reply_that_is_not_a_page_fails_the_sync() {
    let w = site(&FIVE);
    w.fake.with(|s| {
        s.issues = many("APP", 1, 1);
        s.priority_page_size = 0; // every page is empty and "not last": it would never end
    });
    let opened = w.open(options());
    sync(&opened.engine);
    assert!(opened.engine.status().last_failure.is_some());
    assert_eq!(
        read::snapshot(opened.engine.store()).unwrap().issues.len(),
        0
    );
}

#[test]
fn a_delta_never_asks_for_the_order_and_changes_priorities_and_versions() {
    let moving = Moving::default();
    let w = site(&FIVE);
    w.fake.with(|s| {
        s.issues = many("APP", 1, 2);
        s.issues[0] = s.issues[0]
            .clone()
            .priority("2", "High")
            .versions(&[("77", "1.0")]);
        s.issues[0].updated = NOW_SECS - 60;
    });
    let opened = w.open(moving_options(&moving));
    sync(&opened.engine);
    let asked = w.fake.with(|s| s.priority_requests.len());
    assert_eq!(asked, 1);
    let before = order(opened.engine.store());
    // The fake now lists another order, but a delta must not read it.
    w.fake
        .with(|s| s.priorities = Some(vec![("5".into(), "Lowest".into())]));
    w.fake.with(|s| {
        s.issues[0] = s.issues[0]
            .clone()
            .priority("1", "Highest")
            .versions(&[("77", "1.0"), ("78", "1.1")]);
    });
    advance(&moving, &w.fake, 30);
    assert_eq!(auto(&opened.engine), Start::Started);
    assert!(opened.engine.status().last_failure.is_none());
    assert_eq!(w.fake.with(|s| s.priority_requests.len()), asked);
    assert_eq!(order(opened.engine.store()), before);
    let (id, name, versions) = cols(opened.engine.store(), "1");
    assert_eq!(
        (id.as_deref(), name.as_deref()),
        (Some("1"), Some("Highest"))
    );
    assert!(versions.unwrap().contains("78"));
    assert_eq!(
        read::state(opened.engine.store()).unwrap().revision,
        2,
        "a changed priority and versions are a change (the fingerprint)"
    );
}

#[test]
fn every_search_and_lookup_asks_for_the_priority_and_the_versions() {
    let w = site(&FIVE);
    w.fake.with(|s| {
        s.issues = many("APP", 1, 2);
        s.issues[0].parent = Some("50".to_owned());
        s.issues.push(FakeIssue::new("50", "OPS-50", "OPS"));
    });
    let opened = w.open(options());
    sync(&opened.engine);
    let (search, bulk) = w
        .fake
        .with(|s| (s.search_fields.clone(), s.bulk_fields.clone()));
    assert!(!search.is_empty() && !bulk.is_empty());
    for fields in search.iter().chain(bulk.iter()) {
        for wanted in ["priority", "fixVersions"] {
            assert!(
                fields.iter().any(|f| f == wanted),
                "{wanted} is not requested"
            );
        }
    }
}
