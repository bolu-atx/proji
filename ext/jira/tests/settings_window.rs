//! The period of closed issues and the other settings in the engine (story 6.3): every place that
//! used the fixed 90 days, a changed period or project, a sync that runs while the settings change,
//! and a pause that a new token ends. NONE of these tests has been run.

mod common;

use std::sync::Arc;
use std::time::Duration;

use jira::config::DEFAULT_CLOSED_DAYS;
use jira::sync::engine::{Engine, Start};
use jira::sync::schedule::Decision;

use common::EMAIL;
use common::fake_jira::*;
use common::world::*;

fn write_config(w: &World, projects: &[&str], days: Option<u32>) {
    let list: Vec<String> = projects.iter().map(|k| format!("\"{k}\"")).collect();
    let mut text = format!(
        "site = \"{SITE}\"\nemail = \"{EMAIL}\"\nprojects = [{}]\n",
        list.join(", ")
    );
    if let Some(days) = days {
        text.push_str(&format!("closed_issue_days = {days}\n"));
    }
    std::fs::write(w.config_dir().join("config.toml"), text).unwrap();
}

fn minutes_of(days: u64) -> u64 {
    days * 24 * 60 + 60
}

/// Issues 1..=5. Issue 2 closed 20 days ago, 3 closed 60 days ago, 4 closed 200 days ago, 5 is open.
fn closed_world(projects: &[&str], days: Option<u32>) -> World {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], projects, None);
    write_config(&w, projects, days);
    w.fake.with(|s| {
        let mut list = many("APP", 1, 5);
        list[1] = list[1].clone().closed_days_ago(20);
        list[2] = list[2].clone().closed_days_ago(60);
        list[3] = list[3].clone().closed_days_ago(200);
        list[4].category = "new".to_owned();
        s.issues = list;
    });
    w
}

#[test]
fn the_jql_the_cutoff_and_the_kept_issues_follow_the_period() {
    for (days, kept) in [
        (30u32, vec!["1", "2", "5"]),
        (90, vec!["1", "2", "3", "5"]),
        (365, vec!["1", "2", "3", "4", "5"]),
        (7, vec!["1", "5"]),
    ] {
        let w = closed_world(&["APP"], Some(days));
        let opened = w.open(options());
        sync(&opened.engine);
        assert_eq!(
            w.fake.with(|s| s.minutes.clone()),
            [minutes_of(u64::from(days))],
            "{days} days of minutes, plus the margin"
        );
        let ids = saved_ids(&opened.engine);
        assert_eq!(
            ids,
            kept.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>(),
            "{days} days"
        );
        assert_eq!(opened.engine.closed_days(), days);
    }
}

#[test]
fn an_old_file_without_the_period_is_90_days_as_before() {
    let w = closed_world(&["APP"], None);
    let opened = w.open(options());
    assert_eq!(opened.engine.closed_days(), DEFAULT_CLOSED_DAYS);
    sync(&opened.engine);
    assert_eq!(w.fake.with(|s| s.minutes.clone()), [129_660]);
    assert!(!opened.engine.needs_full_sync());
}

#[test]
fn a_delta_uses_the_period_for_its_scope_too() {
    let w = closed_world(&["APP"], Some(30));
    let moving = Moving::default();
    let opened = w.open(moving.options());
    sync(&opened.engine);
    advance(&moving, &w.fake, 40);
    auto(&opened.engine);
    let scopes = w.fake.with(|s| s.minutes.clone());
    assert_eq!(scopes.len(), 2);
    assert!(
        scopes
            .iter()
            .all(|m| *m >= minutes_of(30) && *m < minutes_of(31)),
        "{scopes:?}"
    );
    assert!(!delta_jqls(&w.fake).is_empty());
}

