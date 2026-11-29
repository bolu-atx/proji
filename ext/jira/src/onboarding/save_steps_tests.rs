// Tests of a failure at every step of the save, and of a file that changed after the person
// agreed. NONE HAVE BEEN RUN. See save_tests.rs.

use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::config;
use crate::credentials::{self, CredentialsFailure as F};
use crate::folders::Located;
use crate::report::ProblemCode;
use crate::secret::Secret;

use super::review::save_problem;
use super::save::{self, Content, Stage, Step, Which};
use super::test_session::*;

// --- a failure at every step ----------------------------------------------------------

fn hook_failing(which: Which, step: Step) -> impl Fn(Stage) -> io::Result<()> {
    move |stage| {
        if stage == (Stage { which, step }) {
            Err(io::Error::other("injected"))
        } else {
            Ok(())
        }
    }
}

#[test]
fn a_failure_at_every_step_leaves_a_safe_state_and_no_temporary_file() {
    let steps = [
        Step::Create,
        Step::Write,
        Step::Sync,
        Step::Verify,
        Step::Rename,
        Step::SyncFolder,
    ];
    for which in [Which::Credentials, Which::Config] {
        for step in steps {
            let dir = tempfile::tempdir().unwrap();
            write(dir.path(), "config.toml", &old_config(), 0o644);
            write(dir.path(), "credentials.json", &old_credentials(), 0o600);
            let session = primed(dir.path(), &[], &["APP"]);
            assert!(session.review(NEW_SITE, EMAIL).ok);
            let result = session.save_with(NEW_SITE, EMAIL, true, &hook_failing(which, step));
            let label = format!("{which:?} {step:?}");
            assert!(!result.ok && !result.saved, "{label}");
            let problem = result.problem.clone().unwrap();
            assert_eq!(problem.code, ProblemCode::SaveFailed, "{label}");
            assert_eq!(
                names(dir.path()),
                ["config.toml", "credentials.json"],
                "{label}: a temporary file is left"
            );
            clean(&format!("{result:?}"));
            let credentials_new = read_all(dir.path(), "credentials.json").contains("acme");
            let config_new = read_all(dir.path(), "config.toml").contains("acme");
            // Where in the order did it stop?
            let (want_credentials, want_config) = match (which, step) {
                (Which::Credentials, Step::SyncFolder) => (true, false),
                (Which::Credentials, _) => (false, false),
                (Which::Config, Step::SyncFolder) => (true, true),
                (Which::Config, _) => (true, false),
            };
            assert_eq!(
                (credentials_new, config_new),
                (want_credentials, want_config),
                "{label}"
            );
            // A half-finished save never releases the token: the files do not agree on a site,
            // or both are the new ones.
            if credentials_new && !config_new {
                assert_eq!(
                    credentials::read(dir.path(), OLD_SITE, OLD_EMAIL).err(),
                    Some(F::SiteDiffers),
                    "{label}"
                );
                assert_eq!(config::load(dir.path(), false).unwrap().site, OLD_SITE);
            }
            if !credentials_new {
                assert_eq!(
                    credentials::read(dir.path(), OLD_SITE, OLD_EMAIL)
                        .unwrap()
                        .unwrap()
                        .expose(),
                    "OLDTOKENMARKER",
                    "{label}"
                );
            }
            assert!(
                session.token_held(),
                "{label}: a failed save keeps the token for another try"
            );
        }
    }
}

#[test]
fn a_failure_with_no_old_files_leaves_nothing_or_only_a_token_that_no_config_names() {
    for (which, step, credentials_written) in [
        (Which::Credentials, Step::Rename, false),
        (Which::Config, Step::Create, true),
        (Which::Config, Step::Rename, true),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let session = primed(dir.path(), &[], &["APP"]);
        assert!(session.review(NEW_SITE, EMAIL).ok);
        assert!(
            !session
                .save_with(NEW_SITE, EMAIL, false, &hook_failing(which, step))
                .ok
        );
        assert_eq!(
            dir.path().join("credentials.json").exists(),
            credentials_written
        );
        assert!(!dir.path().join("config.toml").exists());
        // With no config.toml, the app is "not set up": the check never gets to the token.
        assert!(config::load(dir.path(), false).is_err());
        assert!(names(dir.path()).iter().all(|n| !n.ends_with(".tmp")));
    }
}

