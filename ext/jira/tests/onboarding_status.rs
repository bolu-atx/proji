//! `Onboarding.status()`: whether to show onboarding, and why. No network, and `credentials.json`
//! only when no higher token source is set and no test server is in use.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use jira::onboarding::status::{EXAMPLE_SITE, decide};
use jira::onboarding::view::{Status, StatusReason};

use common::{
    EMAIL, FAKE_TOKEN, config_text, credentials_text, env_of, write_config, write_credentials,
};

fn status_in(dir: &Path, vars: &[(&str, &str)]) -> Status {
    let mut all = vec![("PROJI_CONFIG_DIR", dir.to_str().unwrap())];
    all.extend_from_slice(vars);
    decide(&env_of(&all), None)
}

fn example_config() -> String {
    format!("site = \"{EXAMPLE_SITE}\"\nemail = \"you@example.com\"\nprojects = [\"APP\"]\n")
}

fn example_credentials() -> String {
    format!(
        "{{\"site\": \"{EXAMPLE_SITE}\", \"email\": \"you@example.com\", \"token\": \"PASTE-YOUR-TOKEN-HERE\"}}\n"
    )
}

#[test]
fn no_files_means_not_set_up() {
    let dir = tempfile::tempdir().unwrap();
    let status = status_in(dir.path(), &[]);
    assert!(status.needed);
    assert_eq!(status.reason, StatusReason::NotSetUp);
    assert!(!status.can_start_over && !status.local_test);
    assert_eq!((status.site, status.email), (None, None));
}

#[test]
fn a_folder_that_does_not_exist_means_not_set_up() {
    let dir = tempfile::tempdir().unwrap();
    let status = status_in(&dir.path().join("not-there"), &[]);
    assert_eq!(status.reason, StatusReason::NotSetUp);
}

#[test]
fn the_example_files_mean_not_set_up_and_are_not_a_problem() {
    let dir = tempfile::tempdir().unwrap();
    write_config(dir.path(), &example_config());
    write_credentials(dir.path(), &example_credentials());
    let status = status_in(dir.path(), &[]);
    assert!(status.needed);
    assert_eq!(status.reason, StatusReason::NotSetUp);
    assert!(!status.can_start_over);
}

#[test]
fn a_real_config_with_no_token_needs_a_token_and_fills_in_the_site_and_email() {
    let dir = tempfile::tempdir().unwrap();
    write_config(dir.path(), &config_text(&["APP"]));
    let status = status_in(dir.path(), &[]);
    assert!(status.needed);
    assert_eq!(status.reason, StatusReason::NeedsToken);
    assert_eq!(
        status.site.as_deref(),
        Some("https://example.atlassian.net")
    );
    assert_eq!(status.email.as_deref(), Some(EMAIL));
    // The example token counts as no token too.
    write_credentials(
        dir.path(),
        &format!(
            "{{\"site\": \"https://example.atlassian.net\", \"email\": \"{EMAIL}\", \"token\": \"PASTE-YOUR-TOKEN-HERE\"}}"
        ),
    );
    assert_eq!(status_in(dir.path(), &[]).reason, StatusReason::NeedsToken);
}

#[test]
fn a_real_config_with_a_matching_token_file_is_ready() {
    let dir = tempfile::tempdir().unwrap();
    write_config(dir.path(), &config_text(&["APP"]));
    write_credentials(dir.path(), &credentials_text(FAKE_TOKEN));
    let status = status_in(dir.path(), &[]);
    assert!(!status.needed);
    assert_eq!(status.reason, StatusReason::Ready);
    assert!(status.message.contains("credentials.json"));
}

#[test]
fn a_broken_config_is_not_new_and_is_never_replaced_silently() {
    let dir = tempfile::tempdir().unwrap();
    for text in [
        "site = \"https://example.atlassian.net\"\nemail = \"nobody\"\nprojects = [\"APP\"]\n",
        "this is not toml [",
        "site = \"https://x.net\"\nunknown = 1\n",
        "site = \"https://example.atlassian.net\"\nemail = \"a@b.c\"\nprojects = []\n",
    ] {
        write_config(dir.path(), text);
        let status = status_in(dir.path(), &[("JIRA_API_TOKEN", FAKE_TOKEN)]);
        assert!(!status.needed, "{text}");
        assert_eq!(status.reason, StatusReason::BrokenConfig);
        assert!(status.can_start_over);
        assert!(
            status.message.contains("did not change the file"),
            "{}",
            status.message
        );
        assert!(status.message.contains("asks first"), "{}", status.message);
        common::assert_clean(&format!("{status:?}"));
    }
}

#[test]
fn an_unreadable_config_is_broken_not_new() {
    let dir = tempfile::tempdir().unwrap();
    write_config(dir.path(), &config_text(&["APP"]));
    std::fs::set_permissions(
        dir.path().join("config.toml"),
        std::fs::Permissions::from_mode(0o000),
    )
    .unwrap();
    let status = status_in(dir.path(), &[]);
    assert_eq!(status.reason, StatusReason::BrokenConfig);
    assert!(!status.needed);
}

#[test]
fn a_bad_config_folder_variable_is_broken_not_new() {
    let status = decide(&env_of(&[("PROJI_CONFIG_DIR", "relative/dir")]), None);
    assert_eq!(status.reason, StatusReason::BrokenConfig);
    assert!(!status.needed);
}

