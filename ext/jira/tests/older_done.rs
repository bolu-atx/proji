//! Older done work in the epic progress (story 7.9): what is saved, what counts, and when the progress
//! says that some of it is missing. Data is made up. No network.

mod common;

use jira::agile::days::Times;
use jira::agile_view::planning;
use jira::agile_view::wire::{BoardEpic, PlanningQuery};
use jira::boards::issues::Estimate;
use jira::issue::Issue;
use jira::store::Store;
use jira::store::boards::older::{OlderDone, OlderSave, save_older};
use jira::store::boards::view::read_view;
use jira::sync::clock::{Shown, fixed_zone};
use jira::views::filter::Filters;
use serde_json::json;

use common::batch::*;
use common::board_data::*;

const MISSING: &str = "Older done work not counted";

fn make(id: &str, level: i32, parent: Option<(&str, i32)>, category: &str) -> Issue {
    let mut issue = json_issue(id, &format!("APP-{id}"));
    issue["fields"]["issuetype"]["hierarchyLevel"] = json!(level);
    issue["fields"]["status"] =
        json!({"id": category, "name": category, "statusCategory": {"key": category}});
    if let Some((parent, level)) = parent {
        issue["fields"]["parent"] = json!({"id": parent, "key": format!("APP-{parent}"),
            "fields": {"summary": "Parent", "issuetype": {"id": "1", "name": "Type", "hierarchyLevel": level}}});
    }
    parse(&issue, None)
}

/// Epic 100 has the open issues 1 and 2 on board 1, and nothing else is saved.
fn scene() -> (tempfile::TempDir, Store) {
    let (dir, store) = store();
    let epic = Some(("100", 1));
    let issues = vec![
        make("100", 1, None, "new"),
        make("1", 0, epic, "new"),
        make("2", 0, epic, "new"),
    ];
    let members = issues.iter().skip(1).cloned();
    let members = members.map(|issue| entry(issue, Estimate::Null)).collect();
    commit(&store, &batch(T1, issues));
    list_boards(&store, vec![scrum(1), scrum(2)]);
    put(&store, &data(1, Some(FIELD), Vec::new(), members, T2));
    (dir, store)
}

fn old(id: &str, parent: &str, level: i32) -> OlderDone {
    OlderDone {
        id: id.to_owned(),
        parent: parent.to_owned(),
        level: Some(level),
        category: Some("done".to_owned()),
    }
}

fn older(issues: Vec<OlderDone>) -> OlderSave {
    OlderSave {
        account_id: "acc-1".to_owned(),
        board: 1,
        epics: vec!["100".to_owned()],
        // Everything that can have older work below it in these tests.
        parents: ["100", "1", "2", "3", "4"].map(str::to_owned).to_vec(),
        issues,
    }
}

fn save(store: &Store, input: &OlderSave) -> bool {
    let saved = save_older(store, input, &mut |_| Ok(())).unwrap();
    saved.is_some_and(|saved| saved.changed)
}

fn set(store: &Store, sql: &str) {
    let write = |tx: &rusqlite::Transaction<'_>| tx.execute_batch(sql).map_err(Into::into);
    store.write(write).unwrap();
}

fn query() -> PlanningQuery {
    PlanningQuery {
        board: 1,
        filters: Filters::default(),
        collapsed: Vec::new(),
        by_person: false,
        hide_issues: false,
        hide_epics: false,
        selected: None,
        selected_index: None,
    }
}

fn epic(store: &Store) -> BoardEpic {
    let now = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_800_000_000);
    let zone = || fixed_zone(0);
    let times = Times { now, zone: zone() };
    let shown = Shown {
        now,
        mono: std::time::Duration::ZERO,
        zone: zone(),
    };
    let prepared = planning::prepare(store, &query(), &times, &shown, 1).unwrap();
    // Only the progress uses these issues.
    assert_eq!(prepared.read.count_text, "2 issues");
    let mut epics = prepared.read.epics.iter();
    epics.find(|one| one.id == "epic:100").unwrap().clone()
}

