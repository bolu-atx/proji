//! The issue list: both layouts, built from a real store that the real save code filled.
//! NONE OF THESE TESTS HAS BEEN RUN. They check Rust's rows: order, groups, counts, parents,
//! loops, context issues, selection, safe addresses. No timing: the 5,000-row test counts rows.

mod common;

use jira::account::ProjectInfo;
use jira::issue::Issue;
use jira::store::Store;
use jira::views::{
    EmptyAction, Layout, RowKind, StatusKind, ViewQuery, ViewRead, ViewRow, read_view,
};
use serde_json::{Value, json};

use common::batch::*;

const T1: &str = "2027-01-15T10:00:00Z";
const YEAR: i32 = 2027;
const ME: &str = "acc-1"; // the account of `batch()`

fn new_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), "test.sqlite").unwrap();
    (dir, store)
}

/// A builder for one issue. `day` makes the creation date (`2027-01-<day>`).
struct B(Value);

fn mk(id: &str, key: &str, day: u32) -> B {
    let mut v = json_issue(id, key);
    v["fields"]["created"] = json!(format!("2027-01-{day:02}T10:00:00.000+0000"));
    B(v)
}

impl B {
    fn status(mut self, name: &str, category: &str) -> B {
        self.0["fields"]["status"] = json!({"name": name, "statusCategory": {"key": category}});
        self
    }
    fn parent(mut self, id: &str, key: &str) -> B {
        self.0["fields"]["parent"] = reference(id, key);
        self
    }
    fn mine(mut self) -> B {
        self.0["fields"]["assignee"] = json!({"accountId": ME, "displayName": "Test User"});
        self
    }
    fn other(mut self) -> B {
        self.0["fields"]["assignee"] = json!({"accountId": "acc-9", "displayName": "Other Person"});
        self
    }
    fn project(mut self, id: &str, key: &str) -> B {
        self.0["fields"]["project"] = json!({"id": id, "key": key});
        self
    }
    fn labels(mut self, labels: &[&str]) -> B {
        self.0["fields"]["labels"] = json!(labels);
        self
    }
    fn done(self) -> B {
        self.status("Done", "done")
    }
    fn issue(&self) -> Issue {
        parse(&self.0, Some(START))
    }
}

fn save_all(store: &Store, issues: &[B], context: &[B], unavailable: &[&str]) {
    let mut b = batch(T1, issues.iter().map(B::issue).collect());
    b.context = context.iter().map(B::issue).collect();
    b.unavailable = unavailable.iter().map(|s| (*s).to_owned()).collect();
    b.projects.push(ProjectInfo {
        id: "2".to_owned(),
        key: "OPS".to_owned(),
        name: Some("Operations".to_owned()),
    });
    commit(store, &b);
}

fn query(view: &str, layout: Layout) -> ViewQuery {
    ViewQuery {
        view: view.to_owned(),
        layout,
        group: jira::views::groups::GroupBy::Status,
        closed: Vec::new(),
        sort: jira::views::sort::SortKey::Created,
        reverse: false,
        filters: jira::views::filter::Filters::default(),
        filter_closed: Vec::new(),
        selected: None,
        selected_index: None,
    }
}

/// A fixed time and zone, so the words about time are the same on every Mac.
fn shown() -> jira::sync::clock::Shown {
    jira::sync::clock::Shown {
        now: std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_800_000_000),
        mono: std::time::Duration::ZERO,
        zone: jira::sync::clock::fixed_zone(2 * 3600),
    }
}

fn read(store: &Store, q: &ViewQuery) -> ViewRead {
    read_view(store, q, YEAR, &shown()).unwrap()
}

fn ids(read: &ViewRead) -> Vec<&str> {
    read.rows.iter().map(|r| r.id.as_str()).collect()
}

fn keys(read: &ViewRead) -> Vec<&str> {
    read.rows
        .iter()
        .map(|r| {
            if r.key.is_empty() {
                r.title.as_str()
            } else {
                r.key.as_str()
            }
        })
        .collect()
}

