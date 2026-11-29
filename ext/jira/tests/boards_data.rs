//! Boards in the store (story 7.1), part 2: the data of one board, estimates, order, the four-state
//! rules for board issues, failures and the revision rule. They run on a real store in a temporary
//! folder with data built by hand: no network. Written, not run.

mod common;

use jira::boards::SprintState;
use jira::boards::issues::Estimate;
use jira::store::boards::data::{DataSaved, Note, note_failure, save_data};
use jira::store::boards::list::{Wanted, save_list, set_wanted};
use jira::store::boards::read::{self, IssueSource};
use jira::store::{Store, StoreError};
use serde_json::json;

use common::assert_clean;
use common::batch::*;
use common::board_data::*;

fn hook() -> impl FnMut(jira::store::boards::BoardStep) -> Result<(), StoreError> {
    |_| Ok(())
}

// ---- the data of one board ---------------------------------------------------------------------

#[test]
fn board_data_is_saved_with_columns_sprints_order_and_the_age_of_the_data() {
    let (_dir, store) = store();
    list_boards(&store, vec![scrum(1)]);
    let mut input = data(
        1,
        Some(FIELD),
        vec![plain("901", "BRD-1"), plain("902", "BRD-2")],
        vec![plain("903", "BRD-3")],
        T1,
    );
    input.closed = vec![
        sprint(5, SprintState::Closed),
        sprint(4, SprintState::Closed),
    ];
    input.closed_more = true;
    input
        .lists
        .insert(1, list(Some(5), vec![plain("902", "BRD-2")]));
    assert!(put(&store, &input).changed);
    let raw = read::read_board(&store, 1).unwrap();
    let board = raw.board.clone().unwrap();
    assert_eq!(
        (board.state, board.synced_at.as_deref(), board.has_data),
        (jira::store::boards::BoardState::Ready, Some(T1), true)
    );
    assert_eq!(raw.estimation_kind.as_deref(), Some("field"));
    assert_eq!(raw.estimation_field_id.as_deref(), Some(FIELD));
    assert_eq!(raw.ranking_field_id, Some(10019));
    assert!(raw.closed_more);
    // Columns keep their order, a column with no statuses is kept, a column keeps its limits.
    let names: Vec<_> = raw.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["To Do", "Review", "Done"]);
    assert!(raw.columns[1].status_ids.is_empty());
    assert_eq!((raw.columns[1].min, raw.columns[1].max), (Some(1), Some(3)));
    assert_eq!(raw.columns[2].status_ids, ["10002", "10003"]);
    // Sprints: the open one, then the closed ones as given.
    let ids: Vec<_> = raw
        .sprints
        .iter()
        .map(|s| (s.id, s.state.as_str()))
        .collect();
    assert_eq!(ids, [(7, "active"), (5, "closed"), (4, "closed")]);
    // Order is per list.
    let lists: Vec<(Option<u32>, Vec<&str>)> = raw
        .lists
        .iter()
        .map(|l| {
            (
                l.sprint_id,
                l.members.iter().map(|m| m.issue_id.as_str()).collect(),
            )
        })
        .collect();
    assert_eq!(
        lists,
        [
            (Some(7), vec!["901", "902"]),
            (Some(5), vec!["902"]),
            (None, vec!["903"])
        ]
    );
    // Every issue is a board issue, and each is saved once.
    assert_eq!(n(&store, "SELECT count(*) FROM board_issues"), 3);
    assert!(
        raw.issues
            .iter()
            .all(|i| i.source == IssueSource::Board && i.member)
    );
}

#[test]
fn an_issue_on_two_boards_keeps_its_own_order_and_estimate_on_each() {
    let (_dir, store) = store();
    list_boards(&store, vec![scrum(1), scrum(2)]);
    let on = |estimate: f64| entry(board_issue("901", "BRD-1"), Estimate::Value(estimate));
    let other = |id: &str, key: &str| entry(board_issue(id, key), Estimate::Null);
    put(
        &store,
        &data(
            1,
            Some(FIELD),
            vec![on(3.0), other("902", "BRD-2")],
            vec![],
            T1,
        ),
    );
    put(
        &store,
        &data(
            2,
            Some("customfield_10077"),
            vec![other("902", "BRD-2"), on(8.0)],
            vec![],
            T1,
        ),
    );
    assert_eq!(
        n(&store, "SELECT count(*) FROM board_issues WHERE id = '901'"),
        1
    );
    assert_eq!(
        texts(
            &store,
            "SELECT board_id || ':' || group_concat(issue_id, ',') FROM
               (SELECT * FROM board_members ORDER BY board_id, position) GROUP BY board_id"
        ),
        ["1:901,902", "2:902,901"]
    );
    assert_eq!(
        texts(
            &store,
            "SELECT board_id || ':' || state || ':' || CAST(COALESCE(value, -1) AS TEXT)
             FROM board_estimates WHERE issue_id = '901' ORDER BY board_id"
        ),
        ["1:value:3.0", "2:value:8.0"]
    );
}

