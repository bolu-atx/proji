//! The relation map (stories 10.1 and 10.3), built from a real store that the real save code filled:
//! the Jira data, the scopes, the epic lanes and their folding, the three hierarchies, the columns of
//! blocker depth, a loop of blockers, the node limit, a deterministic layout, and the demo fixture.

mod common;

use jira::map::Service;
use jira::map::build::build;
use jira::map::wire::{FocusRequest, MapEmptyKind, MapQuery, MapRead, NodeKind};
use jira::store::Store;
use jira::views::filter::Filters;
use serde_json::{Value, json};

use common::timeline::*;

fn query(center: Option<&str>, scope: &str) -> MapQuery {
    MapQuery {
        project: Some("1".to_owned()),
        center: center.map(str::to_owned),
        scope: scope.to_owned(),
        closed: false,
        blocks: true,
        parents: true,
        others: true,
        filters: Filters::default(),
        hierarchy: "full".to_owned(),
        opened: Vec::new(),
        folded: Vec::new(),
    }
}

/// The same query in blocker order only (no lanes, nothing folds).
fn flat(center: Option<&str>, scope: &str) -> MapQuery {
    MapQuery {
        hierarchy: "blockers".to_owned(),
        ..query(center, scope)
    }
}

fn prepare(service: &mut Service, store: &Store, q: &MapQuery) -> MapRead {
    let number = service.start();
    let prepared = build(store, q, number).unwrap();
    service.install(prepared)
}

fn read(store: &Store, q: &MapQuery) -> MapRead {
    prepare(&mut Service::default(), store, q)
}

fn keys(read: &MapRead) -> Vec<&str> {
    read.nodes.iter().map(|n| n.key.as_str()).collect()
}

fn node<'a>(read: &'a MapRead, key: &str) -> &'a jira::map::wire::MapNodeView {
    read.nodes.iter().find(|n| n.key == key).unwrap()
}

fn lane_ids(read: &MapRead) -> Vec<(&str, bool)> {
    read.lanes.iter().map(|l| (l.id.as_str(), l.open)).collect()
}

/// A link of another type, from this issue to `other`.
fn relates(mut b: B, id: &str, other: &str, key: &str) -> B {
    b.0["fields"]["issuelinks"].as_array_mut().unwrap().push(json!({
        "id": id,
        "type": {"id": "10003", "name": "Relates", "inward": "relates to", "outward": "relates to"},
        "outwardIssue": {"id": other, "key": key, "fields": {"summary": key, "status": {"name": "To Do", "statusCategory": {"key": "new"}}}}
    }));
    b
}

/// APP-1 is an epic and the parent of APP-2. APP-3 blocks APP-2. APP-4 relates to APP-2. APP-5 stands
/// alone. APP-6 is done and is the parent of nothing.
fn fixture(store: &Store) {
    save(
        store,
        &[
            mk("1", "APP-1", 1).level(1, "Epic"),
            mk("2", "APP-2", 2).parent("1", "APP-1"),
            mk("3", "APP-3", 3).blocks("L1", "2", "APP-2"),
            relates(mk("4", "APP-4", 4), "L2", "2", "APP-2"),
            mk("5", "APP-5", 5),
            mk("6", "APP-6", 6).done(),
        ],
        &[],
        &[],
    );
}