fn row<'a>(read: &'a ViewRead, id: &str) -> &'a ViewRow {
    read.rows
        .iter()
        .find(|r| r.id == id)
        .unwrap_or_else(|| panic!("no row {id}"))
}

// ---- status layout -----------------------------------------------------------------------------

#[test]
fn status_groups_go_todo_progress_done_unknown_then_by_name_and_same_names_stay_apart() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1).status("Done", "done"),
            mk("2", "APP-2", 2).status("Zeta", "indeterminate"),
            mk("3", "APP-3", 3).status("Backlog", "new"),
            mk("4", "APP-4", 4).status("Alpha", "indeterminate"),
            // The same name as a "new" status, in another category: a group of its own.
            mk("5", "APP-5", 5).status("Backlog", "indeterminate"),
            mk("6", "APP-6", 6).status("Odd", "something-new"),
            mk("7", "APP-7", 7).status("Backlog", "new"),
        ],
        &[],
        &[],
    );
    let r = read(&store, &query("all", Layout::Status));
    assert_eq!(
        keys(&r),
        [
            "Backlog", "APP-3", "APP-7", "Alpha", "APP-4", "Backlog", "APP-5", "Zeta", "APP-2",
            "Done", "APP-1", "Odd", "APP-6"
        ]
    );
    let groups: Vec<_> = r.rows.iter().filter(|x| x.kind == RowKind::Group).collect();
    assert_eq!(groups.len(), 6);
    assert_ne!(
        groups[0].id, groups[2].id,
        "same name, other category: two groups"
    );
    assert_eq!(groups[0].id, "status:new:Backlog");
    assert_eq!(groups[0].count_text.as_deref(), Some("2"));
    assert_eq!(groups[0].status_kind, StatusKind::Todo);
    assert_eq!(groups[5].status_kind, StatusKind::Unknown);
}

#[test]
fn status_issues_are_oldest_first_with_numeric_id_ties_and_show_the_parent_key() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("10", "APP-10", 5).status("To Do", "new"),
            mk("9", "APP-9", 5).status("To Do", "new"),
            mk("3", "APP-3", 2)
                .status("To Do", "new")
                .parent("10", "APP-10"),
        ],
        &[],
        &[],
    );
    let r = read(&store, &query("all", Layout::Status));
    assert_eq!(keys(&r), ["To Do", "APP-3", "APP-9", "APP-10"]);
    assert_eq!(row(&r, "3").list_parent.as_deref(), Some("APP-10"));
    assert_eq!(row(&r, "9").list_parent, None);
    assert_eq!(row(&r, "3").parent_row.as_deref(), Some("status:new:To Do"));
}

#[test]
fn status_layout_leaves_out_and_does_not_count_context_issues() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[mk("2", "APP-2", 2).parent("1", "OPS-1")],
        &[mk("1", "OPS-1", 1).project("2", "OPS")],
        &[],
    );
    let r = read(&store, &query("all", Layout::Status));
    assert_eq!(keys(&r), ["In Progress", "APP-2"]);
    assert_eq!(r.count_text, "1 issue");
    assert_eq!(
        row(&r, "2").list_parent.as_deref(),
        Some("OPS-1"),
        "the parent's key still shows"
    );
    assert_eq!(r.views[1].count_text, "1");
}

#[test]
fn a_closed_group_hides_its_issues_and_takes_the_selection() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[mk("1", "APP-1", 1), mk("2", "APP-2", 2).done()],
        &[],
        &[],
    );
    let mut q = query("all", Layout::Status);
    q.closed = vec!["status:indeterminate:In Progress".to_owned()];
    q.selected = Some("1".to_owned());
    let r = read(&store, &q);
    assert_eq!(keys(&r), ["In Progress", "Done", "APP-2"]);
    assert!(!row(&r, "status:indeterminate:In Progress").open);
    assert_eq!(
        r.selected_id.as_deref(),
        Some("status:indeterminate:In Progress")
    );
    assert!(r.closeable.contains(&"status:done:Done".to_owned()));
}

// ---- tree ------------------------------------------------------------------------------------------