#[test]
fn every_estimate_state_is_kept_and_zero_is_not_none() {
    let (_dir, store) = store();
    list_boards(&store, vec![scrum(1), scrum(2)]);
    let with =
        |id: &str, estimate: Estimate| entry(board_issue(id, &format!("BRD-{id}")), estimate);
    let issues = vec![
        with("1", Estimate::Absent),
        with("2", Estimate::Null),
        with("3", Estimate::Value(0.0)),
        with("4", Estimate::Value(5.5)),
        with("5", Estimate::Invalid),
    ];
    put(&store, &data(1, Some(FIELD), issues.clone(), vec![], T1));
    assert_eq!(
        texts(
            &store,
            "SELECT issue_id || ':' || state || ':' || COALESCE(CAST(value AS TEXT), '-')
             FROM board_estimates WHERE board_id = 1 ORDER BY issue_id"
        ),
        [
            "1:unknown:-",
            "2:none:-",
            "3:value:0.0",
            "4:value:5.5",
            "5:invalid:-"
        ]
    );
    // Through the read: the raw state and number.
    let raw = read::read_board(&store, 1).unwrap();
    let got: Vec<_> = raw.lists[0]
        .members
        .iter()
        .map(|m| (m.estimate_state, m.estimate))
        .collect();
    use read::EstimateState as E;
    assert_eq!(
        got,
        [
            (E::Unknown, None),
            (E::None, None),
            (E::Value, Some(0.0)),
            (E::Value, Some(5.5)),
            (E::Invalid, None)
        ]
    );
    // A board that counts issues or has no estimate saves no estimate at all.
    put(&store, &data(2, None, issues, vec![], T1));
    assert_eq!(
        n(
            &store,
            "SELECT count(*) FROM board_estimates WHERE board_id = 2"
        ),
        0
    );
}

#[test]
fn a_save_that_fails_at_any_step_changes_nothing() {
    let (_dir, store) = store();
    list_boards(&store, vec![scrum(1)]);
    put(
        &store,
        &data(1, Some(FIELD), vec![plain("901", "BRD-1")], vec![], T1),
    );
    let before = dump(&store);
    let changed = data(
        1,
        Some(FIELD),
        vec![plain("902", "BRD-2"), plain("903", "BRD-3")],
        vec![plain("904", "BRD-4")],
        T2,
    );
    for step in DATA_STEPS_ALL {
        let error = save_data(&store, &changed, &mut failing_at(step)).unwrap_err();
        assert!(matches!(error, StoreError::Injected(_)), "{step:?}");
        assert_eq!(dump(&store), before, "{step:?}");
    }
    // The same list save, at each of its steps.
    let new_list = listing("acc-1", T2, vec![listed("APP", vec![scrum(1), scrum(2)])]);
    for step in LIST_STEPS_ALL {
        assert!(
            save_list(&store, &new_list, &mut failing_at(step)).is_err(),
            "{step:?}"
        );
        assert_eq!(dump(&store), before, "{step:?}");
    }
    // Stopped (the app quits) is the same.
    let stopped = save_data(&store, &changed, &mut |_| Err(StoreError::Cancelled)).unwrap_err();
    assert_eq!(stopped, StoreError::Cancelled);
    assert_eq!(dump(&store), before);
    // And then it works.
    put(&store, &changed);
    assert_ne!(dump(&store), before);
}