#[test]
fn the_group_holds_parents_blockers_and_other_links_from_saved_data() {
    let (_d, store) = new_store();
    fixture(&store);
    let mut service = Service::default();
    let read = prepare(&mut service, &store, &query(Some("2"), "group"));
    assert_eq!(keys(&read), ["APP-1", "APP-2", "APP-3", "APP-4"]);
    assert_eq!(read.scope, "group");
    assert_eq!(read.scope_text, "Connected to APP-2");
    assert_eq!(read.count_text, "4 issues, 3 links");
    let mut words: Vec<&str> = read.edges.iter().map(|e| e.words.as_str()).collect();
    words.sort_unstable();
    assert_eq!(
        words,
        [
            "APP-1 is the parent of APP-2",
            "APP-3 blocks APP-2",
            "APP-4 relates to APP-2"
        ]
    );
    assert_eq!(node(&read, "APP-2").state, NodeKind::Blocked);
    assert_eq!(node(&read, "APP-3").state, NodeKind::Ready);
    assert_eq!(
        read.ready.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
        ["3"]
    );
    assert!(read.bottlenecks[0].text.ends_with("blocks 1 open issue"));
    // The pill of the bottleneck.
    assert_eq!(node(&read, "APP-3").pill.as_deref(), Some("blocks 1"));
    assert_eq!(node(&read, "APP-2").pill, None);
    // The card has the same facts as the drawing.
    let focus = service.focus(&FocusRequest {
        prepared: read.prepared,
        selected: Some("2".to_owned()),
        edge: None,
    });
    let card = focus.card.unwrap();
    assert!(card.lines.contains(&"State: Blocked".to_owned()));
    assert!(card.lines.contains(&"Column: Next".to_owned()));
    assert!(card.lines.iter().any(|l| l.starts_with("Epic: APP-1")));
    assert_eq!(card.links.len(), 3);
    assert_eq!(
        focus.chain.len(),
        2,
        "APP-2 and its blocker APP-3 stay in color"
    );
    // Downstream too: APP-3's chain holds APP-2.
    let focus = service.focus(&FocusRequest {
        prepared: read.prepared,
        selected: Some("3".to_owned()),
        edge: None,
    });
    assert_eq!(focus.chain.len(), 2);
}

#[test]
fn columns_follow_the_blocker_depth_and_done_issues_go_last() {
    let (_d, store) = new_store();
    save(
        &store,
        &[
            mk("1", "APP-1", 1).blocks("L1", "2", "APP-2"),
            mk("2", "APP-2", 2).blocks("L2", "3", "APP-3"),
            mk("3", "APP-3", 3),
            mk("4", "APP-4", 4).done().blocks("L3", "3", "APP-3"),
        ],
        &[],
        &[],
    );
    let read = read(&store, &flat(Some("3"), "group"));
    let column = |key: &str| node(&read, key).column;
    assert_eq!(
        [
            column("APP-1"),
            column("APP-2"),
            column("APP-3"),
            column("APP-4")
        ],
        [0, 1, 2, 3]
    );
    let labels: Vec<&str> = read.columns.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["Start now", "Next", "Then +2", "Done"]);
    assert!(node(&read, "APP-1").x < node(&read, "APP-2").x);
    // The critical path: APP-1 → APP-2 → APP-3, in thicker edges.
    assert!(node(&read, "APP-1").critical && node(&read, "APP-3").critical);
    assert!(!node(&read, "APP-4").critical);
    assert_eq!(read.edges.iter().filter(|e| e.critical).count(), 2);
    assert!(
        read.edges.iter().all(|e| e.path.len() == 8),
        "every edge has a curve"
    );
    assert_eq!(node(&read, "APP-1").pill.as_deref(), Some("blocks 2"));
}

/// Epics E1 (APP-1: APP-2, APP-3) and E2 (APP-10: APP-11), and APP-20 with no epic.
fn lanes_fixture(store: &Store) {
    save(
        store,
        &[
            mk("1", "APP-1", 1).level(1, "Epic"),
            mk("2", "APP-2", 2).parent("1", "APP-1"),
            mk("3", "APP-3", 3)
                .parent("1", "APP-1")
                .blocks("L1", "11", "APP-11"),
            mk("10", "APP-10", 4).level(1, "Epic"),
            mk("11", "APP-11", 5).parent("10", "APP-10"),
            mk("12", "APP-12", 6).parent("10", "APP-10").done(),
            mk("20", "APP-20", 7),
        ],
        &[],
        &[],
    );
}