fn chain(len: usize) -> Vec<B> {
    (1..=len)
        .map(|n| {
            let b = mk(&n.to_string(), &format!("APP-{n}"), n as u32);
            if n == 1 {
                b
            } else {
                b.parent(&(n - 1).to_string(), &format!("APP-{}", n - 1))
            }
        })
        .collect()
}

#[test]
fn a_deep_tree_indents_20_points_for_5_levels_and_then_shows_the_level_number() {
    let (_d, store) = new_store();
    save_all(&store, &chain(8), &[], &[]);
    let r = read(&store, &query("all", Layout::Tree));
    assert_eq!(ids(&r), ["1", "2", "3", "4", "5", "6", "7", "8"]);
    let indents: Vec<u32> = r.rows.iter().map(|x| x.indent).collect();
    assert_eq!(indents, [0, 20, 40, 60, 80, 80, 80, 80]);
    let levels: Vec<u32> = r.rows.iter().map(|x| x.level).collect();
    assert_eq!(levels, [1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(row(&r, "5").level_text, None);
    assert_eq!(row(&r, "6").level_text.as_deref(), Some("L6"));
    assert_eq!(row(&r, "8").level_text.as_deref(), Some("L8"));
    assert!(row(&r, "1").can_open && !row(&r, "8").can_open);
}

#[test]
fn siblings_and_top_level_rows_are_oldest_first_and_counts_use_direct_saved_children() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 10), // the epic
            mk("2", "APP-2", 9).parent("1", "APP-1").done(),
            mk("3", "APP-3", 3).parent("1", "APP-1"),
            mk("4", "APP-4", 4).parent("3", "APP-3").done(),
            mk("5", "APP-5", 1), // older top-level issue
        ],
        &[],
        &[],
    );
    let r = read(&store, &query("all", Layout::Tree));
    assert_eq!(ids(&r), ["5", "1", "3", "4", "2"]);
    assert_eq!(
        row(&r, "1").count_text.as_deref(),
        Some("1/2"),
        "direct children only"
    );
    assert_eq!(row(&r, "3").count_text.as_deref(), Some("1/1"));
    assert_eq!(row(&r, "5").count_text, None);
    assert!(row(&r, "1").count_tip.as_deref().unwrap().contains("saved"));
    assert_eq!(row(&r, "4").parent_row.as_deref(), Some("3"));
    assert_eq!(row(&r, "1").first_child.as_deref(), Some("3"));
    assert_eq!(r.count_text, "5 issues");
}

#[test]
fn closed_parents_hide_their_descendants_and_new_parents_start_open() {
    let (_d, store) = new_store();
    save_all(&store, &chain(4), &[], &[]);
    let open = read(&store, &query("all", Layout::Tree));
    assert!(
        open.rows.iter().filter(|x| x.can_open).all(|x| x.open),
        "new parents start open"
    );
    let mut q = query("all", Layout::Tree);
    q.closed = vec!["2".to_owned()];
    q.selected = Some("4".to_owned());
    let r = read(&store, &q);
    assert_eq!(ids(&r), ["1", "2"]);
    assert!(!row(&r, "2").open);
    assert_eq!(
        row(&r, "2").first_child,
        None,
        "a closed row has no child to go to"
    );
    assert_eq!(
        r.selected_id.as_deref(),
        Some("2"),
        "the selected row is hidden: select its parent"
    );
    assert_eq!(
        r.closeable,
        ["1", "2", "3"],
        "hidden parents can be closed or opened too"
    );
    // The outermost closed parent takes the selection.
    q.closed = vec!["1".to_owned(), "3".to_owned()];
    assert_eq!(read(&store, &q).selected_id.as_deref(), Some("1"));
}

#[test]
fn context_parents_are_dimmed_and_not_counted() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("2", "APP-2", 2).parent("1", "OPS-1"),
            mk("3", "APP-3", 3).parent("1", "OPS-1").done(),
        ],
        &[mk("1", "OPS-1", 1)
            .project("2", "OPS")
            .status("To Do", "new")],
        &[],
    );
    let r = read(&store, &query("all", Layout::Tree));
    assert_eq!(ids(&r), ["1", "2", "3"]);
    assert!(row(&r, "1").dimmed && !row(&r, "2").dimmed);
    assert_eq!(
        r.count_text, "2 issues",
        "the context parent is not counted"
    );
    assert_eq!(row(&r, "1").count_text.as_deref(), Some("1/2"));
    assert!(row(&r, "1").name.contains("only as a parent"));
}

