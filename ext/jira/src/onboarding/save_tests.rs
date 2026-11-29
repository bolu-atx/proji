// Tests of the real save: the folder, each file and the yes. NONE HAVE BEEN RUN. They inject the
// state of a session (no network). Every file is made by the test, in its own temporary folder, with
// fake values. Permissions are set directly: the process umask is never changed.

use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use std::sync::Arc;

use crate::config;
use crate::credentials::{self, CredentialsFailure as F, Facts};
use crate::folders::Located;
use crate::report::ProblemCode;
use crate::secret::Secret;

use super::projects::{Listed, Project};
use super::review::save_problem;
use super::save::{self, Which};
use super::session::{Conn, Session};
use super::test_session::*;

// --- a new save -----------------------------------------------------------------------

#[test]
fn a_new_save_writes_both_files_privately_and_reads_them_back_with_the_normal_code() {
    let dir = tempfile::tempdir().unwrap();
    let session = primed(dir.path(), &[], &["APP", "WEB"]);
    let review = session.review(NEW_SITE, EMAIL);
    assert!(
        review.ok && !review.needs_confirmation && !review.local_test,
        "{review:?}"
    );
    assert_eq!(
        review
            .files
            .iter()
            .map(|f| f.action.as_str())
            .collect::<Vec<_>>(),
        ["new", "new"]
    );
    assert!(review.files[0].path.ends_with("/credentials.json"));
    let saved = session.save(NEW_SITE, EMAIL, false);
    assert!(saved.ok && saved.saved && !saved.local_test, "{saved:?}");
    assert_eq!(saved.title, "You're ready");
    assert!(saved.summary.contains(NEW_SITE));
    assert_eq!(
        names(dir.path()),
        ["config.toml", "credentials.json"],
        "no temporary file is left"
    );
    for name in ["config.toml", "credentials.json"] {
        assert_eq!(mode_of(&dir.path().join(name)), 0o600, "{name}");
    }
    let loaded = config::load(dir.path(), false).unwrap();
    assert_eq!(
        (loaded.site.as_str(), loaded.email.as_str()),
        (NEW_SITE, EMAIL)
    );
    assert_eq!(loaded.projects, ["APP", "WEB"]);
    let token = credentials::read(dir.path(), NEW_SITE, EMAIL)
        .unwrap()
        .unwrap();
    assert_eq!(token.expose(), TOKEN);
    assert!(
        !session.token_held(),
        "the token is forgotten after the save"
    );
    clean(&format!("{review:?} {saved:?}"));
    // Made with the crates: valid JSON and TOML, with the token escaped.
    let json: serde_json::Value =
        serde_json::from_str(&read_all(dir.path(), "credentials.json")).unwrap();
    assert_eq!(json["token"], TOKEN);
}

#[test]
fn a_folder_that_does_not_exist_is_created_private_and_a_save_makes_nothing_before_the_end() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("a").join("b").join("config");
    let session = primed(&dir, &[], &["APP"]);
    let review = session.review(NEW_SITE, EMAIL);
    assert!(review.ok, "{review:?}");
    assert!(!dir.exists(), "reviewing creates nothing");
    assert!(session.save(NEW_SITE, EMAIL, false).saved);
    for folder in [&dir, &dir.parent().unwrap().to_path_buf()] {
        assert_eq!(mode_of(folder), 0o700);
    }
    assert_eq!(names(&dir), ["config.toml", "credentials.json"]);
}