#[test]
fn lanes_come_from_epics_and_issues_without_one_go_last() {
    let (_d, store) = new_store();
    lanes_fixture(&store);
    let mut q = query(None, "project");
    q.opened = vec!["epic:1".to_owned(), "epic:10".to_owned(), "none".to_owned()];
    let read = read(&store, &q);
    assert!(read.banded);
    assert_eq!(
        lane_ids(&read),
        [("epic:1", true), ("epic:10", true), ("none", true)]
    );
    assert_eq!(node(&read, "APP-2").lane, "epic:1");
    assert_eq!(node(&read, "APP-11").lane, "epic:10");
    assert_eq!(node(&read, "APP-20").lane, "none");
    assert!(node(&read, "APP-1").head, "the epic is its lane's header");
    assert_eq!(read.lanes[0].head.as_deref(), Some("1"));
    assert_eq!(read.lanes[2].name, "No epic");
    // The lanes stack, and a blocker link between lanes is an edge between them.
    assert!(read.lanes[1].top >= read.lanes[0].top + read.lanes[0].height);
    let lane = |key: &str| {
        read.lanes
            .iter()
            .find(|l| l.id == node(&read, key).lane)
            .unwrap()
    };
    let inside = |key: &str| {
        let (n, l) = (node(&read, key), lane(key));
        n.y > l.top && n.y < l.top + l.height
    };
    assert!(inside("APP-3") && inside("APP-11") && inside("APP-20"));
    assert!(read.edges.iter().any(|e| e.words == "APP-3 blocks APP-11"));
}

#[test]
fn folded_lanes_are_one_row_with_their_counts_and_open_on_request() {
    let (_d, store) = new_store();
    lanes_fixture(&store);
    // The project with no selection: every lane is folded, and only the epics stay, as headers.
    let read = read(&store, &query(None, "project"));
    assert_eq!(
        lane_ids(&read),
        [("epic:1", false), ("epic:10", false), ("none", false)]
    );
    assert_eq!(keys(&read), ["APP-1", "APP-10"]);
    let e2 = &read.lanes[1];
    assert_eq!(
        e2.summary, "2 issues · 1 blocked · 50% done",
        "done issues count"
    );
    assert!((e2.progress - 0.5).abs() < 1e-9);
    assert!(e2.spoken.ends_with("Folded."));
    assert_eq!(read.lanes[0].summary, "2 issues · 0 blocked · 0% done");
    // The selected issue's lane starts open.
    let read2 = prepare(
        &mut Service::default(),
        &store,
        &query(Some("11"), "project"),
    );
    assert_eq!(
        lane_ids(&read2),
        [("epic:1", false), ("epic:10", true), ("none", false)]
    );
    assert!(read2.nodes.iter().any(|n| n.key == "APP-11"));
    // A person opens one and folds the other.
    let mut q = query(Some("11"), "project");
    q.opened = vec!["none".to_owned()];
    q.folded = vec!["epic:10".to_owned()];
    let read3 = prepare(&mut Service::default(), &store, &q);
    assert_eq!(
        lane_ids(&read3),
        [("epic:1", false), ("epic:10", false), ("none", true)]
    );
    assert_eq!(keys(&read3), ["APP-1", "APP-10", "APP-20"]);
    // In the group every lane starts open.
    let group = prepare(&mut Service::default(), &store, &query(Some("3"), "group"));
    assert!(group.lanes.iter().all(|l| l.open));
}

