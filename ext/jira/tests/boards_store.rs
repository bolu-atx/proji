//! Boards in the store (story 7.1), part 1 (part 2 is `boards_data.rs`): migration 5, the list of boards, wanted boards, the data
//! of one board, estimates, order, the four-state rules, failures and the revision rule. They run
//! on a real store in a temporary folder with data built by hand: no network. Written, not run.

mod common;

use jira::boards::BoardType;
use jira::store::boards::list::{ListResult, ProjectList, Wanted, save_list, set_wanted};
use jira::store::boards::read;
use jira::store::read::state;
use jira::store::{Store, StoreError, schema};
use jira::sync::kind::{Settings, needs_full};

use common::board_data::*;

fn hook() -> impl FnMut(jira::store::boards::BoardStep) -> Result<(), StoreError> {
    |_| Ok(())
}

// ---- migration 5 -------------------------------------------------------------------------------

#[test]
fn migration_5_keeps_every_row_adds_empty_board_tables_and_asks_for_a_full_sync() {
    let dir = tempfile::tempdir().unwrap();
    let old = Store::open_with(
        dir.path(),
        "v4.sqlite",
        &schema::MIGRATIONS[..4],
        &mut |_| {},
    )
    .unwrap();
    old.write(|tx| {
        tx.execute(
            "UPDATE sync_state SET revision = 7, account_id = 'acc-1', last_started_at = ?1,
                 last_finished_at = ?1, issue_count = 2, context_count = 0, project_count = 1,
                 last_full_finished_at = ?1, full_projects = '[\"APP\"]'",
            [T1],
        )?;
        for id in ["1", "2"] {
            tx.execute(
                "INSERT INTO issues (id, key, fetched_at) VALUES (?1, ?2, ?3)",
                rusqlite::params![id, format!("APP-{id}"), T1],
            )?;
        }
        tx.execute(
            "INSERT INTO details (issue_id, key, fetched_at, props, description_kind)
             VALUES ('1', 'APP-1', ?1, '{}', 'none')",
            [T1],
        )?;
        Ok(())
    })
    .unwrap();
    let settings = Settings {
        projects: vec!["APP".to_owned()],
        ..Settings::default()
    };
    assert!(
        !needs_full(&state(&old).unwrap(), &settings),
        "version 4 trusted this file"
    );
    drop(old);

    let migrated = Store::open(dir.path(), "v4.sqlite").unwrap();
    let after = state(&migrated).unwrap();
    assert_eq!(
        (after.revision, after.issue_count),
        (7, Some(2)),
        "data is kept"
    );
    assert_eq!(after.full_projects, None);
    assert!(needs_full(&after, &settings), "the next sync is a FULL one");
    assert_eq!(
        n(&migrated, "SELECT count(*) FROM issues"),
        2,
        "no row is removed"
    );
    assert_eq!(n(&migrated, "SELECT count(*) FROM details"), 1);
    assert_eq!(
        n(
            &migrated,
            "SELECT count(*) FROM issues WHERE status_id IS NOT NULL"
        ),
        0,
        "the status ID is unknown, not empty"
    );
    for table in [
        "boards",
        "board_lists",
        "board_projects",
        "board_columns",
        "board_column_statuses",
        "board_sprints",
        "board_members",
        "board_estimates",
        "board_issues",
        "board_links",
    ] {
        assert_eq!(
            n(&migrated, &format!("SELECT count(*) FROM {table}")),
            0,
            "{table}"
        );
    }
    drop(migrated);
    assert!(
        Store::open(dir.path(), "v4.sqlite").is_ok(),
        "opening again changes nothing"
    );
}

// ---- the list of boards ------------------------------------------------------------------------

