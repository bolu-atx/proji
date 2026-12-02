//! Story 7.8: Planning with completed work hidden.

use super::*;
use crate::agile_view::wire::{PlanningMoveKind, PlanningMoveRequest};

fn done(id: &str) -> BoardIssueRaw {
    issue(id, IssueSource::Synced, "3", "done")
}

fn open(id: &str) -> BoardIssueRaw {
    issue(id, IssueSource::Synced, "1", "new")
}

/// The sprint has 1 (open), 2 (done), 3 (open) and 4 (done). The future sprint has 5 (done).
fn board() -> ViewData {
    data(
        &["1", "2", "3", "4"],
        &["5"],
        &[],
        vec![open("1"), done("2"), open("3"), done("4"), done("5")],
    )
}

fn hiding() -> PlanningQuery {
    PlanningQuery {
        hide_issues: true,
        hide_epics: true,
        ..planning_query()
    }
}

fn text(prepared: &PreparedPlanning, id: &str) -> Option<String> {
    prepared.item(id, prepared.day).unwrap().text
}

#[test]
fn hidden_rows_are_not_items_and_the_line_above_the_list_does_not_change() {
    let off = plan(&board(), &planning_query());
    let on = plan(&board(), &hiding());
    assert_eq!(
        on.read.items,
        [
            "sprint:1",
            "sprint:1/1",
            "sprint:1/3",
            "hidden:sprint:1",
            "sprint:2",
            "empty:sprint:2",
            "backlog",
            "empty:backlog"
        ]
    );
    assert_eq!(on.read.count_text, off.read.count_text);
    assert_eq!(on.read.epics_hidden, None);
    let group = on.item("sprint:1", on.day).unwrap().group.unwrap();
    assert!(group.meta_text.ends_with("4 issues"), "{}", group.meta_text);
    assert_eq!(
        text(&on, "hidden:sprint:1").as_deref(),
        Some("2 completed issues are hidden.")
    );
    // The keys skip it, and it cannot be selected.
    let mut query = hiding();
    query.selected = Some("hidden:sprint:1".to_owned());
    let picked = plan(&board(), &query).read.selected;
    assert_ne!(picked.as_deref(), Some("hidden:sprint:1"));
    let next = on.step(&BoardStepRequest {
        prepared: on.id,
        kind: BoardStepKind::Next,
        selected: Some("sprint:1/3".to_owned()),
        issue: None,
    });
    assert_eq!(next.select.as_deref(), Some("sprint:2"));
}

#[test]
fn a_group_with_only_hidden_issues_does_not_look_empty() {
    let on = plan(&board(), &hiding());
    assert_eq!(
        text(&on, "empty:sprint:2").as_deref(),
        Some(planning::ALL_HIDDEN)
    );
    assert_eq!(
        text(&on, "empty:backlog").as_deref(),
        Some(planning::EMPTY_BACKLOG)
    );

    let mut labelled = board();
    labelled.raw.issues[1].labels = vec!["ui".to_owned()];
    let mut query = hiding();
    query.filters.labels = vec!["label:ui".to_owned()];
    let mut plain = planning_query();
    plain.filters = query.filters.clone();
    assert!(
        plan(&labelled, &plain)
            .read
            .items
            .contains(&"sprint:1/2".to_owned()),
        "the filter finds issue 2"
    );
    let on = plan(&labelled, &query);
    assert_eq!(
        text(&on, "empty:sprint:1").as_deref(),
        Some(planning::MATCHES_HIDDEN)
    );
    assert_eq!(
        text(&on, "empty:sprint:2").as_deref(),
        Some(planning::NO_MATCH)
    );
}

#[test]
fn a_nearby_row_is_selected_when_the_selected_one_gets_hidden() {
    let off = plan(&board(), &planning_query());
    let at = off.read.items.iter().position(|id| id == "sprint:1/2");
    let mut query = hiding();
    query.selected = Some("sprint:1/2".to_owned());
    query.selected_index = at.map(|at| u32::try_from(at).unwrap());
    let on = plan(&board(), &query);
    assert_eq!(on.read.selected.as_deref(), Some("sprint:1/3"));
    assert_eq!(on.read.selected_issue.as_deref(), Some("3"));
}

