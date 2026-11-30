//! Board issues appear in NO other view (story 7.1). One test for each reader of `issues`: the
//! list rows, the tree, the status groups, the sidebar counts, the done counts, the filters and their
//! choices, quick find, the snapshot that the timeline and the details read, the blocker markers and
//! the sync numbers. The idea of each test: build the scene WITHOUT the board data, read everything,
//! save the board data (board issues with a title, status, label, version, assignee and project that
//! nothing else has), read again, and expect the same answer. They run on a real store with data
//! built by hand. Written, not run.

mod common;

use jira::boards::issues::Estimate;
use jira::find::{FindIndex, IssueInput};
use jira::store::Store;
use jira::store::read::{snapshot, state};
use jira::views::choices::ChoicesQuery;
use jira::views::filter::{FilterKind, KINDS};
use jira::views::sort::SortKey;
use jira::views::{Layout, ViewQuery, ViewRead, read_choices, read_view};
use serde_json::json;

use common::batch::*;
use common::board_data::*;

const YEAR: i32 = 2027;
/// The IDs of the board issues of the scene.
const BOARD_IDS: [&str; 5] = ["900", "901", "902", "903", "904"];

fn shown() -> jira::sync::clock::Shown {
    jira::sync::clock::Shown {
        now: std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_800_000_000),
        mono: std::time::Duration::ZERO,
        zone: jira::sync::clock::fixed_zone(0),
    }
}

fn query(view: &str, layout: Layout) -> ViewQuery {
    ViewQuery {
        view: view.to_owned(),
        layout,
        group: jira::views::groups::GroupBy::Status,
        closed: Vec::new(),
        sort: SortKey::Created,
        reverse: false,
        filters: jira::views::filter::Filters::default(),
        filter_closed: Vec::new(),
        selected: None,
        selected_index: None,
    }
}

/// The synced scene: issue 1 (mine, blocked by the board issue 901), issue 2 (done), issue 3 (the
/// child of the context issue 9). Nothing of the boards yet.
fn scene() -> (tempfile::TempDir, Store) {
    let (dir, store) = store();
    let mut first = json_issue("1", "APP-1");
    first["fields"]["assignee"] = json!({"accountId": "acc-1", "displayName": "Test User"});
    first["fields"]["issuelinks"] = json!([in_link("L1", "901", "BRD-1")]);
    let second = with(
        json_issue("2", "APP-2"),
        "status",
        json!({"id": "10002", "name": "Done", "statusCategory": {"key": "done"}}),
    );
    let third = with(json_issue("3", "APP-3"), "parent", reference("9", "APP-9"));
    let mut b = batch(
        T1,
        vec![
            parse(&first, None),
            parse(&second, None),
            parse(&third, None),
        ],
    );
    b.context = vec![parse(&json_issue("9", "APP-9"), None)];
    commit(&store, &b);
    list_boards(&store, vec![scrum(1)]);
    (dir, store)
}

/// Board issues with values that nothing else in the store has.
fn add_board_data(store: &Store) {
    let mut issues = Vec::new();
    for (id, key) in [
        ("901", "BRD-1"),
        ("902", "BRD-2"),
        ("903", "BRD-3"),
        ("904", "BRD-4"),
    ] {
        let mut json = board_json(id, key);
        json["fields"]["summary"] = json!(format!("Zebra board task {id}"));
        json["fields"]["status"] =
            json!({"id": "20000", "name": "Boardstatus", "statusCategory": {"key": "new"}});
        json["fields"]["labels"] = json!(["boardonly"]);
        json["fields"]["fixVersions"] = json!([{"id": "v-board", "name": "Boardver"}]);
        json["fields"]["assignee"] = json!({"accountId": "acc-1", "displayName": "Boardy"});
        if id == "902" {
            json["fields"]["status"] =
                json!({"id": "20001", "name": "Boardstatus", "statusCategory": {"key": "done"}});
        }
        if id == "904" {
            json["fields"]["parent"] =
                json!({"id": "900", "key": "BRD-0", "fields": {"summary": "Zebra epic"}});
        }
        issues.push(entry(parse(&json, None), Estimate::Value(3.0)));
    }
    put(store, &data(1, Some(FIELD), issues, vec![], T2));
    assert_eq!(
        n(store, "SELECT count(*) FROM board_issues"),
        5,
        "the scene has board issues"
    );
}

/// Every answer of the views that the app reads: both layouts of three views, and an answer with a
/// filter on.
fn read_all(store: &Store) -> Vec<ViewRead> {
    let mut out = Vec::new();
    for view in ["mine", "all", "project:1", "project:9"] {
        for layout in [Layout::Tree, Layout::Status] {
            out.push(read_view(store, &query(view, layout), YEAR, &shown()).unwrap());
        }
    }
    out
}