#[test]
fn an_existing_folder_keeps_its_permissions_unless_it_is_the_normal_folder_with_group_write() {
    // A folder chosen by PROJI_CONFIG_DIR is never changed. 0755 is fine and stays 0755.
    let dir = tempfile::tempdir().unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(primed(dir.path(), &[], &["APP"]).review(NEW_SITE, EMAIL).ok);
    assert!(
        primed(dir.path(), &[], &["APP"])
            .save(NEW_SITE, EMAIL, false)
            .ok
    );
    assert_eq!(mode_of(dir.path()), 0o755);
    // A chosen folder that others can write to is refused with the credentials text, and unchanged.
    let open = tempfile::tempdir().unwrap();
    std::fs::set_permissions(open.path(), std::fs::Permissions::from_mode(0o775)).unwrap();
    let session = primed(open.path(), &[], &["APP"]);
    let review = session.review(NEW_SITE, EMAIL);
    assert!(!review.ok);
    let problem = review.problem.unwrap();
    assert_eq!(problem.title, "Other users can change the config folder");
    assert!(problem.fix.contains("chmod go-w '"), "{}", problem.fix);
    assert_eq!(mode_of(open.path()), 0o775);
    assert!(names(open.path()).is_empty());
    std::fs::set_permissions(open.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn proji_s_own_normal_folder_with_group_write_is_tightened_to_0700() {
    let home = tempfile::tempdir().unwrap();
    let normal = home
        .path()
        .join("Library")
        .join("Application Support")
        .join("com.boluatx.proji");
    std::fs::create_dir_all(&normal).unwrap();
    std::fs::set_permissions(&normal, std::fs::Permissions::from_mode(0o775)).unwrap();
    let session = Arc::new(Session::new(
        env(&[]),
        Some(home.path().to_path_buf()),
        timeouts(),
    ));
    {
        let mut inner = session.lock();
        inner.conn = Some(Conn {
            address: NEW_SITE.to_owned(),
            email: EMAIL.to_owned(),
        });
        inner.held = Some(Secret::new(TOKEN.to_owned()));
        inner.listed = Some(Listed {
            projects: vec![Project {
                key: "APP".into(),
                name: String::new(),
            }],
            truncated: false,
            skipped: 0,
        });
        inner.selected = vec!["APP".to_owned()];
    }
    // Reviewing looks at the files only. Opening the folder for the save tightens it.
    let _ = session.review(NEW_SITE, EMAIL);
    let located = Located {
        path: normal.clone(),
        overridden: false,
    };
    assert!(save::open_folder(&located, false).unwrap().is_some());
    assert_eq!(mode_of(&normal), 0o700);
}

// --- what a file is, and the yes ------------------------------------------------------

#[test]
fn the_example_files_and_empty_files_are_replaced_without_a_yes() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "config.toml",
        "site = \"https://your-company.invalid\"\nemail = \"you@example.com\"\nprojects = [\"APP\"]\n",
        0o644,
    );
    write(
        dir.path(),
        "credentials.json",
        "{\"site\": \"https://your-company.invalid\", \"email\": \"you@example.com\", \"token\": \"PASTE-YOUR-TOKEN-HERE\"}\n",
        0o600,
    );
    let session = primed(dir.path(), &[], &["APP"]);
    let review = session.review(NEW_SITE, EMAIL);
    assert!(
        review.ok && !review.needs_confirmation && review.confirm_text.is_none(),
        "{review:?}"
    );
    assert!(
        review
            .files
            .iter()
            .all(|f| f.action == "replace" && f.note.contains("example"))
    );
    assert!(session.save(NEW_SITE, EMAIL, false).saved);
    assert_eq!(config::load(dir.path(), false).unwrap().site, NEW_SITE);

    let blank = tempfile::tempdir().unwrap();
    write(blank.path(), "config.toml", "  \n", 0o600);
    write(blank.path(), "credentials.json", "", 0o600);
    let session = primed(blank.path(), &[], &["APP"]);
    let review = session.review(NEW_SITE, EMAIL);
    assert!(!review.needs_confirmation);
    assert!(
        review
            .files
            .iter()
            .all(|f| f.action == "new" && f.note.contains("empty"))
    );
    assert!(session.save(NEW_SITE, EMAIL, false).saved);
}

#[test]
fn real_files_are_replaced_only_after_a_yes_and_the_review_never_shows_what_is_in_them() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "config.toml", &old_config(), 0o644);
    write(dir.path(), "credentials.json", &old_credentials(), 0o600);
    let session = primed(dir.path(), &[], &["APP"]);
    let review = session.review(NEW_SITE, EMAIL);
    assert!(review.ok && review.needs_confirmation, "{review:?}");
    let question = review.confirm_text.clone().unwrap();
    assert!(
        question.contains("credentials.json") && question.contains("config.toml"),
        "{question}"
    );
    assert!(
        review
            .files
            .iter()
            .all(|f| f.action == "replace" && f.note.contains("your own content"))
    );
    clean(&format!("{review:?}"));
    // No yes: refused, and not one byte changed.
    let before = (
        read_all(dir.path(), "config.toml"),
        read_all(dir.path(), "credentials.json"),
    );
    let refused = session.save(NEW_SITE, EMAIL, false);
    assert!(!refused.ok && refused.problem.as_ref().unwrap().code == ProblemCode::ConfirmNeeded);
    assert_eq!(
        before,
        (
            read_all(dir.path(), "config.toml"),
            read_all(dir.path(), "credentials.json")
        )
    );
    assert!(session.token_held(), "the token is kept: nothing was saved");
    // A yes.
    let saved = session.save(NEW_SITE, EMAIL, true);
    assert!(saved.ok && saved.saved, "{saved:?}");
    clean(&format!("{saved:?}"));
    assert_eq!(
        credentials::read(dir.path(), NEW_SITE, EMAIL)
            .unwrap()
            .unwrap()
            .expose(),
        TOKEN
    );
}