#[test]
fn another_account_is_refused_by_every_board_write() {
    let (_dir, store) = store();
    list_boards(&store, vec![scrum(1)]);
    put(
        &store,
        &data(1, None, vec![plain("901", "BRD-1")], vec![], T1),
    );
    let before = dump(&store);
    let mut other = data(1, None, vec![plain("902", "BRD-2")], vec![], T2);
    other.account_id = "acc-OTHER".to_owned();
    assert_eq!(
        save_data(&store, &other, &mut hook()).unwrap_err(),
        StoreError::AccountMismatch
    );
    assert_eq!(
        save_list(
            &store,
            &listing("acc-OTHER", T2, vec![listed("APP", vec![])]),
            &mut hook()
        )
        .unwrap_err(),
        StoreError::AccountMismatch
    );
    assert_eq!(
        note_failure(&store, "acc-OTHER", 1, T2, &Note::NotAvailable).unwrap_err(),
        StoreError::AccountMismatch
    );
    assert_eq!(dump(&store), before);
}

#[test]
fn a_board_that_is_not_saved_is_not_filled_from_a_late_read() {
    let (_dir, store) = store();
    let saved = save_data(
        &store,
        &data(5, None, vec![plain("901", "BRD-1")], vec![], T1),
        &mut hook(),
    );
    assert_eq!(saved.unwrap(), DataSaved::BoardMissing);
    assert_eq!(n(&store, "SELECT count(*) FROM board_issues"), 0);
}

// ---- board issues: the four-state rules and old data ------------------------------------------

#[test]
fn old_data_never_replaces_new_data_and_a_synced_issue_is_never_touched() {
    let (_dir, store) = store();
    list_boards(&store, vec![scrum(1)]);
    // A normal issue that the issue sync owns.
    let mut synced = batch(T1, vec![issue("1", "APP-1")]);
    synced.issues.push(issue("2", "APP-2"));
    commit(&store, &synced);
    let issues_before = texts(
        &store,
        "SELECT id || '|' || key || '|' || COALESCE(summary,'') || '|' || is_context || '|' || COALESCE(updated,'') FROM issues ORDER BY id",
    );
    // A board list names it with other data, and a board issue with a newer copy first.
    let newer = with(board_json("901", "BRD-1"), "summary", json!("New"));
    let older = with(
        with(board_json("901", "BRD-1"), "summary", json!("Old")),
        "updated",
        json!("2026-12-31T10:00:00.000+0000"),
    );
    let mut copy = with(json_issue("1", "APP-1"), "summary", json!("Board copy"));
    copy["fields"]["updated"] = json!("2027-03-01T10:00:00.000+0000");
    let as_entry = |value: &serde_json::Value| entry(parse(value, None), Estimate::Absent);
    put(
        &store,
        &data(1, None, vec![as_entry(&newer), as_entry(&copy)], vec![], T1),
    );
    put(
        &store,
        &data(1, None, vec![as_entry(&older), as_entry(&copy)], vec![], T2),
    );
    assert_eq!(
        texts(&store, "SELECT summary FROM board_issues WHERE id = '901'"),
        ["New"],
        "an older copy does not replace a newer one"
    );
    assert_eq!(
        texts(
            &store,
            "SELECT id || '|' || key || '|' || COALESCE(summary,'') || '|' || is_context || '|' || COALESCE(updated,'') FROM issues ORDER BY id",
        ),
        issues_before,
        "the issue sync owns its issues: a board list changes none of their fields"
    );
    assert_eq!(
        n(
            &store,
            "SELECT count(*) FROM board_issues WHERE id IN ('1', '2')"
        ),
        0,
        "a normal issue never becomes a board issue because of a board save"
    );
    assert_eq!(
        n(
            &store,
            "SELECT count(*) FROM board_members WHERE issue_id = '1'"
        ),
        1
    );
}

#[test]
fn dates_that_a_board_list_does_not_send_stay_unknown() {
    let (_dir, store) = store();
    list_boards(&store, vec![scrum(1)]);
    let due = |value: Option<serde_json::Value>| {
        let mut json = board_json("901", "BRD-1");
        match value {
            Some(value) => json["fields"]["duedate"] = value,
            None => {
                json["fields"].as_object_mut().unwrap().remove("duedate");
            }
        }
        entry(parse(&json, None), Estimate::Absent)
    };
    let due_of = |store: &Store| {
        texts(
            store,
            "SELECT COALESCE(due_date, 'none') || '/' || COALESCE(start_date, 'none') FROM board_issues",
        )
    };
    put(
        &store,
        &data(1, None, vec![due(Some(json!("2027-02-01")))], vec![], T1),
    );
    assert_eq!(
        due_of(&store),
        ["2027-02-01/none"],
        "no start date: the list has no start field"
    );
    put(&store, &data(1, None, vec![due(None)], vec![], T2));
    assert_eq!(
        due_of(&store),
        ["2027-02-01/none"],
        "an absent date is unknown: kept"
    );
    put(
        &store,
        &data(1, None, vec![due(Some(json!(null)))], vec![], T2),
    );
    assert_eq!(
        due_of(&store),
        ["none/none"],
        "a null date is empty: cleared"
    );
}

