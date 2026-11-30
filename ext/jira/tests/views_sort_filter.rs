//! Story 4.3: sort and filter the issue list. Built from a real store that the real save code filled.
//! NONE OF THESE TESTS HAS BEEN RUN. No timing: the 5,000-issue test counts rows only.

mod common;

use jira::account::ProjectInfo;
use jira::issue::Issue;
use jira::priorities::PriorityInfo;
use jira::store::Store;
use jira::views::choices::{ChoicesQuery, MAX_CHOICES};
use jira::views::filter::{FilterKind, Filters, NONE};
use jira::views::sort::SortKey;
use jira::views::{EmptyAction, Layout, ViewQuery, ViewRead, read_choices, read_view};
use serde_json::{Value, json};

use common::batch::*;

const T1: &str = "2027-01-15T10:00:00Z";
const YEAR: i32 = 2027;

fn new_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), "test.sqlite").unwrap();
    (dir, store)
}

/// One issue. `day` makes the creation date and the update date (`2027-01-<day>`).
struct B(Value);

fn mk(id: &str, key: &str, day: u32) -> B {
    let mut v = json_issue(id, key);
    v["fields"]["created"] = json!(format!("2027-01-{day:02}T10:00:00.000+0000"));
    v["fields"]["updated"] = json!(format!("2027-01-{day:02}T11:00:00.000+0000"));
    B(v)
}

impl B {
    fn f(mut self, name: &str, value: Value) -> B {
        self.0["fields"][name] = value;
        self
    }
    fn status(self, name: &str, category: &str) -> B {
        self.f(
            "status",
            json!({"name": name, "statusCategory": {"key": category}}),
        )
    }
    fn parent(self, id: &str, key: &str) -> B {
        self.f("parent", reference(id, key))
    }
    fn priority(self, id: &str, name: &str) -> B {
        self.f("priority", json!({"id": id, "name": name}))
    }
    fn who(self, account: &str, name: &str) -> B {
        // The email is in Jira's reply and must never be saved or returned.
        self.f(
            "assignee",
            json!({"accountId": account, "displayName": name, "emailAddress": "pat@example.com"}),
        )
    }
    fn labels(self, labels: &[&str]) -> B {
        self.f("labels", json!(labels))
    }
    fn versions(self, versions: &[(&str, &str)]) -> B {
        let list: Vec<Value> = versions
            .iter()
            .map(|(i, n)| json!({"id": i, "name": n}))
            .collect();
        self.f("fixVersions", Value::Array(list))
    }
    fn project(self, id: &str, key: &str) -> B {
        self.f("project", json!({"id": id, "key": key}))
    }
    fn without(mut self, name: &str) -> B {
        self.0["fields"].as_object_mut().unwrap().remove(name);
        self
    }
    fn issue(&self) -> Issue {
        parse(&self.0, Some(START))
    }
}

/// Saves the issues. The site's priority order is Highest, High, Medium, Low.
fn save_all(store: &Store, issues: &[B]) {
    let mut b = batch(T1, issues.iter().map(B::issue).collect());
    b.projects.push(ProjectInfo {
        id: "2".into(),
        key: "OPS".into(),
        name: Some("Operations".into()),
    });
    b.priority_order = Some(
        [
            ("1", "Highest"),
            ("2", "High"),
            ("3", "Medium"),
            ("4", "Low"),
        ]
        .iter()
        .map(|(i, n)| PriorityInfo {
            id: (*i).to_owned(),
            name: Some((*n).to_owned()),
        })
        .collect(),
    );
    commit(store, &b);
}

fn query(layout: Layout) -> ViewQuery {
    ViewQuery {
        view: "all".to_owned(),
        layout,
        group: jira::views::groups::GroupBy::Status,
        closed: Vec::new(),
        sort: SortKey::Created,
        reverse: false,
        filters: Filters::default(),
        filter_closed: Vec::new(),
        selected: None,
        selected_index: None,
    }
}

fn sorted(layout: Layout, key: SortKey, reverse: bool) -> ViewQuery {
    ViewQuery {
        sort: key,
        reverse,
        ..query(layout)
    }
}

fn filtered(layout: Layout, f: impl FnOnce(&mut Filters)) -> ViewQuery {
    let mut q = query(layout);
    f(&mut q.filters);
    q
}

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

