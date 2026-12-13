//! Tests of Planning and Sprint as the app builds them from one board read (written, not run). The
//! rules' own cases are in `agile/*_tests.rs`: these cover what the read adds: the sources of an
//! issue, blockers through both link tables, epics, filters and totals, an issue in two groups, the
//! sizes, time zones and the states.

use std::collections::HashSet;
use std::time::{Duration, SystemTime};

use crate::agile::days::Times;
use crate::agile_view::planning::{self, PreparedPlanning};
use crate::agile_view::sprint;
use crate::agile_view::wire::{
    BoardStepKind, BoardStepRequest, ItemKind, PlanningQuery, ScreenKind, SprintQuery,
};
use crate::store::boards::BoardState;
use crate::store::boards::read::{
    BoardIssueRaw, BoardLinkRaw, BoardRaw, BoardSummary, ColumnRaw, EstimateState, IssueSource,
    ListRaw, MemberRaw, SprintRaw,
};
use crate::store::boards::view::{EndData, ViewData};
use crate::sync::clock::{Shown, fixed_zone};
use crate::views::filter::Filters;

/// 2026-11-29T12:00:00Z.
const NOW: u64 = 1_795_953_600;

fn times(zone: i32) -> Times {
    Times {
        now: SystemTime::UNIX_EPOCH + Duration::from_secs(NOW),
        zone: fixed_zone(zone),
    }
}

fn shown() -> Shown {
    Shown {
        now: SystemTime::UNIX_EPOCH + Duration::from_secs(NOW),
        mono: Duration::ZERO,
        zone: fixed_zone(0),
    }
}

fn summary() -> BoardSummary {
    BoardSummary {
        id: 7,
        name: "App board".to_owned(),
        kind: "simple".to_owned(),
        project_key: Some("APP".to_owned()),
        project_name: Some("App".to_owned()),
        wanted: true,
        state: BoardState::Ready,
        not_listed: false,
        has_data: true,
        synced_at: Some("2026-11-29T11:00:00Z".to_owned()),
        problem: None,
        problem_at: None,
        text: None,
    }
}

fn issue(id: &str, source: IssueSource, status: &str, category: &str) -> BoardIssueRaw {
    BoardIssueRaw {
        id: id.to_owned(),
        key: format!("APP-{id}"),
        source,
        member: true,
        partial: false,
        unknown_fields: 0,
        project_key: Some("APP".to_owned()),
        summary: Some(format!("Issue {id}")),
        status_id: Some(status.to_owned()),
        status_name: Some(format!("Status {status}")),
        status_category: Some(category.to_owned()),
        type_id: None,
        type_name: None,
        type_level: Some(0),
        type_subtask: Some(false),
        parent_id: None,
        labels: Vec::new(),
        assignee_account_id: None,
        assignee_name: None,
        created: None,
        updated: None,
        due_date: None,
        start_date: None,
        pr_state: None,
        pr_count: None,
        pr_open: None,
    }
}

fn member(id: &str, value: Option<f64>) -> MemberRaw {
    MemberRaw {
        issue_id: id.to_owned(),
        unavailable: false,
        estimate_state: if value.is_some() {
            EstimateState::Value
        } else {
            EstimateState::None
        },
        estimate: value,
        text: None,
    }
}

fn sprint_raw(id: u32, state: &str) -> SprintRaw {
    SprintRaw {
        id,
        name: format!("Sprint {id}"),
        state: state.to_owned(),
        start: Some("2026-11-23T09:00:00Z".to_owned()),
        end: Some("2026-12-02T02:00:00Z".to_owned()),
        complete: None,
        start_text: None,
        end_text: None,
        complete_text: None,
        dates_text: String::new(),
        goal: None,
        origin_board_id: None,
    }
}

fn column(name: &str, statuses: &[&str], max: Option<u32>) -> ColumnRaw {
    ColumnRaw {
        name: name.to_owned(),
        status_ids: statuses.iter().map(|s| (*s).to_owned()).collect(),
        min: None,
        max,
    }
}

