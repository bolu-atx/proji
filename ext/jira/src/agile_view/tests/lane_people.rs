//! Story 7.7: Sprint grouped by person, inside each lane.

use super::*;
use crate::agile_view::PreparedSprint;
use crate::agile_view::wire::{BoardStepKind, BoardStepRequest};
use crate::overlay::{AssigneeOver, Overlay};

fn of(id: &str, status: &str, person: Option<(&str, &str)>) -> BoardIssueRaw {
    let category = if status == "1" { "new" } else { "done" };
    let mut issue = issue(id, IssueSource::Synced, status, category);
    issue.assignee_account_id = person.map(|(account, _)| account.to_owned());
    issue.assignee_name = person.map(|(_, name)| name.to_owned());
    issue
}

/// The first lane has 1 (Bo), 2 (nobody), 3 (Ada), 4 (me, Zoe) and 5 (Bo). Another lane has 6 (Bo) and
/// 7 (Ada). 9 is not saved.
fn board() -> ViewData {
    let (ada, bo) = (Some(("a", "Ada")), Some(("b", "Bo")));
    let mut data = data(
        &["1", "2", "3", "4", "5", "6", "7", "9"],
        &[],
        &[],
        vec![
            of("1", "1", bo),
            of("2", "1", None),
            of("3", "1", ada),
            of("4", "1", Some(("me", "Zoe"))),
            of("5", "1", bo),
            of("6", "3", bo),
            of("7", "3", ada),
        ],
    );
    data.account_id = Some("me".to_owned());
    data
}

fn prepared(data: &ViewData, query: &SprintQuery) -> PreparedSprint {
    sprint::build(data, query, &times(0), &shown(), 1)
}

fn grouped() -> SprintQuery {
    SprintQuery {
        by_person: true,
        ..sprint_query()
    }
}

/// The items of the lane that holds a card: a heading with its count, or a card ID. It also checks
/// that each heading's place is right.
fn items(prepared: &PreparedSprint, card: &str) -> Vec<String> {
    let lanes = &prepared.read.lanes;
    let lane = lanes
        .iter()
        .find(|lane| lane.cards.iter().any(|id| id == card));
    let lane = lane.unwrap();
    for heading in &lane.people {
        assert_eq!(lane.items[heading.at as usize], heading.id);
    }
    assert_eq!(lane.items.len(), lane.cards.len() + lane.people.len());
    let text = |id: &String| match lane.people.iter().find(|heading| heading.id == *id) {
        Some(heading) => format!("{} ({})", heading.person.title, heading.person.count),
        None => id.clone(),
    };
    lane.items.iter().map(text).collect()
}

fn step(prepared: &PreparedSprint, from: &str, kind: BoardStepKind) -> Option<String> {
    let request = BoardStepRequest {
        prepared: prepared.id,
        kind,
        selected: Some(from.to_owned()),
        issue: None,
    };
    prepared.step(&request).select
}

#[test]
fn each_lane_has_its_people_in_order_and_their_cards_in_the_sprints_order() {
    let all = prepared(&board(), &grouped());
    let first = [
        "Zoe (1)",
        "4",
        "Ada (1)",
        "3",
        "Bo (2)",
        "1",
        "5",
        "Unassigned (1)",
        "2",
    ];
    assert_eq!(items(&all, "1"), first);
    assert_eq!(items(&all, "6"), ["Ada (1)", "7", "Bo (1)", "6"]);
    assert_eq!(items(&all, "9"), ["Not available (1)", "9"]);
    // Bo has a heading in two lanes, each with its own ID.
    let headings = all.read.lanes.iter().flat_map(|lane| &lane.people);
    let mut ids: Vec<&str> = headings.map(|heading| heading.id.as_str()).collect();
    let count = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), count);
    let name = all.card("3", all.day).unwrap().name;
    assert!(name.ends_with("Under Ada."), "{name}");
}