#[test]
fn an_unavailable_parent_makes_a_top_level_row_with_a_warning_and_wins_over_a_saved_copy() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[mk("2", "APP-2", 2).parent("60", "OPS-60")],
        &[],
        &["60"],
    );
    let r = read(&store, &query("all", Layout::Tree));
    assert_eq!(ids(&r), ["2"]);
    assert_eq!(
        row(&r, "2").warning.as_deref(),
        Some("Parent not available")
    );
    assert_eq!(row(&r, "2").level, 1);
    assert!(row(&r, "2").name.contains("Parent not available"));

    // A saved copy of the parent, and the marker too: the marker wins.
    let (_d2, store2) = new_store();
    save_all(
        &store2,
        &[mk("2", "APP-2", 2).parent("60", "OPS-60")],
        &[mk("60", "OPS-60", 1).project("2", "OPS")],
        &[],
    );
    store2
        .write(|tx| {
            tx.execute(
                "INSERT INTO parent_unavailable (parent_id, checked_at) VALUES ('60', 'x')",
                [],
            )?;
            Ok(())
        })
        .unwrap();
    let r = read(&store2, &query("all", Layout::Tree));
    assert_eq!(ids(&r), ["2"], "the saved copy is not used as a parent");
    assert_eq!(
        row(&r, "2").warning.as_deref(),
        Some("Parent not available")
    );
}

#[test]
fn a_loop_is_cut_at_the_oldest_issue_every_time_with_a_warning_and_nothing_hidden() {
    let (_d, store) = new_store();
    // 1 -> 3 -> 2 -> 1 is a ring. 4 hangs off 2. Issue 1 is the oldest.
    let issues = vec![
        mk("1", "APP-1", 1).parent("3", "APP-3"),
        mk("2", "APP-2", 2).parent("1", "APP-1"),
        mk("3", "APP-3", 3).parent("2", "APP-2"),
        mk("4", "APP-4", 4).parent("2", "APP-2"),
    ];
    save_all(&store, &issues, &[], &[]);
    let r = read(&store, &query("all", Layout::Tree));
    assert_eq!(r.rows.len(), 4, "no issue is hidden");
    assert_eq!(row(&r, "1").level, 1);
    assert!(
        row(&r, "1")
            .warning
            .as_deref()
            .unwrap()
            .starts_with("Parent loop")
    );
    assert!(row(&r, "2").warning.is_none());
    // The order of the rows does not depend on how the issues were saved.
    let (_d2, reversed) = new_store();
    let mut back = issues;
    back.reverse();
    save_all(&reversed, &back, &[], &[]);
    let again = read(&reversed, &query("all", Layout::Tree));
    assert_eq!(ids(&r), ids(&again));
    assert_eq!(r.rows, again.rows);
    // Two read calls give the same rows.
    assert_eq!(read(&store, &query("all", Layout::Tree)).rows, r.rows);
}

#[test]
fn a_loop_of_one_issue_that_is_its_own_parent_shows_once_with_a_warning() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[mk("1", "APP-1", 1).parent("1", "APP-1")],
        &[],
        &[],
    );
    let r = read(&store, &query("all", Layout::Tree));
    assert_eq!(ids(&r), ["1"]);
    assert!(row(&r, "1").warning.is_some());
}

// ---- views -----------------------------------------------------------------------------------------