/// The keys of the issue rows, top to bottom (groups are left out).
fn keys(r: &ViewRead) -> Vec<&str> {
    r.rows
        .iter()
        .filter(|row| !row.key.is_empty())
        .map(|row| row.key.as_str())
        .collect()
}

fn choices(
    store: &Store,
    kind: FilterKind,
    selected: &[&str],
    text: &str,
) -> jira::views::choices::ChoiceList {
    read_choices(
        store,
        &ChoicesQuery {
            view: "all".to_owned(),
            kind,
            selected: selected.iter().map(|s| (*s).to_owned()).collect(),
            text: text.to_owned(),
        },
    )
    .unwrap()
}

// ---- sorts -------------------------------------------------------------------------------------

#[test]
fn the_default_is_created_oldest_first_and_equal_dates_break_by_id_as_a_number() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("10", "APP-10", 5),
            mk("9", "APP-9", 5),
            mk("2", "APP-2", 1),
        ],
    );
    for layout in [Layout::Tree, Layout::Status] {
        let r = read(&store, &query(layout));
        assert_eq!(
            keys(&r),
            ["APP-2", "APP-9", "APP-10"],
            "{layout:?}: 9 before 10"
        );
        assert_eq!(r.sort.text, "Created, oldest first");
    }
}

#[test]
fn created_and_updated_sort_both_ways_with_unknown_values_last_in_both_directions() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 3),
            mk("2", "APP-2", 1),
            mk("3", "APP-3", 2).without("created").without("updated"),
            mk("4", "APP-4", 2),
        ],
    );
    for layout in [Layout::Tree, Layout::Status] {
        for key in [SortKey::Created, SortKey::Updated] {
            let up = read(&store, &sorted(layout, key, false));
            assert_eq!(
                keys(&up),
                ["APP-2", "APP-4", "APP-1", "APP-3"],
                "{layout:?} {key:?}"
            );
            let down = read(&store, &sorted(layout, key, true));
            assert_eq!(
                keys(&down),
                ["APP-1", "APP-4", "APP-2", "APP-3"],
                "{layout:?} {key:?} reversed"
            );
        }
    }
    let r = read(&store, &sorted(Layout::Tree, SortKey::Updated, true));
    assert_eq!(r.sort.text, "Updated, newest first");
}

#[test]
fn the_key_sorts_by_project_and_then_by_number() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-10", 1),
            mk("2", "APP-9", 2),
            mk("3", "OPS-1", 3).project("2", "OPS"),
            mk("4", "APP-100", 4),
            mk("5", "APP-2", 5),
        ],
    );
    for layout in [Layout::Tree, Layout::Status] {
        let up = read(&store, &sorted(layout, SortKey::Key, false));
        assert_eq!(
            keys(&up),
            ["APP-2", "APP-9", "APP-10", "APP-100", "OPS-1"],
            "{layout:?}"
        );
        let down = read(&store, &sorted(layout, SortKey::Key, true));
        assert_eq!(
            keys(&down),
            ["OPS-1", "APP-100", "APP-10", "APP-9", "APP-2"],
            "{layout:?}"
        );
    }
}

#[test]
fn the_priority_follows_the_site_order_never_the_name_or_the_id() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1).priority("3", "Medium"),
            mk("2", "APP-2", 2).priority("1", "Highest"),
            // Not in the saved order: after the known ones, by name.
            mk("3", "APP-3", 3).priority("99", "Wibble"),
            mk("4", "APP-4", 4).priority("98", "Alpha"),
            // No priority: last.
            mk("5", "APP-5", 5),
            mk("6", "APP-6", 6).priority("4", "Low"),
            mk("7", "APP-7", 7).priority("1", "Highest"),
        ],
    );
    for layout in [Layout::Tree, Layout::Status] {
        let up = read(&store, &sorted(layout, SortKey::Priority, false));
        assert_eq!(
            keys(&up),
            [
                "APP-2", "APP-7", "APP-1", "APP-6", "APP-4", "APP-3", "APP-5"
            ],
            "{layout:?}: ties by ID, unknown ones by name, none last"
        );
        let down = read(&store, &sorted(layout, SortKey::Priority, true));
        // Known ones reversed, the unranked tier still after them (its names follow the direction),
        // and an issue with no priority still last.
        assert_eq!(
            keys(&down),
            [
                "APP-6", "APP-1", "APP-2", "APP-7", "APP-3", "APP-4", "APP-5"
            ],
            "{layout:?}"
        );
    }
    let r = read(&store, &sorted(Layout::Tree, SortKey::Priority, false));
    assert_eq!(r.sort.text, "Priority, highest first");
}