/// The same reads with the revision set to one number: board data moves the revision (a screen
/// that shows boards must read again), and nothing else may differ.
fn same_but_revision(before: Vec<ViewRead>, mut after: Vec<ViewRead>) {
    assert_eq!(before.len(), after.len());
    for (before, after) in before.iter().zip(after.iter_mut()) {
        after.revision = before.revision;
        assert_eq!(before, after, "view {} {:?}", before.view, before.layout);
    }
}

#[test]
fn the_list_the_tree_and_the_status_groups_show_no_board_issue() {
    let (_dir, store) = scene();
    let before = read_all(&store);
    add_board_data(&store);
    let after = read_all(&store);
    for read in &after {
        for row in &read.rows {
            assert!(!BOARD_IDS.contains(&row.id.as_str()), "row {}", row.id);
            assert!(!row.key.starts_with("BRD"), "key {}", row.key);
            assert!(!row.title.contains("Zebra"), "title {}", row.title);
            assert!(!row.status_name.contains("Boardstatus"));
            assert!(!row.labels_text.contains("boardonly"));
        }
    }
    same_but_revision(before, after);
}

#[test]
fn the_sidebar_counts_and_the_done_counts_ignore_board_issues() {
    let (_dir, store) = scene();
    add_board_data(&store);
    let all = read_view(&store, &query("all", Layout::Tree), YEAR, &shown()).unwrap();
    let count = |view: &str| {
        all.views
            .iter()
            .find(|v| v.view == view)
            .unwrap()
            .count_text
            .clone()
    };
    assert_eq!(
        count("all"),
        "3",
        "issues 1, 2 and 3: not the context issue, not a board issue"
    );
    assert_eq!(
        count("mine"),
        "1",
        "the board issues are assigned to me too, and are not counted"
    );
    assert_eq!(all.count_text, "3 issues");
    assert!(
        all.projects.iter().all(|p| p.view != "project:9"),
        "no project of board issues"
    );
    // The done count of the parent in the tree: the context issue holds only issue 3.
    let tree = read_view(&store, &query("all", Layout::Tree), YEAR, &shown()).unwrap();
    let parent = tree.rows.iter().find(|r| r.id == "9").unwrap();
    assert_eq!(parent.count_text.as_deref(), Some("0/1"));
}

#[test]
fn the_status_groups_have_no_board_group_and_no_board_count() {
    let (_dir, store) = scene();
    add_board_data(&store);
    let read = read_view(&store, &query("all", Layout::Status), YEAR, &shown()).unwrap();
    let groups: Vec<&str> = read
        .rows
        .iter()
        .filter(|r| r.kind == jira::views::RowKind::Group)
        .map(|r| r.title.as_str())
        .collect();
    assert!(
        !groups.iter().any(|g| g.contains("Boardstatus")),
        "{groups:?}"
    );
    let issues = read
        .rows
        .iter()
        .filter(|r| r.kind == jira::views::RowKind::Issue)
        .count();
    assert_eq!(issues, 3);
}

#[test]
fn filter_choices_never_offer_a_value_of_a_board_issue() {
    let (_dir, store) = scene();
    let ask = |kind: FilterKind| {
        read_choices(
            &store,
            &ChoicesQuery {
                view: "all".to_owned(),
                kind,
                selected: Vec::new(),
                text: String::new(),
            },
        )
        .unwrap()
    };
    let before: Vec<_> = KINDS.iter().map(|kind| ask(*kind)).collect();
    add_board_data(&store);
    for (kind, before) in KINDS.iter().zip(before) {
        let mut after = ask(*kind);
        after.revision = before.revision;
        assert_eq!(after, before, "{kind:?}");
        for choice in &after.choices {
            for word in [
                "Boardstatus",
                "Boardy",
                "boardonly",
                "Boardver",
                "v-board",
                "acc-board",
            ] {
                assert!(
                    !choice.text.contains(word) && !choice.id.contains(word),
                    "{kind:?}"
                );
            }
        }
    }
}

#[test]
fn a_filter_that_matches_only_a_board_value_finds_nothing() {
    let (_dir, store) = scene();
    add_board_data(&store);
    let mut q = query("all", Layout::Tree);
    q.filters.labels = vec!["boardonly".to_owned()];
    let read = read_view(&store, &q, YEAR, &shown()).unwrap();
    assert!(read.rows.is_empty(), "no synced issue has the label");
    assert_eq!(read.count_text, "0 of 3 issues");
}

