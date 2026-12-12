//! Parents (story 8.12): the old changes file moves to version 4 with every row kept, a parent is
//! set, moved and cleared with one request each, a refusal and an unclear result keep their rules,
//! the open change shows over the synced parent where a reader holds it in memory, and a sync never
//! overwrites it. A local fake Jira only.

mod common;

use std::sync::Arc;

use jira::pending::{ChangeKind, Owner, ParentChange, PendingChange, PendingState};
use jira::store::Store;
use jira::store::outbox::{Extra, Outbox, file_name, schema};
use jira::sync::engine::Engine;
use jira::writes_view::{AnswerKind, FieldView, WriteAnswer};

use common::block_on;
use common::fake_jira::FakeIssue;
use common::fake_writes::*;
use common::world::*;

const SITE: &str = "jira-_test-site.sqlite";
const ME: &str = "acc-1";

/// Three base issues (10, 11, 12), two epics (5000, 5001) and a subtask (7000) of issue 10. The
/// fake gives IDs from 5000 level 1 and IDs from 7000 level -1.
fn world(moving: &Moving) -> (World, jira::sync::open::Opened, Arc<Wire>) {
    let mut issues = many("APP", 10, 3);
    issues.push(FakeIssue::new("5000", "APP-50", "APP"));
    issues.push(FakeIssue::new("5001", "APP-51", "APP"));
    issues.push(FakeIssue::new("7000", "APP-70", "APP").parent("10"));
    write_world_with(moving_options(moving), issues)
}

fn set(engine: &Arc<Engine>, issue: &str, parent: Option<&str>) -> WriteAnswer {
    settled(
        engine,
        block_on(engine.change_parent(issue.to_owned(), parent.map(str::to_owned))),
    )
}

/// The parent that `readIssues` shows.
fn listed(engine: &Engine, issue: &str) -> Option<String> {
    jira::store::read::snapshot(engine.store())
        .unwrap()
        .issues
        .into_iter()
        .find(|i| i.id == issue)
        .unwrap()
        .parent_id
}

/// The parent that the list and the tree read (`views::load`).
fn in_tree(engine: &Engine, issue: &str) -> Option<String> {
    jira::views::load::load(engine.store())
        .unwrap()
        .nodes
        .into_iter()
        .find(|n| n.id == issue)
        .unwrap()
        .parent_id
}

fn jira_parent(w: &World, issue: &str) -> Option<String> {
    w.fake.with(|s| {
        s.issues
            .iter()
            .find(|i| i.id == issue)
            .unwrap()
            .parent
            .clone()
    })
}

fn set_jira_parent(w: &World, issue: &str, parent: Option<&str>) {
    w.fake.with(|s| {
        s.issues.iter_mut().find(|i| i.id == issue).unwrap().parent = parent.map(str::to_owned);
    });
}

#[test]
fn an_old_changes_file_keeps_every_row_and_then_takes_parents() {
    let dir = tempfile::tempdir().unwrap();
    let name = file_name(SITE);
    // A file of version 3 with an open queued-era row, an unclear one and a label change.
    {
        let old =
            Store::open_with(dir.path(), &name, &schema::MIGRATIONS[..3], &mut |_| {}).unwrap();
        old.write(|tx| {
            for (id, issue, field, kind, parts) in [
                (
                    "c1",
                    "10",
                    "status",
                    r#"{"t":"status","issue":"10","transition":"21","from":"10001","to":"10002"}"#,
                    r#"[{"s":"saved","end":null,"fresh":null}]"#,
                ),
                (
                    "c2",
                    "11",
                    "labels",
                    r#"{"t":"labels","issue":"11","label":"x","add":true}"#,
                    r#"[{"s":"unclear","end":50,"fresh":null}]"#,
                ),
            ] {
                tx.execute(
                    "INSERT INTO changes (local_id, site, account, issue_id, field, kind, parts,
                         shown, message_title, message_todo, message_screen, message_dismissed,
                         created_at, updated_at, finished_at, auto_boot, last_check_at, draft_edit,
                         queue_owner, queued_at, queue_guard)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, '{\"name\":\"x\"}', 't', 'd', 's', 1,
                         7, 8, NULL, 'boot', 9, 3, NULL, NULL, NULL)",
                    [id, SITE, ME, issue, field, kind, parts],
                )?;
            }
            tx.execute(
                "INSERT INTO drafts VALUES (?1, ?2, '12', 'made-up draft', 4, 10)",
                [SITE, ME],
            )?;
            // Version 3 refuses the new field.
            assert!(
                tx.execute(
                    "INSERT INTO changes (local_id, site, account, issue_id, field, kind, parts,
                         created_at, updated_at) VALUES ('x', 'a', 'b', '1', 'parent', '', '', 1, 1)",
                    [],
                )
                .is_err()
            );
            Ok(())
        })
        .unwrap();
    }
    let all_columns = |store: &Store| -> Vec<String> {
        store
            .read(|tx| {
                let mut statement = tx.prepare(
                    "SELECT json_array(local_id, site, account, issue_id, field, kind, parts, shown,
                         message_title, message_todo, message_screen, message_dismissed,
                         created_at, updated_at, finished_at, auto_boot, last_check_at, draft_edit,
                         queue_owner, queued_at, queue_guard)
                     FROM changes ORDER BY rowid",
                )?;
                let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
                Ok(rows.collect::<Result<Vec<_>, _>>()?)
            })
            .unwrap()
    };
    let before = {
        let old =
            Store::open_with(dir.path(), &name, &schema::MIGRATIONS[..3], &mut |_| {}).unwrap();
        all_columns(&old)
    };
    assert_eq!(before.len(), 2);

    let outbox = Outbox::open(dir.path(), SITE, None).unwrap();
    assert_eq!(all_columns(outbox.store()), before, "no column changed");
    let loaded = outbox.load(SITE, ME).unwrap();
    assert!(loaded.unreadable.is_empty());
    let states: Vec<_> = loaded.rows.iter().map(|r| r.change.state()).collect();
    assert_eq!(states, [PendingState::Saved, PendingState::Unclear]);
    let draft = outbox.read_draft(SITE, ME, "12").unwrap().unwrap();
    assert_eq!(draft.edit_no, 4);
    let (version, indexes): (i64, i64) = outbox
        .store()
        .read(|tx| {
            let version = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
            let indexes = tx.query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'index'
                     AND name IN ('changes_scope', 'changes_queue')",
                [],
                |row| row.get(0),
            )?;
            Ok((version, indexes))
        })
        .unwrap();
    assert_eq!((version, indexes), (schema::LATEST, 2));
    let parent = PendingChange::new(
        Owner {
            local_id: "c3",
            site: SITE,
            account: ME,
        },
        ChangeKind::Parent(ParentChange {
            issue_id: "12".to_owned(),
            from: None,
            to: Some("5000".to_owned()),
        }),
    )
    .unwrap();
    outbox.insert(&parent, &Extra::default(), None, 20).unwrap();
    assert_eq!(outbox.load(SITE, ME).unwrap().rows[2].change, parent);
}