#[test]
fn my_issues_keep_the_parents_of_my_issues_dimmed_and_leave_them_out_of_the_counts() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1).other(), // not mine, but a parent of mine
            mk("2", "APP-2", 2).mine().parent("1", "APP-1"),
            mk("3", "APP-3", 3).other().parent("1", "APP-1"), // not mine: not shown
            mk("4", "APP-4", 4).other(),
            mk("5", "APP-5", 5).mine().done(),
        ],
        &[],
        &[],
    );
    let r = read(&store, &query("mine", Layout::Tree));
    assert_eq!(ids(&r), ["1", "2", "5"]);
    assert!(row(&r, "1").dimmed);
    assert_eq!(r.count_text, "2 issues", "the dimmed parent is not counted");
    assert_eq!(
        row(&r, "1").count_text.as_deref(),
        Some("0/1"),
        "only my children count"
    );
    assert_eq!(r.views[0].count_text, "2");
    assert_eq!(r.views[1].count_text, "5");
    assert_eq!(
        r.selected_id.as_deref(),
        Some("2"),
        "nothing was selected: the first row that is not a dimmed parent"
    );
    let status = read(&store, &query("mine", Layout::Status));
    assert_eq!(
        keys(&status),
        ["In Progress", "APP-2", "Done", "APP-5"],
        "no parents in the status layout"
    );
}

#[test]
fn my_issues_without_a_saved_account_say_so_and_offer_a_sync() {
    let (_d, store) = new_store(); // nothing saved: no account
    let r = read(&store, &query("mine", Layout::Tree));
    assert!(r.rows.is_empty());
    let empty = r.empty.unwrap();
    assert!(empty.text.contains("No account"));
    assert_eq!(empty.action, EmptyAction::Sync);
}

#[test]
fn an_empty_view_and_an_empty_store_have_their_own_sentence() {
    let (_d, store) = new_store();
    save_all(&store, &[mk("1", "APP-1", 1).other()], &[], &[]);
    let r = read(&store, &query("mine", Layout::Tree));
    assert_eq!(r.empty.as_ref().unwrap().text, "No issues in this view.");
    assert_eq!(r.empty.unwrap().action, EmptyAction::AllIssues);
    let r = read(&store, &query("project:2", Layout::Tree));
    assert_eq!(r.title, "Operations");
    assert!(r.rows.is_empty());
    let (_d2, blank) = new_store();
    let r = read(&blank, &query("all", Layout::Tree));
    assert!(r.empty.unwrap().text.contains("No issues are saved"));
}

#[test]
fn project_views_hold_that_project_and_the_sidebar_counts_each() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1),
            mk("2", "OPS-2", 2).project("2", "OPS"),
            mk("3", "OPS-3", 3).project("2", "OPS").parent("1", "APP-1"),
        ],
        &[],
        &[],
    );
    let r = read(&store, &query("project:2", Layout::Tree));
    assert_eq!(r.title, "Operations");
    assert_eq!(
        ids(&r),
        ["1", "3", "2"],
        "OPS-3 keeps its parent from another project, dimmed, and nests under it"
    );
    assert!(row(&r, "1").dimmed);
    assert_eq!(r.count_text, "2 issues");
    let titles: Vec<_> = r
        .projects
        .iter()
        .map(|p| (p.title.as_str(), p.count_text.as_str(), p.view.as_str()))
        .collect();
    assert_eq!(
        titles,
        [("App", "1", "project:1"), ("Operations", "2", "project:2")]
    );
}

#[test]
fn an_empty_view_says_whether_other_views_have_issues() {
    let (_dir, store) = new_store();
    assert!(!read(&store, &query("mine", Layout::Tree)).has_saved);
    save_all(&store, &[mk("1", "APP-1", 1)], &[], &[]);
    let project = read(&store, &query("project:none", Layout::Tree));
    assert_eq!(project.view, "mine");
    assert!(project.has_saved);
}

#[test]
fn a_view_that_does_not_exist_reads_as_my_issues() {
    let (_d, store) = new_store();
    save_all(&store, &[mk("1", "APP-1", 1).mine()], &[], &[]);
    for bad in ["", "project:999", "garbage", "project:", "MINE"] {
        let r = read(&store, &query(bad, Layout::Tree));
        assert_eq!(r.view, "mine", "{bad}");
        assert_eq!(r.title, "My Issues");
    }
}

// ---- selection --------------------------------------------------------------------------------------