#[test]
fn without_a_saved_order_every_priority_sorts_by_name_after_nothing_and_none_stays_last() {
    let (_d, store) = new_store();
    let mut b = batch(
        T1,
        vec![
            mk("1", "APP-1", 1).priority("1", "Zed").issue(),
            mk("2", "APP-2", 2).priority("2", "Ann").issue(),
            mk("3", "APP-3", 3).issue(),
        ],
    );
    b.priority_order = None;
    commit(&store, &b);
    let r = read(&store, &sorted(Layout::Tree, SortKey::Priority, false));
    assert_eq!(
        keys(&r),
        ["APP-2", "APP-1", "APP-3"],
        "an order is never invented"
    );
}

#[test]
fn in_the_tree_a_sort_works_only_among_issues_with_the_same_parent_and_in_the_status_layout_inside_each_group()
 {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1),
            mk("2", "APP-2", 5).parent("1", "APP-1"),
            mk("3", "APP-3", 3).parent("1", "APP-1"),
            mk("4", "APP-4", 2),
            mk("5", "APP-5", 4).parent("4", "APP-4"),
            mk("6", "APP-6", 6)
                .parent("4", "APP-4")
                .status("Done", "done"),
            mk("7", "APP-7", 7).status("Done", "done"),
        ],
    );
    let tree = read(&store, &sorted(Layout::Tree, SortKey::Created, true));
    // Roots newest first; each family stays under its parent, newest first.
    assert_eq!(
        keys(&tree),
        [
            "APP-7", "APP-4", "APP-6", "APP-5", "APP-1", "APP-2", "APP-3"
        ]
    );
    let status = read(&store, &sorted(Layout::Status, SortKey::Created, true));
    let titles: Vec<&str> = status
        .rows
        .iter()
        .map(|r| {
            if r.key.is_empty() {
                r.title.as_str()
            } else {
                r.key.as_str()
            }
        })
        .collect();
    // The groups keep their order (In Progress, then Done). Inside each group: newest first.
    assert_eq!(
        titles,
        [
            "In Progress",
            "APP-2",
            "APP-5",
            "APP-3",
            "APP-4",
            "APP-1",
            "Done",
            "APP-7",
            "APP-6"
        ]
    );
}

// ---- filters -----------------------------------------------------------------------------------

#[test]
fn a_status_filter_matches_the_name_and_the_category() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1).status("Backlog", "new"),
            mk("2", "APP-2", 2).status("Backlog", "indeterminate"),
            mk("3", "APP-3", 3).status("Done", "done"),
        ],
    );
    for layout in [Layout::Tree, Layout::Status] {
        let r = read(
            &store,
            &filtered(layout, |f| f.statuses = vec!["status:new:Backlog".into()]),
        );
        assert_eq!(
            keys(&r),
            ["APP-1"],
            "{layout:?}: the same name in another category is another status"
        );
        let both = read(
            &store,
            &filtered(layout, |f| {
                f.statuses = vec!["status:new:Backlog".into(), "status:done:Done".into()]
            }),
        );
        assert_eq!(keys(&both), ["APP-1", "APP-3"], "OR inside a type");
    }
}