/// The number, and the line below it if there is one.
fn text(store: &Store) -> String {
    let epic = epic(store);
    match epic.note {
        Some(note) => format!("{}, {note}", epic.progress_text),
        None => epic.progress_text,
    }
}

#[test]
fn older_done_issues_and_their_subtasks_count_only_in_the_progress() {
    let (_dir, store) = scene();
    let before = epic(&store);
    assert_eq!(before.progress_text, "0/2", "the number stays short");
    assert_eq!(before.note.as_deref(), Some(MISSING));
    assert!(before.name.contains(MISSING), "{}", before.name);
    let issues = n(&store, "SELECT count(*) FROM issues");
    let all = vec![
        old("3", "100", 0),
        old("4", "3", -1), // below an older issue
        old("5", "1", -1), // below an issue that is open
        old("9", "77", 0), // below something else
    ];
    assert!(save(&store, &older(all.clone())));
    let after = epic(&store);
    assert_eq!((after.progress_text.as_str(), after.percent), ("3/5", 60));
    assert!(!after.name.contains(MISSING));
    assert_eq!(n(&store, "SELECT count(*) FROM issues"), issues);
    assert!(read_view(&store, 1).unwrap().below.is_empty());
    // The same set again changes nothing on screen.
    assert!(!save(&store, &older(all)));
}

#[test]
fn a_new_set_replaces_the_old_one_also_with_nothing() {
    let (_dir, store) = scene();
    save(&store, &older(vec![old("3", "100", 0), old("4", "3", -1)]));
    assert!(save(&store, &older(vec![old("4", "100", 0)])));
    assert_eq!(text(&store), "1/3");
    assert!(save(&store, &older(Vec::new())));
    assert_eq!(text(&store), "0/2");
}

#[test]
fn a_normal_copy_wins_and_no_issue_counts_twice() {
    let (_dir, store) = scene();
    // Issue 3 was reopened, and a delta saved it. Issue 1 is on the board.
    save(&store, &older(vec![old("3", "100", 0), old("1", "100", 0)]));
    assert_eq!(text(&store), "1/3");
    let mut issues = vec![make("100", 1, None, "new")];
    issues.extend(["1", "2", "3"].map(|id| make(id, 0, Some(("100", 1)), "new")));
    commit(&store, &batch(T1, issues));
    assert_eq!(text(&store), "0/3");
    // It moved to another epic: the old parent does not count it.
    set(&store, "UPDATE issues SET parent_id = '200' WHERE id = '3'");
    assert_eq!(text(&store), "0/2");
    // Saved only as a parent, it still counts, with the status of that newer copy.
    set(
        &store,
        "UPDATE issues SET parent_id = '100', is_context = 1 WHERE id = '3'",
    );
    assert_eq!(text(&store), "0/3");
    set(
        &store,
        "UPDATE issues SET status_category = 'done' WHERE id = '3'",
    );
    assert_eq!(text(&store), "1/3");
}

#[test]
fn the_progress_says_what_is_missing_when_the_set_does_not_meet_the_sync() {
    let (_dir, store) = scene();
    set(
        &store,
        "UPDATE sync_state SET last_started_at = '2027-01-15T10:00:00Z', full_projects = '[\"APP\"]'",
    );
    save(&store, &older(vec![old("3", "100", 0)]));
    assert_eq!(text(&store), "1/3");
    let missing = format!("1/3, {MISSING}");
    for (sql, expected) in [
        // Up to a day later, the overlap of the two searches fills the gap.
        ("last_started_at = '2027-01-16T10:00:00Z'", "1/3"),
        ("last_started_at = '2027-01-16T10:00:01Z'", missing.as_str()),
        ("last_started_at = '2027-01-15T10:00:00Z'", "1/3"),
        ("full_projects = '[\"APP\",\"OPS\"]'", missing.as_str()),
        (
            "full_projects = '[\"APP\",\"closed_issue_days=30\"]'",
            missing.as_str(),
        ),
        ("full_projects = NULL", missing.as_str()),
        ("full_projects = '[\"APP\"]'", "1/3"),
    ] {
        set(&store, &format!("UPDATE sync_state SET {sql}"));
        assert_eq!(text(&store), expected, "{sql}");
    }
    // A complete read of another epic says nothing about this one.
    let mut other = older(vec![old("3", "100", 0)]);
    other.epics = vec!["200".to_owned()];
    save(&store, &other);
    assert_eq!(text(&store), missing);
}

