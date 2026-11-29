//! Builders for the board store tests (story 7.1): boards, sprints, board issues and saves, on a
//! real store in a temporary folder. No network. None of the tests that use them has been run.
#![allow(dead_code)]

use jira::boards::issues::{BoardIssue, Estimate};
use jira::boards::{
    Board, BoardColumn, BoardConfig, BoardProject, BoardType, ConstraintType, Estimation,
    EstimationType, Sprint, SprintState,
};
use jira::issue::Issue;
use jira::store::boards::data::{DataSave, DataSaved, MemberList, save_data};
use jira::store::boards::list::{ListResult, ListSave, ProjectList, save_list};
use jira::store::boards::{BoardSaved, DATA_STEPS, LIST_STEPS};
use jira::store::{Store, StoreError};
use serde_json::{Value, json};

use super::batch::{json_issue, parse, with};

/// When the board data was read, and the time of lists, in the tests.
pub const T1: &str = "2027-01-15T10:00:00Z";
pub const T2: &str = "2027-01-15T10:10:00Z";
/// Eight days after `T1`: past the seven days that a board that Jira stopped listing is kept.
pub const T9: &str = "2027-01-23T10:00:00Z";
/// Seven days before `T9`.
pub const CUT9: &str = "2027-01-16T10:00:00Z";
pub const FIELD: &str = "customfield_10016";

/// A store with the account `acc-1` saved, as after a first sync.
pub fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path(), "test.sqlite").unwrap();
    store
        .write(|tx| {
            tx.execute("UPDATE sync_state SET account_id = 'acc-1'", [])?;
            Ok(())
        })
        .unwrap();
    (dir, store)
}

pub fn board(id: u64, kind: BoardType) -> Board {
    Board {
        id,
        name: format!("Board {id}"),
        kind,
        project: Some(BoardProject {
            id: Some("1".to_owned()),
            key: Some("APP".to_owned()),
            name: Some("App".to_owned()),
        }),
    }
}

pub fn scrum(id: u64) -> Board {
    board(id, BoardType::Scrum)
}

pub fn config(id: u64, field: Option<&str>) -> BoardConfig {
    BoardConfig {
        id,
        name: format!("Board {id}"),
        columns: vec![
            BoardColumn {
                name: "To Do".to_owned(),
                status_ids: vec!["10000".to_owned()],
                min: None,
                max: None,
            },
            BoardColumn {
                name: "Review".to_owned(),
                status_ids: Vec::new(),
                min: Some(1),
                max: Some(3),
            },
            BoardColumn {
                name: "Done".to_owned(),
                status_ids: vec!["10002".to_owned(), "10003".to_owned()],
                min: None,
                max: None,
            },
        ],
        constraint: Some(ConstraintType::IssueCount),
        estimation: match field {
            Some(field) => Estimation {
                kind: EstimationType::Field,
                field_id: Some(field.to_owned()),
                field_name: Some("Story Points".to_owned()),
            },
            None => Estimation {
                kind: EstimationType::IssueCount,
                field_id: None,
                field_name: None,
            },
        },
        ranking_field_id: Some(10019),
    }
}

pub fn sprint(id: u64, state: SprintState) -> Sprint {
    Sprint {
        id,
        name: format!("Sprint {id}"),
        state,
        start: None,
        end: None,
        complete: None,
        origin_board_id: None,
        goal: None,
    }
}

/// An issue that is on a board and in no synced project (project `BRD`).
pub fn board_json(id: &str, key: &str) -> Value {
    with(
        json_issue(id, key),
        "project",
        json!({"id": "9", "key": "BRD"}),
    )
}

pub fn board_issue(id: &str, key: &str) -> Issue {
    parse(&board_json(id, key), None)
}

pub fn entry(issue: Issue, estimate: Estimate) -> BoardIssue {
    BoardIssue { issue, estimate }
}

pub fn plain(id: &str, key: &str) -> BoardIssue {
    entry(board_issue(id, key), Estimate::Absent)
}

pub fn list(sprint: Option<u64>, issues: Vec<BoardIssue>) -> MemberList {
    MemberList { sprint, issues }
}

/// A save of board `id`: one active sprint (7) with `sprint_issues`, and the backlog.
pub fn data(
    id: u64,
    field: Option<&str>,
    sprint_issues: Vec<BoardIssue>,
    backlog: Vec<BoardIssue>,
    at: &str,
) -> DataSave {
    DataSave {
        account_id: "acc-1".to_owned(),
        started_at: at.to_owned(),
        board: id,
        config: config(id, field),
        open: vec![sprint(7, SprintState::Active)],
        closed: Vec::new(),
        closed_more: false,
        lists: vec![list(Some(7), sprint_issues), list(None, backlog)],
    }
}

pub fn put(store: &Store, input: &DataSave) -> BoardSaved {
    match save_data(store, input, &mut |_| Ok(())).unwrap() {
        DataSaved::Saved(saved) => saved,
        DataSaved::BoardMissing => panic!("the board is not in the store"),
    }
}

pub fn listing(account: &str, now: &str, lists: Vec<ProjectList>) -> ListSave {
    ListSave {
        account_id: account.to_owned(),
        now: now.to_owned(),
        delete_before: String::new(),
        lists,
        skipped: false,
    }
}

pub fn listed(key: &str, boards: Vec<Board>) -> ProjectList {
    ProjectList {
        key: key.to_owned(),
        result: ListResult::Listed {
            boards,
            complete: true,
        },
    }
}

/// Saves a list of boards for the project APP, at `T1`.
pub fn list_boards(store: &Store, boards: Vec<Board>) -> BoardSaved {
    save_list(
        store,
        &listing("acc-1", T1, vec![listed("APP", boards)]),
        &mut |_| Ok(()),
    )
    .unwrap()
}

/// One number from a query.
pub fn n(store: &Store, sql: &str) -> i64 {
    store
        .read(|tx| Ok(tx.query_row(sql, [], |row| row.get(0))?))
        .unwrap()
}

/// One text column of every row of a query, in order.
pub fn texts(store: &Store, sql: &str) -> Vec<String> {
    store
        .read(|tx| {
            let mut statement = tx.prepare(sql)?;
            let rows = statement
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(rows)
        })
        .unwrap()
}

/// The hook that fails at one step, for the tests that fail a save at every step.
pub fn failing_at(
    step: jira::store::boards::BoardStep,
) -> impl FnMut(jira::store::boards::BoardStep) -> Result<(), StoreError> {
    move |at| {
        if at == step {
            Err(StoreError::Injected(format!("{step:?}")))
        } else {
            Ok(())
        }
    }
}

pub const DATA_STEPS_ALL: [jira::store::boards::BoardStep; 8] = DATA_STEPS;
pub const LIST_STEPS_ALL: [jira::store::boards::BoardStep; 4] = LIST_STEPS;