#[test]
fn assignee_label_and_version_filters_with_their_none_choices() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1)
                .who("u1", "Pat")
                .labels(&["api"])
                .versions(&[("7", "1.0")]),
            mk("2", "APP-2", 2)
                .who("u2", "Sam")
                .labels(&["ui", "api"])
                .versions(&[]),
            mk("3", "APP-3", 3).labels(&[]).versions(&[("8", "1.1")]),
            // No fixVersions field at all: unknown, which is not "No version".
            mk("4", "APP-4", 4).who("u1", "Pat"),
        ],
    );
    let ids = |f: &dyn Fn(&mut Filters)| {
        let mut q = query(Layout::Status);
        f(&mut q.filters);
        keys(&read(&store, &q))
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        ids(&|f| f.assignees = vec!["user:u1".into()]),
        ["APP-1", "APP-4"]
    );
    assert_eq!(ids(&|f| f.assignees = vec![NONE.into()]), ["APP-3"]);
    assert_eq!(
        ids(&|f| f.assignees = vec![NONE.into(), "user:u2".into()]),
        ["APP-2", "APP-3"]
    );
    assert_eq!(
        ids(&|f| f.labels = vec!["label:api".into()]),
        ["APP-1", "APP-2"]
    );
    assert_eq!(ids(&|f| f.labels = vec![NONE.into()]), ["APP-3", "APP-4"]);
    assert_eq!(ids(&|f| f.versions = vec!["version:7".into()]), ["APP-1"]);
    assert_eq!(
        ids(&|f| f.versions = vec![NONE.into()]),
        ["APP-2"],
        "APP-4 never synced versions"
    );
    assert_eq!(
        ids(&|f| f.versions = vec![NONE.into(), "version:8".into()]),
        ["APP-2", "APP-3"]
    );
    // Different types are AND.
    assert_eq!(
        ids(&|f| {
            f.assignees = vec!["user:u1".into()];
            f.labels = vec!["label:api".into()];
        }),
        ["APP-1"]
    );
    assert_eq!(
        ids(&|f| {
            f.assignees = vec!["user:u2".into()];
            f.versions = vec!["version:7".into()];
        }),
        Vec::<String>::new()
    );
}

#[test]
fn the_same_version_name_in_two_projects_is_two_choices_that_show_the_project() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1).versions(&[("7", "1.0")]),
            mk("2", "OPS-1", 2)
                .project("2", "OPS")
                .versions(&[("70", "1.0")]),
            mk("3", "OPS-2", 3)
                .project("2", "OPS")
                .versions(&[("70", "1.0")]),
        ],
    );
    let list = choices(&store, FilterKind::Version, &[], "");
    let real: Vec<_> = list.choices.iter().filter(|c| !c.none).collect();
    assert_eq!(real.len(), 2);
    assert_eq!(
        real.iter()
            .map(|c| (c.id.as_str(), c.detail.as_deref(), c.count))
            .collect::<Vec<_>>(),
        [
            ("version:7", Some("APP"), 1),
            ("version:70", Some("OPS"), 2)
        ]
    );
    assert!(real[0].name.contains("(APP)") && real[1].name.contains("(OPS)"));
    let r = read(
        &store,
        &filtered(Layout::Status, |f| f.versions = vec!["version:70".into()]),
    );
    assert_eq!(keys(&r), ["OPS-1", "OPS-2"]);
    assert_eq!(r.filters.chips[0].text, "Version: 1.0 (OPS)");
}

#[test]
fn matches_keep_all_their_parents_which_are_dimmed_and_the_counts_include_only_matches() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1).labels(&["x"]),
            mk("2", "APP-2", 2).parent("1", "APP-1").labels(&["x"]),
            mk("3", "APP-3", 3)
                .parent("2", "APP-2")
                .labels(&["hit"])
                .status("Done", "done"),
            mk("4", "APP-4", 4).parent("2", "APP-2").labels(&["x"]),
            mk("5", "APP-5", 5).labels(&["x"]),
        ],
    );
    let r = read(
        &store,
        &filtered(Layout::Tree, |f| f.labels = vec!["label:hit".into()]),
    );
    assert_eq!(
        keys(&r),
        ["APP-1", "APP-2", "APP-3"],
        "the match with every parent, nothing else"
    );
    let row = |key: &str| r.rows.iter().find(|x| x.key == key).unwrap();
    assert!(row("APP-1").dimmed && row("APP-2").dimmed && !row("APP-3").dimmed);
    // The done count counts the matching children only: APP-4 is a child of APP-2 but no match.
    assert_eq!(row("APP-2").count_text.as_deref(), Some("1/1"));
    assert_eq!(
        row("APP-1").count_text,
        None,
        "its only child is not a match"
    );
    assert_eq!(r.count_text, "1 of 5 issues");
    assert!(r.filtered);
    // The status layout shows matches only, with no dimmed rows.
    let s = read(
        &store,
        &filtered(Layout::Status, |f| f.labels = vec!["label:hit".into()]),
    );
    assert_eq!(keys(&s), ["APP-3"]);
    assert_eq!(s.rows[0].count_text.as_deref(), Some("1"));
}

