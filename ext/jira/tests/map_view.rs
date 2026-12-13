//! The relation map (story 10.1), built from a real store that the real save code filled: the Jira
//! data, the scopes, the node limit, a deterministic layout, kept positions, pins and a loop of blockers.

mod common;

use jira::map::Service;
use jira::map::build::build;
use jira::map::wire::{
    FocusRequest, HitRequest, MapCamera, MapEmptyKind, MapQuery, MapRead, NodeKind, PinRequest,
    UnpinRequest,
};
use jira::store::Store;
use jira::views::filter::Filters;
use serde_json::json;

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
    }
}

fn prepare(service: &mut Service, store: &Store, q: &MapQuery) -> MapRead {
    let (number, layout, pins) = service.start();
    let prepared = build(store, q, layout, &pins, number).unwrap();
    service.install(prepared)
}

fn keys(read: &MapRead) -> Vec<&str> {
    read.nodes.iter().map(|n| n.key.as_str()).collect()
}

fn place(read: &MapRead, key: &str) -> (f64, f64) {
    let node = read.nodes.iter().find(|n| n.key == key).unwrap();
    (node.x, node.y)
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
    let state = |key: &str| read.nodes.iter().find(|n| n.key == key).unwrap().state;
    assert_eq!(state("APP-2"), NodeKind::Blocked);
    assert_eq!(state("APP-3"), NodeKind::Ready);
    assert_eq!(
        read.ready.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
        ["3"]
    );
    assert_eq!(read.bottlenecks.len(), 1);
    assert!(read.bottlenecks[0].text.ends_with("blocks 1 open issue"));
    // The card has the same facts as the drawing.
    let focus = service.focus(&FocusRequest {
        prepared: read.prepared,
        selected: Some("2".to_owned()),
        edge: None,
    });
    let card = focus.card.unwrap();
    assert!(card.lines.contains(&"State: Blocked".to_owned()));
    assert!(card.lines.iter().any(|l| l.starts_with("Epic: APP-1")));
    assert_eq!(card.links.len(), 3);
    assert_eq!(focus.chain.len(), 1, "APP-3 is the chain of blockers");
}

#[test]
fn the_project_scope_shows_every_open_issue_and_an_issue_alone_says_so() {
    let (_d, store) = new_store();
    fixture(&store);
    let mut service = Service::default();
    let read = prepare(&mut service, &store, &query(Some("2"), "project"));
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
    let mut closed = query(None, "project");
    closed.closed = true;
    assert_eq!(prepare(&mut service, &store, &closed).nodes.len(), 6);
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
    let project = prepare(&mut service, &store, &query(Some("2"), "project"));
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
    let mut q = query(None, "project");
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
    let mut service = Service::default();
    let read = prepare(&mut service, &store, &query(None, "group"));
    assert_eq!(read.empty.unwrap().kind, MapEmptyKind::NoIssues);
}

#[test]
fn the_layout_is_the_same_each_time() {
    let (_d, store) = new_store();
    fixture(&store);
    let one = prepare(&mut Service::default(), &store, &query(None, "project"));
    let two = prepare(&mut Service::default(), &store, &query(None, "project"));
    assert_eq!(one.nodes, two.nodes);
    assert!(one.nodes.iter().all(|n| n.x.is_finite() && n.y.is_finite()));
    // Blockers sit before what they block (the pull to the right).
    assert!(place(&one, "APP-3").0 < place(&one, "APP-2").0);
}