#[test]
fn the_selected_issue_stays_selected_when_it_moves_and_a_gone_one_gives_a_nearby_row() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1),
            mk("2", "APP-2", 2),
            mk("3", "APP-3", 3),
        ],
        &[],
        &[],
    );
    let mut q = query("all", Layout::Tree);
    q.selected = Some("3".to_owned());
    assert_eq!(read(&store, &q).selected_id.as_deref(), Some("3"));
    // Gone: the row in the same place, or the last one.
    q.selected = Some("99".to_owned());
    q.selected_index = Some(1);
    assert_eq!(read(&store, &q).selected_id.as_deref(), Some("2"));
    q.selected_index = Some(50);
    assert_eq!(read(&store, &q).selected_id.as_deref(), Some("3"));
    q.selected = None;
    q.selected_index = None;
    assert_eq!(read(&store, &q).selected_id.as_deref(), Some("1"));
    // The selection follows the ID into the other layout and the other view.
    q.selected = Some("2".to_owned());
    q.layout = Layout::Status;
    assert_eq!(read(&store, &q).selected_id.as_deref(), Some("2"));
    q.view = "project:2".to_owned();
    q.selected_index = Some(0);
    assert_eq!(
        read(&store, &q).selected_id,
        None,
        "no rows, nothing to select"
    );
}

// ---- sizes and safety ------------------------------------------------------------------------------

#[test]
fn five_thousand_issues_with_a_wide_parent_and_a_deep_chain_give_every_row() {
    let (_d, store) = new_store();
    let mut issues = Vec::new();
    for n in 1..=5000u32 {
        let day = 1 + n % 28;
        let mut b = mk(&n.to_string(), &format!("APP-{n}"), day);
        b = match n {
            1 => b, // an epic with 500 children
            2..=501 => b.parent("1", "APP-1"),
            502 => b.parent("2", "APP-2"), // a chain of 40 below one child
            503..=541 => b.parent(&(n - 1).to_string(), &format!("APP-{}", n - 1)),
            _ => b.status(
                if n % 3 == 0 { "Done" } else { "To Do" },
                if n % 3 == 0 { "done" } else { "new" },
            ),
        };
        issues.push(b);
    }
    save_all(&store, &issues, &[], &[]);
    let tree = read(&store, &query("all", Layout::Tree));
    assert_eq!(tree.rows.len(), 5000);
    assert_eq!(row(&tree, "1").count_text.as_deref(), Some("0/500"));
    assert_eq!(tree.rows.iter().map(|r| r.level).max(), Some(42));
    let status = read(&store, &query("all", Layout::Status));
    assert_eq!(
        status
            .rows
            .iter()
            .filter(|r| r.kind == RowKind::Issue)
            .count(),
        5000
    );
    // Close everything: only the top level is left.
    let mut q = query("all", Layout::Tree);
    q.closed = tree.closeable.clone();
    let closed = read(&store, &q);
    assert!(closed.rows.iter().all(|r| r.level == 1));
}

#[test]
fn no_token_email_or_account_id_is_in_any_row() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1).mine().labels(&["data", "sync", "ui"]),
            mk("2", "APP-2", 2).other(),
        ],
        &[],
        &[],
    );
    for layout in [Layout::Tree, Layout::Status] {
        for view in ["mine", "all", "project:1"] {
            let mut shown = read(&store, &query(view, layout));
            let text = format!("{shown:?}");
            assert!(!text.contains(common::FAKE_TOKEN));
            assert!(!text.contains(common::EMAIL));
            assert!(!text.contains(ME), "no account ID");
            // The assignee column (story 7.4) is the one place for a person's name. Nowhere else.
            for row in &mut shown.rows {
                row.assignee_text.clear();
                row.assignee_spoken.clear();
            }
            let text = format!("{shown:?}");
            assert!(
                !text.contains("Test User") && !text.contains("Other Person"),
                "no person's name"
            );
        }
    }
    let r = read(&store, &query("all", Layout::Tree));
    assert_eq!(
        row(&r, "1").labels,
        ["data", "sync"],
        "a row shows two labels"
    );
    assert_eq!(row(&r, "1").labels_text, "data, sync, ui");
}