#[test]
fn closed_rows_are_ignored_while_filtering_and_come_back_when_the_filter_is_cleared() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1),
            mk("2", "APP-2", 2).parent("1", "APP-1").labels(&["hit"]),
            mk("3", "APP-3", 3),
        ],
    );
    let closed = vec!["1".to_owned()];
    let plain = ViewQuery {
        closed: closed.clone(),
        ..query(Layout::Tree)
    };
    assert_eq!(
        keys(&read(&store, &plain)),
        ["APP-1", "APP-3"],
        "closed, no filter"
    );
    let mut with = ViewQuery {
        closed: closed.clone(),
        ..query(Layout::Tree)
    };
    with.filters.labels = vec!["label:hit".into()];
    assert_eq!(
        keys(&read(&store, &with)),
        ["APP-1", "APP-2"],
        "every match shows under a closed parent"
    );
    // A row closed during the filter hides its match, until TSX clears `filter_closed`.
    with.filter_closed = vec!["1".to_owned()];
    assert_eq!(keys(&read(&store, &with)), ["APP-1"]);
    // Clearing the filter: the saved closed rows are as they were.
    let cleared = ViewQuery {
        closed,
        filter_closed: vec!["1".to_owned()],
        ..query(Layout::Tree)
    };
    assert_eq!(
        keys(&read(&store, &cleared)),
        ["APP-1", "APP-3"],
        "filter_closed is ignored without a filter"
    );
    // `closeable` lists the parents that can close, also while filtering.
    assert_eq!(read(&store, &with).closeable, ["1"]);
}

#[test]
fn no_match_gives_an_empty_state_with_the_action_to_clear_the_filters() {
    let (_d, store) = new_store();
    save_all(&store, &[mk("1", "APP-1", 1), mk("2", "APP-2", 2)]);
    for layout in [Layout::Tree, Layout::Status] {
        let r = read(
            &store,
            &filtered(layout, |f| f.labels = vec!["label:nothing".into()]),
        );
        assert!(r.rows.is_empty());
        let empty = r.empty.unwrap();
        assert_eq!(empty.text, "No issues match these filters");
        assert_eq!(empty.action, EmptyAction::ClearFilters);
        assert_eq!(r.count_text, "0 of 2 issues");
        assert_eq!(r.filters.clear_text, "Clear filters");
    }
    // No filter, no issues in the view: the old sentence.
    let none = read(
        &store,
        &ViewQuery {
            view: "project:2".into(),
            ..query(Layout::Tree)
        },
    );
    assert_eq!(none.empty.unwrap().action, EmptyAction::AllIssues);
}

#[test]
fn the_selection_follows_the_issue_and_a_filtered_out_issue_uses_the_old_replacement_rule() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1),
            mk("2", "APP-2", 2).labels(&["hit"]),
            mk("3", "APP-3", 3).labels(&["hit"]),
        ],
    );
    let mut q = filtered(Layout::Status, |f| f.labels = vec!["label:hit".into()]);
    q.selected = Some("3".to_owned());
    assert_eq!(
        read(&store, &q).selected_id.as_deref(),
        Some("3"),
        "it still matches"
    );
    q.selected = Some("1".to_owned());
    q.selected_index = Some(1);
    // Rows: the group header, APP-2, APP-3. The old place is 1: the row now at that place.
    assert_eq!(read(&store, &q).selected_id.as_deref(), Some("2"));
    q.selected_index = None;
    // No old place: the first row that is not dimmed. That is the group header.
    assert_eq!(
        read(&store, &q).selected_id.as_deref(),
        Some("status:indeterminate:In Progress")
    );
}

// ---- choices -----------------------------------------------------------------------------------

