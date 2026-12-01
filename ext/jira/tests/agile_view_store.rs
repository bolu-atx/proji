//! Planning and Sprint read ONE board in ONE transaction from a real store (stories 7.2 and 7.3), and change nothing that another
//! view shows. Data is made up. Written, not run.

mod common;

use jira::agile::days::Times;
use jira::agile_view::planning;
use jira::agile_view::sprint;
use jira::agile_view::wire::{PlanningQuery, ScreenKind, SprintQuery};
use jira::boards::issues::Estimate;
use jira::store::boards::view::read_view;
use jira::sync::clock::{Shown, fixed_zone};
use jira::views::filter::Filters;
use serde_json::json;

use common::batch::*;
use common::board_data::*;

fn times() -> Times {
    Times {
        now: std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_800_000_000),
        zone: fixed_zone(0),
    }
}

fn shown() -> Shown {
    Shown {
        now: std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_800_000_000),
        mono: std::time::Duration::ZERO,
        zone: fixed_zone(0),
    }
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

/// Issue 1 is a normal issue (open), issue 2 a normal issue that is blocked by the board-only issue 901 (open) through `links`, and
/// 902 is a board-only issue that is blocked by the normal issue 1 through `board_links`.
fn scene() -> (tempfile::TempDir, jira::store::Store) {
    let (dir, store) = store();
    let mut first = json_issue("1", "APP-1");
    first["fields"]["issuelinks"] = json!([out_link("L2", "902", "BRD-2")]);
    let mut second = json_issue("2", "APP-2");
    second["fields"]["issuelinks"] = json!([in_link("L1", "901", "BRD-1")]);
    let b = batch(T1, vec![parse(&first, None), parse(&second, None)]);
    commit(&store, &b);
    list_boards(&store, vec![scrum(1)]);
    let mut open = board_json("901", "BRD-1");
    open["fields"]["status"] = json!({"id": "1", "name": "Open", "statusCategory": {"key": "new"}});
    let mut blocked = board_json("902", "BRD-2");
    blocked["fields"]["issuelinks"] = json!([in_link("L2", "1", "APP-1")]);
    let issues = vec![
        entry(parse(&open, None), Estimate::Value(2.0)),
        entry(parse(&blocked, None), Estimate::Null),
    ];
    let mut save = data(1, Some(FIELD), issues, vec![plain("5", "BRD-5")], T2);
    save.lists[0]
        .issues
        .push(entry(issue("1", "APP-1"), Estimate::Value(1.0)));
    save.lists[0]
        .issues
        .push(entry(issue("2", "APP-2"), Estimate::Null));
    put(&store, &save);
    (dir, store)
}

#[test]
fn reading_a_board_writes_nothing_and_changes_no_other_view() {
    let (_dir, store) = scene();
    let revision = n(&store, "SELECT revision FROM sync_state");
    let (issues, board_issues, links) = (
        n(&store, "SELECT count(*) FROM issues"),
        n(&store, "SELECT count(*) FROM board_issues"),
        n(&store, "SELECT count(*) FROM links"),
    );
    let data = read_view(&store, 1).unwrap();
    assert!(data.raw.found);
    let _ = planning::build(&data, &query(), &times(), &shown(), 1);
    assert_eq!(n(&store, "SELECT revision FROM sync_state"), revision);
    assert_eq!(n(&store, "SELECT count(*) FROM issues"), issues);
    assert_eq!(n(&store, "SELECT count(*) FROM board_issues"), board_issues);
    assert_eq!(n(&store, "SELECT count(*) FROM links"), links);
}

#[test]
fn blockers_use_both_link_tables_and_the_saved_normal_copy() {
    let (_dir, store) = scene();
    let data = read_view(&store, 1).unwrap();
    let p = planning::build(&data, &query(), &times(), &shown(), 1);
    assert_eq!(p.read.screen.kind, ScreenKind::Ready);
    let id = |group: &str, issue: &str| format!("{group}/{issue}");
    let row = |issue: &str| {
        let item = p.item(&id("sprint:7", issue), p.day).unwrap();
        item.row.unwrap()
    };
    // 2 is blocked by 901, a board-only issue that is open (`links`, the other end from `board_issues`).
    assert!(row("2").blocked.is_some());
    // 902 is board-only and blocked by the normal issue 1, which is open (`board_links`).
    assert!(row("902").blocked.is_some());
    // 1 blocks 902 and is not blocked itself.
    assert!(row("1").blocked.is_none() && row("1").blocking.is_some());
}