#[test]
fn dates_show_without_the_year_in_the_current_year_and_with_it_in_another() {
    let (_d, store) = new_store();
    let mut old = mk("2", "APP-2", 5);
    old.0["fields"]["created"] = json!("2025-11-28T10:00:00.000+0000");
    let mut none = mk("1", "APP-1", 5);
    none.0["fields"]["duedate"] = json!(null);
    save_all(&store, &[none, old], &[], &[]);
    let r = read(&store, &query("all", Layout::Status));
    assert_eq!(row(&r, "1").date_text, "Jan 5");
    assert_eq!(row(&r, "2").date_text, "Nov 28, 2025");
    assert_eq!(row(&r, "1").due_text, "", "no due date");
    assert_eq!(row(&r, "1").due_column, "");
    assert_eq!(
        row(&r, "2").due_text,
        "Unknown",
        "the reply had no due date field"
    );
}

#[test]
fn issue_addresses_are_encoded_and_cannot_leave_the_site() {
    use jira::views::url::{IssueAction, issue_url, result_text};
    assert_eq!(
        issue_url("https://example.atlassian.net", "APP-12").unwrap(),
        "https://example.atlassian.net/browse/APP-12"
    );
    assert_eq!(
        issue_url("https://example.atlassian.net/", "APP-12").unwrap(),
        "https://example.atlassian.net/browse/APP-12"
    );
    let bad = issue_url("https://example.atlassian.net", "../x?y=1#z /é").unwrap();
    assert_eq!(
        bad,
        "https://example.atlassian.net/browse/..%2Fx%3Fy%3D1%23z%20%2F%C3%A9"
    );
    assert!(!bad.contains('?') && !bad.contains('#') && !bad.contains(' '));
    assert!(issue_url("https://example.atlassian.net", "").is_err());
    assert_eq!(
        result_text(IssueAction::OpenInJira, "APP-1", true),
        "Opened APP-1 in Jira."
    );
    assert_eq!(
        result_text(IssueAction::CopyKey, "APP-1", false),
        "Could not copy APP-1."
    );
    assert_eq!(
        result_text(IssueAction::CopyLink, "APP-1", true),
        "Copied the link to APP-1."
    );
    assert_eq!(
        result_text(IssueAction::CopyLink, "APP-1", false),
        "Could not copy the link to APP-1."
    );
}

#[test]
fn only_setup_problems_ask_for_the_setup_check() {
    use jira::report::{Problem, ProblemCode};
    use jira::views::attention::of;
    let problem = |code| Problem {
        code,
        title: "t".into(),
        fix: "f".into(),
        setting: None,
        project: None,
    };
    for code in [
        ProblemCode::ConfigMissing,
        ProblemCode::NoToken,
        ProblemCode::Unauthorized,
        ProblemCode::ProjectNotFound,
    ] {
        assert!(of(problem(code)).setup, "{code:?}");
    }
    for code in [
        ProblemCode::NoNetwork,
        ProblemCode::Timeout,
        ProblemCode::StoreDamaged,
        ProblemCode::SyncLookupFailed,
        ProblemCode::AccountChanged,
    ] {
        assert!(!of(problem(code)).setup, "{code:?}");
    }
    // A store that cannot be used gives no rows and the problem.
    let read = jira::views::failed(
        &query("mine", Layout::Tree),
        problem(ProblemCode::StoreDamaged),
    );
    assert!(read.rows.is_empty() && read.attention.is_some());
}

#[test]
fn the_saved_at_sentence_uses_local_words_and_never_raw_utc() {
    let (_d, store) = new_store();
    // Nothing saved yet: no sentence.
    assert_eq!(read(&store, &query("all", Layout::Tree)).stale_text, None);
    save_all(&store, &[mk("1", "APP-1", 1)], &[], &[]);
    // T1 is 10:00 UTC on the day of `shown()`'s "now". The zone is +2 hours, so it reads 12:00.
    assert_eq!(
        read(&store, &query("all", Layout::Tree))
            .stale_text
            .as_deref(),
        Some("Showing the issues saved at 12:00.")
    );
}
