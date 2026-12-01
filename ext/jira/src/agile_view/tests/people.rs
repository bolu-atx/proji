//! Story 7.6: Planning grouped by person.

use super::*;
use crate::agile_view::wire::{
    BoardStepKind, BoardStepRequest, ItemKind, PlanningMoveKind, PlanningMoveRequest,
};
use crate::overlay::{AssigneeOver, Overlay};

fn of(id: &str, account: Option<&str>, name: Option<&str>) -> BoardIssueRaw {
    let mut issue = issue(id, IssueSource::Synced, "1", "new");
    issue.assignee_account_id = account.map(str::to_owned);
    issue.assignee_name = name.map(str::to_owned);
    issue
}

/// The sprint has 1 (Bo), 2 (nobody), 3 (Ada), 4 (not known), 5 (me, Zoe), 6 (Bo) and 9 (not
/// saved). The backlog has 7 (Ada).
fn board() -> ViewData {
    let mut unknown = of("4", None, None);
    unknown.unknown_fields = u32::from(crate::issue::unknown::ASSIGNEE);
    let mut data = data(
        &["1", "2", "3", "4", "5", "6", "9"],
        &[],
        &["7"],
        vec![
            of("1", Some("b"), Some("Bo")),
            of("2", None, None),
            of("3", Some("a"), Some("Ada")),
            unknown,
            of("5", Some("me"), Some("Zoe")),
            of("6", Some("b"), Some("Bo")),
            of("7", Some("a"), Some("Ada")),
        ],
    );
    data.account_id = Some("me".to_owned());
    data
}

fn grouped() -> PlanningQuery {
    PlanningQuery {
        by_person: true,
        ..planning_query()
    }
}

/// Each item of the list: a heading with its count, or an ID.
fn shown_items(prepared: &PreparedPlanning) -> Vec<String> {
    let item = |id: &String| prepared.item(id, prepared.day).unwrap();
    let ids = prepared.read.items.iter();
    ids.map(|id| match item(id).person {
        Some(person) => format!("{} ({})", person.title, person.count),
        None => id.clone(),
    })
    .collect()
}

#[test]
fn people_are_in_order_inside_each_section_and_rows_keep_jiras_order() {
    let prepared = plan(&board(), &grouped());
    let items = shown_items(&prepared);
    assert_eq!(
        items[..14],
        [
            "sprint:1",
            "Zoe (1)",
            "sprint:1/5",
            "Ada (1)",
            "sprint:1/3",
            "Bo (2)",
            "sprint:1/1",
            "sprint:1/6",
            "Unassigned (1)",
            "sprint:1/2",
            "Assignee unknown (1)",
            "sprint:1/4",
            "Not available (1)",
            "sprint:1/9",
        ]
    );
    let backlog = ["backlog", "Ada (1)", "backlog/7"];
    assert_eq!(items[items.len() - 3..], backlog);
    // One ID for each item: Ada has a heading in two sections.
    let mut ids = prepared.read.items.clone();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), items.len());
    assert!(row(&prepared, "sprint:1/3").name.ends_with("Under Ada."));
}

#[test]
fn without_grouping_nothing_changes_and_with_it_the_counts_and_points_stay() {
    let plain = plan(&board(), &planning_query());
    let by_person = plan(&board(), &grouped());
    assert!(plain.read.rank_off.is_none() && by_person.read.rank_off.is_some());
    assert_eq!(plain.read.count_text, by_person.read.count_text);
    for id in &plain.read.groups {
        let group = |prepared: &PreparedPlanning| prepared.item(id, prepared.day).unwrap().group;
        assert_eq!(group(&plain), group(&by_person));
    }
    let items = shown_items(&plain);
    assert!(items.iter().all(|item| !item.ends_with(')')), "{items:?}");
    assert_eq!(items[1..3], ["sprint:1/1", "sprint:1/2"]);
    assert!(!row(&plain, "sprint:1/3").name.contains("Under"));
}

#[test]
fn the_keys_skip_the_headings_and_the_selected_issue_stays() {
    let mut query = grouped();
    query.selected = Some("sprint:1/6".to_owned());
    query.selected_index = Some(1);
    let prepared = plan(&board(), &query);
    assert_eq!(prepared.read.selected.as_deref(), Some("sprint:1/6"));
    let step = |from: &str, kind: BoardStepKind| {
        let request = BoardStepRequest {
            prepared: prepared.id,
            kind,
            selected: Some(from.to_owned()),
            issue: None,
        };
        prepared.step(&request).select
    };
    let next = step("sprint:1/5", BoardStepKind::Next);
    assert_eq!(next.as_deref(), Some("sprint:1/3"));
    let previous = step("sprint:1/3", BoardStepKind::Previous);
    assert_eq!(previous.as_deref(), Some("sprint:1/5"));
    let right = step("sprint:1", BoardStepKind::Right);
    assert_eq!(right.as_deref(), Some("sprint:1/5"));
    let left = step("sprint:1/6", BoardStepKind::Left);
    assert_eq!(left.as_deref(), Some("sprint:1"));
    // A heading is never selected, also when it was asked for.
    for id in &prepared.read.items {
        let item = prepared.item(id, prepared.day).unwrap();
        if item.kind == ItemKind::Person {
            let mut query = grouped();
            query.selected = Some(id.clone());
            query.selected_index = Some(1);
            let selected = plan(&board(), &query).read.selected.unwrap();
            assert!(!selected.starts_with("person:"), "{selected}");
        }
    }
}