#[test]
fn nodes_that_stay_keep_their_places_and_pins_stay_put() {
    let (_d, store) = new_store();
    fixture(&store);
    let mut service = Service::default();
    let group = prepare(&mut service, &store, &query(Some("2"), "group"));
    let project = prepare(&mut service, &store, &query(Some("2"), "project"));
    for key in ["APP-1", "APP-2", "APP-3", "APP-4"] {
        assert_eq!(
            place(&group, key),
            place(&project, key),
            "{key} stays when the scope changes"
        );
    }
    // Drop APP-5 at the canvas centre: it moves to the camera point and is pinned.
    let camera = MapCamera {
        x: 40.0,
        y: -10.0,
        zoom: 1.0,
    };
    let at = HitRequest {
        prepared: project.prepared,
        camera,
        width: 800.0,
        height: 600.0,
        x: 400.0,
        y: 300.0,
        selected: None,
    };
    let pinned = service
        .pin(&PinRequest {
            at: at.clone(),
            id: "5".to_owned(),
        })
        .unwrap();
    assert_eq!(place(&pinned, "APP-5"), (40.0, -10.0));
    assert!(
        pinned
            .nodes
            .iter()
            .find(|n| n.key == "APP-5")
            .unwrap()
            .pinned
    );
    assert_eq!(
        service.node_at(&at).as_deref(),
        Some("5"),
        "the hit test finds it where it was dropped"
    );
    // A new read keeps the pin.
    let again = prepare(&mut service, &store, &query(Some("2"), "project"));
    assert_eq!(place(&again, "APP-5"), (40.0, -10.0));
    // Unpinned, the layout settles again: APP-5 moves, and nothing else does.
    let (copy, free) = service
        .unpin(&UnpinRequest {
            prepared: again.prepared,
            id: "5".to_owned(),
        })
        .unwrap();
    let read = service.resettled(jira::map::resettle(copy, free)).unwrap();
    assert!(!read.nodes.iter().find(|n| n.key == "APP-5").unwrap().pinned);
    assert_ne!(place(&read, "APP-5"), (40.0, -10.0));
    for key in ["APP-1", "APP-2", "APP-3", "APP-4"] {
        assert_eq!(
            place(&read, key),
            place(&again, key),
            "{key} stays when APP-5 is unpinned"
        );
    }
}

/// A pin or an unpin made while a prepare runs is kept when that prepare is installed.
#[test]
fn a_pin_or_unpin_during_a_prepare_is_kept() {
    let (_d, store) = new_store();
    fixture(&store);
    let mut service = Service::default();
    let q = query(Some("2"), "project");
    let first = prepare(&mut service, &store, &q);
    let at = |prepared: u32| HitRequest {
        prepared,
        camera: MapCamera {
            x: 40.0,
            y: -10.0,
            zoom: 1.0,
        },
        width: 800.0,
        height: 600.0,
        x: 400.0,
        y: 300.0,
        selected: None,
    };
    // A prepare starts (its snapshot has no pin), then APP-5 is pinned on the map that shows, then
    // the prepare installs.
    let (number, layout, pins) = service.start();
    assert!(pins.is_empty());
    let running = build(&store, &q, layout, &pins, number).unwrap();
    service
        .pin(&PinRequest {
            at: at(first.prepared),
            id: "5".to_owned(),
        })
        .unwrap();
    let read = service.install(running);
    let node = read.nodes.iter().find(|n| n.key == "APP-5").unwrap();
    assert!(node.pinned, "the pin made meanwhile is kept");
    assert_eq!((node.x, node.y), (40.0, -10.0));
    // An unpin while a prepare runs whose snapshot still has the pin.
    let (number, layout, pins) = service.start();
    let running = build(&store, &q, layout, &pins, number).unwrap();
    service.unpin(&UnpinRequest {
        prepared: read.prepared,
        id: "5".to_owned(),
    });
    let read = service.install(running);
    assert!(
        !read.nodes.iter().find(|n| n.key == "APP-5").unwrap().pinned,
        "the unpin made meanwhile is kept"
    );
}

#[test]
fn a_loop_of_blockers_shows_and_ends() {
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
    let read = prepare(&mut Service::default(), &store, &query(Some("1"), "group"));
    assert_eq!(read.nodes.len(), 3);
    assert_eq!(
        read.loop_text.as_deref(),
        Some("A loop of blockers: APP-1 → APP-2 → APP-3 → APP-1")
    );
    assert!(read.ready.is_empty());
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
    let read = prepare(&mut Service::default(), &store, &query(Some("1"), "group"));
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