#[test]
fn a_parent_that_a_child_names_is_saved_as_a_partial_board_issue_until_it_is_on_a_list() {
    let (_dir, store) = store();
    list_boards(&store, vec![scrum(1)]);
    let mut child = board_json("902", "BRD-2");
    child["fields"]["parent"] = json!({"id": "900", "key": "BRD-0", "fields": {
        "summary": "The epic",
        "status": {"id": "10001", "name": "In Progress", "statusCategory": {"key": "indeterminate"}},
        "issuetype": {"id": "10000", "name": "Epic", "hierarchyLevel": 1, "subtask": false}}});
    let child = entry(parse(&child, None), Estimate::Absent);
    put(&store, &data(1, None, vec![child.clone()], vec![], T1));
    assert_eq!(
        texts(
            &store,
            "SELECT id || '|' || key || '|' || summary || '|' || type_level || '|' || partial || '|' || COALESCE(parent_id, '-') FROM board_issues WHERE id = '900'"
        ),
        ["900|BRD-0|The epic|1|1|-"]
    );
    let raw = read::read_board(&store, 1).unwrap();
    let epic = raw.issues.iter().find(|i| i.id == "900").unwrap();
    assert!((epic.partial, epic.member, epic.source) == (true, false, IssueSource::Board));
    assert_eq!(
        raw.issues
            .iter()
            .find(|i| i.id == "902")
            .unwrap()
            .parent_id
            .as_deref(),
        Some("900")
    );
    // The epic is on a list later: a full row replaces the partial one.
    put(
        &store,
        &data(1, None, vec![child, plain("900", "BRD-0")], vec![], T2),
    );
    assert_eq!(
        n(&store, "SELECT partial FROM board_issues WHERE id = '900'"),
        0
    );
}

#[test]
fn board_issues_that_no_board_needs_go_in_a_board_save() {
    let (_dir, store) = store();
    list_boards(&store, vec![scrum(1)]);
    let mut child = board_json("902", "BRD-2");
    child["fields"]["parent"] = json!({"id": "900", "key": "BRD-0", "fields": {"summary": "E"}});
    let child = entry(parse(&child, None), Estimate::Absent);
    put(
        &store,
        &data(1, None, vec![plain("901", "BRD-1"), child], vec![], T1),
    );
    assert_eq!(
        texts(&store, "SELECT id FROM board_issues ORDER BY id"),
        ["900", "901", "902"]
    );
    // 902 and its parent leave the lists: both go. 901 stays.
    put(
        &store,
        &data(1, None, vec![plain("901", "BRD-1")], vec![], T2),
    );
    assert_eq!(
        texts(&store, "SELECT id FROM board_issues ORDER BY id"),
        ["901"]
    );
}