#[test]
fn a_higher_token_source_with_a_valid_config_means_ready_and_the_file_is_not_opened() {
    let dir = tempfile::tempdir().unwrap();
    write_config(dir.path(), &config_text(&["APP"]));
    // A file that would be an error (and a FIFO, which would block a blocking open).
    write_credentials(dir.path(), "not json at all");
    let status = status_in(dir.path(), &[("JIRA_API_TOKEN", FAKE_TOKEN)]);
    assert_eq!(status.reason, StatusReason::Ready);
    assert!(status.message.contains("JIRA_API_TOKEN"));
    std::fs::remove_file(dir.path().join("credentials.json")).unwrap();
    assert!(
        std::process::Command::new("mkfifo")
            .arg(dir.path().join("credentials.json"))
            .status()
            .unwrap()
            .success()
    );
    assert_eq!(
        status_in(dir.path(), &[("JIRA_API_TOKEN", FAKE_TOKEN)]).reason,
        StatusReason::Ready
    );
}

#[test]
fn token_command_with_a_valid_config_means_ready_and_the_command_is_never_run() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("ran");
    write_config(
        dir.path(),
        &format!(
            "{}token_command = [\"/usr/bin/touch\", \"{}\"]\n",
            config_text(&["APP"]),
            marker.display()
        ),
    );
    write_credentials(dir.path(), "not json at all");
    let status = status_in(dir.path(), &[]);
    assert_eq!(status.reason, StatusReason::Ready);
    assert!(status.message.contains("token_command"));
    assert!(
        !marker.exists(),
        "the command must not run to find the status"
    );
}

#[test]
fn a_test_server_means_ready_for_a_valid_config_and_credentials_json_is_not_opened() {
    let dir = tempfile::tempdir().unwrap();
    write_config(dir.path(), &config_text(&["APP"]));
    std::fs::write(dir.path().join("credentials.json"), "x").unwrap();
    std::fs::set_permissions(
        dir.path().join("credentials.json"),
        std::fs::Permissions::from_mode(0o000),
    )
    .unwrap();
    let status = status_in(dir.path(), &[("JIRA_API_BASE", "http://127.0.0.1:1")]);
    assert_eq!(status.reason, StatusReason::Ready);
    assert!(status.local_test && !status.needed);
}

#[test]
fn a_test_server_with_no_config_is_not_set_up_and_still_a_test() {
    let dir = tempfile::tempdir().unwrap();
    let status = status_in(dir.path(), &[("JIRA_API_BASE", "http://127.0.0.1:1")]);
    assert_eq!(status.reason, StatusReason::NotSetUp);
    assert!(status.needed && status.local_test);
}

#[test]
fn a_broken_or_foreign_token_file_is_not_new() {
    let dir = tempfile::tempdir().unwrap();
    write_config(dir.path(), &config_text(&["APP"]));
    for (content, mode) in [
        ("garbage", 0o600),
        (
            "{\"site\": \"https://other.atlassian.net\", \"email\": \"tester@example.com\", \"token\": \"t\"}",
            0o600,
        ),
        (
            "{\"site\": \"https://example.atlassian.net\", \"email\": \"other@example.com\", \"token\": \"t\"}",
            0o600,
        ),
        (
            "{\"site\": \"https://example.atlassian.net\", \"email\": \"tester@example.com\", \"token\": \"t\"}",
            0o644,
        ),
    ] {
        write_credentials(dir.path(), content);
        std::fs::set_permissions(
            dir.path().join("credentials.json"),
            std::fs::Permissions::from_mode(mode),
        )
        .unwrap();
        let status = status_in(dir.path(), &[]);
        assert_eq!(status.reason, StatusReason::BrokenToken, "{content}");
        assert!(!status.needed && status.can_start_over);
        assert!(status.message.contains("did not change the file"));
        common::assert_clean(&format!("{status:?}"));
    }
}

#[test]
fn an_empty_or_unusable_saved_token_is_broken_not_ready() {
    for token in ["", "  ", "FAKE\nsecond-line"] {
        let dir = tempfile::tempdir().unwrap();
        write_config(dir.path(), &config_text(&["APP"]));
        let site = jira::config::load(dir.path(), false).unwrap();
        let text = serde_json::json!({ "site": site.site, "email": site.email, "token": token })
            .to_string();
        write_credentials(dir.path(), &text);
        let status = status_in(dir.path(), &[]);
        assert_eq!(status.reason, StatusReason::BrokenToken, "{token:?}");
        assert!(!status.needed && status.can_start_over);
    }
}

#[test]
fn nothing_in_a_status_repeats_a_file_value() {
    let dir = tempfile::tempdir().unwrap();
    write_config(
        dir.path(),
        "site = \"https://example.atlassian.net\"\nemail = \"a@b.c\"\nprojects = [\"MARKERKEY\"]\ntoken = \"MARKERTOKEN\"\n",
    );
    let shown = format!("{:?}", status_in(dir.path(), &[]));
    assert!(
        !shown.contains("MARKERTOKEN") && !shown.contains("MARKERKEY"),
        "{shown}"
    );
}