/// A board with sprint 1 (active: `sprint`), sprint 2 (future: `future`) and the backlog.
fn data(
    sprint_ids: &[&str],
    future: &[&str],
    backlog: &[&str],
    issues: Vec<BoardIssueRaw>,
) -> ViewData {
    let list = |sprint: Option<u32>, ids: &[&str]| ListRaw {
        sprint_id: sprint,
        members: ids.iter().map(|id| member(id, Some(2.0))).collect(),
    };
    ViewData {
        account_id: None,
        raw: BoardRaw {
            revision: 5,
            found: true,
            board: Some(summary()),
            constraint_type: Some("issueCount".to_owned()),
            estimation_kind: Some("field".to_owned()),
            estimation_field_id: Some("customfield_1".to_owned()),
            estimation_field_name: Some("Story Points".to_owned()),
            ranking_field_id: None,
            closed_more: false,
            closed_text: None,
            columns: vec![
                column("To do", &["1"], Some(2)),
                column("Doing", &["2"], None),
                column("Done", &["3"], None),
            ],
            sprints: vec![sprint_raw(1, "active"), sprint_raw(2, "future")],
            lists: vec![
                list(Some(1), sprint_ids),
                list(Some(2), future),
                list(None, backlog),
            ],
            issues,
            links: Vec::new(),
        },
        parent_unavailable: HashSet::new(),
        ends: Vec::new(),
        below: Vec::new(),
        older_missing: Vec::new(),
        overlay: None,
    }
}

fn planning_query() -> PlanningQuery {
    PlanningQuery {
        board: 7,
        filters: Filters::default(),
        collapsed: Vec::new(),
        by_person: false,
        hide_issues: false,
        hide_epics: false,
        selected: None,
        selected_index: None,
    }
}

fn sprint_query() -> SprintQuery {
    SprintQuery {
        board: 7,
        current: None,
        last_active: None,
        filters: Filters::default(),
        by_person: false,
        selected: None,
        selected_lane: None,
        selected_index: None,
    }
}

fn plan(data: &ViewData, query: &PlanningQuery) -> PreparedPlanning {
    planning::build(data, query, &times(0), &shown(), 1)
}

fn block(from: &str, to: &str, id: &str, outgoing: bool, table_holder: &str) -> BoardLinkRaw {
    BoardLinkRaw {
        issue_id: table_holder.to_owned(),
        link_id: id.to_owned(),
        type_name: "Blocks".to_owned(),
        inward: "is blocked by".to_owned(),
        outward: "blocks".to_owned(),
        outgoing,
        other_id: if outgoing {
            to.to_owned()
        } else {
            from.to_owned()
        },
        other_key: None,
        other_summary: None,
        other_status_name: None,
        other_status_category: None,
    }
}

fn row(prepared: &PreparedPlanning, id: &str) -> crate::agile_view::wire::BoardRow {
    prepared
        .item(id, prepared.day)
        .and_then(|item| item.row)
        .unwrap_or_else(|| panic!("no row {id}"))
}

#[test]
fn a_simple_board_with_sprints_makes_groups_in_order() {
    let d = data(
        &["1"],
        &["2"],
        &["3"],
        vec![
            issue("1", IssueSource::Synced, "1", "new"),
            issue("2", IssueSource::Synced, "2", "indeterminate"),
            issue("3", IssueSource::Board, "3", "done"),
        ],
    );
    let p = plan(&d, &planning_query());
    assert_eq!(p.read.screen.kind, ScreenKind::Ready);
    assert_eq!(
        p.read.groups,
        vec![
            "sprint:1".to_owned(),
            "sprint:2".to_owned(),
            "backlog".to_owned()
        ]
    );
    assert_eq!(p.read.items.len(), 6, "three headers and three rows");
}