#[test]
fn a_valid_old_config_keeps_token_command_and_start_date_field_and_says_which_come_first() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "config.toml", &old_config(), 0o644);
    let session = primed(dir.path(), &[], &["APP"]);
    let review = session.review(NEW_SITE, EMAIL);
    let notes = review.notes.join(" ");
    assert!(
        notes.contains("keeps token_command and start_date_field"),
        "{notes}"
    );
    assert!(
        notes.contains("will not use the new token until you remove token_command"),
        "{notes}"
    );
    clean(&review.notes.join(" "));
    assert!(session.save(NEW_SITE, EMAIL, true).saved);
    let loaded = config::load(dir.path(), false).unwrap();
    assert_eq!(
        loaded.token_command.as_deref(),
        Some(&["/bin/echo".to_owned(), "MARKERARG".to_owned()][..])
    );
    assert_eq!(
        loaded.start_date_field.as_deref(),
        Some("customfield_10015")
    );
    assert_eq!(
        (loaded.site.as_str(), loaded.projects.clone()),
        (NEW_SITE, vec!["APP".to_owned()])
    );
}

#[test]
fn a_valid_old_sync_interval_is_kept_when_config_toml_is_rewritten() {
    let dir = tempfile::tempdir().unwrap();
    let old = format!("{}sync_interval_seconds = 120\n", old_config());
    write(dir.path(), "config.toml", &old, 0o644);
    let session = primed(dir.path(), &[], &["APP"]);
    let review = session.review(NEW_SITE, EMAIL);
    let notes = review.notes.join(" ");
    assert!(notes.contains("sync_interval_seconds"), "{notes}");
    assert!(session.save(NEW_SITE, EMAIL, true).saved);
    let loaded = config::load(dir.path(), false).unwrap();
    assert_eq!(loaded.sync_interval_seconds, Some(120));
    assert_eq!(loaded.projects, vec!["APP".to_owned()]);
}

#[test]
fn a_config_that_already_says_the_same_is_left_alone_byte_for_byte() {
    let dir = tempfile::tempdir().unwrap();
    let same = format!(
        "# my own comment\nsite = \"{NEW_SITE}\"\nemail = \"{EMAIL}\"\nprojects = [\"WEB\", \"APP\"]\n"
    );
    write(dir.path(), "config.toml", &same, 0o644);
    let before = std::fs::metadata(dir.path().join("config.toml")).unwrap();
    let session = primed(dir.path(), &[], &["APP", "WEB"]);
    let review = session.review(NEW_SITE, EMAIL);
    assert!(review.ok && !review.needs_confirmation, "{review:?}");
    assert_eq!(review.files[1].action, "unchanged");
    assert!(session.save(NEW_SITE, EMAIL, false).saved);
    let after = std::fs::metadata(dir.path().join("config.toml")).unwrap();
    assert_eq!(read_all(dir.path(), "config.toml"), same);
    assert_eq!(
        (before.ino(), before.mode() & 0o777),
        (after.ino(), after.mode() & 0o777),
        "not even rewritten"
    );
    assert_eq!(
        credentials::read(dir.path(), NEW_SITE, EMAIL)
            .unwrap()
            .unwrap()
            .expose(),
        TOKEN
    );
}

#[test]
fn a_broken_old_config_needs_a_yes_and_none_of_its_settings_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "config.toml",
        "this is [ not toml MARKERARG",
        0o644,
    );
    let session = primed(dir.path(), &[], &["APP"]);
    let review = session.review(NEW_SITE, EMAIL);
    assert!(review.needs_confirmation);
    assert!(
        review
            .notes
            .join(" ")
            .contains("none of its settings are kept")
    );
    clean(&format!("{review:?}"));
    assert!(session.save(NEW_SITE, EMAIL, true).saved);
}

#[test]
fn a_token_source_that_comes_first_is_named_never_shown() {
    let dir = tempfile::tempdir().unwrap();
    let session = primed(
        dir.path(),
        &[("JIRA_API_TOKEN", "ENVTOKENMARKER")],
        &["APP"],
    );
    let review = session.review(NEW_SITE, EMAIL);
    let notes = review.notes.join(" ");
    assert!(
        notes.contains("JIRA_API_TOKEN is set") && notes.contains("Remove that variable"),
        "{notes}"
    );
    assert!(!format!("{review:?}").contains("ENVTOKENMARKER"));
    let saved = session.save(NEW_SITE, EMAIL, false);
    assert!(saved.saved && saved.notes.join(" ").contains("JIRA_API_TOKEN"));
    assert!(!format!("{saved:?}").contains("ENVTOKENMARKER"));
}