#[test]
fn the_choice_lists_are_sorted_with_counts_and_ready_made_text() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1)
                .status("Done", "done")
                .who("u2", "sam")
                .labels(&["b", "a", "a"]),
            mk("2", "APP-2", 2)
                .status("Backlog", "new")
                .who("u1", "Pat")
                .labels(&["B"]),
            mk("3", "APP-3", 3).status("Backlog", "new"),
        ],
    );
    let status = choices(&store, FilterKind::Status, &[], "");
    let s: Vec<_> = status
        .choices
        .iter()
        .map(|c| (c.text.as_str(), c.detail.as_deref(), c.count))
        .collect();
    assert_eq!(
        s,
        [("Backlog", Some("To do"), 2), ("Done", Some("Done"), 1)],
        "to do, then done"
    );
    assert_eq!(status.title, "Status");
    let people = choices(&store, FilterKind::Assignee, &[], "");
    let p: Vec<_> = people
        .choices
        .iter()
        .map(|c| (c.text.as_str(), c.count, c.none))
        .collect();
    assert_eq!(
        p,
        [
            ("Unassigned", 1, true),
            ("Pat", 1, false),
            ("sam", 1, false)
        ],
        "none first, then by name"
    );
    assert_eq!(people.choices[0].id, NONE);
    let labels = choices(&store, FilterKind::Label, &[], "");
    let l: Vec<_> = labels
        .choices
        .iter()
        .map(|c| (c.text.as_str(), c.count))
        .collect();
    assert_eq!(
        l,
        [("No label", 1), ("a", 1), ("B", 1), ("b", 1)],
        "an issue counts once for a label"
    );
    assert_eq!(labels.choices[1].count_text, "1 issue");
    // The list for "No version" exists with a count of 0 when no issue is known to have none.
    let versions = choices(&store, FilterKind::Version, &[], "");
    assert_eq!(versions.choices.len(), 1);
    assert_eq!(
        (versions.choices[0].none, versions.choices[0].count),
        (true, 0)
    );
}

#[test]
fn the_choice_search_matches_text_and_the_project_and_a_long_list_is_cut() {
    let (_d, store) = new_store();
    let mut issues: Vec<B> = (1..=400u32)
        .map(|n| {
            mk(&n.to_string(), &format!("APP-{n}"), 1 + n % 25).labels(&[&format!("label-{n:03}")])
        })
        .collect();
    issues.push(
        mk("500", "OPS-1", 2)
            .project("2", "OPS")
            .versions(&[("70", "Tidy")]),
    );
    save_all(&store, &issues);
    let all = choices(&store, FilterKind::Label, &[], "");
    assert_eq!(all.total, 401, "400 labels and the none choice");
    assert_eq!(all.choices.len(), MAX_CHOICES);
    assert_eq!(
        all.cut_text.as_deref(),
        Some("Showing 300 of 401. Type to narrow the list.")
    );
    // A chosen value is never cut, so that it can be removed.
    let kept = choices(&store, FilterKind::Label, &["label:label-400"], "");
    assert!(
        kept.choices
            .iter()
            .any(|c| c.id == "label:label-400" && c.selected && !c.missing)
    );
    let found = choices(&store, FilterKind::Label, &[], "LABEL-39");
    assert_eq!(
        found.choices.len(),
        10,
        "label-390 to label-399, ignoring case"
    );
    assert_eq!(found.cut_text, None);
    let by_project = choices(&store, FilterKind::Version, &[], "ops");
    assert_eq!(by_project.choices.len(), 1);
    assert_eq!(by_project.choices[0].text, "Tidy");
    let nothing = choices(&store, FilterKind::Label, &[], "zzz");
    assert!(nothing.choices.is_empty());
    assert_eq!(nothing.empty_text, "No value matches the search.");
}

#[test]
fn a_chosen_value_that_no_longer_exists_is_listed_marked_and_matches_nothing() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[mk("1", "APP-1", 1).labels(&["real"]).status("To Do", "new")],
    );
    let list = choices(
        &store,
        FilterKind::Label,
        &["label:real", "label:gone", "label:gone"],
        "",
    );
    let gone = list
        .choices
        .iter()
        .filter(|c| c.id == "label:gone")
        .collect::<Vec<_>>();
    assert_eq!(gone.len(), 1, "listed once");
    assert!(gone[0].missing && gone[0].selected);
    assert_eq!(gone[0].text, "gone");
    assert!(gone[0].name.ends_with("no longer available"));
    // In the view: the chip says so, and the choice matches nothing.
    let q = filtered(Layout::Status, |f| {
        f.labels = vec!["label:gone".into()];
        f.statuses = vec!["status:done:Closed".into()];
        f.assignees = vec!["user:zz".into()];
        f.versions = vec!["version:404".into()];
    });
    let r = read(&store, &q);
    assert!(r.rows.is_empty());
    let chips: Vec<_> = r
        .filters
        .chips
        .iter()
        .map(|c| (c.text.as_str(), c.missing))
        .collect();
    assert_eq!(
        chips,
        [
            ("Status: Closed (no longer available)", true),
            ("Assignee: Unknown person (no longer available)", true),
            ("Label: gone (no longer available)", true),
            ("Version: Unknown version (no longer available)", true),
        ]
    );
    assert_eq!(
        r.filters.chips[2].name,
        "Remove filter Label: gone (no longer available)"
    );
    // One missing choice next to a real one is an OR: the real one still matches.
    let mixed = read(
        &store,
        &filtered(Layout::Status, |f| {
            f.labels = vec!["label:gone".into(), "label:real".into()]
        }),
    );
    assert_eq!(keys(&mixed), ["APP-1"]);
    let kinds: Vec<_> = r
        .filters
        .kinds
        .iter()
        .map(|k| (k.title.as_str(), k.chosen))
        .collect();
    assert_eq!(
        kinds,
        [
            ("Status", 1),
            ("Assignee", 1),
            ("Label", 1),
            ("Version", 1),
            ("Blocked", 0)
        ]
    );
}