#[test]
fn a_parent_is_set_moved_and_cleared_with_one_request_each() {
    let moving = Moving::default();
    let (w, opened, wire) = world(&moving);
    let engine = &opened.engine;
    let answer = set(engine, "10", Some("5000"));
    assert_eq!(answer.kind, AnswerKind::Done, "{answer:?}");
    assert_eq!(wire.writes(), ["PUT /rest/api/3/issue/10"]);
    assert_eq!(
        wire.edits.lock().unwrap()[0],
        r#"{"fields":{"parent":{"id":"5000"}}}"#
    );
    assert_eq!(jira_parent(&w, "10").as_deref(), Some("5000"));
    // Done, and not synced yet: the list and the tree show the new parent.
    assert_eq!(listed(engine, "10").as_deref(), Some("5000"));
    assert_eq!(in_tree(engine, "10").as_deref(), Some("5000"));

    assert_eq!(sync(engine), jira::sync::engine::Start::Started);
    let moved = set(engine, "10", Some("5001"));
    assert_eq!(moved.kind, AnswerKind::Done, "{moved:?}");
    assert_eq!(
        wire.edits.lock().unwrap()[1],
        r#"{"fields":{"parent":{"id":"5001"}}}"#
    );
    assert_eq!(jira_parent(&w, "10").as_deref(), Some("5001"));

    assert_eq!(sync(engine), jira::sync::engine::Start::Started);
    let cleared = set(engine, "10", None);
    assert_eq!(cleared.kind, AnswerKind::Done, "{cleared:?}");
    assert_eq!(
        wire.edits.lock().unwrap()[2],
        r#"{"update":{"parent":[{"set":{"none":true}}]}}"#
    );
    assert_eq!(jira_parent(&w, "10"), None);
    assert_eq!(listed(engine, "10"), None);
}

#[test]
fn nothing_is_sent_for_a_subtask_a_wrong_level_the_same_parent_or_a_changed_one() {
    let moving = Moving::default();
    let (w, opened, wire) = world(&moving);
    let engine = &opened.engine;
    let subtask = set(engine, "7000", Some("5000"));
    assert_eq!(subtask.kind, AnswerKind::NotSent);
    assert!(subtask.what_to_do.contains("Move screen"), "{subtask:?}");
    // A base issue is not one level above a base issue, and an issue is never its own parent.
    assert_eq!(set(engine, "10", Some("11")).kind, AnswerKind::NotSent);
    assert_eq!(set(engine, "10", Some("10")).kind, AnswerKind::NotSent);
    // No parent now, and none asked for.
    assert_eq!(set(engine, "10", None).kind, AnswerKind::NotSent);
    // Jira shows another parent than the person saw: the queue reads it and sends nothing.
    set_jira_parent(&w, "11", Some("5001"));
    let changed = set(engine, "11", Some("5000"));
    assert_eq!(changed.kind, AnswerKind::NotSent, "{changed:?}");
    assert_eq!(wire.write_count(), 0);
}