#[test]
fn the_three_hierarchies_place_subtasks_differently() {
    let (_d, store) = new_store();
    save(
        &store,
        &[
            mk("1", "APP-1", 1).level(1, "Epic"),
            mk("2", "APP-2", 2).parent("1", "APP-1"),
            mk("3", "APP-3", 3)
                .parent("2", "APP-2")
                .level(-1, "Subtask"),
            mk("4", "APP-4", 4)
                .parent("2", "APP-2")
                .level(-1, "Subtask")
                .blocks("L1", "5", "APP-5"),
            mk("5", "APP-5", 5).parent("1", "APP-1"),
        ],
        &[],
        &[],
    );
    let mut q = query(Some("2"), "group");
    // Epic → story → subtask: the subtasks sit in rows under their story, in its column.
    let full = read(&store, &q);
    assert_eq!(full.hierarchy, "full");
    assert_eq!(full.hierarchy_text, "Full tree");
    let (story, a, b) = (
        node(&full, "APP-2"),
        node(&full, "APP-3"),
        node(&full, "APP-4"),
    );
    assert!(a.sub && b.sub && !story.sub);
    assert_eq!((a.column, b.column), (story.column, story.column));
    assert!(story.y < a.y && a.y < b.y);
    assert!(a.w < story.w);
    assert_eq!(
        node(&full, "APP-5").column,
        1,
        "the story's subtask blocks it"
    );
    // Epic → story: the subtasks fold into their story, and its links go to the story.
    q.hierarchy = "stories".to_owned();
    let stories = read(&store, &q);
    assert_eq!(keys(&stories), ["APP-1", "APP-2", "APP-5"]);
    assert_eq!(
        node(&stories, "APP-2").subtasks.as_deref(),
        Some("2 subtasks")
    );
    assert!(
        stories
            .edges
            .iter()
            .any(|e| e.words == "APP-2 blocks APP-5")
    );
    // Blocker order only: no lanes, no rows; only the blocker depth places the nodes.
    q.hierarchy = "blockers".to_owned();
    let blockers = read(&store, &q);
    assert!(!blockers.banded && blockers.lanes.is_empty());
    assert_eq!(
        keys(&blockers),
        ["APP-1", "APP-2", "APP-3", "APP-4", "APP-5"]
    );
    assert!(blockers.nodes.iter().all(|n| !n.sub && !n.head));
    assert_eq!(node(&blockers, "APP-5").column, 1);
    assert_eq!(node(&blockers, "APP-3").column, 0);
    // Anything else reads as the default.
    q.hierarchy = "sideways".to_owned();
    assert_eq!(read(&store, &q).hierarchy, "full");
}

#[test]
fn the_project_scope_shows_every_open_issue_and_an_issue_alone_says_so() {
    let (_d, store) = new_store();
    fixture(&store);
    let mut service = Service::default();
    let read = prepare(&mut service, &store, &flat(Some("2"), "project"));
    assert_eq!(
        keys(&read),
        ["APP-1", "APP-2", "APP-3", "APP-4", "APP-5"],
        "APP-6 is done"
    );
    let none = prepare(&mut service, &store, &query(None, "group"));
    assert_eq!(none.scope, "project", "no selection: the project");
    let alone = prepare(&mut service, &store, &query(Some("5"), "group"));
    assert_eq!(keys(&alone), ["APP-5"]);
    assert!(alone.alone_text.unwrap().starts_with("APP-5 has no parent"));
    let mut closed = flat(None, "project");
    closed.closed = true;
    let all = prepare(&mut service, &store, &closed);
    assert_eq!(all.nodes.len(), 6);
    assert_eq!(all.columns.last().map(|c| c.label.as_str()), Some("Done"));
}

/// A context issue (saved only as the parent of a project issue) is not a project member: the
/// project scope leaves it out, and the group of its child shows it.
#[test]
fn context_issues_show_in_the_group_but_not_in_the_project() {
    let (_d, store) = new_store();
    save(
        &store,
        &[
            mk("2", "APP-2", 2).parent("9", "APP-9"),
            mk("5", "APP-5", 5),
        ],
        &[mk("9", "APP-9", 9).level(1, "Epic")],
        &[],
    );
    let mut service = Service::default();
    let project = prepare(&mut service, &store, &flat(Some("2"), "project"));
    assert_eq!(keys(&project), ["APP-2", "APP-5"]);
    let group = prepare(&mut service, &store, &query(Some("2"), "group"));
    assert_eq!(keys(&group), ["APP-2", "APP-9"]);
}

#[test]
fn filters_and_link_switches_change_the_map() {
    let (_d, store) = new_store();
    fixture(&store);
    let mut service = Service::default();
    let mut q = query(Some("2"), "group");
    q.others = false;
    assert_eq!(
        keys(&prepare(&mut service, &store, &q)),
        ["APP-1", "APP-2", "APP-3"]
    );
    let mut q = flat(None, "project");
    q.filters.epics = vec!["epic:1".to_owned()];
    let read = prepare(&mut service, &store, &q);
    assert_eq!(
        keys(&read),
        ["APP-1", "APP-2"],
        "the epic and the issues below it"
    );
    assert!(read.filters.active);
    q.filters.epics = vec!["epic:999".to_owned()];
    let read = prepare(&mut service, &store, &q);
    assert_eq!(read.empty.unwrap().kind, MapEmptyKind::NoMatches);
}