#[test]
fn a_set_belongs_to_one_board_and_goes_with_it() {
    let (_dir, store) = scene();
    let mut two = older(vec![old("3", "100", 0)]);
    two.board = 2;
    save(&store, &two);
    assert_eq!(text(&store), format!("0/2, {MISSING}"));
    two.board = 99;
    let gone = save_older(&store, &two, &mut |_| Ok(())).unwrap();
    assert!(gone.is_none(), "there is no such board");
    // Jira stopped listing board 2, long ago.
    let mut list = listing("acc-1", T2, vec![listed("APP", vec![scrum(1)])]);
    jira::store::boards::list::save_list(&store, &list, &mut |_| Ok(())).unwrap();
    list.now = "2027-03-01T10:00:00Z".to_owned();
    list.delete_before = "2027-02-28T10:00:00Z".to_owned();
    jira::store::boards::list::save_list(&store, &list, &mut |_| Ok(())).unwrap();
    assert_eq!(n(&store, "SELECT count(*) FROM boards WHERE id = 2"), 0);
    for table in [
        "board_older_done",
        "board_older_reads",
        "board_older_parents",
    ] {
        let sql = format!("SELECT count(*) FROM {table}");
        assert_eq!(n(&store, &sql), 0, "{table}");
    }
}

#[test]
fn a_save_that_fails_or_is_for_another_account_changes_nothing() {
    let (_dir, store) = scene();
    save(&store, &older(vec![old("3", "100", 0)]));
    let failed = save_older(&store, &older(Vec::new()), &mut |_| {
        Err(jira::store::StoreError::Cancelled)
    });
    assert!(failed.is_err());
    let mut other = older(Vec::new());
    other.account_id = "acc-2".to_owned();
    assert!(save_older(&store, &other, &mut |_| Ok(())).is_err());
    assert_eq!(text(&store), "1/3");
}

#[test]
fn an_existing_issue_that_was_not_searched_makes_the_progress_say_so_and_a_new_one_does_not() {
    let (_dir, store) = scene();
    set(
        &store,
        "UPDATE sync_state SET last_started_at = '2027-01-15T10:00:00Z', full_projects = '[\"APP\"]'",
    );
    save(&store, &older(vec![old("3", "100", 0)]));
    assert_eq!(text(&store), "1/3");
    let add = |id: &str, created: &str, level: i32| {
        set(
            &store,
            &format!(
                "INSERT INTO issues (id, key, project_id, project_key, status_category, type_level,
                     parent_id, created, fetched_at)
                 VALUES ('{id}', 'APP-{id}', '1', 'APP', 'new', {level}, '100', {created}, '2027-01-15T10:00:00Z')"
            ),
        );
    };
    // Made after the read: it cannot have work below it that became done long ago.
    add("20", "'2027-01-15T10:00:01Z'", 0);
    assert_eq!(text(&store), "1/4");
    // An epic below the epic has a progress of its own.
    add("21", "'2026-01-01T10:00:00Z'", 1);
    assert_eq!(text(&store), "1/4");
    // It was somewhere else at the read, and its older subtasks were not searched.
    add("22", "'2026-01-01T10:00:00Z'", 0);
    assert_eq!(text(&store), format!("1/5, {MISSING}"));
    set(&store, "DELETE FROM issues WHERE id = '22'");
    for created in ["NULL", "'not a time'"] {
        add("23", created, 0);
        assert_eq!(text(&store), format!("1/5, {MISSING}"), "{created}");
        set(&store, "DELETE FROM issues WHERE id = '23'");
    }
    add("23", "NULL", 0);
    // A read that asked about it is enough.
    let mut asked = older(vec![old("3", "100", 0)]);
    asked.parents.push("23".to_owned());
    save(&store, &asked);
    assert_eq!(text(&store), "1/5");
}