#[test]
fn choices_ignore_the_filters_and_follow_the_view() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[
            mk("1", "APP-1", 1)
                .who("acc-1", "Test User")
                .labels(&["mine"]),
            mk("2", "APP-2", 2).who("u2", "Sam").labels(&["theirs"]),
        ],
    );
    let all = choices(&store, FilterKind::Label, &[], "");
    assert_eq!(all.choices.len(), 3, "none, mine, theirs");
    // The same query for "mine" holds only the labels of my issues.
    let mine = read_choices(
        &store,
        &ChoicesQuery {
            view: "mine".into(),
            kind: FilterKind::Label,
            selected: vec![],
            text: String::new(),
        },
    )
    .unwrap();
    let texts: Vec<&str> = mine.choices.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(texts, ["No label", "mine"]);
}

// ---- size and secrets --------------------------------------------------------------------------

#[test]
fn five_thousand_issues_sort_and_filter_in_both_layouts() {
    let (_d, store) = new_store();
    let issues: Vec<B> = (1..=5000u32)
        .map(|n| {
            let parent = if n > 1 && n % 3 != 0 {
                Some(n - 1 - (n - 1) % 50)
            } else {
                None
            };
            let mut b = mk(&n.to_string(), &format!("APP-{n}"), 1 + n % 28)
                .priority(&(1 + n % 4).to_string(), "Any")
                .labels(&[if n % 10 == 0 { "ten" } else { "other" }])
                .versions(&[("7", "1.0")]);
            if let Some(p) = parent.filter(|p| *p >= 1) {
                b = b.parent(&p.to_string(), &format!("APP-{p}"));
            }
            b
        })
        .collect();
    save_all(&store, &issues);
    for layout in [Layout::Tree, Layout::Status] {
        for key in [
            SortKey::Created,
            SortKey::Updated,
            SortKey::Priority,
            SortKey::Key,
        ] {
            let mut q = sorted(layout, key, true);
            let all = read(&store, &q);
            assert_eq!(all.count_text, "5000 issues");
            assert!(all.rows.len() >= 5000, "{layout:?} {key:?}");
            q.filters.labels = vec!["label:ten".into()];
            let some = read(&store, &q);
            assert_eq!(some.count_text, "500 of 5000 issues");
            let matches = some
                .rows
                .iter()
                .filter(|r| !r.dimmed && !r.key.is_empty())
                .count();
            assert_eq!(matches, 500, "{layout:?} {key:?}: every match, no more");
        }
    }
    let list = choices(&store, FilterKind::Label, &[], "");
    assert_eq!(list.choices.iter().map(|c| c.count).sum::<u32>(), 5000);
}

#[test]
fn no_token_or_email_is_in_any_result() {
    let (_d, store) = new_store();
    save_all(
        &store,
        &[mk("1", "APP-1", 1)
            .who("u1", "Pat")
            .labels(&["a"])
            .versions(&[("7", "1.0")])
            .priority("1", "Highest")],
    );
    let mut dumps = vec![format!(
        "{:?}",
        read(
            &store,
            &filtered(Layout::Tree, |f| f.assignees = vec!["user:u1".into()])
        )
    )];
    for kind in [
        FilterKind::Status,
        FilterKind::Assignee,
        FilterKind::Label,
        FilterKind::Version,
    ] {
        dumps.push(format!("{:?}", choices(&store, kind, &[], "")));
    }
    dumps.push(dump(&store));
    for text in dumps {
        for secret in [
            common::FAKE_TOKEN,
            common::EMAIL,
            "pat@example.com",
            "example.com",
            "emailAddress",
        ] {
            assert!(!text.contains(secret), "{secret} is in a result");
        }
    }
}