#[test]
fn an_issue_in_two_groups_is_two_rows_and_selecting_one_leaves_the_other() {
    let d = data(
        &["1"],
        &[],
        &["1"],
        vec![issue("1", IssueSource::Synced, "1", "new")],
    );
    let p = plan(&d, &planning_query());
    let ids: Vec<&String> = p.read.items.iter().filter(|id| id.contains('/')).collect();
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);
    let step = p.step(&BoardStepRequest {
        prepared: 1,
        kind: BoardStepKind::Next,
        selected: Some(ids[0].clone()),
        issue: None,
    });
    assert_ne!(step.select.as_ref(), Some(ids[0]));
}

#[test]
fn a_board_only_issue_has_facts_and_a_sentence_that_says_so() {
    let d = data(
        &["1"],
        &[],
        &[],
        vec![issue("1", IssueSource::Board, "1", "new")],
    );
    let p = plan(&d, &planning_query());
    let facts = p.facts("1").unwrap();
    assert!(facts.note.unwrap().contains("details are not saved"));
    let normal = data(
        &["1"],
        &[],
        &[],
        vec![issue("1", IssueSource::Synced, "1", "new")],
    );
    assert!(
        plan(&normal, &planning_query())
            .facts("1")
            .unwrap()
            .note
            .is_none()
    );
}

/// Story 7.4: the pane of Planning and Sprint never shows a field that is not known as none.
#[test]
fn the_facts_say_unknown_for_a_due_date_or_labels_that_are_not_known() {
    let facts = |change: fn(&mut BoardIssueRaw)| {
        let mut one = issue("1", IssueSource::Board, "1", "new");
        change(&mut one);
        let facts = plan(&data(&["1"], &[], &[], vec![one]), &planning_query())
            .facts("1")
            .unwrap();
        (facts.due_text, facts.labels_text)
    };
    let unknown = ("Unknown".to_owned(), "Unknown".to_owned());
    assert_eq!(facts(|_| {}), (String::new(), String::new()));
    assert_eq!(facts(|one| one.unknown_fields = 6), unknown);
    assert_eq!(facts(|one| one.partial = true), unknown);
    assert_eq!(
        facts(|one| one.due_date = Some("soon".to_owned())),
        ("Unknown".to_owned(), String::new())
    );
}

#[test]
fn a_saved_normal_issue_wins_over_a_board_copy() {
    let mut board_copy = issue("1", IssueSource::Board, "3", "done");
    board_copy.summary = Some("Board copy".to_owned());
    let d = data(
        &["1"],
        &[],
        &[],
        vec![board_copy, issue("1", IssueSource::Synced, "1", "new")],
    );
    let p = plan(&d, &planning_query());
    let row = row(&p, "sprint:1/1");
    assert_eq!(row.title, "Issue 1");
    assert_eq!(p.facts("1").unwrap().title, "Issue 1");
}

#[test]
fn blockers_use_both_link_tables_and_every_copy() {
    // 1 (normal) is blocked by 8 (board-only, open) from board_links, and 2 (board-only) is blocked
    // by 9 (a normal issue that is not on the board: an end from `links`), and 3 by an unknown end.
    let mut d = data(
        &["1", "2", "3"],
        &[],
        &[],
        vec![
            issue("1", IssueSource::Synced, "1", "new"),
            issue("2", IssueSource::Board, "1", "new"),
            issue("3", IssueSource::Synced, "1", "new"),
        ],
    );
    d.raw.links = vec![
        block("8", "1", "L1", false, "1"),
        block("9", "2", "L2", false, "2"),
        block("5", "3", "L3", false, "3"),
    ];
    d.ends = vec![
        EndData {
            id: "8".into(),
            key: Some("APP-8".into()),
            category: Some("indeterminate".into()),
        },
        EndData {
            id: "9".into(),
            key: Some("APP-9".into()),
            category: Some("done".into()),
        },
    ];
    let p = plan(&d, &planning_query());
    assert!(row(&p, "sprint:1/1").blocked.is_some());
    let second = row(&p, "sprint:1/2");
    assert!(
        second.blocked.is_none() && second.blocked_unknown.is_none(),
        "the blocker is done"
    );
    let third = row(&p, "sprint:1/3");
    assert!(third.blocked.is_none());
    assert!(third.blocked_unknown.is_some(), "unknown stays unknown");
}