#[test]
fn an_empty_store_says_so() {
    let (_d, store) = new_store();
    let read = read(&store, &query(None, "group"));
    assert_eq!(read.empty.unwrap().kind, MapEmptyKind::NoIssues);
}

#[test]
fn the_same_data_gives_the_same_layout() {
    let (_d, store) = new_store();
    fixture(&store);
    let mut q = query(None, "project");
    q.opened = vec!["epic:1".to_owned(), "none".to_owned()];
    let one = read(&store, &q);
    let two = read(&store, &q);
    assert_eq!(one, two);
    assert!(one.nodes.iter().all(|n| n.x.is_finite() && n.y.is_finite()));
    // Blockers sit left of what they block.
    assert!(node(&one, "APP-3").x < node(&one, "APP-2").x);
}

#[test]
fn a_loop_of_blockers_breaks_at_one_link_in_key_order_and_ends() {
    let (_d, store) = new_store();
    save(
        &store,
        &[
            mk("1", "APP-1", 1).blocks("L1", "2", "APP-2"),
            mk("2", "APP-2", 2).blocks("L2", "3", "APP-3"),
            mk("3", "APP-3", 3).blocks("L3", "1", "APP-1"),
        ],
        &[],
        &[],
    );
    let read = read(&store, &query(Some("1"), "group"));
    assert_eq!(read.nodes.len(), 3);
    assert_eq!(
        read.loop_text.as_deref(),
        Some("A loop of blockers: APP-1 → APP-2 → APP-3 → APP-1")
    );
    let broken: Vec<&str> = read
        .edges
        .iter()
        .filter(|e| e.broken)
        .map(|e| e.words.as_str())
        .collect();
    assert_eq!(
        broken,
        ["APP-3 blocks APP-1"],
        "the link that closes the loop"
    );
    let column = |key: &str| node(&read, key).column;
    assert_eq!(
        [column("APP-1"), column("APP-2"), column("APP-3")],
        [0, 1, 2]
    );
    assert!(read.ready.is_empty());
    // The same each time.
    let again = self::read(&store, &query(Some("1"), "group"));
    assert_eq!(again.edges, read.edges);
}

#[test]
fn a_loop_through_a_done_issue_is_no_loop() {
    let (_d, store) = new_store();
    save(
        &store,
        &[
            mk("1", "APP-1", 1).blocks("L1", "2", "APP-2"),
            mk("2", "APP-2", 2).done().blocks("L2", "1", "APP-1"),
        ],
        &[],
        &[],
    );
    let read = read(&store, &query(Some("1"), "group"));
    assert_eq!(read.nodes.len(), 2, "the done blocker shows");
    assert_eq!(read.loop_text, None, "a done issue's links do not count");
    assert!(read.edges.iter().all(|e| !e.broken));
}

#[test]
fn a_loop_through_a_subtask_is_a_loop_of_its_story() {
    let (_d, store) = new_store();
    // APP-2 is a subtask of APP-1. APP-2 blocks APP-3, and APP-3 blocks APP-1: no loop of issues, but
    // APP-1 and its subtask move as one, so APP-1 → APP-3 → APP-1 is a loop.
    save(
        &store,
        &[
            mk("1", "APP-1", 1),
            mk("2", "APP-2", 2)
                .parent("1", "APP-1")
                .blocks("L1", "3", "APP-3"),
            mk("3", "APP-3", 3).blocks("L2", "1", "APP-1"),
        ],
        &[],
        &[],
    );
    let read = read(&store, &query(Some("1"), "group"));
    assert_eq!(
        read.loop_text.as_deref(),
        Some("A loop of blockers: APP-1 → APP-3 → APP-1")
    );
    let broken: Vec<&str> = read
        .edges
        .iter()
        .filter(|e| e.broken)
        .map(|e| e.words.as_str())
        .collect();
    assert_eq!(
        broken,
        ["APP-3 blocks APP-1"],
        "the note and the red link match"
    );
}