#[test]
fn a_changed_period_makes_the_next_sync_a_full_one_and_changing_it_back_does_too() {
    let w = closed_world(&["APP"], None);
    let opened = w.open(options());
    sync(&opened.engine);
    assert!(!opened.engine.needs_full_sync_now().unwrap());
    write_config(&w, &["APP"], Some(30));
    assert!(
        opened.engine.needs_full_sync_now().unwrap(),
        "a shorter period"
    );
    sync(&opened.engine);
    assert!(!opened.engine.needs_full_sync_now().unwrap());
    write_config(&w, &["APP"], Some(180));
    assert!(
        opened.engine.needs_full_sync_now().unwrap(),
        "a longer period"
    );
    sync(&opened.engine);
    write_config(&w, &["APP"], None);
    assert!(
        opened.engine.needs_full_sync_now().unwrap(),
        "back to the default"
    );
}

#[test]
fn a_shorter_period_removes_old_closed_issues_only_in_a_full_sync_that_worked() {
    let w = closed_world(&["APP"], None);
    let opened = w.open(options());
    sync(&opened.engine);
    assert_eq!(
        saved_ids(&opened.engine),
        ["1", "2", "3", "5"].map(String::from)
    );
    write_config(&w, &["APP"], Some(30));
    // A sync that fails (a page error) removes nothing.
    w.fake.with(|s| s.fail_page = Some(("APP".to_owned(), 0)));
    sync(&opened.engine);
    assert!(opened.engine.status().last_failure.is_some());
    assert_eq!(
        saved_ids(&opened.engine),
        ["1", "2", "3", "5"].map(String::from),
        "a failed sync removes nothing"
    );
    // A sync that works looks the issue up by ID and removes it (closed 60 days ago, outside 30).
    w.fake.with(|s| {
        s.fail_page = None;
        s.bulk_requests.clear();
    });
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine), ["1", "2", "5"].map(String::from));
    assert_eq!(
        w.fake.with(|s| s.bulk_requests.clone()),
        [["3"]],
        "the lookup by ID of the rules of 3.3"
    );
}

#[test]
fn a_longer_period_adds_issues_and_removes_none() {
    let w = closed_world(&["APP"], Some(30));
    let opened = w.open(options());
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine), ["1", "2", "5"].map(String::from));
    write_config(&w, &["APP"], Some(365));
    sync(&opened.engine);
    assert_eq!(
        saved_ids(&opened.engine),
        ["1", "2", "3", "4", "5"].map(String::from)
    );
}

#[test]
fn a_removed_project_loses_its_issues_and_its_row_and_comes_back_when_it_is_added_again() {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP", "OPS"], None);
    w.fake.with(|s| {
        let mut list = many("APP", 1, 3);
        list.extend(many("OPS", 4, 2));
        s.issues = list;
    });
    let opened = w.open(options());
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine).len(), 5);
    let rows = |engine: &Engine| -> Vec<String> {
        engine
            .store()
            .read(|tx| {
                let mut statement = tx.prepare("SELECT key FROM projects ORDER BY key")?;
                let keys = statement
                    .query_map([], |row| row.get(0))?
                    .collect::<rusqlite::Result<Vec<String>>>()?;
                Ok(keys)
            })
            .unwrap()
    };
    assert_eq!(rows(&opened.engine), ["APP", "OPS"]);
    write_config(&w, &["APP"], None);
    assert!(
        opened.engine.needs_full_sync_now().unwrap(),
        "a removed project"
    );
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine), ["1", "2", "3"].map(String::from));
    assert_eq!(
        rows(&opened.engine),
        ["APP"],
        "the row of a project that left the settings goes"
    );
    write_config(&w, &["APP", "OPS"], None);
    assert!(
        opened.engine.needs_full_sync_now().unwrap(),
        "an added project"
    );
    sync(&opened.engine);
    assert_eq!(saved_ids(&opened.engine).len(), 5);
    assert_eq!(rows(&opened.engine), ["APP", "OPS"]);
}

