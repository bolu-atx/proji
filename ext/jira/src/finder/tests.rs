//! Tests of the quick find rows and texts (story 6.1). They use plain data: no store. Written, not run.

use super::*;
use crate::views::load::{Node, Raw};

fn node(id: &str, key: &str, title: &str, context: bool, parent: Option<&str>) -> Node {
    Node {
        reporter_id: None,
        reporter_name: None,
        id: id.to_owned(),
        key: key.to_owned(),
        project_id: Some("1".to_owned()),
        summary: title.to_owned(),
        status_name: Some("In Progress".to_owned()),
        status_category: Some("indeterminate".to_owned()),
        parent_id: parent.map(str::to_owned),
        parent_unavailable: false,
        labels: Vec::new(),
        assignee_id: None,
        created: None,
        updated: Some("2026-11-01T10:00:00Z".to_owned()),
        due: None,
        start: None,
        type_level: None,
        is_context: context,
        project_key: Some("APP".to_owned()),
        assignee_name: None,
        priority_id: None,
        priority_name: None,
        priority_pos: None,
        versions: None,
        unknown: 0,
        pending: None,
        pulls: crate::pull_summary::PullField::Absent,
    }
}

fn raw(revision: i64, nodes: Vec<Node>) -> Raw {
    Raw {
        revision,
        account_id: Some("acc".to_owned()),
        last_started_at: None,
        projects: Vec::new(),
        nodes,
        links: Vec::new(),
        targets: Vec::new(),
    }
}

#[test]
fn context_issues_are_never_found_but_can_be_a_parent_key() {
    let built = Built::new(&raw(
        3,
        vec![
            node("1", "APP-1", "Login crash", false, Some("9")),
            node("9", "APP-9", "Login epic", true, None),
        ],
    ));
    assert_eq!(built.len(), 1);
    assert!(built.is_saved("1"));
    assert!(
        !built.is_saved("9"),
        "a context issue is not a saved normal issue"
    );
    let found = answer(&built, "login");
    assert_eq!(found.rows.len(), 1);
    assert_eq!(found.rows[0].id, "1");
    assert_eq!(found.rows[0].parent_key.as_deref(), Some("APP-9"));
    assert_eq!(found.rows[0].project_key.as_deref(), Some("APP"));
    assert_eq!(found.revision, 3);
    assert_eq!(found.heading, "Saved issues");
}

#[test]
fn a_row_names_its_key_title_status_parent_and_project_for_a_screen_reader() {
    let built = Built::new(&raw(
        1,
        vec![
            node("1", "APP-1", "Login crash", false, Some("9")),
            node("9", "APP-9", "Epic", false, None),
        ],
    ));
    let row = answer(&built, "APP-1").rows.remove(0);
    assert_eq!(
        row.name,
        "APP-1, Login crash. Status: In Progress. Parent: APP-9. Project: APP."
    );
    assert_eq!(row.meta, "In Progress · APP · Parent APP-9");
}

#[test]
fn empty_text_shows_the_open_issues_and_has_no_jira_row() {
    let built = Built::new(&raw(1, vec![node("1", "APP-1", "One", false, None)]));
    let found = answer(&built, "   ");
    assert_eq!(found.heading, "Open issues");
    assert_eq!(found.rows.len(), 1);
    assert_eq!(found.jira_text, None);
    assert_eq!(found.text, "");
}

#[test]
fn the_jira_row_names_the_trimmed_text() {
    let built = Built::new(&raw(1, vec![node("1", "APP-1", "One", false, None)]));
    assert_eq!(
        answer(&built, "  one  ").jira_text.as_deref(),
        Some("Search Jira for \"one\"")
    );
}

#[test]
fn with_no_saved_issue_the_answer_says_so() {
    let found = answer(&Built::new(&raw(1, Vec::new())), "x");
    assert!(found.no_saved);
    assert!(found.rows.is_empty());
    assert_eq!(
        found.empty_text.as_deref(),
        Some("No issues are saved yet. They appear after the first sync.")
    );
}