#[test]
fn a_board_only_blocker_is_found_from_the_board_only_issues_own_links() {
    let mut d = data(
        &["1"],
        &[],
        &[],
        vec![issue("1", IssueSource::Board, "1", "new")],
    );
    d.raw.links = vec![block("1", "7", "L9", true, "1")];
    d.ends = vec![EndData {
        id: "7".into(),
        key: Some("APP-7".into()),
        category: Some("new".into()),
    }];
    let p = plan(&d, &planning_query());
    assert!(row(&p, "sprint:1/1").blocking.is_some());
}

#[test]
fn a_parent_marked_unavailable_is_never_no_epic() {
    let mut child = issue("1", IssueSource::Synced, "1", "new");
    child.parent_id = Some("50".to_owned());
    let mut epic = issue("50", IssueSource::Context, "1", "new");
    epic.type_level = Some(1);
    epic.member = false;
    let mut d = data(&["1"], &[], &[], vec![child, epic]);
    assert_eq!(
        row(&plan(&d, &planning_query()), "sprint:1/1").epic,
        "Issue 50"
    );
    d.parent_unavailable.insert("50".to_owned());
    assert_eq!(
        row(&plan(&d, &planning_query()), "sprint:1/1").epic,
        "Epic not known"
    );
}

#[test]
fn the_epic_filter_and_the_row_agree() {
    let mut a = issue("1", IssueSource::Synced, "1", "new");
    a.parent_id = Some("50".to_owned());
    let b = issue("2", IssueSource::Synced, "1", "new");
    let mut c = issue("3", IssueSource::Synced, "1", "new");
    c.parent_id = Some("404".to_owned());
    let mut epic = issue("50", IssueSource::Context, "1", "new");
    epic.type_level = Some(1);
    epic.member = false;
    let d = data(&["1", "2", "3"], &[], &[], vec![a, b, c, epic]);
    let mut query = planning_query();
    query.filters.epics = vec!["epic:50".to_owned()];
    let p = plan(&d, &query);
    assert_eq!(p.read.count_text, "1 of 3 issues");
    assert!(p.item("sprint:1/1", p.day).is_some());
    assert!(p.item("sprint:1/2", p.day).is_none());
    assert!(
        p.item("sprint:1/3", p.day).is_none(),
        "an unknown epic matches no epic"
    );
    query.filters.epics = vec!["none".to_owned()];
    let p = plan(&d, &query);
    assert!(p.item("sprint:1/2", p.day).is_some());
    assert!(
        p.item("sprint:1/3", p.day).is_none(),
        "unknown is not No epic"
    );
}

#[test]
fn a_filter_shows_both_amounts_and_a_type_not_offered_never_filters() {
    let mut a = issue("1", IssueSource::Synced, "1", "new");
    a.labels = vec!["x".to_owned()];
    let b = issue("2", IssueSource::Synced, "1", "new");
    let d = data(&["1", "2"], &[], &[], vec![a, b]);
    let mut query = planning_query();
    query.filters.labels = vec!["label:x".to_owned()];
    let p = plan(&d, &query);
    let group = p.item("sprint:1", p.day).unwrap().group.unwrap();
    assert!(
        group.points_text.contains("of"),
        "both amounts: {}",
        group.points_text
    );
    assert!(group.meta_text.contains("1 of 2 issues"));
    let mut other = planning_query();
    other.filters.statuses = vec!["status:new:Status 1".to_owned()];
    other.filters.blocked = vec!["blocked:blocked".to_owned()];
    let p = plan(&d, &other);
    assert_eq!(
        p.read.items.len(),
        3 + 2 + 2,
        "nothing filtered: 3 headers, 2 rows and 2 empty-group texts"
    );
}

