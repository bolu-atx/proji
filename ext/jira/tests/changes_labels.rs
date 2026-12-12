//! Labels (story 8.5): the old changes file moves to version 2 with every row kept, one label is
//! sent and never the list, an unclear result stays unclear until a read decides, and the open
//! change shows over the synced labels. A local fake Jira only.

mod common;

use std::sync::Arc;

use jira::pending::{
    AssigneeChange, ChangeKind, CommentChange, LabelChange, MoveAnchor, MoveChange, Owner,
    PendingChange, PendingState, StatusChange, mark_sending, mark_unclear,
};
use jira::store::Store;
use jira::store::outbox::{Extra, Outbox, WriteStep, file_name, schema};
use jira::sync::engine::Engine;
use jira::writes_view::{AnswerKind, FieldView};

use common::block_on;
use common::fake_writes::*;
use common::world::*;

const SITE: &str = "jira-_test-site.sqlite";
const ME: &str = "acc-1";

fn change(id: &str, kind: ChangeKind) -> PendingChange {
    let owner = Owner {
        local_id: id,
        site: SITE,
        account: ME,
    };
    PendingChange::new(owner, kind).unwrap()
}

/// One change of each old kind.
fn old_changes() -> Vec<PendingChange> {
    let status = ChangeKind::Status(StatusChange {
        issue_id: "10".to_owned(),
        transition_id: "21".to_owned(),
        from_status: "10001".to_owned(),
        to_status: "10002".to_owned(),
    });
    let assignee = ChangeKind::Assignee(AssigneeChange {
        issue_id: "11".to_owned(),
        from: None,
        to: Some("acc-bob".to_owned()),
    });
    let comment = ChangeKind::Comment(
        CommentChange::from_text("12", "12", "made-up text", Some(vec![])).unwrap(),
    );
    let moved = ChangeKind::Move(MoveChange {
        board: "3".to_owned(),
        issues: vec!["13".to_owned(), "14".to_owned()],
        from_place: vec!["backlog".to_owned(), "backlog".to_owned()],
        to_place: "sprint-5".to_owned(),
        anchor: MoveAnchor {
            before: None,
            after: None,
        },
    });
    vec![
        change("c1", status),
        change("c2", assignee),
        change("c3", comment),
        change("c4", moved),
    ]
}

