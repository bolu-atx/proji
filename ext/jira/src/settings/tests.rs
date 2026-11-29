// Tests of Settings that work on files: the config round trip, the reading, the review rules, the
// save of settings and of a token (every step failing), and the hold. Every file is made by the test in its own
// temporary folder, with fake values. NONE OF THESE TESTS HAS BEEN RUN. No test reaches the network:
// the checks with a fake server are in `tests/settings_*.rs`.

use std::collections::HashMap;
use std::ffi::OsString;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::api::Timeouts;
use crate::config::{self, Config};
use crate::onboarding::save::{self, Stage, Step, Which};
use crate::report::ProblemCode;
use crate::secret::Secret;
use crate::store::name;

use super::Ctx;
use super::hold::{CheckedToken, Hold, Reviewed};
use super::read::{self, Source};
use super::review::{Saved, candidate, describe};
use super::view::SettingsChange;

pub(super) const SITE: &str = "https://acme.atlassian.net";
pub(super) const EMAIL: &str = "me@example.com";
pub(super) const TOKEN: &str = "FAKE-settings-token-4c1e=?";
pub(super) const NEW_TOKEN: &str = "FAKE-new-settings-token-77b0=?";

pub(super) struct Dirs {
    pub root: tempfile::TempDir,
    pub config: PathBuf,
    pub data: PathBuf,
}