#[test]
fn a_partial_sync_with_a_project_removed_removes_nothing() {
    let w = fake_world(&[("1", "APP"), ("2", "OPS")], &["APP", "OPS"], None);
    w.fake.with(|s| {
        let mut list = many("APP", 1, 3);
        list.extend(many("OPS", 4, 2));
        s.issues = list;
    });
    let opened = w.open(options());
    sync(&opened.engine);
    write_config(&w, &["APP"], None);
    w.fake.with(|s| s.fail_page = Some(("APP".to_owned(), 0)));
    sync(&opened.engine);
    assert_eq!(
        saved_ids(&opened.engine).len(),
        5,
        "nothing removed by a failed sync"
    );
}

fn paused_engine() -> (World, jira::sync::open::Opened) {
    let w = fake_world(&[("1", "APP")], &["APP"], None);
    w.fake.with(|s| {
        s.issues = many("APP", 1, 3);
        s.fail_next.push(FailRule {
            kind: "myself".to_owned(),
            remaining: 1,
            status: 401,
            retry_after: None,
        });
    });
    let opened = w.open(options());
    opened.engine.enable_schedule();
    let _ = opened.engine.tick();
    opened.engine.join();
    assert!(opened.engine.status().paused);
    (w, opened)
}

#[test]
fn saving_a_new_token_or_settings_ends_a_pause_and_the_next_tick_syncs() {
    let (_w, opened) = paused_engine();
    assert_eq!(
        opened.engine.tick(),
        Decision::Idle,
        "paused: nothing starts"
    );
    opened.engine.settings_saved().unwrap();
    let status = opened.engine.status();
    assert!(!status.paused && status.last_failure.is_none());
    assert!(matches!(opened.engine.tick(), Decision::Run(_)));
    opened.engine.join();
    assert!(opened.engine.status().last_failure.is_none());
}

#[test]
fn settings_that_were_saved_while_a_sync_runs_do_not_mix_and_one_full_sync_follows() {
    let w = closed_world(&["APP"], None);
    w.fake
        .with(|s| s.slow_search = Some(Duration::from_millis(500)));
    let opened = w.open(options());
    assert_eq!(opened.engine.start_full_sync().unwrap(), Start::Started);
    std::thread::sleep(Duration::from_millis(100));
    write_config(&w, &["APP"], Some(30));
    opened.engine.settings_saved().unwrap();
    opened.engine.join();
    // The running sync used the old settings from its start to its end. The one after it used the new.
    let minutes = w.fake.with(|s| s.minutes.clone());
    assert_eq!(
        minutes,
        [minutes_of(90), minutes_of(30)],
        "no sync used half of each"
    );
    assert!(!opened.engine.needs_full_sync_now().unwrap());
    assert_eq!(saved_ids(&opened.engine), ["1", "2", "5"].map(String::from));
}

#[test]
fn a_failure_of_a_sync_that_began_before_the_save_does_not_pause_the_schedule() {
    let w = closed_world(&["APP"], None);
    w.fake.with(|s| {
        s.slow_search = Some(Duration::from_millis(400));
        s.fail_page = Some(("APP".to_owned(), 0));
    });
    let opened = w.open(options());
    opened.engine.enable_schedule();
    assert_eq!(opened.engine.start_full_sync().unwrap(), Start::Started);
    std::thread::sleep(Duration::from_millis(100));
    opened.engine.settings_saved().unwrap();
    w.fake.with(|s| s.fail_page = None);
    opened.engine.join();
    let status = opened.engine.status();
    assert!(
        !status.paused,
        "the old sync's failure says nothing about the new settings"
    );
}

#[test]
fn the_engine_is_a_single_one_after_a_save_and_a_stopped_engine_stays_stopped() {
    let w = closed_world(&["APP"], None);
    let opened = w.open(options());
    let engine: &Arc<Engine> = &opened.engine;
    engine.settings_saved().unwrap();
    engine.stop();
    engine.join_all();
    assert_eq!(engine.start_full_sync().unwrap(), Start::Stopped);
}