#[test]
fn the_keys_and_the_places_follow_what_shows() {
    use BoardStepKind::{First, Left, Next, Previous, Right};
    let all = prepared(&board(), &grouped());
    let go = |from: &str, kind| step(&all, from, kind);
    assert_eq!(go("1", First).as_deref(), Some("4"));
    for (above, below) in [("4", "3"), ("3", "1"), ("1", "5"), ("5", "2")] {
        assert_eq!(go(above, Next).as_deref(), Some(below));
        assert_eq!(go(below, Previous).as_deref(), Some(above));
    }
    assert_eq!(go("2", Next), None);
    // The first card of each lane, and the second one.
    assert_eq!(go("4", Right).as_deref(), Some("7"));
    assert_eq!(go("3", Right).as_deref(), Some("6"));
    assert_eq!(go("6", Left).as_deref(), Some("3"));
    for lane in &all.read.lanes {
        for (place, id) in lane.cards.iter().enumerate() {
            let card = all.card(id, all.day).unwrap();
            assert_eq!((card.lane, card.place as usize), (lane.lane, place));
        }
        let cards = lane.items.iter().filter(|id| !id.starts_with("person:"));
        assert!(cards.eq(&lane.cards));
    }
}

#[test]
fn the_selected_card_stays_when_the_grouping_changes() {
    let mut query = grouped();
    query.selected = Some("1".to_owned());
    query.selected_lane = Some(0);
    query.selected_index = Some(0);
    let on = prepared(&board(), &query).read;
    assert_eq!(
        (on.selected.as_deref(), on.selected_index),
        (Some("1"), Some(2))
    );
    query.by_person = false;
    query.selected_index = Some(2);
    let off = prepared(&board(), &query).read;
    assert_eq!(
        (off.selected.as_deref(), off.selected_index),
        (Some("1"), Some(0))
    );
}

#[test]
fn grouping_changes_no_limit_count_or_total_and_off_is_as_before() {
    let mut data = board();
    data.raw.columns[0].max = Some(2);
    let on = prepared(&data, &grouped()).read;
    let off = prepared(&data, &sprint_query()).read;
    assert_eq!(on.header, off.header);
    assert_eq!(on.lanes.len(), off.lanes.len());
    assert!(off.lanes[0].warning.is_some());
    for (on, off) in on.lanes.iter().zip(&off.lanes) {
        let mut plain = on.clone();
        plain.cards.clone_from(&off.cards);
        plain.items.clone_from(&off.items);
        plain.people.clear();
        assert_eq!(plain, *off);
        assert_eq!(off.items, off.cards);
        let mut same = on.cards.clone();
        same.sort();
        let mut cards = off.cards.clone();
        cards.sort();
        assert_eq!(same, cards);
    }
    assert_eq!(off.lanes[0].cards, ["1", "2", "3", "4", "5"]);
}

#[test]
fn an_open_change_moves_no_card_and_a_filter_leaves_only_the_people_that_show() {
    let mut data = board();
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
    let all = prepared(&data, &grouped());
    assert_eq!(items(&all, "3")[2..4], ["Ada (1)", "3"]);
    let assignee = all.card("3", all.day).unwrap().assignee;
    assert!(assignee.starts_with("Bo"), "{assignee}");

    let mut data = board();
    data.raw.issues[4].labels = vec!["ui".to_owned()];
    let mut query = grouped();
    query.filters.labels = vec!["label:ui".to_owned()];
    let filtered = prepared(&data, &query);
    assert_eq!(items(&filtered, "5"), ["Bo (1)", "5"]);
    for lane in &filtered.read.lanes {
        assert_eq!(lane.cards.is_empty(), lane.items.is_empty(), "{lane:?}");
    }
}

#[test]
fn the_lanes_after_the_columns_are_grouped_too_and_one_name_can_be_two_people() {
    let unmapped = |id: &str, account: &str| of(id, "77", Some((account, "Bo")));
    let mut unknown = of("4", "1", Some(("b1", "Bo")));
    unknown.status_id = None;
    let mut nobody = of("5", "1", None);
    nobody.status_id = None;
    let issues = vec![
        unmapped("1", "b1"),
        unmapped("2", "b2"),
        unmapped("3", "b1"),
        nobody,
        unknown,
    ];
    let data = data(&["1", "2", "3", "5", "4"], &[], &[], issues);
    let all = prepared(&data, &grouped());
    assert_eq!(items(&all, "1"), ["Bo (2)", "1", "3", "Bo (1)", "2"]);
    assert_eq!(items(&all, "4"), ["Bo (1)", "4", "Unassigned (1)", "5"]);
}