#[test]
fn the_issue_sources_come_from_the_best_copy_and_a_board_only_issue_says_so() {
    let (_dir, store) = scene();
    let data = read_view(&store, 1).unwrap();
    let p = planning::build(&data, &query(), &times(), &shown(), 1);
    assert!(p.facts("902").unwrap().note.is_some(), "board only");
    assert!(p.facts("1").unwrap().note.is_none(), "a saved normal issue");
    assert!(p.facts("404").is_none(), "not saved at all");
}

#[test]
fn sprint_and_planning_read_the_same_board_and_a_missing_board_is_a_state() {
    let (_dir, store) = scene();
    let data = read_view(&store, 1).unwrap();
    let query = SprintQuery {
        board: 1,
        current: None,
        last_active: None,
        filters: Filters::default(),
        by_person: false,
        selected: None,
        selected_lane: None,
        selected_index: None,
    };
    let s = sprint::build(&data, &query, &times(), &shown(), 1);
    assert_eq!(s.read.sprint, Some(7));
    assert!(s.card("902", s.day).is_some());
    let missing = read_view(&store, 99).unwrap();
    assert_eq!(
        planning::build(
            &missing,
            &PlanningQuery {
                board: 99,
                ..self::query()
            },
            &times(),
            &shown(),
            2
        )
        .read
        .screen
        .kind,
        ScreenKind::NotFound
    );
}

#[test]
fn no_text_of_a_read_holds_a_token_an_email_or_a_url() {
    let (_dir, store) = scene();
    let data = read_view(&store, 1).unwrap();
    let p = planning::build(&data, &query(), &times(), &shown(), 1);
    let text = format!("{:?}", p.read);
    for bad in ["@", "token", "http", "Bearer", "acc-1"] {
        assert!(!text.contains(bad), "{bad} in the read");
    }
}

/// Story 7.6: the account of the last sync and the saved assignees decide the groups. The signed-in
/// person has the last name of the alphabet, so only their account makes them the first.
#[test]
fn planning_by_person_puts_the_account_of_the_last_sync_first() {
    let (_dir, store) = store();
    let person = |id: &str, key: &str, account: &str, name: &str| {
        let mut issue = json_issue(id, key);
        issue["fields"]["assignee"] = json!({"accountId": account, "displayName": name});
        parse(&issue, None)
    };
    let issues = vec![
        person("1", "APP-1", "acc-2", "Ada Example"),
        person("2", "APP-2", "acc-1", "Zoe Sample"),
    ];
    let members = issues.clone().into_iter();
    let members = members.map(|issue| entry(issue, Estimate::Null)).collect();
    commit(&store, &batch(T1, issues));
    list_boards(&store, vec![scrum(1)]);
    put(&store, &data(1, Some(FIELD), members, Vec::new(), T2));
    assert_eq!(
        read_view(&store, 1).unwrap().account_id.as_deref(),
        Some("acc-1")
    );
    let mut by_person = query();
    by_person.by_person = true;
    let prepared = planning::prepare(&store, &by_person, &times(), &shown(), 1).unwrap();
    let items = prepared.read.items.iter();
    let people: Vec<String> = items
        .filter_map(|id| prepared.item(id, prepared.day)?.person)
        .map(|person| person.title)
        .collect();
    assert_eq!(people, ["Zoe Sample", "Ada Example"]);
}