#[test]
fn a_board_that_two_projects_list_is_saved_once() {
    let (_dir, store) = store();
    let lists = vec![
        listed("APP", vec![scrum(1), scrum(2)]),
        listed("OPS", vec![scrum(2)]),
    ];
    save_list(&store, &listing("acc-1", T1, lists), &mut hook()).unwrap();
    assert_eq!(n(&store, "SELECT count(*) FROM boards"), 2);
    assert_eq!(
        texts(
            &store,
            "SELECT board_id || project_key FROM board_projects ORDER BY 1"
        ),
        ["1APP", "2APP", "2OPS"]
    );
    let ops = read::read_project(&store, "OPS", 5).unwrap();
    assert_eq!(ops.boards.iter().map(|b| b.id).collect::<Vec<_>>(), [2]);
    assert_eq!(
        read::read_project(&store, "APP", 5).unwrap().boards.len(),
        2
    );
}

#[test]
fn only_boards_that_can_have_sprints_are_synced_and_only_five_can_be_wanted() {
    let (_dir, store) = store();
    let mut boards: Vec<_> = (1..=7).map(scrum).collect();
    boards.push(board(20, BoardType::Kanban));
    boards.push(board(21, BoardType::Simple));
    boards.push(board(22, BoardType::Other("next-gen".to_owned())));
    list_boards(&store, boards);
    let state_of = |id: i64| {
        texts(
            &store,
            &format!("SELECT availability FROM boards WHERE id = {id}"),
        )[0]
        .clone()
    };
    assert_eq!(state_of(1), "unknown");
    // The board of a team-managed project is `simple`, and it can have sprints.
    assert_eq!(state_of(21), "unknown");
    assert!(matches!(
        set_wanted(&store, 21, true, 5).unwrap(),
        Wanted::Set(_)
    ));
    assert_eq!(read::askable(&store, &[21]).unwrap(), [21]);
    assert_eq!(read::due_boards(&store, "", &[]).unwrap().1, [21]);
    set_wanted(&store, 21, false, 5).unwrap();
    for id in [20, 22] {
        assert_eq!(state_of(id), "unsupported", "board {id}");
        assert_eq!(
            set_wanted(&store, id, true, 5).unwrap(),
            Wanted::Unsupported
        );
    }
    for id in 1..=5 {
        assert!(matches!(
            set_wanted(&store, id, true, 5).unwrap(),
            Wanted::Set(_)
        ));
    }
    assert_eq!(set_wanted(&store, 6, true, 5).unwrap(), Wanted::TooMany);
    assert_eq!(
        set_wanted(&store, 99, true, 5).unwrap(),
        Wanted::NoSuchBoard
    );
    // Asking again for a wanted board is not "one more".
    assert!(matches!(
        set_wanted(&store, 5, true, 5).unwrap(),
        Wanted::Set(_)
    ));
    assert!(matches!(
        set_wanted(&store, 5, false, 5).unwrap(),
        Wanted::Set(_)
    ));
    assert!(matches!(
        set_wanted(&store, 6, true, 5).unwrap(),
        Wanted::Set(_)
    ));
    assert_eq!(n(&store, "SELECT count(*) FROM boards WHERE wanted = 1"), 5);
}

#[test]
fn a_board_that_jira_stops_listing_is_marked_and_kept_then_deleted_after_seven_days() {
    let (_dir, store) = store();
    list_boards(&store, vec![scrum(1), scrum(2), scrum(3)]);
    for id in [2, 3] {
        put(
            &store,
            &data(id, None, vec![plain("901", "BRD-1")], vec![], T1),
        );
    }
    set_wanted(&store, 2, true, 5).unwrap();
    // A complete list without 2 and 3: they are marked, not deleted.
    let mut input = listing("acc-1", T2, vec![listed("APP", vec![scrum(1)])]);
    input.delete_before = "2027-01-08T10:10:00Z".to_owned();
    save_list(&store, &input, &mut hook()).unwrap();
    assert_eq!(
        texts(
            &store,
            "SELECT id || ':' || not_listed_since FROM boards WHERE not_listed_since IS NOT NULL ORDER BY id"
        ),
        [format!("2:{T2}"), format!("3:{T2}")]
    );
    assert_eq!(
        n(&store, "SELECT count(*) FROM board_members"),
        2,
        "the data is kept"
    );
    assert_eq!(n(&store, "SELECT count(*) FROM board_issues"), 1);
    // Eight days later: 3 (not wanted) goes with its data, 2 (wanted) stays.
    let mut later = listing("acc-1", T9, vec![listed("APP", vec![scrum(1)])]);
    later.delete_before = CUT9.to_owned();
    save_list(&store, &later, &mut hook()).unwrap();
    assert_eq!(
        texts(&store, "SELECT CAST(id AS TEXT) FROM boards ORDER BY id"),
        ["1", "2"]
    );
    assert_eq!(
        n(
            &store,
            "SELECT count(*) FROM board_members WHERE board_id = 3"
        ),
        0
    );
    assert_eq!(
        n(
            &store,
            "SELECT count(*) FROM board_members WHERE board_id = 2"
        ),
        1
    );
    // Board 2 is listed again: it is a normal board again.
    save_list(
        &store,
        &listing("acc-1", T9, vec![listed("APP", vec![scrum(1), scrum(2)])]),
        &mut hook(),
    )
    .unwrap();
    assert_eq!(
        n(
            &store,
            "SELECT count(*) FROM boards WHERE not_listed_since IS NOT NULL"
        ),
        0
    );
}