#[test]
fn groups_can_be_closed_and_an_empty_group_says_so() {
    let d = data(
        &["1"],
        &[],
        &[],
        vec![issue("1", IssueSource::Synced, "1", "new")],
    );
    let mut query = planning_query();
    query.collapsed = vec!["sprint:1".to_owned()];
    let p = plan(&d, &query);
    assert!(p.item("sprint:1/1", p.day).is_none());
    assert!(p.item("sprint:1", p.day).unwrap().group.unwrap().collapsed);
    assert_eq!(
        p.item("empty:backlog", p.day).unwrap().text.unwrap(),
        planning::EMPTY_BACKLOG
    );
    assert_eq!(
        p.item("empty:sprint:2", p.day).unwrap().kind,
        ItemKind::Empty
    );
}

#[test]
fn an_issue_that_is_not_saved_is_a_row_with_no_details() {
    let d = data(
        &["1", "99"],
        &[],
        &[],
        vec![issue("1", IssueSource::Synced, "1", "new")],
    );
    let p = plan(&d, &planning_query());
    let item = p.item("sprint:1/99", p.day).unwrap();
    assert!(item.row.unwrap().unavailable);
    assert!(item.issue_id.is_none(), "nothing is loaded for it");
}

#[test]
fn two_thousand_backlog_issues_make_one_small_read() {
    let ids: Vec<String> = (0..2000).map(|n| (1000 + n).to_string()).collect();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let issues = ids
        .iter()
        .map(|id| issue(id, IssueSource::Synced, "1", "new"))
        .collect();
    let d = data(&[], &[], &refs, issues);
    let p = plan(&d, &planning_query());
    assert_eq!(
        p.read.items.len(),
        2000 + 3 + 2,
        "2000 rows, 3 headers and the 2 empty-group texts"
    );
    assert!(p.read.epics.len() <= 2, "the sidebar holds epics, not rows");
}

#[test]
fn five_hundred_cards_make_lanes_of_ids_and_cards_come_one_at_a_time() {
    let ids: Vec<String> = (0..500).map(|n| (1000 + n).to_string()).collect();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let issues = ids
        .iter()
        .enumerate()
        .map(|(n, id)| issue(id, IssueSource::Synced, ["1", "2", "3"][n % 3], "new"))
        .collect();
    let d = data(&refs, &[], &[], issues);
    let p = sprint::build(&d, &sprint_query(), &times(0), &shown(), 1);
    let cards: usize = p.read.lanes.iter().map(|lane| lane.cards.len()).sum();
    assert_eq!(cards, 500);
    assert!(p.card("1000", p.day).is_some());
}

#[test]
fn the_limit_uses_every_card_and_a_filter_only_hides_cards() {
    let mut a = issue("1", IssueSource::Synced, "1", "new");
    a.labels = vec!["x".to_owned()];
    let d = data(
        &["1", "2", "3"],
        &[],
        &[],
        vec![
            a,
            issue("2", IssueSource::Synced, "1", "new"),
            issue("3", IssueSource::Synced, "1", "new"),
        ],
    );
    let all = sprint::build(&d, &sprint_query(), &times(0), &shown(), 1);
    let mut query = sprint_query();
    query.filters.labels = vec!["label:x".to_owned()];
    let some = sprint::build(&d, &query, &times(0), &shown(), 2);
    assert_eq!(all.read.lanes[0].warning, some.read.lanes[0].warning);
    assert!(some.read.lanes[0].warning.is_some(), "3 cards, max 2");
    assert_eq!(some.read.lanes[0].cards.len(), 1);
    assert_eq!(some.read.lanes[0].count_text, "1 of 3 issues");
}

#[test]
fn unmapped_and_unknown_and_unavailable_cards_have_their_own_lanes() {
    let mut unmapped = issue("2", IssueSource::Synced, "77", "new");
    unmapped.status_id = Some("77".to_owned());
    let mut unknown = issue("3", IssueSource::Synced, "1", "new");
    unknown.status_id = None;
    let d = data(
        &["1", "2", "3", "4"],
        &[],
        &[],
        vec![
            issue("1", IssueSource::Synced, "1", "new"),
            unmapped,
            unknown,
        ],
    );
    let p = sprint::build(&d, &sprint_query(), &times(0), &shown(), 1);
    let kinds: Vec<_> = p.read.lanes.iter().map(|lane| lane.kind).collect();
    use crate::agile_view::wire::LaneKind::*;
    assert_eq!(
        kinds,
        vec![Column, Column, Column, Unmapped, Unknown, Unavailable]
    );
}