#[test]
fn the_temporary_file_is_private_random_exclusive_and_complete_before_it_replaces_anything() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "credentials.json", &old_credentials(), 0o600);
    let session = primed(dir.path(), &[], &["APP"]);
    assert!(session.review(NEW_SITE, EMAIL).ok);
    let seen: std::sync::Mutex<Vec<(String, u32, u64)>> = Default::default();
    let path = PathBuf::from(dir.path());
    let hook = |stage: Stage| -> io::Result<()> {
        if stage
            == (Stage {
                which: Which::Credentials,
                step: Step::Rename,
            })
        {
            for name in names(&path).into_iter().filter(|n| n.ends_with(".tmp")) {
                let meta = std::fs::metadata(path.join(&name)).unwrap();
                seen.lock()
                    .unwrap()
                    .push((name, meta.permissions().mode() & 0o777, meta.len()));
            }
            // The old file is still the old file until the rename.
            assert!(read_all(&path, "credentials.json").contains("OLDTOKENMARKER"));
        }
        Ok(())
    };
    assert!(session.save_with(NEW_SITE, EMAIL, true, &hook).saved);
    let seen = seen.into_inner().unwrap();
    assert_eq!(seen.len(), 1);
    let (name, mode, length) = &seen[0];
    assert!(
        name.starts_with(".credentials.json.")
            && name.ends_with(".tmp")
            && name.len() == ".credentials.json.".len() + 24 + 4,
        "{name}"
    );
    assert_eq!(*mode, 0o600);
    assert!(
        *length > 40,
        "all of the file was written before the rename"
    );
    // Two saves use two names.
    let a = save_name_of_two();
    assert_ne!(a.0, a.1);
}

fn save_name_of_two() -> (String, String) {
    let one = tempfile::tempdir().unwrap();
    let found: std::sync::Mutex<Vec<String>> = Default::default();
    for _ in 0..2 {
        let session = primed(one.path(), &[], &["APP"]);
        let _ = session.review(NEW_SITE, EMAIL);
        let path = one.path().to_path_buf();
        let hook = |stage: Stage| -> io::Result<()> {
            if stage
                == (Stage {
                    which: Which::Credentials,
                    step: Step::Rename,
                })
            {
                found.lock().unwrap().push(
                    names(&path)
                        .into_iter()
                        .find(|n| n.ends_with(".tmp"))
                        .unwrap(),
                );
            }
            Ok(())
        };
        let _ = session.save_with(NEW_SITE, EMAIL, true, &hook);
    }
    let found = found.into_inner().unwrap();
    (found[0].clone(), found[1].clone())
}

// --- a file that changed after the person agreed --------------------------------------

#[test]
fn a_file_that_changed_after_the_yes_is_not_replaced() {
    for (name, how) in [
        ("credentials.json", "append"),
        ("credentials.json", "same size, new file"),
        ("config.toml", "append"),
        ("config.toml", "same size, new file"),
        ("config.toml", "removed"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "config.toml", &old_config(), 0o644);
        write(dir.path(), "credentials.json", &old_credentials(), 0o600);
        let session = primed(dir.path(), &[], &["APP"]);
        assert!(session.review(NEW_SITE, EMAIL).needs_confirmation);
        let path = dir.path().join(name);
        let original = std::fs::read_to_string(&path).unwrap();
        match how {
            "append" => std::fs::write(&path, format!("{original}# changed\n")).unwrap(),
            "removed" => std::fs::remove_file(&path).unwrap(),
            _ => {
                // The same size and content, but another file (another inode).
                let copy = dir.path().join("copy");
                std::fs::write(&copy, &original).unwrap();
                std::fs::set_permissions(&copy, std::fs::Permissions::from_mode(0o600)).unwrap();
                std::fs::rename(&copy, &path).unwrap();
            }
        }
        let result = session.save(NEW_SITE, EMAIL, true);
        let label = format!("{name} {how}");
        assert!(!result.ok, "{label}");
        assert_eq!(
            result.problem.as_ref().unwrap().code,
            ProblemCode::FileChanged,
            "{label}"
        );
        assert!(
            result
                .problem
                .as_ref()
                .unwrap()
                .fix
                .contains(if name == "config.toml" {
                    "credentials.json was already replaced"
                } else {
                    "Nothing was saved"
                }),
            "{label}"
        );
        // The changed file is exactly as the other program left it.
        match how {
            "append" => assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                format!("{original}# changed\n")
            ),
            "removed" => assert!(!path.exists()),
            _ => assert_eq!(std::fs::read_to_string(&path).unwrap(), original),
        }
        assert!(
            names(dir.path()).iter().all(|n| !n.ends_with(".tmp")),
            "{label}"
        );
        if name == "credentials.json" {
            assert!(
                read_all(dir.path(), "config.toml").contains("old.atlassian.net"),
                "{label}: config.toml was not written"
            );
        }
    }
}