#[test]
fn a_clock_that_was_set_back_makes_no_old_set_complete() {
    let (_dir, store) = scene();
    let at = |time: &str| {
        let sql = "UPDATE sync_state SET full_projects = '[\"APP\"]', last_started_at";
        set(&store, &format!("{sql} = '{time}'"));
    };
    at("2027-03-15T10:00:00Z"); // two months ahead
    save(&store, &older(Vec::new()));
    assert_eq!(text(&store), "0/2");
    at("2027-01-15T10:00:00Z");
    assert_eq!(text(&store), format!("0/2, {MISSING}"));
    // The same set, the same day, but an earlier start: the note must go, so the screen must draw.
    at("2027-03-15T08:00:00Z");
    assert_eq!(text(&store), format!("0/2, {MISSING}"));
    assert!(save(&store, &older(Vec::new())));
    assert_eq!(text(&store), "0/2");
    at("2027-03-15T09:00:00Z");
    assert!(
        !save(&store, &older(Vec::new())),
        "forward on the same day: nothing to draw"
    );
}

#[test]
fn the_parent_of_a_newer_copy_that_is_only_a_parent_wins() {
    let (_dir, store) = scene();
    save(&store, &older(vec![old("3", "100", 0)]));
    assert_eq!(text(&store), "1/3");
    // A later full sync saw 3 below epic 50, as the parent of an open subtask.
    set(
        &store,
        "INSERT INTO issues (id, key, status_category, type_level, parent_id, is_context, fetched_at)
         VALUES ('3', 'APP-3', 'done', 0, '50', 1, '2027-01-15T10:00:00Z')",
    );
    assert_eq!(text(&store), "0/2");
}

#[test]
fn an_epic_that_jira_does_not_show_is_not_asked_about() {
    let (_dir, store) = scene();
    set(&store, "UPDATE boards SET wanted = 1 WHERE id = 1");
    let roots = || jira::store::boards::older::wanted_roots(&store).unwrap();
    assert_eq!(roots()[0].1.epics, ["100"]);
    set(
        &store,
        "INSERT INTO parent_unavailable (parent_id, checked_at) VALUES ('100', '2027-01-15T10:00:00Z')",
    );
    assert!(roots()[0].1.epics.is_empty());
    assert!(roots()[0].1.children.is_empty());
}

#[test]
fn the_board_that_waits_the_longest_is_read_first() {
    let (_dir, store) = scene();
    put(&store, &data(2, Some(FIELD), Vec::new(), Vec::new(), T2));
    set(&store, "UPDATE boards SET wanted = 1");
    let order = || -> Vec<u64> {
        let roots = jira::store::boards::older::wanted_roots(&store).unwrap();
        roots.into_iter().map(|(board, _)| board).collect()
    };
    assert_eq!(order(), [1, 2], "none has a set");
    set(
        &store,
        "UPDATE sync_state SET last_started_at = '2027-01-15T10:00:00Z'",
    );
    save(&store, &older(Vec::new()));
    assert_eq!(order(), [2, 1]);
    // A board with no epics has nothing to wait for, but its read counts too.
    let mut two = older(Vec::new());
    (two.board, two.epics, two.parents) = (2, Vec::new(), Vec::new());
    set(
        &store,
        "UPDATE sync_state SET last_started_at = '2027-01-15T11:00:00Z'",
    );
    save(&store, &two);
    assert_eq!(order(), [1, 2]);
}