#[test]
fn the_links_of_a_board_issue_are_kept_apart_from_the_links_of_the_other_views() {
    let (_dir, store) = store();
    list_boards(&store, vec![scrum(1)]);
    let with_links = |links: Vec<serde_json::Value>| {
        let mut json = board_json("901", "BRD-1");
        json["fields"]["issuelinks"] = json!(links);
        entry(parse(&json, None), Estimate::Absent)
    };
    let link_ids = |store: &Store| texts(store, "SELECT link_id FROM board_links ORDER BY link_id");
    put(
        &store,
        &data(
            1,
            None,
            vec![with_links(vec![
                out_link("l1", "7", "APP-7"),
                in_link("l2", "8", "APP-8"),
            ])],
            vec![],
            T1,
        ),
    );
    assert_eq!(link_ids(&store), ["l1", "l2"]);
    assert_eq!(
        n(&store, "SELECT count(*) FROM links"),
        0,
        "`links` is for the synced issues"
    );
    assert_eq!(n(&store, "SELECT count(*) FROM link_targets"), 0);
    // A complete list replaces the saved one.
    put(
        &store,
        &data(
            1,
            None,
            vec![with_links(vec![in_link("l2", "8", "APP-8")])],
            vec![],
            T2,
        ),
    );
    assert_eq!(link_ids(&store), ["l2"]);
    // A list with an entry that cannot be read only adds: nothing is removed because of it.
    let broken = with_links(vec![out_link("l3", "9", "APP-9"), json!({"id": "bad"})]);
    put(&store, &data(1, None, vec![broken], vec![], T2));
    assert_eq!(link_ids(&store), ["l2", "l3"]);
    // `issuelinks` absent is unknown: nothing changes.
    let mut absent = board_json("901", "BRD-1");
    absent["fields"]
        .as_object_mut()
        .unwrap()
        .remove("issuelinks");
    put(
        &store,
        &data(
            1,
            None,
            vec![entry(parse(&absent, None), Estimate::Absent)],
            vec![],
            T2,
        ),
    );
    assert_eq!(link_ids(&store), ["l2", "l3"]);
    // The raw read gives the member's links with the direction.
    let raw = read::read_board(&store, 1).unwrap();
    assert_eq!(
        raw.links
            .iter()
            .map(|l| (l.link_id.as_str(), l.outgoing))
            .collect::<Vec<_>>(),
        [("l2", false), ("l3", true)]
    );
}

#[test]
fn status_ids_columns_without_statuses_and_unmapped_statuses_are_saved_as_they_are() {
    let (_dir, store) = store();
    list_boards(&store, vec![scrum(1)]);
    let with_status = |id: &str, status: &str| {
        let mut json = board_json(id, &format!("BRD-{id}"));
        json["fields"]["status"] =
            json!({"id": status, "name": "S", "statusCategory": {"key": "new"}});
        entry(parse(&json, None), Estimate::Absent)
    };
    put(
        &store,
        &data(
            1,
            None,
            vec![
                with_status("1", "10000"),
                with_status("2", "10003"),
                with_status("3", "99999"),
            ],
            vec![],
            T1,
        ),
    );
    let raw = read::read_board(&store, 1).unwrap();
    let mapped: Vec<&str> = raw
        .columns
        .iter()
        .flat_map(|c| c.status_ids.iter().map(String::as_str))
        .collect();
    let ids: Vec<_> = raw
        .issues
        .iter()
        .map(|i| i.status_id.as_deref().unwrap())
        .collect();
    assert_eq!(ids, ["10000", "10003", "99999"]);
    assert!(mapped.contains(&"10000") && mapped.contains(&"10003") && !mapped.contains(&"99999"));
    // The status ID changes (a newer copy): the new one is saved. Another status with no ID: unknown.
    let mut moved = board_json("1", "BRD-1");
    moved["fields"]["status"] =
        json!({"id": "10002", "name": "Done", "statusCategory": {"key": "done"}});
    moved["fields"]["updated"] = json!("2027-02-02T10:00:00.000+0000");
    put(
        &store,
        &data(
            1,
            None,
            vec![entry(parse(&moved, None), Estimate::Absent)],
            vec![],
            T2,
        ),
    );
    assert_eq!(
        texts(&store, "SELECT status_id FROM board_issues WHERE id = '1'"),
        ["10002"]
    );
    let mut no_id = moved.clone();
    no_id["fields"]["status"] =
        json!({"name": "Another status", "statusCategory": {"key": "done"}});
    put(
        &store,
        &data(
            1,
            None,
            vec![entry(parse(&no_id, None), Estimate::Absent)],
            vec![],
            T2,
        ),
    );
    assert_eq!(
        texts(
            &store,
            "SELECT COALESCE(status_id, 'unknown') FROM board_issues WHERE id = '1'"
        ),
        ["unknown"],
        "another status with no ID never keeps the old ID: the card would be in the wrong column"
    );
}

// ---- the revision rule and no secrets ------------------------------------------------------------