#[test]
fn a_file_that_appears_after_the_review_is_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let session = primed(dir.path(), &[], &["APP"]);
    assert!(session.review(NEW_SITE, EMAIL).ok);
    write(
        dir.path(),
        "credentials.json",
        "SOMEONE ELSE MADE THIS",
        0o600,
    );
    let result = session.save(NEW_SITE, EMAIL, false);
    assert_eq!(result.problem.unwrap().code, ProblemCode::FileChanged);
    assert_eq!(
        read_all(dir.path(), "credentials.json"),
        "SOMEONE ELSE MADE THIS"
    );
    assert_eq!(names(dir.path()), ["credentials.json"]);
}

#[test]
fn a_read_back_that_does_not_match_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let located = Located {
        path: dir.path().to_path_buf(),
        overridden: true,
    };
    let folder = save::open_folder(&located, true).unwrap().unwrap();
    let inspection = save::inspect(&folder).unwrap();
    let token = Secret::new(TOKEN.to_owned());
    let real = config::Config {
        site: NEW_SITE.into(),
        email: EMAIL.into(),
        projects: vec!["APP".into()],
        token_command: None,
        start_date_field: None,
        sync_interval_seconds: None,
        closed_issue_days: None,
    };
    let wrong = config::Config {
        projects: vec!["OPS".into()],
        ..real.clone()
    };
    let credentials = save::credentials_bytes(NEW_SITE, EMAIL, &token);
    let config_text = save::config_bytes(&real);
    let files = save::Files {
        credentials: &credentials,
        config: Some(&config_text),
        site: NEW_SITE,
        email: EMAIL,
        token: &token,
        expect: &wrong,
    };
    assert_eq!(
        save::write_files(&folder, &files, &inspection, &|_| Ok(())),
        Err(save::SaveError::ReadBack)
    );
    let files = save::Files {
        expect: &real,
        ..files
    };
    let inspection = save::inspect(&folder).unwrap();
    assert_eq!(
        save::write_files(&folder, &files, &inspection, &|_| Ok(())),
        Ok(())
    );
}

#[test]
fn files_are_classified_by_what_they_hold() {
    let dir = tempfile::tempdir().unwrap();
    let located = Located {
        path: dir.path().to_path_buf(),
        overridden: true,
    };
    let folder = save::open_folder(&located, false).unwrap().unwrap();
    assert_eq!(
        save::inspect_file(&folder, Which::Credentials)
            .unwrap()
            .content,
        Content::Absent
    );
    for (text, want) in [
        ("", Content::Empty),
        (" \n\t ", Content::Empty),
        ("garbage", Content::Real),
        (
            "{\"site\": \"https://your-company.invalid\", \"email\": \"you@example.com\", \"token\": \"PASTE-YOUR-TOKEN-HERE\"}",
            Content::Example,
        ),
        (
            "{\"site\": \"https://other.atlassian.net\", \"email\": \"a@b.c\", \"token\": \"PASTE-YOUR-TOKEN-HERE\"}",
            Content::Example,
        ),
        (old_credentials().as_str(), Content::Real),
    ] {
        write(dir.path(), "credentials.json", text, 0o600);
        assert_eq!(
            save::inspect_file(&folder, Which::Credentials)
                .unwrap()
                .content,
            want,
            "{text}"
        );
    }
    write(dir.path(), "config.toml", &"x".repeat(70_000), 0o644);
    assert_eq!(
        save::inspect_file(&folder, Which::Config).unwrap().content,
        Content::Real
    );
    // Opening is relative to the open folder: a link in the name is a refusal, not a read.
    std::fs::remove_file(dir.path().join("config.toml")).unwrap();
    std::os::unix::fs::symlink("/etc/hosts", dir.path().join("config.toml")).unwrap();
    assert!(save::inspect_file(&folder, Which::Config).is_err());
}

#[test]
fn nothing_in_a_save_problem_holds_a_token_a_typed_value_or_file_content() {
    use save::SaveError::*;
    let dir = Path::new("/some/where/Application Support/com.boluatx.proji");
    for error in [
        Folder(F::Unreadable),
        Folder(F::FolderOwner),
        Folder(F::FolderWritable),
        Folder(F::FolderLink),
        CreateFolder,
        Refused(Which::Credentials, F::Symlink),
        Refused(Which::Config, F::NotRegular),
        Changed(Which::Config),
        Failed(Which::Credentials, Step::Rename),
        Failed(Which::Config, Step::SyncFolder),
        ReadBack,
    ] {
        let problem = save_problem(error, dir);
        let shown = format!("{problem:?}");
        assert!(!shown.is_empty());
        clean(&shown);
    }
}