/// What a real site showed on 2026-11-30: Jira's backlog list leaves out the done issues, so the board lists only
/// the open ones, and every epic stayed at 0 of N. The issue sync has saved the done ones.
#[test]
fn epic_progress_counts_the_saved_issues_that_no_list_of_the_board_has() {
    let (_dir, store) = store();
    let make = |id: &str, level: i32, parent: Option<(&str, i32)>, category: &str| {
        let mut issue = json_issue(id, &format!("APP-{id}"));
        issue["fields"]["issuetype"]["hierarchyLevel"] = json!(level);
        issue["fields"]["status"] =
            json!({"id": category, "name": category, "statusCategory": {"key": category}});
        if let Some((parent, level)) = parent {
            issue["fields"]["parent"] = json!({"id": parent, "key": format!("APP-{parent}"),
                "fields": {"summary": "Parent", "issuetype": {"id": "1", "name": "Type", "hierarchyLevel": level}}});
        }
        parse(&issue, None)
    };
    let epic = Some(("100", 1));
    let open = vec![
        make("100", 1, None, "new"),
        make("1", 0, epic, "new"),
        make("2", 0, epic, "indeterminate"),
        make("3", -1, Some(("2", 0)), "new"),
    ];
    // On no list: a done child, a done subtask of an open child, and an epic below the epic with its own done child.
    let off = vec![
        make("4", 0, epic, "done"),
        make("5", -1, Some(("2", 0)), "done"),
        make("200", 1, epic, "done"),
        make("6", 0, Some(("200", 1)), "done"),
    ];
    let members = open.iter().cloned();
    let members = members.map(|issue| entry(issue, Estimate::Null)).collect();
    commit(&store, &batch(T1, [open, off].concat()));
    list_boards(&store, vec![scrum(1)]);
    put(&store, &data(1, Some(FIELD), Vec::new(), members, T2));

    let prepared = planning::prepare(&store, &query(), &times(), &shown(), 1).unwrap();
    let epics = &prepared.read.epics;
    let found = epics.iter().find(|one| one.id == "epic:100").unwrap();
    // No older done work was read (story 7.9), and the text says so.
    let text = "2/5, older done work not counted";
    assert_eq!((found.progress_text.as_str(), found.percent), (text, 40));
    assert!(epics.iter().all(|one| one.id != "epic:200"), "{epics:?}");
    // Only the progress counts them: the rows and the count of the board are as before.
    assert_eq!(prepared.read.count_text, "4 issues");
    let rows = prepared.read.items.iter().filter(|id| id.contains('/'));
    assert_eq!(rows.count(), 4);
}

/// The epic progress follows the rules of the epic on a row (`agile/epics.rs`) and of the Issues
/// list: an issue that is saved only as a parent does not count, but the ones below it do. Below an
/// issue with no level, or a parent that is not available, the epic is not known.
#[test]
fn epic_progress_counts_no_context_issue_and_nothing_whose_epic_is_not_known() {
    let (_dir, store) = store();
    let make = |id: &str, parent: &str| {
        let mut issue = json_issue(id, &format!("APP-{id}"));
        issue["fields"]["status"] =
            json!({"id": "4", "name": "Done", "statusCategory": {"key": "done"}});
        issue["fields"]["parent"] = json!({"id": parent, "key": format!("APP-{parent}")});
        parse(&issue, None)
    };
    let mut epic = json_issue("100", "APP-100");
    epic["fields"]["issuetype"]["hierarchyLevel"] = json!(1);
    let listed = make("1", "100");
    let issues = vec![
        parse(&epic, None),
        listed.clone(),
        make("2", "100"), // saved only as a parent
        make("3", "2"),   // below it
        make("4", "100"), // no level
        make("5", "4"),   // below it
        make("6", "100"), // not available, as Jira says to its child
        make("7", "6"),   // the child
    ];
    commit(&store, &batch(T1, issues));
    let set = |sql: &str| {
        let write = |tx: &rusqlite::Transaction<'_>| tx.execute_batch(sql).map_err(Into::into);
        store.write(write).unwrap();
    };
    set("UPDATE issues SET is_context = 1 WHERE id = '2';
         UPDATE issues SET type_level = NULL WHERE id = '4';
         INSERT INTO parent_unavailable (parent_id, checked_at)
             VALUES ('6', '2027-01-01T00:00:00Z');");
    list_boards(&store, vec![scrum(1)]);
    let members = vec![entry(listed, Estimate::Null)];
    put(&store, &data(1, Some(FIELD), Vec::new(), members, T2));

    let prepared = planning::prepare(&store, &query(), &times(), &shown(), 1).unwrap();
    let epics = prepared.read.epics.iter();
    let text = epics.filter(|one| one.id == "epic:100");
    let text: Vec<&str> = text.map(|one| one.progress_text.as_str()).collect();
    // 1, 3, 4 and 6: not 2 (a context issue), and not 5 or 7 (their epic is not known).
    assert_eq!(text, ["4/4, older done work not counted"]);
    // Sprint has no epic progress, so its read does not look for these issues.
    assert!(read_view(&store, 1).unwrap().below.is_empty());
}