#[test]
fn an_open_change_moves_no_issue_and_the_newest_copy_names_a_person() {
    let mut data = board();
    data.raw.issues[0].updated = Some("2026-01-01T00:00:00Z".to_owned());
    data.raw.issues[5].assignee_name = Some("Bo New".to_owned());
    data.raw.issues[5].updated = Some("2026-02-01T00:00:00Z".to_owned());
    let mut open = Overlay::default();
    open.assignee.insert(
        "3".to_owned(),
        AssigneeOver {
            account: Some("b".to_owned()),
            name: Some("Bo".to_owned()),
            label: "pending",
        },
    );
    data.overlay = Some(open);
    let items = shown_items(&plan(&data, &grouped()));
    let at = |item: &str| items.iter().position(|one| one == item);
    assert_eq!(at("sprint:1/3"), at("Ada (1)").map(|at| at + 1));
    assert!(
        at("Bo New (2)").is_some() && at("Bo (1)").is_none(),
        "{items:?}"
    );
}

#[test]
fn people_with_one_name_stay_apart_and_what_is_not_known_is_not_nobody() {
    let mut partial = of("3", Some("c"), Some("Cy"));
    partial.partial = true;
    let issues = vec![
        of("1", Some("b1"), Some("Bo")),
        of("2", Some("b2"), Some("Bo")),
        partial,
        of("4", Some("x"), None),
        of("5", Some("b1"), Some("Bo")),
    ];
    let data = data(&["1", "2", "3", "4", "5"], &[], &[], issues);
    let items = shown_items(&plan(&data, &grouped()));
    assert_eq!(
        items[..9],
        [
            "sprint:1",
            "Bo (2)",
            "sprint:1/1",
            "sprint:1/5",
            "Bo (1)",
            "sprint:1/2",
            "Assignee unknown (2)",
            "sprint:1/3",
            "sprint:1/4",
        ]
    );
}

#[test]
fn a_renamed_person_moves_to_the_place_of_the_new_name() {
    let mut data = board();
    data.raw.issues[0].updated = None;
    data.raw.issues[5].assignee_name = Some("Aaron".to_owned());
    data.raw.issues[5].updated = Some("2026-02-01T00:00:00Z".to_owned());
    let items = shown_items(&plan(&data, &grouped()));
    let at = |item: &str| items.iter().position(|one| one == item).unwrap();
    assert!(at("Zoe (1)") < at("Aaron (2)") && at("Aaron (2)") < at("Ada (1)"));
}

#[test]
fn a_closed_section_and_a_filter_leave_only_the_people_that_show() {
    let mut query = grouped();
    query.collapsed = vec!["sprint:1".to_owned()];
    let items = shown_items(&plan(&board(), &query));
    assert!(items.contains(&"sprint:1".to_owned()) && !items.contains(&"Zoe (1)".to_owned()));
    let mut data = board();
    data.raw.issues[2].labels = vec!["ui".to_owned()];
    let mut query = grouped();
    query.filters.labels = vec!["label:ui".to_owned()];
    let items = shown_items(&plan(&data, &query));
    assert_eq!(items[..3], ["sprint:1", "Ada (1)", "sprint:1/3"]);
    assert!(!items.iter().any(|item| item.starts_with("Bo")));
}

#[test]
fn grouped_rows_cannot_be_ranked_and_can_still_go_to_another_place() {
    // On screen Zoe's 5 is above Bo's 1. In Jira's order 1 is first.
    let ask = |prepared: &PreparedPlanning, kind, to_place: Option<&str>| {
        prepared.move_request(&PlanningMoveRequest {
            prepared: prepared.id,
            revision: prepared.read.revision,
            kind,
            rows: vec!["sprint:1/5".to_owned(), "sprint:1/1".to_owned()],
            to_place: to_place.map(str::to_owned),
        })
    };
    use PlanningMoveKind::{Down, First, Last, Place, Up};
    let prepared = plan(&board(), &grouped());
    for kind in [Up, Down, First, Last] {
        let answer = ask(&prepared, kind, None);
        assert!(answer.request.is_none(), "{kind:?}");
        assert_eq!(answer.title, "Reordering is off");
    }
    let placed = ask(&prepared, Place, Some("backlog")).request.unwrap();
    assert_eq!(placed.issues, ["1", "5"]);
    let plain = plan(&board(), &planning_query());
    assert!(ask(&plain, Last, None).request.is_some());
}