#[test]
fn a_person_whose_issues_are_all_hidden_has_no_heading() {
    let mut data = board();
    for (at, name) in [(0, "Ada"), (1, "Bo"), (2, "Ada"), (3, "Ada")] {
        data.raw.issues[at].assignee_account_id = Some(name.to_lowercase());
        data.raw.issues[at].assignee_name = Some(name.to_owned());
    }
    let mut query = hiding();
    query.by_person = true;
    let on = plan(&data, &query);
    let people: Vec<(String, u32)> = on
        .read
        .items
        .iter()
        .filter_map(|id| on.item(id, on.day)?.person)
        .map(|person| (person.title, person.count))
        .collect();
    assert_eq!(people, [("Ada".to_owned(), 2)]);
}

#[test]
fn an_issue_with_an_open_change_to_done_stays() {
    let mut data = board();
    data.overlay = Some(open_changes());
    assert_eq!(
        plan(&data, &hiding()).read.items,
        plan(&board(), &hiding()).read.items
    );
}

/// Issue 2 (done in the last sync) with an open change of its status.
fn changed(category: Option<&str>) -> ViewData {
    use crate::overlay::{Overlay, StatusOver};
    let mut data = board();
    let mut overlay = Overlay::default();
    overlay.status.insert(
        "2".to_owned(),
        StatusOver {
            id: None,
            name: Some("Another status".to_owned()),
            category: category.map(str::to_owned),
            label: "pending",
        },
    );
    data.overlay = Some(overlay);
    data
}

#[test]
fn a_done_issue_that_was_just_reopened_stays_and_the_counts_do_not_change() {
    let hidden = |data: &ViewData| {
        let on = plan(data, &hiding());
        !on.read.items.contains(&"sprint:1/2".to_owned())
    };
    assert!(hidden(&board()));
    assert!(!hidden(&changed(Some("new"))));
    assert!(!hidden(&changed(Some("indeterminate"))));
    // Another done status, or one with no known category, does not say that it is open again.
    assert!(hidden(&changed(Some("done"))));
    assert!(hidden(&changed(None)));
    let on = plan(&changed(Some("new")), &hiding());
    assert_eq!(
        text(&on, "hidden:sprint:1").as_deref(),
        Some("1 completed issue is hidden.")
    );
    let meta = |one: &PreparedPlanning| {
        let group = one.item("sprint:1", one.day).unwrap().group.unwrap();
        group.meta_text
    };
    assert_eq!(meta(&on), meta(&plan(&board(), &hiding())));
    // It is a row like the others, so a move inside the group can go past it, and it can move.
    let up = |row: &str| {
        let request = PlanningMoveRequest {
            prepared: on.read.prepared,
            revision: on.read.revision,
            rows: vec![row.to_owned()],
            kind: PlanningMoveKind::Up,
            to_place: None,
        };
        on.move_request(&request).request.unwrap().before
    };
    assert_eq!(up("sprint:1/3").as_deref(), Some("2"));
    assert_eq!(up("sprint:1/2").as_deref(), Some("1"));
}

#[test]
fn moves_use_the_rules_for_rows_that_do_not_show() {
    let on = plan(&board(), &hiding());
    let ask = |row: &str, kind| {
        on.move_request(&PlanningMoveRequest {
            prepared: on.read.prepared,
            revision: on.read.revision,
            rows: vec![row.to_owned()],
            kind,
            to_place: None,
        })
    };
    // Up goes past the next issue that shows, not past the hidden 2.
    let up = ask("sprint:1/3", PlanningMoveKind::Up).request.unwrap();
    assert_eq!(up.before.as_deref(), Some("1"));
    // Last goes after the hidden 4.
    let last = ask("sprint:1/1", PlanningMoveKind::Last).request.unwrap();
    assert_eq!(last.after.as_deref(), Some("4"));
    // A hidden row is never moved.
    assert!(ask("sprint:1/2", PlanningMoveKind::Up).request.is_none());
}