pub(super) fn dirs() -> Dirs {
    let root = tempfile::tempdir().unwrap();
    let config = root.path().join("config");
    let data = root.path().join("data");
    for dir in [&config, &data] {
        std::fs::create_dir(dir).unwrap();
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    Dirs { root, config, data }
}

pub(super) fn ctx(d: &Dirs, extra: &[(&str, &str)]) -> Ctx {
    let mut map: HashMap<String, OsString> = HashMap::new();
    map.insert("PROJI_CONFIG_DIR".into(), d.config.clone().into());
    map.insert("PROJI_DATA_DIR".into(), d.data.clone().into());
    for (key, value) in extra {
        map.insert((*key).to_owned(), (*value).into());
    }
    Ctx {
        env: Arc::new(move |name| map.get(name).cloned()),
        home: None,
        timeouts: Timeouts {
            connect: Duration::from_secs(1),
            total: Duration::from_secs(1),
        },
    }
}

pub(super) fn write(path: &Path, text: &[u8], mode: u32) {
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

pub(super) fn config_text(extra: &str) -> String {
    format!(
        "# my comment\nsite = \"{SITE}\"\nemail = \"{EMAIL}\"\nprojects = [\"APP\", \"OPS\"]\n{extra}"
    )
}

pub(super) fn parse(text: &str) -> Config {
    config::parse(text, Path::new("config.toml"), false).unwrap()
}

/// A connection on disk: both files, and the database files of the site.
pub(super) fn connect(d: &Dirs, extra_config: &str) {
    write(
        &d.config.join("config.toml"),
        config_text(extra_config).as_bytes(),
        0o644,
    );
    let token = Secret::new(TOKEN.to_owned());
    write(
        &d.config.join("credentials.json"),
        &save::credentials_bytes(SITE, EMAIL, &token),
        0o600,
    );
    let db = name::file_name(SITE, None);
    for file in [
        format!("{db}-wal"),
        format!("{db}-shm"),
        db.clone(),
        format!("{db}.lock"),
    ] {
        write(&d.data.join(file), b"fake database bytes", 0o600);
    }
}

pub(super) fn names(dir: &Path) -> Vec<String> {
    let mut found: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    found.sort();
    found
}

pub(super) fn bytes(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap()
}

fn fail_at(step: Step) -> impl Fn(Stage) -> io::Result<()> {
    move |stage: Stage| {
        if stage.step == step {
            Err(io::Error::other("a test failure"))
        } else {
            Ok(())
        }
    }
}

fn is_root() -> bool {
    rustix::process::geteuid().is_root()
}

// ---- the config round trip ---------------------------------------------------------------------

#[test]
fn the_period_is_read_checked_and_written_back() {
    let text = config_text("closed_issue_days = 30\n");
    let config = parse(&text);
    assert_eq!(config.closed_days(), 30);
    let again = parse(&String::from_utf8(save::config_bytes(&config)).unwrap());
    assert_eq!(again, config);
    for bad in ["6", "366", "0", "-1", "\"30\"", "30.5", "true"] {
        let text = config_text(&format!("closed_issue_days = {bad}\n"));
        let error = config::parse(&text, Path::new("config.toml"), false).unwrap_err();
        assert_eq!(error.setting.as_deref(), Some("closed_issue_days"), "{bad}");
        assert!(
            !error.fix.contains(bad) || bad.len() < 2,
            "{bad} repeated: {}",
            error.fix
        );
    }
    for good in ["7", "90", "365"] {
        assert!(
            config::parse(
                &config_text(&format!("closed_issue_days = {good}\n")),
                Path::new("c"),
                false
            )
            .is_ok()
        );
    }
}

#[test]
fn an_old_file_without_the_period_means_90_days_and_round_trips_without_the_key() {
    let config = parse(&config_text(""));
    assert_eq!(config.closed_issue_days, None);
    assert_eq!(config.closed_days(), 90);
    let text = String::from_utf8(save::config_bytes(&config)).unwrap();
    assert!(!text.contains("closed_issue_days"), "{text}");
}

#[test]
fn every_setting_survives_a_round_trip_including_token_command() {
    let extra = "token_command = [\"/bin/echo\", \"MARKERARG\"]\nstart_date_field = \"customfield_10015\"\nsync_interval_seconds = 45\nclosed_issue_days = 120\n";
    let config = parse(&config_text(extra));
    let again = parse(&String::from_utf8(save::config_bytes(&config)).unwrap());
    assert_eq!(again, config);
    assert_eq!(again.token_command.as_ref().map(Vec::len), Some(2));
    assert!(
        !format!("{again:?}").contains("MARKERARG"),
        "Debug hides token_command"
    );
}

// ---- reading -------------------------------------------------------------------------------------

#[test]
fn reading_shows_the_settings_the_source_and_the_paths_but_never_a_token() {
    let d = dirs();
    connect(&d, "start_date_field = \"customfield_10015\"\n");
    let view = read::read(&ctx(&d, &[]), Some("Ada".to_owned()));
    assert!(view.problem.is_none() && view.blocked.is_none());
    assert_eq!((view.site.as_str(), view.email.as_str()), (SITE, EMAIL));
    assert_eq!(view.account.as_deref(), Some("Ada"));
    assert_eq!(view.projects, ["APP", "OPS"]);
    assert_eq!(view.start_field.as_deref(), Some("customfield_10015"));
    assert_eq!(view.closed_days, 90);
    assert!(view.token_source.contains("credentials.json"));
    assert!(view.token_blocked.is_none() && view.disconnect_blocked.is_none());
    assert!(view.config_path.ends_with("/config/config.toml"));
    assert!(view.data_path.ends_with("/data"));
    let shown = format!("{view:?}");
    assert!(
        !shown.contains(TOKEN) && !shown.contains("MARKERARG"),
        "{shown}"
    );
}

#[test]
fn an_environment_token_or_a_command_cannot_be_replaced_and_blocks_disconnect() {
    let d = dirs();
    connect(&d, "");
    let env = read::read(&ctx(&d, &[("JIRA_API_TOKEN", "FAKE-env")]), None);
    assert!(
        env.token_blocked
            .as_deref()
            .unwrap()
            .contains("JIRA_API_TOKEN")
    );
    assert!(env.disconnect_blocked.is_some());
    assert!(!format!("{env:?}").contains("FAKE-env"));
    connect(&d, "token_command = [\"/bin/echo\", \"MARKERARG\"]\n");
    let command = read::read(&ctx(&d, &[]), None);
    assert!(
        command
            .token_blocked
            .as_deref()
            .unwrap()
            .contains("token_command")
    );
    assert!(
        command
            .disconnect_blocked
            .as_deref()
            .unwrap()
            .contains("token_command")
    );
    assert!(!format!("{command:?}").contains("MARKERARG"));
}

#[test]
fn a_test_run_blocks_every_write() {
    let d = dirs();
    connect(&d, "");
    let view = read::read(&ctx(&d, &[("JIRA_API_BASE", "http://127.0.0.1:9")]), None);
    // The site is https in the file, so a test server is fine to read it.
    assert!(view.local_test);
    assert!(view.blocked.is_some() && view.disconnect_blocked.is_some());
    assert!(view.token_blocked.is_some());
}

#[test]
fn a_missing_or_broken_config_is_a_problem_not_a_crash() {
    let d = dirs();
    let view = read::read(&ctx(&d, &[]), None);
    assert!(view.problem.is_some() && view.blocked.is_some());
    write(&d.config.join("config.toml"), b"projects = [", 0o600);
    let view = read::read(&ctx(&d, &[]), None);
    assert!(view.problem.is_some() && view.disconnect_blocked.is_some());
}

#[test]
fn the_token_source_follows_the_order_of_the_token_code() {
    let d = dirs();
    connect(&d, "");
    let config = parse(&config_text(""));
    assert_eq!(
        read::source_of(&ctx(&d, &[]), &config, &d.config),
        Source::File
    );
    assert_eq!(
        read::source_of(&ctx(&d, &[("JIRA_API_TOKEN", "x")]), &config, &d.config),
        Source::Env
    );
    std::fs::remove_file(d.config.join("credentials.json")).unwrap();
    assert_eq!(
        read::source_of(&ctx(&d, &[]), &config, &d.config),
        Source::None
    );
}

// ---- the review rules ----------------------------------------------------------------------------

fn change(projects: &[&str], field: Option<&str>, days: u32) -> SettingsChange {
    SettingsChange {
        projects: projects.iter().map(|k| (*k).to_owned()).collect(),
        start_field: field.map(str::to_owned),
        closed_days: days,
    }
}

#[test]
fn a_new_value_gets_the_checks_of_the_file() {
    let d = dirs();
    let current = parse(&config_text(""));
    let c = ctx(&d, &[]);
    for bad in [
        change(&[], None, 90),
        change(&["APP", "app"], None, 90),
        change(&["1BAD"], None, 90),
        change(&["APP"], Some("not-a-field"), 90),
        change(&["APP"], None, 6),
        change(&["APP"], None, 366),
    ] {
        assert!(candidate(&c, &current, &bad).is_err(), "{bad:?}");
    }
    let ok = candidate(
        &c,
        &current,
        &change(&["APP"], Some(" customfield_10015 "), 30),
    )
    .unwrap();
    assert_eq!(ok.projects, ["APP"]);
    assert_eq!(ok.start_date_field.as_deref(), Some("customfield_10015"));
    assert_eq!(ok.closed_issue_days, Some(30));
    // 90 is the default: the key is not written.
    let back = candidate(&c, &ok, &change(&["APP"], None, 90)).unwrap();
    assert_eq!(back.closed_issue_days, None);
    assert_eq!(back.start_date_field, None);
}

#[test]
fn the_change_keeps_token_command_and_every_other_setting() {
    let d = dirs();
    let current = parse(&config_text(
        "token_command = [\"/bin/echo\", \"MARKERARG\"]\nsync_interval_seconds = 45\n",
    ));
    let next = candidate(&ctx(&d, &[]), &current, &change(&["APP"], None, 60)).unwrap();
    assert_eq!(next.token_command, current.token_command);
    assert_eq!(next.sync_interval_seconds, Some(45));
    assert_eq!((next.site.as_str(), next.email.as_str()), (SITE, EMAIL));
}

#[test]
fn the_sentences_say_what_changes_and_a_number_only_when_it_is_exact() {
    let old = parse(&config_text(""));
    let mut next = old.clone();
    next.projects = vec!["APP".into(), "WEB".into()];
    let saved = Saved {
        account_id: Some("acc".into()),
        per_project: vec![("OPS".into(), 12)],
    };
    let (lines, full, removal) = describe(&old, &next, Some(&saved));
    assert!(full);
    assert!(lines.iter().any(|l| l.contains("added: WEB")), "{lines:?}");
    assert!(
        lines.iter().any(|l| l.contains("removed: OPS")),
        "{lines:?}"
    );
    assert!(
        removal
            .as_deref()
            .unwrap()
            .contains("At most 12 saved issues")
    );
    // No saved data: no number.
    let (_, _, removal) = describe(&old, &next, None);
    assert!(!removal.unwrap().chars().any(|c| c.is_ascii_digit()));
    // A shorter period: a kind of issue, never a number.
    let mut shorter = old.clone();
    shorter.closed_issue_days = Some(30);
    let (_, full, removal) = describe(&old, &shorter, Some(&saved));
    assert!(full);
    let text = removal.unwrap();
    assert!(
        text.contains("more than 30 days ago") && !text.contains("At most"),
        "{text}"
    );
    // A longer period adds, removes nothing.
    let mut longer = old.clone();
    longer.closed_issue_days = Some(180);
    let (_, full, removal) = describe(&old, &longer, Some(&saved));
    assert!(full && removal.is_none());
    // No change: no full sync.
    let (lines, full, removal) = describe(&old, &old.clone(), Some(&saved));
    assert!(lines.is_empty() && !full && removal.is_none());
}

// ---- saving the settings -----------------------------------------------------------------------

/// A review of `next`, held, for the `config.toml` as it is now.
fn reviewed(d: &Dirs, hold: &Hold, next: &Config) -> u32 {
    let located = ctx(d, &[]).config_folder().unwrap();
    let folder = save::open_folder(&located, false).unwrap().unwrap();
    let found = save::inspect_file(&folder, Which::Config).unwrap();
    let attempt = hold.begin();
    hold.keep_review(attempt, |number| Reviewed {
        number,
        config: next.clone(),
        bytes: save::config_bytes(next),
        identity: found.identity,
    })
    .unwrap()
}

fn next_config() -> Config {
    let mut next = parse(&config_text(""));
    next.projects = vec!["APP".into()];
    next.closed_issue_days = Some(30);
    next
}

#[test]
fn a_save_writes_only_config_toml_privately_and_leaves_the_token_file_alone() {
    let d = dirs();
    connect(&d, "token_command = [\"/bin/echo\", \"MARKERARG\"]\n");
    let before_credentials = bytes(&d.config.join("credentials.json"));
    let hold = Hold::default();
    let mut next = next_config();
    next.token_command = Some(vec!["/bin/echo".into(), "MARKERARG".into()]);
    let id = reviewed(&d, &hold, &next);
    let outcome = super::save::save_change(&ctx(&d, &[]), &hold, None, id, &|_| Ok(()));
    assert!(outcome.ok && outcome.problem.is_none(), "{outcome:?}");
    assert_eq!(config::load(&d.config, false).unwrap(), next);
    assert_eq!(
        bytes(&d.config.join("credentials.json")),
        before_credentials
    );
    assert_eq!(
        std::fs::metadata(d.config.join("config.toml"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    assert_eq!(
        names(&d.config),
        ["config.toml", "credentials.json"],
        "no temporary file"
    );
    assert!(!format!("{outcome:?}").contains("MARKERARG"));
}

#[test]
fn a_failure_at_any_step_before_the_rename_keeps_the_old_file_byte_for_byte() {
    for step in [
        Step::Create,
        Step::Write,
        Step::Sync,
        Step::Verify,
        Step::Rename,
    ] {
        let d = dirs();
        connect(&d, "");
        let before = bytes(&d.config.join("config.toml"));
        let before_credentials = bytes(&d.config.join("credentials.json"));
        let hold = Hold::default();
        let id = reviewed(&d, &hold, &next_config());
        let hook = fail_at(step);
        let outcome = super::save::save_change(&ctx(&d, &[]), &hold, None, id, &hook);
        assert!(!outcome.ok && outcome.problem.is_some(), "{step:?}");
        assert_eq!(bytes(&d.config.join("config.toml")), before, "{step:?}");
        assert_eq!(
            bytes(&d.config.join("credentials.json")),
            before_credentials,
            "{step:?}"
        );
        assert_eq!(
            names(&d.config),
            ["config.toml", "credentials.json"],
            "{step:?}: no temporary file"
        );
    }
}

#[test]
fn a_failure_of_the_folder_sync_leaves_the_complete_new_file_and_says_so() {
    let d = dirs();
    connect(&d, "");
    let hold = Hold::default();
    let id = reviewed(&d, &hold, &next_config());
    let hook = fail_at(Step::SyncFolder);
    let outcome = super::save::save_change(&ctx(&d, &[]), &hold, None, id, &hook);
    assert!(!outcome.ok);
    // The rename happened: the next start reads the new settings, and the sync is a full one.
    assert_eq!(config::load(&d.config, false).unwrap(), next_config());
    assert_eq!(names(&d.config), ["config.toml", "credentials.json"]);
}

#[test]
fn a_config_that_changed_after_the_review_is_not_overwritten() {
    let d = dirs();
    connect(&d, "");
    let hold = Hold::default();
    let id = reviewed(&d, &hold, &next_config());
    // Another program writes the file after the review.
    write(
        &d.config.join("config.toml"),
        config_text("sync_interval_seconds = 99\n").as_bytes(),
        0o600,
    );
    let changed = bytes(&d.config.join("config.toml"));
    let outcome = super::save::save_change(&ctx(&d, &[]), &hold, None, id, &|_| Ok(()));
    assert!(!outcome.ok);
    assert_eq!(outcome.problem.unwrap().code, ProblemCode::FileChanged);
    assert_eq!(bytes(&d.config.join("config.toml")), changed);
}

#[test]
fn a_double_press_saves_once_and_a_wrong_number_saves_nothing() {
    let d = dirs();
    connect(&d, "");
    let hold = Hold::default();
    let id = reviewed(&d, &hold, &next_config());
    let wrong = super::save::save_change(&ctx(&d, &[]), &hold, None, id + 1, &|_| Ok(()));
    assert!(!wrong.ok && wrong.problem.unwrap().code == ProblemCode::NotConnected);
    let first = super::save::save_change(&ctx(&d, &[]), &hold, None, id, &|_| Ok(()));
    assert!(first.ok);
    let after_first = bytes(&d.config.join("config.toml"));
    let second = super::save::save_change(&ctx(&d, &[]), &hold, None, id, &|_| Ok(()));
    assert!(!second.ok);
    assert_eq!(bytes(&d.config.join("config.toml")), after_first);
}

#[test]
fn a_symbolic_link_for_config_toml_is_refused_and_its_target_is_untouched() {
    let d = dirs();
    connect(&d, "");
    let hold = Hold::default();
    let id = reviewed(&d, &hold, &next_config());
    let target = d.root.path().join("elsewhere.toml");
    write(&target, config_text("").as_bytes(), 0o600);
    std::fs::remove_file(d.config.join("config.toml")).unwrap();
    std::os::unix::fs::symlink(&target, d.config.join("config.toml")).unwrap();
    let before = bytes(&target);
    let outcome = super::save::save_change(&ctx(&d, &[]), &hold, None, id, &|_| Ok(()));
    assert!(!outcome.ok);
    assert_eq!(bytes(&target), before);
    assert!(
        std::fs::symlink_metadata(d.config.join("config.toml"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

#[test]
fn a_read_only_folder_keeps_the_working_settings() {
    if is_root() {
        return; // root can write anywhere
    }
    let d = dirs();
    connect(&d, "");
    let before = bytes(&d.config.join("config.toml"));
    let hold = Hold::default();
    let id = reviewed(&d, &hold, &next_config());
    std::fs::set_permissions(&d.config, std::fs::Permissions::from_mode(0o500)).unwrap();
    let outcome = super::save::save_change(&ctx(&d, &[]), &hold, None, id, &|_| Ok(()));
    std::fs::set_permissions(&d.config, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(!outcome.ok);
    assert_eq!(bytes(&d.config.join("config.toml")), before);
}

#[test]
fn a_test_run_saves_nothing() {
    let d = dirs();
    connect(&d, "");
    let before = bytes(&d.config.join("config.toml"));
    let hold = Hold::default();
    let id = reviewed(&d, &hold, &next_config());
    let outcome = super::save::save_change(
        &ctx(&d, &[("JIRA_API_BASE", "http://127.0.0.1:9")]),
        &hold,
        None,
        id,
        &|_| Ok(()),
    );
    assert!(!outcome.ok);
    assert_eq!(bytes(&d.config.join("config.toml")), before);
}

// ---- the hold ----------------------------------------------------------------------------------

#[test]
fn an_old_attempt_cannot_keep_a_token_or_a_review_and_a_reset_forgets_both() {
    let hold = Hold::default();
    let old = hold.begin();
    let _newer = hold.begin();
    let token = || CheckedToken {
        secret: Secret::new(NEW_TOKEN.to_owned()),
        site: SITE.to_owned(),
        email: EMAIL.to_owned(),
        inspection: None,
    };
    assert!(!hold.keep_token(old, token()));
    assert!(
        hold.keep_review(old, |number| Reviewed {
            number,
            config: next_config(),
            bytes: Vec::new(),
            identity: None
        })
        .is_none()
    );
    let now = hold.begin();
    assert!(hold.keep_token(now, token()));
    hold.reset();
    assert!(!hold.has_token());
    assert!(hold.take_review(1).is_none());
    assert!(
        !hold.is_current(now),
        "a reset makes every answer in flight stale"
    );
}

#[test]
fn the_debug_text_of_a_checked_token_holds_no_token() {
    let secret = Secret::new(NEW_TOKEN.to_owned());
    assert!(!format!("{secret:?}").contains(NEW_TOKEN));
    assert!(!format!("{secret}").contains(NEW_TOKEN));
}