#[test]
fn a_blocker_in_a_folded_lane_still_sets_the_columns_the_pills_and_the_path() {
    let (_d, store) = new_store();
    lanes_fixture(&store);
    let mut all = query(Some("11"), "project");
    all.opened = vec!["epic:1".to_owned(), "epic:10".to_owned(), "none".to_owned()];
    let open = read(&store, &all);
    // APP-11's lane is open; APP-3's lane (epic 1) is folded.
    let folded = read(&store, &query(Some("11"), "project"));
    assert!(!keys(&folded).contains(&"APP-3"));
    let eleven = node(&folded, "APP-11");
    assert_eq!(eleven.state, NodeKind::Blocked);
    assert_eq!(
        eleven.column, 1,
        "Next, not Start now: its blocker is in a folded lane"
    );
    assert_eq!(eleven.column, node(&open, "APP-11").column);
    assert_eq!(folded.columns[1].label, "Next");
    assert_eq!(eleven.critical, node(&open, "APP-11").critical);
    // The other way: APP-3's pill counts APP-11 although APP-11's lane is folded.
    let mut other = query(Some("3"), "project");
    other.folded = vec!["epic:10".to_owned()];
    let other = read(&store, &other);
    assert!(!keys(&other).contains(&"APP-11"));
    assert_eq!(node(&other, "APP-3").pill.as_deref(), Some("blocks 1"));
    assert_eq!(
        other
            .bottlenecks
            .iter()
            .map(|b| b.id.as_str())
            .collect::<Vec<_>>(),
        ["3"],
        "the strip counts it too"
    );
}

#[test]
fn a_blocker_that_the_limit_cut_still_sets_the_column() {
    let (_d, store) = new_store();
    // APP-1 is the parent of APP-2 to APP-320. APP-400 blocks APP-2: it is two hops from APP-1, so the
    // limit cuts it first.
    let mut issues = vec![mk("1", "APP-1", 1)];
    for n in 2..=320 {
        issues.push(mk(&n.to_string(), &format!("APP-{n}"), 2).parent("1", "APP-1"));
    }
    issues.push(mk("400", "APP-400", 3).blocks("L1", "2", "APP-2"));
    save(&store, &issues, &[], &[]);
    let read = read(&store, &flat(Some("1"), "group"));
    assert!(read.more_text.is_some());
    assert!(!keys(&read).contains(&"APP-400"));
    let two = node(&read, "APP-2");
    assert_eq!(two.state, NodeKind::Blocked);
    assert_eq!(
        two.column, 1,
        "Next: its blocker is only cut from the drawing"
    );
}

#[test]
fn past_the_node_limit_the_nearest_issues_stay() {
    let (_d, store) = new_store();
    // APP-1 is the parent of APP-2 to APP-320; APP-2 is the parent of APP-321.
    let mut issues = vec![mk("1", "APP-1", 1)];
    for n in 2..=320 {
        issues.push(mk(&n.to_string(), &format!("APP-{n}"), 2).parent("1", "APP-1"));
    }
    issues.push(mk("321", "APP-321", 3).parent("2", "APP-2"));
    save(&store, &issues, &[], &[]);
    let read = read(&store, &query(Some("1"), "group"));
    assert_eq!(read.nodes.len(), 300);
    assert_eq!(
        read.more_text
            .as_deref()
            .map(|t| t.starts_with("21 more issues are not shown")),
        Some(true)
    );
    assert!(
        read.nodes.iter().any(|n| n.key == "APP-1"),
        "the centre stays"
    );
    assert!(
        !read.nodes.iter().any(|n| n.key == "APP-321"),
        "two hops away goes first"
    );
}