#[test]
fn nothing_is_marked_or_deleted_after_a_list_that_is_not_complete() {
    let (_dir, store) = store();
    list_boards(&store, vec![scrum(1), scrum(2)]);
    let marked = |store: &Store| {
        n(
            store,
            "SELECT count(*) FROM boards WHERE not_listed_since IS NOT NULL",
        )
    };
    let cases: Vec<Vec<ProjectList>> = vec![
        // One project failed, in each way.
        vec![
            listed("APP", vec![scrum(1)]),
            ProjectList {
                key: "OPS".to_owned(),
                result: ListResult::Failed,
            },
        ],
        vec![
            listed("APP", vec![scrum(1)]),
            ProjectList {
                key: "OPS".to_owned(),
                result: ListResult::NotPermitted,
            },
        ],
        vec![
            listed("APP", vec![scrum(1)]),
            ProjectList {
                key: "OPS".to_owned(),
                result: ListResult::NotAvailable,
            },
        ],
        // A list that was cut short (too many boards, or items kept moving).
        vec![ProjectList {
            key: "APP".to_owned(),
            result: ListResult::Listed {
                boards: vec![scrum(1)],
                complete: false,
            },
        }],
    ];
    for lists in cases {
        let mut input = listing("acc-1", T9, lists);
        input.delete_before = CUT9.to_owned();
        save_list(&store, &input, &mut hook()).unwrap();
        assert_eq!(marked(&store), 0);
        assert_eq!(n(&store, "SELECT count(*) FROM boards"), 2);
    }
    // A project that was not read at all (the step stopped).
    let mut input = listing("acc-1", T9, vec![listed("APP", vec![scrum(1)])]);
    input.skipped = true;
    input.delete_before = CUT9.to_owned();
    save_list(&store, &input, &mut hook()).unwrap();
    assert_eq!(
        (marked(&store), n(&store, "SELECT count(*) FROM boards")),
        (0, 2)
    );
    // The state of a failed list is saved with the boards that were kept.
    let ops = read::read_project(&store, "OPS", 5).unwrap();
    assert_eq!(
        ops.list_state,
        read::ListState::NotAvailable,
        "the last list of OPS said 404"
    );
    assert_eq!(ops.listed_at, None, "OPS was never listed completely");
}

#[test]
fn a_project_that_left_the_settings_is_handled_like_a_board_that_jira_stopped_listing() {
    let (_dir, store) = store();
    let both = vec![listed("APP", vec![scrum(1)]), listed("OPS", vec![scrum(2)])];
    save_list(&store, &listing("acc-1", T1, both), &mut hook()).unwrap();
    // OPS is no longer configured: only APP is listed. Board 2 is marked, not deleted.
    list_boards(&store, vec![scrum(1)]);
    assert_eq!(
        texts(
            &store,
            "SELECT CAST(id AS TEXT) FROM boards WHERE not_listed_since IS NOT NULL"
        ),
        ["2"]
    );
}