#[test]
fn the_selection_follows_the_card_then_a_neighbour_and_keys_use_rust_targets() {
    let d = data(
        &["1", "2"],
        &[],
        &[],
        vec![
            issue("1", IssueSource::Synced, "1", "new"),
            issue("2", IssueSource::Synced, "2", "new"),
        ],
    );
    let mut query = sprint_query();
    query.selected = Some("2".to_owned());
    query.selected_lane = Some(1);
    query.selected_index = Some(0);
    let p = sprint::build(&d, &query, &times(0), &shown(), 1);
    assert_eq!(p.read.selected.as_deref(), Some("2"));
    let left = p.step(&BoardStepRequest {
        prepared: 1,
        kind: BoardStepKind::Left,
        selected: Some("2".into()),
        issue: None,
    });
    assert_eq!(left.select.as_deref(), Some("1"));
    // The card is gone: a nearby card is selected.
    let gone = data(
        &["1"],
        &[],
        &[],
        vec![issue("1", IssueSource::Synced, "1", "new")],
    );
    let p = sprint::build(&gone, &query, &times(0), &shown(), 2);
    assert_eq!(p.read.selected.as_deref(), Some("1"));
}

#[test]
fn days_left_follow_the_zone_and_a_new_day_makes_cards_stale() {
    let d = data(
        &["1"],
        &[],
        &[],
        vec![issue("1", IssueSource::Synced, "1", "new")],
    );
    let utc = sprint::build(&d, &sprint_query(), &times(0), &shown(), 1);
    let west = sprint::build(&d, &sprint_query(), &times(-5 * 3600), &shown(), 1);
    // The sprint ends at 02:00Z on Dec 2: Dec 1 in a zone five hours west.
    let left = |p: &sprint::PreparedSprint| p.read.header.clone().unwrap().days_left_text;
    assert_ne!(left(&utc), left(&west));
    let tomorrow = crate::day::Day::from_days(utc.day.days() + 1);
    assert!(utc.card("1", tomorrow).unwrap().stale);
    assert!(!utc.card("1", utc.day).unwrap().stale);
    assert!(utc.read.day_ends_in_ms > 0.0 && utc.read.day_ends_in_ms <= 86_400_000.0);
}

#[test]
fn a_sprint_that_disappears_falls_back_to_the_first_active_one() {
    let d = data(
        &["1"],
        &[],
        &[],
        vec![issue("1", IssueSource::Synced, "1", "new")],
    );
    let mut query = sprint_query();
    query.current = Some(999);
    let p = sprint::build(&d, &query, &times(0), &shown(), 1);
    assert_eq!(p.read.sprint, Some(1));
}

#[test]
fn a_board_with_no_active_sprint_and_an_empty_sprint_explain_themselves() {
    let mut d = data(&[], &[], &[], Vec::new());
    let p = sprint::build(&d, &sprint_query(), &times(0), &shown(), 1);
    assert_eq!(p.read.empty_text.as_deref(), Some(sprint::EMPTY_SPRINT));
    d.raw.sprints.clear();
    d.raw.lists.clear();
    let p = sprint::build(&d, &sprint_query(), &times(0), &shown(), 1);
    assert!(p.read.notice.unwrap().contains("no sprints"));
}

#[test]
fn every_state_without_data_shows_no_board_and_never_an_empty_one() {
    let mut d = data(&["1"], &[], &[], Vec::new());
    d.raw.board.as_mut().unwrap().has_data = false;
    d.raw.board.as_mut().unwrap().synced_at = None;
    let p = plan(&d, &planning_query());
    assert_eq!(p.read.screen.kind, ScreenKind::NeverSynced);
    assert!(p.read.items.is_empty());
    d.raw.board.as_mut().unwrap().problem = Some("no_sprints".to_owned());
    assert_eq!(
        plan(&d, &planning_query()).read.screen.kind,
        ScreenKind::NoSprints
    );
    d.raw.found = false;
    d.raw.board = None;
    assert_eq!(
        plan(&d, &planning_query()).read.screen.kind,
        ScreenKind::NotFound
    );
}