#[test]
fn no_match_has_its_own_sentence_and_not_the_no_saved_flag() {
    let built = Built::new(&raw(1, vec![node("1", "APP-1", "One", false, None)]));
    let found = answer(&built, "zzz");
    assert!(!found.no_saved);
    assert_eq!(
        found.empty_text.as_deref(),
        Some("No issues match \"zzz\".")
    );
}

#[test]
fn five_thousand_issues_show_fifty_rows_and_say_how_many_are_not_shown() {
    let nodes: Vec<Node> = (1..=5000)
        .map(|n| {
            node(
                &n.to_string(),
                &format!("APP-{n}"),
                &format!("Task {n}"),
                false,
                None,
            )
        })
        .collect();
    let built = Built::new(&raw(7, nodes));
    assert_eq!(built.len(), 5000);
    let found = answer(&built, "task");
    assert_eq!(found.rows.len(), LIMIT);
    assert_eq!(found.total, 5000);
    assert_eq!(
        found.cut_text.as_deref(),
        Some("Showing 50 of 5000. 4950 not shown.")
    );
    assert_eq!(answer(&built, "").rows.len(), LIMIT);
}

#[test]
fn text_is_cut_to_the_find_limit() {
    let built = Built::new(&raw(1, vec![node("1", "APP-1", "One", false, None)]));
    let long = "a".repeat(MAX_QUERY_CHARS + 50);
    assert_eq!(answer(&built, &long).text.chars().count(), MAX_QUERY_CHARS);
}

#[test]
fn the_reveal_text_says_exactly_what_changed() {
    use super::reveal::{RevealChange, pane_only_text, text};
    let none = RevealChange {
        key: "APP-1".to_owned(),
        went_to: None,
        tree_layout: false,
        parents_opened: 0,
        filters_cleared: false,
    };
    assert_eq!(text(&none), None);
    let all = RevealChange {
        went_to: Some("All Issues".to_owned()),
        tree_layout: true,
        parents_opened: 2,
        filters_cleared: true,
        ..none.clone()
    };
    assert_eq!(
        text(&all).as_deref(),
        Some(
            "Showing APP-1. Went to All Issues. Switched to the tree layout. Cleared the filters of this view. Opened 2 closed parents."
        )
    );
    let one = RevealChange {
        parents_opened: 1,
        ..none
    };
    assert_eq!(
        text(&one).as_deref(),
        Some("Showing APP-1. Opened 1 closed parent.")
    );
    assert!(pane_only_text("APP-1").contains("details pane only"));
}

#[test]
fn a_found_row_says_pending_and_the_order_and_matching_ignore_it() {
    use crate::overlay::{Overlay, StatusOver};
    let built = Built::new(&raw(
        1,
        vec![
            node("1", "APP-1", "Login crash", false, None),
            node("2", "APP-2", "Login page", false, None),
        ],
    ));
    let mut table = Overlay::default();
    table.status.insert(
        "2".to_owned(),
        StatusOver {
            id: None,
            name: Some("Done".to_owned()),
            category: Some("done".to_owned()),
            label: "pending",
        },
    );
    for text in ["login", ""] {
        let plain = answer(&built, text);
        let shown = answer_with(&built, text, Some(&table));
        let ids = |read: &FindRead| read.rows.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
        assert_eq!(
            ids(&plain),
            ids(&shown),
            "the order never depends on a pending status"
        );
        assert_eq!(plain.total, shown.total);
    }
    let shown = answer_with(&built, "login", Some(&table));
    let row = shown.rows.iter().find(|r| r.id == "2").expect("row");
    assert_eq!(row.status_name, "Done (pending)");
    assert!(row.meta.starts_with("Done (pending)"));
    assert!(row.name.contains("Status: Done (pending)."));
    let other = shown.rows.iter().find(|r| r.id == "1").expect("row");
    assert_eq!(other.status_name, "In Progress");
    // The kept index still holds the synced name.
    let plain = answer(&built, "login");
    let kept = plain.rows.iter().find(|r| r.id == "2").expect("row");
    assert_eq!(kept.status_name, "In Progress");
}