#[test]
fn the_node_limit_counts_only_the_issues_of_open_lanes() {
    let (_d, store) = new_store();
    // Epic APP-1 holds 320 issues; epic APP-500 holds APP-501.
    let mut issues = vec![mk("1", "APP-1", 1).level(1, "Epic")];
    for n in 2..=321 {
        issues.push(mk(&n.to_string(), &format!("APP-{n}"), 2).parent("1", "APP-1"));
    }
    issues.push(mk("500", "APP-500", 3).level(1, "Epic"));
    issues.push(mk("501", "APP-501", 3).parent("500", "APP-500"));
    save(&store, &issues, &[], &[]);
    // APP-501's lane is open, APP-1's is folded: its 320 issues do not count.
    let folded = read(&store, &query(Some("501"), "project"));
    assert_eq!(folded.more_text, None);
    assert_eq!(keys(&folded), ["APP-1", "APP-500", "APP-501"]);
    assert_eq!(folded.lanes[0].summary, "320 issues · 0 blocked · 0% done");
    // Opened, they do.
    let mut q = query(Some("501"), "project");
    q.opened = vec!["epic:1".to_owned()];
    let open = read(&store, &q);
    assert_eq!(open.nodes.len(), 300);
    assert!(open.more_text.is_some());
}

/// The demo fixture (scripts/e2e/fixtures/jira-demo.json): 1,000 made-up issues in 16 epics, with
/// 323 blocker links. Counts only: no speed check.
#[test]
fn the_demo_fixture_lays_out() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../scripts/e2e/fixtures/jira-demo.json"
    );
    let data: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let demo: Vec<&Value> = data["issues"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["project"] == "DEMO")
        .collect();
    let key_of = |id: &str| {
        demo.iter()
            .find(|i| i["id"] == id)
            .map(|i| i["key"].as_str().unwrap().to_owned())
    };
    let mut issues: Vec<B> = demo
        .iter()
        .map(|i| {
            let (id, key) = (i["id"].as_str().unwrap(), i["key"].as_str().unwrap());
            let mut b = mk(id, key, 1);
            for field in ["summary", "status", "issuetype", "assignee"] {
                b.0["fields"][field] = i["fields"][field].clone();
            }
            if let Some(parent) = i["parent"].as_str() {
                b = b.parent(parent, &key_of(parent).unwrap());
            }
            b
        })
        .collect();
    let mut links = 0;
    for link in data["links"].as_array().unwrap() {
        let (from, to) = (link["from"].as_str().unwrap(), link["to"].as_str().unwrap());
        let (Some(at), Some(key)) = (demo.iter().position(|i| i["id"] == from), key_of(to)) else {
            continue;
        };
        let b = std::mem::replace(&mut issues[at], mk("0", "X-0", 1));
        issues[at] = b.blocks(link["id"].as_str().unwrap(), to, &key);
        links += 1;
    }
    assert_eq!((issues.len(), links), (1000, 323));
    let (_d, store) = new_store();
    save(&store, &issues, &[], &[]);
    // The project: 16 epic lanes and `No epic`, folded.
    let project = read(&store, &query(None, "project"));
    assert_eq!(project.lanes.len(), 17);
    assert!(project.lanes.iter().all(|l| !l.open));
    // Every lane open: the 300 nearest open issues, laid out.
    let mut q = query(None, "project");
    q.opened = project.lanes.iter().map(|l| l.id.clone()).collect();
    let open = read(&store, &q);
    // The limit counts every node of an open lane, the epics at the lane heads too.
    assert_eq!(open.nodes.len(), 300);
    assert_eq!(open.nodes.iter().filter(|n| n.head).count(), 9);
    assert!(
        open.more_text
            .as_deref()
            .is_some_and(|t| t.starts_with("545 more issues are not shown")),
        "{:?}",
        open.more_text
    );
    assert!(
        open.nodes
            .iter()
            .all(|n| n.x.is_finite() && n.y.is_finite())
    );
    // Blocker order only.
    let blockers = read(&store, &flat(None, "project"));
    assert_eq!(blockers.nodes.len(), 300);
    assert!(blockers.columns.len() > 1);
}
