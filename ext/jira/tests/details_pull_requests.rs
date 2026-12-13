//! Story 4.6: a details refresh reads the issue's GitHub pull requests from Jira's dev-status routes, saves them with the
//! details and returns them ready to draw. A problem with them never fails the refresh. Made-up data in the shape of a
//! real site (#125).
mod common;

use jira::detail_view::{PullStateView, RefreshOutcome};
use jira::sync::engine::details::Mode;
use serde_json::json;

use common::details::*;
use common::fake_devstatus::{SOURCE, pull};
use common::fake_jira::*;
use common::world::*;

#[test]
fn the_pull_requests_are_read_saved_and_shown_open_first_then_the_newest() {
    let (w, opened) = synced(options());
    w.fake.with(|s| {
        s.pull_requests.insert(
            "10".to_owned(),
            vec![
                pull(1, "MERGED", "2026-12-03T10:00:00.000+0000"),
                pull(2, "OPEN", "2026-12-01T10:00:00.000+0000"),
                pull(3, "DRAFT", "2026-12-02T10:00:00.000+0000"),
            ],
        );
    });
    let answer = refresh(&opened.engine, "10", Mode::Explicit);
    assert_eq!(answer.outcome, RefreshOutcome::Updated, "{answer:?}");
    let view = answer.details.unwrap();
    assert_eq!(view.pull_requests_title.as_deref(), Some("3 pull requests"));
    assert_eq!(view.pull_requests_note, None);
    let rows: Vec<(&str, PullStateView, &str, &str)> = view
        .pull_requests
        .iter()
        .map(|p| {
            (
                p.title.as_str(),
                p.state,
                p.state_text.as_str(),
                p.place_text.as_str(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("Change 3", PullStateView::Draft, "Draft", "example/app #3"),
            ("Change 2", PullStateView::Open, "Open", "example/app #2"),
            (
                "Change 1",
                PullStateView::Merged,
                "Merged",
                "example/app #1"
            ),
        ]
    );
    assert_eq!(
        view.pull_requests[0].url,
        "https://github.com/example/app/pull/3"
    );
    // The detail read names the source that the summary gave, never `GitHub`.
    let requests = w.fake.with(|s| s.devstatus_requests.clone());
    assert_eq!(requests.len(), 2, "{requests:?}");
    assert!(requests[0].starts_with("/rest/dev-status/latest/issue/summary?issueId=10"));
    assert!(
        requests[1].contains(&format!("applicationType={SOURCE}"))
            && requests[1].contains("dataType=pullrequest")
    );
    // Saved: a read with no network gives the same rows.
    let read = opened.engine.read_details("10").unwrap();
    assert_eq!(read.details.unwrap().pull_requests, view.pull_requests);
}

#[test]
fn an_issue_with_none_needs_only_the_summary_and_shows_no_section() {
    let (w, opened) = synced(options());
    let view = refresh(&opened.engine, "10", Mode::Explicit)
        .details
        .unwrap();
    assert_eq!(view.pull_requests_title, None);
    assert!(view.pull_requests.is_empty());
    assert_eq!(view.pull_requests_note, None);
    assert_eq!(w.fake.with(|s| s.devstatus_requests.len()), 1);
}

#[test]
fn a_failed_read_of_the_pull_requests_keeps_the_details_and_says_so() {
    let (w, opened) = synced(options());
    w.fake.with(|s| {
        s.pull_requests
            .insert("10".to_owned(), vec![pull(1, "OPEN", "")]);
        s.fail_next.push(FailRule {
            kind: "devstatus".to_owned(),
            remaining: 99,
            status: 403,
            retry_after: None,
        });
    });
    let answer = refresh(&opened.engine, "10", Mode::Explicit);
    assert_eq!(answer.outcome, RefreshOutcome::Updated, "{answer:?}");
    let view = answer.details.unwrap();
    assert!(view.pull_requests.is_empty());
    assert_eq!(
        view.pull_requests_note.as_deref(),
        Some("Pull requests could not be read from Jira.")
    );
}

#[test]
fn a_pull_request_whose_address_is_not_github_s_is_left_out() {
    let (w, opened) = synced(options());
    let mut bad = pull(9, "OPEN", "");
    bad["url"] = json!("https://evil.example/pull/9");
    w.fake.with(|s| {
        s.pull_requests
            .insert("10".to_owned(), vec![bad, pull(2, "OPEN", "")]);
    });
    let view = refresh(&opened.engine, "10", Mode::Explicit)
        .details
        .unwrap();
    let urls: Vec<&str> = view.pull_requests.iter().map(|p| p.url.as_str()).collect();
    assert_eq!(urls, ["https://github.com/example/app/pull/2"]);
}

/// Story 6.11: the dev-status summary of a details read updates the saved marker of the issue, and the screens read the
/// rows again (the revision moves). Made-up data.
#[test]
fn a_details_read_updates_the_saved_pull_request_marker() {
    let (w, opened) = synced(options());
    w.fake.with(|s| {
        s.pull_requests.insert(
            "10".to_owned(),
            vec![
                pull(1, "MERGED", "2026-12-03T10:00:00.000+0000"),
                pull(2, "OPEN", "2026-12-01T10:00:00.000+0000"),
            ],
        );
    });
    let before = opened.engine.status().revision;
    refresh(&opened.engine, "10", Mode::Explicit);
    let saved: (Option<String>, Option<i64>, Option<i64>) = opened
        .engine
        .store()
        .read(|tx| {
            Ok(tx.query_row(
                "SELECT pr_state, pr_count, pr_open FROM issues WHERE id = '10'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?)
        })
        .unwrap();
    assert_eq!(saved, (Some("open".to_owned()), Some(2), Some(1)));
    assert_eq!(opened.engine.status().revision, before + 1);
    // The same answer again changes nothing.
    refresh(&opened.engine, "10", Mode::Explicit);
    assert_eq!(opened.engine.status().revision, before + 1);
}