#[test]
fn quick_find_and_the_snapshot_never_hold_a_board_issue() {
    let (_dir, store) = scene();
    add_board_data(&store);
    let snap = snapshot(&store).unwrap();
    // The snapshot is what the timeline and the details read: no board issue, no board link.
    let mut ids: Vec<&str> = snap.issues.iter().map(|i| i.id.as_str()).collect();
    ids.sort();
    assert_eq!(ids, ["1", "2", "3", "9"]);
    assert!(
        snap.issues
            .iter()
            .all(|i| !BOARD_IDS.contains(&i.id.as_str()))
    );
    assert!(
        snap.issues
            .iter()
            .all(|i| i.project_key.as_deref() != Some("BRD"))
    );
    // Quick find gets the saved issues that are not context issues.
    let inputs: Vec<IssueInput> = snap
        .issues
        .iter()
        .map(|i| IssueInput {
            id: i.id.clone(),
            key: i.key.clone(),
            title: i.summary.clone().unwrap_or_default(),
            status_category: i.status_category.clone(),
            status_name: i.status_name.clone(),
            parent_key: None,
            updated: i.updated.clone(),
            project_id: i.project_id.clone(),
            is_context: i.is_context,
        })
        .collect();
    let index = FindIndex::build(&inputs);
    for text in ["Zebra", "BRD-1", "BRD", "board", "901"] {
        assert_eq!(index.search(text, 50).total, 0, "{text}");
    }
    assert_eq!(index.search("APP-1", 50).total, 1);
}

#[test]
fn the_blocker_marker_of_a_synced_issue_uses_what_its_own_link_said_not_the_board_copy() {
    let (_dir, store) = scene();
    let marker = |store: &Store| {
        let read = read_view(store, &query("all", Layout::Tree), YEAR, &shown()).unwrap();
        let row = read.rows.iter().find(|r| r.id == "1").unwrap();
        (row.blocked.clone(), row.blocked_unknown.clone())
    };
    let before = marker(&store);
    assert!(
        before.0.is_some(),
        "issue 1 is blocked by BRD-1, open as its own link says"
    );
    add_board_data(&store);
    // The board copy of BRD-1 says "new". Make it say "done": the marker must not follow it.
    store
        .write(|tx| {
            tx.execute(
                "UPDATE board_issues SET status_category = 'done' WHERE id = '901'",
                [],
            )?;
            Ok(())
        })
        .unwrap();
    assert_eq!(marker(&store), before);
    // The link keeps the key and status of its other end in `link_targets`, as before.
    assert_eq!(
        texts(&store, "SELECT key FROM link_targets WHERE id = '901'"),
        ["BRD-1"]
    );
    // And a board issue has no blocker marker of its own anywhere in the list.
    let read = read_view(&store, &query("all", Layout::Tree), YEAR, &shown()).unwrap();
    assert!(
        read.rows
            .iter()
            .all(|r| !BOARD_IDS.contains(&r.id.as_str()))
    );
}

#[test]
fn the_sync_numbers_count_only_synced_and_context_issues() {
    let (_dir, store) = scene();
    add_board_data(&store);
    let numbers = |store: &Store| {
        let s = state(store).unwrap();
        (s.issue_count, s.context_count)
    };
    assert_eq!(numbers(&store), (Some(3), Some(1)));
    // A full sync saves again: the counts are of `issues`, with board issues around.
    let mut b = batch("2027-01-15T11:00:00Z", Vec::new());
    b.issues = vec![
        issue("1", "APP-1"),
        issue("2", "APP-2"),
        issue("3", "APP-3"),
    ];
    let saved = commit(&store, &b);
    assert_eq!(
        (saved.state.issue_count, saved.state.context_count),
        (Some(3), Some(0))
    );
    assert_eq!(saved.issues, 3);
    assert_eq!(
        n(&store, "SELECT count(*) FROM board_issues"),
        5,
        "the board issues are kept"
    );
}

#[test]
fn every_reader_gives_the_same_answer_with_and_without_board_data() {
    let (_dir, store) = scene();
    let before = (
        snapshot(&store).unwrap(),
        jira::views::load::load(&store).unwrap().nodes.len(),
    );
    add_board_data(&store);
    let after = (
        snapshot(&store).unwrap(),
        jira::views::load::load(&store).unwrap().nodes.len(),
    );
    assert_eq!(before.1, after.1);
    assert_eq!(before.0.issues, after.0.issues);
    assert_eq!(before.0.links, after.0.links);
    // The details of an issue: a board issue is not saved as an issue.
    assert!(
        !jira::store::details::freshness(&store, "901")
            .unwrap()
            .issue_saved
    );
    assert!(
        jira::store::details::freshness(&store, "1")
            .unwrap()
            .issue_saved
    );
}