// --- things that are refused ----------------------------------------------------------

#[test]
fn a_link_a_folder_or_a_fifo_in_the_place_of_a_file_is_refused_and_nothing_changes() {
    for (name, kind) in [
        ("credentials.json", "link"),
        ("config.toml", "link"),
        ("config.toml", "dangling"),
        ("credentials.json", "folder"),
        ("config.toml", "fifo"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let target = elsewhere.path().join("target");
        std::fs::write(&target, "UNTOUCHED").unwrap();
        let path = dir.path().join(name);
        match kind {
            "link" => std::os::unix::fs::symlink(&target, &path).unwrap(),
            "dangling" => std::os::unix::fs::symlink(elsewhere.path().join("gone"), &path).unwrap(),
            "folder" => std::fs::create_dir(&path).unwrap(),
            _ => assert!(
                std::process::Command::new("mkfifo")
                    .arg(&path)
                    .status()
                    .unwrap()
                    .success()
            ),
        }
        let session = primed(dir.path(), &[], &["APP"]);
        let review = session.review(NEW_SITE, EMAIL);
        assert!(!review.ok, "{name} {kind}");
        let problem = review.problem.unwrap();
        assert_eq!(problem.code, ProblemCode::SaveFailed);
        assert!(
            problem
                .title
                .contains(&format!("{name} cannot be replaced")),
            "{}",
            problem.title
        );
        assert!(problem.fix.contains("Nothing was saved"));
        assert!(!session.save(NEW_SITE, EMAIL, true).ok);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "UNTOUCHED");
        assert!(std::fs::symlink_metadata(&path).is_ok());
        assert_eq!(
            names(dir.path()).len(),
            1,
            "{name} {kind}: nothing else was made"
        );
    }
}

#[test]
fn a_folder_that_is_a_link_is_refused() {
    let real = tempfile::tempdir().unwrap();
    let parent = tempfile::tempdir().unwrap();
    let link = parent.path().join("config");
    std::os::unix::fs::symlink(real.path(), &link).unwrap();
    let session = primed(&link, &[], &["APP"]);
    let review = session.review(NEW_SITE, EMAIL);
    assert!(!review.ok);
    assert_eq!(
        review.problem.unwrap().title,
        "The config folder is a symbolic link"
    );
    assert!(names(real.path()).is_empty());
}

#[test]
fn the_owner_rules_work_on_the_facts_of_a_target() {
    let mine = Facts {
        is_file: true,
        uid: 501,
        links: 1,
        mode: 0o644,
        size: 3,
    };
    assert_eq!(save::check_target(&mine, 501), Ok(()));
    assert_eq!(save::check_target(&mine, 502), Err(F::WrongOwner));
    assert_eq!(
        save::check_target(
            &Facts {
                is_file: false,
                ..mine
            },
            501
        ),
        Err(F::NotRegular)
    );
    // A file that is group-readable is fine to replace: the new one is private.
    assert_eq!(
        save::check_target(
            &Facts {
                mode: 0o666,
                ..mine
            },
            501
        ),
        Ok(())
    );
    let problem = save_problem(
        save::SaveError::Refused(Which::Config, F::WrongOwner),
        Path::new("/x"),
    );
    assert!(problem.fix.contains("belongs to another user"));
    let problem = save_problem(save::SaveError::Folder(F::FolderOwner), Path::new("/x"));
    assert_eq!(problem.title, "The config folder belongs to another user");
}

#[test]
fn a_save_is_refused_if_test_mode_changed_after_the_review() {
    use std::sync::atomic::{AtomicBool, Ordering};
    for starts_local in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut session = primed(dir.path(), &[], &["APP"]);
        let local = Arc::new(AtomicBool::new(starts_local));
        let (flag, path) = (local.clone(), dir.path().as_os_str().to_owned());
        Arc::get_mut(&mut session).unwrap().env = Arc::new(move |name| match name {
            "PROJI_CONFIG_DIR" => Some(path.clone()),
            "JIRA_API_BASE" if flag.load(Ordering::SeqCst) => Some("http://127.0.0.1:9".into()),
            _ => None,
        });
        assert!(session.review(NEW_SITE, EMAIL).ok);
        local.store(!starts_local, Ordering::SeqCst);
        let result = session.save(NEW_SITE, EMAIL, true);
        assert!(!result.ok && !result.saved);
        assert!(!dir.path().join("credentials.json").exists());
        assert!(!dir.path().join("config.toml").exists());
    }
}