#[test]
fn the_revision_moves_only_if_something_a_screen_shows_changed() {
    let (_dir, store) = store();
    let first = list_boards(&store, vec![scrum(1)]);
    assert!(first.changed);
    let same = list_boards(&store, vec![scrum(1)]);
    assert!(
        (same.changed, same.revision) == (false, first.revision),
        "the same list: no move"
    );
    let saved = put(
        &store,
        &data(
            1,
            Some(FIELD),
            vec![entry(board_issue("901", "BRD-1"), Estimate::Value(3.0))],
            vec![],
            T1,
        ),
    );
    assert!(saved.changed);
    // The same data read again, later: only the age moved. The revision stays.
    let again = put(
        &store,
        &data(
            1,
            Some(FIELD),
            vec![entry(board_issue("901", "BRD-1"), Estimate::Value(3.0))],
            vec![],
            T2,
        ),
    );
    assert!((again.changed, again.revision) == (false, saved.revision));
    assert_eq!(
        texts(&store, "SELECT synced_at FROM boards"),
        [T2],
        "but the age is saved"
    );
    // A changed estimate, order or column moves it.
    let moved = put(
        &store,
        &data(
            1,
            Some(FIELD),
            vec![entry(board_issue("901", "BRD-1"), Estimate::Value(5.0))],
            vec![],
            T2,
        ),
    );
    assert!(moved.changed && moved.revision == saved.revision + 1);
    // A failed try: the first one is news (the board shows a problem), the same one later is not.
    let first_note =
        note_failure(&store, "acc-1", 1, T2, &Note::Problem("offline".to_owned())).unwrap();
    assert!(first_note.changed);
    let second_note =
        note_failure(&store, "acc-1", 1, T9, &Note::Problem("offline".to_owned())).unwrap();
    assert!(!second_note.changed);
    // A good read clears the problem, which is news.
    let cleared = put(
        &store,
        &data(
            1,
            Some(FIELD),
            vec![entry(board_issue("901", "BRD-1"), Estimate::Value(5.0))],
            vec![],
            T9,
        ),
    );
    assert!(cleared.changed);
    assert_eq!(
        n(
            &store,
            "SELECT count(*) FROM boards WHERE problem IS NOT NULL"
        ),
        0
    );
    // The want of a board is a choice that screens show.
    assert!(matches!(set_wanted(&store, 1, true, 5).unwrap(), Wanted::Set(s) if s.changed));
    assert!(matches!(set_wanted(&store, 1, true, 5).unwrap(), Wanted::Set(s) if !s.changed));
}

#[test]
fn a_failed_try_keeps_the_data_and_its_age_and_403_or_404_change_the_state() {
    let (_dir, store) = store();
    list_boards(&store, vec![scrum(1)]);
    put(
        &store,
        &data(1, None, vec![plain("901", "BRD-1")], vec![], T1),
    );
    note_failure(&store, "acc-1", 1, T2, &Note::Problem("status".to_owned())).unwrap();
    let summary = read::read_board(&store, 1).unwrap().board.unwrap();
    assert_eq!(summary.problem.as_deref(), Some("status"));
    assert_eq!(
        summary.synced_at.as_deref(),
        Some(T1),
        "the age of the data does not move"
    );
    for (note, expected) in [
        (
            Note::NotPermitted,
            jira::store::boards::BoardState::NotPermitted,
        ),
        (
            Note::NotAvailable,
            jira::store::boards::BoardState::NotAvailable,
        ),
    ] {
        note_failure(&store, "acc-1", 1, T9, &note).unwrap();
        let summary = read::read_board(&store, 1).unwrap().board.unwrap();
        assert_eq!(
            (summary.state, summary.synced_at.as_deref()),
            (expected, Some(T1))
        );
    }
    assert_eq!(
        n(&store, "SELECT count(*) FROM board_members"),
        1,
        "the data is kept"
    );
    assert_eq!(n(&store, "SELECT count(*) FROM board_issues"), 1);
    // A good read puts the board right.
    put(
        &store,
        &data(1, None, vec![plain("901", "BRD-1")], vec![], T9),
    );
    let summary = read::read_board(&store, 1).unwrap().board.unwrap();
    assert_eq!(summary.state, jira::store::boards::BoardState::Ready);
}

#[test]
fn no_token_and_no_email_is_saved_with_the_boards() {
    let (_dir, store) = store();
    list_boards(&store, vec![scrum(1)]);
    put(
        &store,
        &data(
            1,
            Some(FIELD),
            vec![plain("901", "BRD-1")],
            vec![plain("902", "BRD-2")],
            T1,
        ),
    );
    note_failure(&store, "acc-1", 1, T2, &Note::Problem("offline".to_owned())).unwrap();
    let text = dump(&store);
    assert_clean(&text);
    assert!(!text.contains(common::EMAIL), "the email is saved");
}