#[test]
fn a_clear_refusal_shows_the_old_parent_and_the_reason() {
    let moving = Moving::default();
    let (_w, opened, wire) = world(&moving);
    let engine = &opened.engine;
    wire.script(Rule::refuse(400));
    let answer = set(engine, "10", Some("5000"));
    assert_eq!(answer.kind, AnswerKind::Rejected, "{answer:?}");
    assert!(answer.what_to_do.contains("wrong level"), "{answer:?}");
    assert_eq!(listed(engine, "10"), None);
    let read = block_on(engine.read_changes(Some("10".to_owned())));
    let change = &read.changes[0];
    assert_eq!(change.field, FieldView::Parent);
    assert_eq!(change.shown_text.as_deref(), Some("Parent APP-50"));
    assert!(change.message.is_some());
}

#[test]
fn an_unclear_set_stays_unclear_and_a_found_parent_does_not_claim_who_set_it() {
    let moving = Moving::default();
    let (w, opened, wire) = world(&moving);
    let engine = &opened.engine;
    wire.script(Rule::applied_but(503));
    let answer = set(engine, "10", Some("5000"));
    assert_eq!(answer.kind, AnswerKind::Unclear, "{answer:?}");
    assert_eq!(listed(engine, "10").as_deref(), Some("5000"));
    // A second parent change of this issue waits.
    assert_eq!(set(engine, "10", Some("5001")).kind, AnswerKind::NotSent);
    advance(&moving, &w.fake, 1);
    let checked = block_on(engine.check_change(answer.local_id.unwrap(), true));
    assert_eq!(checked.kind, AnswerKind::Done, "{checked:?}");
    assert!(
        checked.what_to_do.contains("cannot tell who"),
        "{checked:?}"
    );
    assert_eq!(wire.write_count(), 1, "a check only reads");
}

#[test]
fn an_unclear_clear_is_not_made_only_after_60_seconds() {
    let moving = Moving::default();
    let (w, opened, wire) = world(&moving);
    let engine = &opened.engine;
    set_jira_parent(&w, "11", Some("5000"));
    assert_eq!(sync(engine), jira::sync::engine::Start::Started);
    wire.script(Rule::refuse(503));
    let id = set(engine, "11", None).local_id.unwrap();
    advance(&moving, &w.fake, 59);
    let early = block_on(engine.check_change(id.clone(), true));
    assert_eq!(early.kind, AnswerKind::Unclear, "{early:?}");
    advance(&moving, &w.fake, 1);
    let late = block_on(engine.check_change(id, true));
    assert_eq!(late.kind, AnswerKind::NotMade, "{late:?}");
    assert_eq!(listed(engine, "11").as_deref(), Some("5000"));
}

#[test]
fn the_choices_are_one_level_up_and_follow_the_open_change() {
    let moving = Moving::default();
    let (_w, opened, wire) = world(&moving);
    let engine = &opened.engine;
    let choices = |issue: &str, query: &str| {
        block_on(engine.parent_choices(issue.to_owned(), query.to_owned()))
    };
    let first = choices("10", "");
    let keys: Vec<_> = first.rows.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(
        keys,
        ["APP-50", "APP-51"],
        "no parent yet, so no \"No parent\" row"
    );
    wire.script(Rule::applied_but(503));
    set(engine, "10", Some("5001"));
    let after = choices("10", "");
    let keys: Vec<_> = after.rows.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(keys, ["No parent", "APP-50", "APP-51"]);
    assert!(after.rows[2].current && !after.rows[1].current);
    assert_eq!(choices("10", "51").rows.len(), 1);
    // An epic's parent is one level above it: this site has none.
    assert!(choices("5000", "").rows.is_empty());
    let subtask = choices("7000", "");
    assert!(subtask.rows.is_empty() && subtask.blocked.is_some());
    assert!(choices("999", "").text.is_some());
}

#[test]
fn a_sync_never_overwrites_an_open_change_and_the_relationships_say_so() {
    let moving = Moving::default();
    let (w, opened, wire) = world(&moving);
    let engine = &opened.engine;
    wire.script(Rule::refuse(503)); // not applied, and not known
    assert_eq!(set(engine, "12", Some("5000")).kind, AnswerKind::Unclear);
    assert_eq!(sync(engine), jira::sync::engine::Start::Started);
    assert_eq!(jira_parent(&w, "12"), None);
    assert_eq!(listed(engine, "12").as_deref(), Some("5000"));
    assert_eq!(in_tree(engine, "12").as_deref(), Some("5000"));
    let shown = jira::sync::clock::Shown {
        now: std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_800_000_000),
        mono: std::time::Duration::ZERO,
        zone: jira::sync::clock::fixed_zone(0),
    };
    let relations = jira::relations::view(engine.store(), "12", &shown).unwrap();
    let head = relations
        .rows
        .iter()
        .find(|row| row.id == "section:parents")
        .unwrap();
    let note = head.note.as_deref().unwrap();
    assert!(
        note.starts_with("Pending parent: APP-50 (unclear)"),
        "{note}"
    );
    // The relationships keep the synced parents: none.
    assert!(relations.parent_id.is_none());
}