#[test]
fn an_old_changes_file_keeps_every_row_and_then_takes_labels() {
    let dir = tempfile::tempdir().unwrap();
    let name = file_name(SITE);
    // A file of version 1 with an open change, an unclear one, a draft and a used comment.
    {
        let old =
            Store::open_with(dir.path(), &name, &schema::MIGRATIONS[..1], &mut |_| {}).unwrap();
        old.write(|tx| {
            for (id, field, kind, parts) in [
                (
                    "c1",
                    "status",
                    r#"{"t":"status","issue":"10","transition":"21","from":"10001","to":"10002"}"#,
                    r#"[{"s":"saved","end":null,"fresh":null}]"#,
                ),
                (
                    "c2",
                    "assignee",
                    r#"{"t":"assignee","issue":"11","from":null,"to":"acc-bob"}"#,
                    r#"[{"s":"unclear","end":50,"fresh":null}]"#,
                ),
            ] {
                tx.execute(
                    "INSERT INTO changes (local_id, site, account, issue_id, field, kind, parts,
                         shown, message_title, message_todo, message_screen, message_dismissed,
                         created_at, updated_at, finished_at, auto_boot, last_check_at, draft_edit)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, '{\"name\":\"x\"}', 't', 'd', 's', 1,
                         7, 8, NULL, 'boot', 9, 3)",
                    [id, SITE, ME, if id == "c1" { "10" } else { "11" }, field, kind, parts],
                )?;
            }
            tx.execute(
                "INSERT INTO drafts VALUES (?1, ?2, '12', 'made-up draft', 4, 10)",
                [SITE, ME],
            )?;
            tx.execute(
                "INSERT INTO used_comments VALUES (?1, ?2, '6001', 'c9', 10)",
                [SITE, ME],
            )?;
            // Version 1 refuses the new field.
            assert!(
                tx.execute(
                    "INSERT INTO changes (local_id, site, account, issue_id, field, kind, parts,
                         created_at, updated_at) VALUES ('x', 'a', 'b', '1', 'labels', '', '', 1, 1)",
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
                         created_at, updated_at, finished_at, auto_boot, last_check_at, draft_edit)
                     FROM changes ORDER BY rowid",
                )?;
                let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
                Ok(rows.collect::<Result<Vec<_>, _>>()?)
            })
            .unwrap()
    };
    let before = {
        let old =
            Store::open_with(dir.path(), &name, &schema::MIGRATIONS[..1], &mut |_| {}).unwrap();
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
    assert_eq!((draft.text.as_str(), draft.edit_no), ("made-up draft", 4));
    assert!(
        outbox
            .used_comment_ids(SITE, ME)
            .unwrap()
            .contains(&"6001".to_owned())
    );
    let version: i64 = outbox
        .store()
        .read(|tx| Ok(tx.pragma_query_value(None, "user_version", |row| row.get(0))?))
        .unwrap();
    assert_eq!(version, schema::LATEST);
    // Story 8.10: an old row is never queued, so nothing can claim it.
    let with_queue_data: i64 = outbox
        .store()
        .read(|tx| {
            Ok(tx.query_row(
                "SELECT count(*) FROM changes WHERE queue_owner IS NOT NULL
                     OR queued_at IS NOT NULL OR queue_guard IS NOT NULL",
                [],
                |row| row.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(with_queue_data, 0);
    assert!(outbox.queue_owners().unwrap().is_empty());
    let indexes: i64 = outbox
        .store()
        .read(|tx| {
            Ok(tx.query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'index' AND name = 'changes_scope'",
                [],
                |row| row.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(indexes, 1);
    let label = change(
        "c5",
        ChangeKind::Label(LabelChange {
            issue_id: "15".to_owned(),
            label: "front-end".to_owned(),
            add: true,
        }),
    );
    outbox.insert(&label, &Extra::default(), None, 20).unwrap();
    assert_eq!(outbox.load(SITE, ME).unwrap().rows[2].change, label);
}

#[test]
fn every_kind_still_saves_and_loads_in_the_new_file() {
    let dir = tempfile::tempdir().unwrap();
    let outbox = Outbox::open(dir.path(), SITE, None).unwrap();
    for one in old_changes() {
        outbox.insert(&one, &Extra::default(), None, 10).unwrap();
        let sending = mark_sending(&one, one.all_parts()).unwrap();
        outbox
            .save(WriteStep::Sending, &sending, None, 11, None)
            .unwrap();
        let unclear = mark_unclear(&sending, sending.all_parts(), 12).unwrap();
        outbox
            .save(WriteStep::Result, &unclear, None, 12, None)
            .unwrap();
    }
    let loaded = outbox.load(SITE, ME).unwrap();
    assert!(loaded.unreadable.is_empty());
    assert_eq!(loaded.rows.len(), 4);
}

fn add(engine: &Arc<Engine>, issue: &str, label: &str) -> jira::writes_view::WriteAnswer {
    settled(
        engine,
        block_on(engine.change_label(issue.to_owned(), label.to_owned(), true)),
    )
}

fn remove(engine: &Arc<Engine>, issue: &str, label: &str) -> jira::writes_view::WriteAnswer {
    settled(
        engine,
        block_on(engine.change_label(issue.to_owned(), label.to_owned(), false)),
    )
}

fn listed(engine: &Engine, issue: &str) -> Vec<String> {
    jira::store::read::snapshot(engine.store())
        .unwrap()
        .issues
        .into_iter()
        .find(|i| i.id == issue)
        .unwrap()
        .labels
}

fn jira_labels(w: &World, issue: &str) -> Vec<String> {
    w.fake.with(|s| {
        s.issues
            .iter()
            .find(|i| i.id == issue)
            .unwrap()
            .labels
            .clone()
    })
}

fn set_jira_labels(w: &World, issue: &str, labels: &[&str]) {
    let labels: Vec<String> = labels.iter().map(|l| (*l).to_owned()).collect();
    w.fake
        .with(|s| s.issues.iter_mut().find(|i| i.id == issue).unwrap().labels = labels);
}

#[test]
fn one_label_is_sent_once_and_never_the_list() {
    let (w, opened, wire) = write_world(moving_options(&Moving::default()));
    let engine = &opened.engine;
    // Somebody else added a label that proji has not synced.
    set_jira_labels(&w, "10", &["theirs"]);
    let answer = add(engine, "10", "mine");
    assert_eq!(answer.kind, AnswerKind::Done, "{answer:?}");
    assert_eq!(wire.writes(), ["PUT /rest/api/3/issue/10"]);
    assert_eq!(
        wire.edits.lock().unwrap().as_slice(),
        [r#"{"update":{"labels":[{"add":"mine"}]}}"#]
    );
    assert_eq!(jira_labels(&w, "10"), ["theirs", "mine"]);
    // Done, and not synced yet: the list shows the new label over the synced ones.
    assert!(listed(engine, "10").contains(&"mine".to_owned()));

    let answer = remove(engine, "10", "theirs");
    assert_eq!(answer.kind, AnswerKind::Done, "{answer:?}");
    assert_eq!(
        wire.edits.lock().unwrap()[1],
        r#"{"update":{"labels":[{"remove":"theirs"}]}}"#
    );
    assert_eq!(jira_labels(&w, "10"), ["mine"]);
}

#[test]
fn nothing_is_sent_for_no_change_a_bad_label_or_an_unread_issue() {
    let (w, opened, wire) = write_world(moving_options(&Moving::default()));
    let engine = &opened.engine;
    set_jira_labels(&w, "10", &["here"]);
    assert_eq!(add(engine, "10", "here").kind, AnswerKind::NotSent);
    assert_eq!(remove(engine, "10", "gone").kind, AnswerKind::NotSent);
    let spaced = add(engine, "10", "two words");
    assert_eq!(spaced.kind, AnswerKind::NotSent);
    assert!(spaced.what_to_do.contains("spaces"), "{spaced:?}");
    assert_eq!(
        add(engine, "10", &"a".repeat(256)).kind,
        AnswerKind::NotSent
    );
    // An issue that Jira does not give: the old labels are not known.
    w.fake.with(|s| s.issues.retain(|i| i.id != "11"));
    assert_eq!(add(engine, "11", "new").kind, AnswerKind::NotSent);
    assert_eq!(wire.write_count(), 0);
    let read = block_on(engine.read_changes(None));
    assert!(read.changes.is_empty(), "{read:?}");
}

#[test]
fn a_clear_refusal_shows_the_old_labels_and_the_reason() {
    let (_w, opened, wire) = write_world(moving_options(&Moving::default()));
    let engine = &opened.engine;
    let before = listed(engine, "10");
    wire.script(Rule::refuse(400));
    let answer = add(engine, "10", "mine");
    assert_eq!(answer.kind, AnswerKind::Rejected, "{answer:?}");
    assert_eq!(listed(engine, "10"), before);
    let read = block_on(engine.read_changes(Some("10".to_owned())));
    let change = &read.changes[0];
    assert_eq!(change.field, FieldView::Labels);
    assert_eq!(change.shown_text.as_deref(), Some("Add mine"));
    assert!(change.message.is_some());
}

#[test]
fn an_unclear_add_stays_unclear_and_a_found_label_does_not_claim_who_added_it() {
    let moving = Moving::default();
    let (w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    wire.script(Rule::applied_but(503));
    let answer = add(engine, "10", "mine");
    assert_eq!(answer.kind, AnswerKind::Unclear, "{answer:?}");
    assert!(listed(engine, "10").contains(&"mine".to_owned()));
    // A second label change of this issue waits.
    assert_eq!(add(engine, "10", "other").kind, AnswerKind::NotSent);
    // Another issue does not.
    assert_eq!(add(engine, "11", "other").kind, AnswerKind::Done);
    advance(&moving, &w.fake, 1);
    let id = answer.local_id.unwrap();
    let checked = block_on(engine.check_change(id, true));
    assert_eq!(checked.kind, AnswerKind::Done, "{checked:?}");
    assert_eq!(checked.title, "Jira shows what you asked for");
    assert!(checked.what_to_do.contains("cannot tell who"));
    assert_eq!(wire.write_count(), 2, "a check only reads");
}

#[test]
fn an_unclear_remove_is_not_made_only_after_60_seconds() {
    let moving = Moving::default();
    let (w, opened, wire) = write_world(moving_options(&moving));
    let engine = &opened.engine;
    set_jira_labels(&w, "10", &["old"]);
    wire.script(Rule::refuse(503));
    let id = remove(engine, "10", "old").local_id.unwrap();
    advance(&moving, &w.fake, 59);
    let early = block_on(engine.check_change(id.clone(), true));
    assert_eq!(early.kind, AnswerKind::Unclear, "{early:?}");
    advance(&moving, &w.fake, 1);
    let late = block_on(engine.check_change(id, true));
    assert_eq!(late.kind, AnswerKind::NotMade, "{late:?}");
    assert_eq!(wire.write_count(), 1);
}

#[test]
fn the_choices_come_from_the_saved_issues_and_follow_the_open_change() {
    let (_w, opened, wire) = write_world(moving_options(&Moving::default()));
    let engine = &opened.engine;
    wire.script(Rule::applied_but(503));
    add(engine, "10", "Mine");
    let choices = |query: &str| block_on(engine.label_choices("10".to_owned(), query.to_owned()));
    let found = choices("min");
    let mine = found.rows.iter().find(|r| r.label == "Mine").unwrap();
    assert!(mine.on, "{found:?}");
    assert!(found.rows.iter().any(|r| r.new && r.label == "min"));
    let spaced = choices("two words");
    assert!(spaced.rows.iter().all(|r| !r.new));
    assert!(spaced.new_problem.unwrap().contains("spaces"));
    let missing = block_on(engine.label_choices("999".to_owned(), String::new()));
    assert!(missing.text.is_some());
}

#[test]
fn the_details_pane_shows_the_open_change_over_the_saved_labels() {
    use jira::overlay::{LabelsOver, Overlay};
    let mut table = Overlay::default();
    table.labels.insert(
        "10".to_owned(),
        LabelsOver {
            edits: vec![("old".to_owned(), false), ("new".to_owned(), true)],
            label: "pending",
        },
    );
    let mut props = serde_json::Map::new();
    props.insert("labels".to_owned(), serde_json::json!(["old", "kept"]));
    table.apply_detail_labels("10", &mut props);
    assert_eq!(props["labels"], serde_json::json!(["kept", "new"]));
    // A list that is not known stays not known: nothing is invented.
    let mut unknown = serde_json::Map::new();
    table.apply_detail_labels("10", &mut unknown);
    assert!(unknown.is_empty());
}

#[test]
fn a_waiting_change_and_a_newer_one_both_show_and_a_sync_never_overwrites_them() {
    let (w, opened, wire) = write_world(moving_options(&Moving::default()));
    let engine = &opened.engine;
    assert_eq!(add(engine, "10", "first").kind, AnswerKind::Done); // waits for a sync
    wire.script(Rule::refuse(503)); // not applied, and not known
    assert_eq!(add(engine, "10", "second").kind, AnswerKind::Unclear);
    let shown = listed(engine, "10");
    assert!(
        shown.contains(&"first".to_owned()) && shown.contains(&"second".to_owned()),
        "{shown:?}"
    );
    // Jira does not have `second`. A sync brings Jira's labels and leaves the open change on top.
    assert_eq!(sync(engine), jira::sync::engine::Start::Started);
    assert_eq!(jira_labels(&w, "10"), ["first"]);
    assert_eq!(listed(engine, "10"), ["first", "second"]);
    // The details pane says it in words.
    let details = engine.read_details("10").unwrap().details.unwrap();
    let labels = details
        .properties
        .iter()
        .find(|p| p.id == "labels")
        .unwrap();
    assert_eq!(labels.value, "first, second (unclear)");
}

/// Story 8.6: on a local test server the permission for real sites counts for nothing, whether the
/// file allows nothing here or cannot be read at all.
#[test]
fn a_test_server_ignores_the_permission_file() {
    let (w, opened, wire) = write_world(moving_options(&Moving::default()));
    let engine = &opened.engine;
    let file = w.config_dir().join("real-changes.toml");
    std::fs::write(
        &file,
        "site = \"https://example.atlassian.net\"\naccount = \"nobody\"\nproject_id = \"999\"\n\
         project_key = \"NONE\"\nactions = [\"status\"]\n",
    )
    .unwrap();
    assert_eq!(add(engine, "10", "one").kind, AnswerKind::Done);
    std::fs::write(&file, "not a permission").unwrap();
    assert_eq!(add(engine, "10", "two").kind, AnswerKind::Done);
    assert_eq!(wire.writes().len(), 2);
}