#[test]
fn no_text_of_a_read_holds_a_token_an_email_or_a_url() {
    let mut a = issue("1", IssueSource::Synced, "1", "new");
    a.assignee_name = Some("Ada".to_owned());
    a.assignee_account_id = Some("acc-9".to_owned());
    let d = data(&["1"], &[], &[], vec![a]);
    let p = plan(&d, &planning_query());
    let text = format!("{:?}", p.read);
    for bad in ["@", "token", "http", "Bearer"] {
        assert!(!text.contains(bad), "{bad} in {text}");
    }
}

fn open_changes() -> crate::overlay::Overlay {
    use crate::overlay::{AssigneeOver, Overlay, StatusOver};
    let mut table = Overlay::default();
    table.status.insert(
        "1".to_owned(),
        StatusOver {
            id: None,
            name: Some("Status 3".to_owned()),
            category: Some("done".to_owned()),
            label: "pending",
        },
    );
    table.assignee.insert(
        "1".to_owned(),
        AssigneeOver {
            account: Some("acc-2".to_owned()),
            name: Some("Bo".to_owned()),
            label: "unclear",
        },
    );
    table
}

#[test]
fn a_card_with_a_pending_status_says_so_and_stays_in_its_lane() {
    let d = data(
        &["1", "2"],
        &[],
        &[],
        vec![
            issue("1", IssueSource::Synced, "1", "new"),
            issue("2", IssueSource::Synced, "1", "new"),
        ],
    );
    let mut with = d.clone();
    with.overlay = Some(open_changes());
    let before = sprint::build(&d, &sprint_query(), &times(0), &shown(), 1);
    let after = sprint::build(&with, &sprint_query(), &times(0), &shown(), 1);
    // Lanes, counts, limit warnings and the header come from synced values: nothing moved.
    for (a, b) in before.read.lanes.iter().zip(&after.read.lanes) {
        assert_eq!(a.cards, b.cards);
        assert_eq!(a.count_text, b.count_text);
        assert_eq!(a.warning, b.warning);
    }
    assert_eq!(before.read.header, after.read.header);
    let card = after.card("1", after.day).expect("card");
    assert_eq!(card.status, "Status 3 (pending)");
    assert_eq!(card.assignee, "Bo (unclear)");
    assert!(card.name.contains("Status: Status 3 (pending)"));
    let other = after.card("2", after.day).expect("card");
    assert_eq!(
        other.status, "Status 1",
        "an issue with no change is untouched"
    );
    assert_eq!(card.lane, before.card("1", before.day).expect("card").lane);
}

#[test]
fn a_planning_row_says_pending_and_the_assignee_filter_agrees_with_the_cards() {
    let mut a = issue("1", IssueSource::Synced, "1", "new");
    a.assignee_account_id = Some("acc-1".to_owned());
    a.assignee_name = Some("Ada".to_owned());
    let mut d = data(
        &["1", "2"],
        &[],
        &[],
        vec![a, issue("2", IssueSource::Synced, "1", "new")],
    );
    d.overlay = Some(open_changes());
    let p = plan(&d, &planning_query());
    assert_eq!(row(&p, "sprint:1/1").status, "Status 3 (pending)");
    // The filter by the NEW person finds the row. The old person finds nothing.
    let mut query = planning_query();
    query.filters.assignees = vec!["user:acc-2".to_owned()];
    let found = plan(&d, &query);
    assert!(found.read.items.iter().any(|id| id == "sprint:1/1"));
    assert!(!found.read.items.iter().any(|id| id == "sprint:1/2"));
    query.filters.assignees = vec!["user:acc-1".to_owned()];
    let old = plan(&d, &query);
    assert!(!old.read.items.iter().any(|id| id == "sprint:1/1"));
}

mod hidden;
mod lane_people;
mod people;
