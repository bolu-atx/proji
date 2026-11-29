//! The settings file: what is accepted, and that no error repeats a value.

mod common;

use std::path::Path;

use jira::config::{self, ConfigErrorKind};

use common::config_text;

fn parse(text: &str) -> Result<config::Config, config::ConfigError> {
    config::parse(text, Path::new("/cfg/config.toml"), false)
}

#[test]
fn a_full_file_is_read() {
    let text = r#"
site = "https://example.atlassian.net/"
email = "me@example.com"
projects = ["APP", "OPS", "web_2"]
token_command = ["op", "read", "op://vault/jira/token"]
start_date_field = "customfield_10015"
"#;
    let config = parse(text).unwrap();
    assert_eq!(config.site, "https://example.atlassian.net");
    assert_eq!(config.email, "me@example.com");
    assert_eq!(config.projects, ["APP", "OPS", "web_2"]);
    assert_eq!(
        config.token_command.unwrap(),
        ["op", "read", "op://vault/jira/token"]
    );
    assert_eq!(
        config.start_date_field.as_deref(),
        Some("customfield_10015")
    );
}

#[test]
fn the_optional_settings_may_be_left_out() {
    let config = parse(&config_text(&["APP"])).unwrap();
    assert_eq!(config.token_command, None);
    assert_eq!(config.start_date_field, None);
}

#[test]
fn a_missing_required_setting_names_it() {
    for (drop, name) in [
        ("site", "site"),
        ("email", "email"),
        ("projects", "projects"),
    ] {
        let text: String = config_text(&["APP"])
            .lines()
            .filter(|line| !line.starts_with(drop))
            .map(|line| format!("{line}\n"))
            .collect();
        let error = parse(&text).unwrap_err();
        assert_eq!(error.kind, ConfigErrorKind::Invalid);
        assert_eq!(error.setting.as_deref(), Some(name));
        assert!(error.fix.contains(name), "{}", error.fix);
    }
}

#[test]
fn an_unknown_key_is_refused() {
    let text = format!("{}colour = \"red\"\n", config_text(&["APP"]));
    let error = parse(&text).unwrap_err();
    // The name of an unknown key is never repeated: it could be a pasted token.
    assert_eq!(error.setting, None);
    assert!(!error.fix.contains("colour"), "{}", error.fix);
    assert!(error.fix.contains("does not know"), "{}", error.fix);
    assert!(error.fix.contains("site, email, projects"), "{}", error.fix);
}

#[test]
fn a_token_key_is_refused_without_showing_its_value() {
    for key in ["token", "api_token", "password", "secret", "Token"] {
        let text = format!(
            "{}{key} = \"{}\"\n",
            config_text(&["APP"]),
            common::FAKE_TOKEN
        );
        let error = parse(&text).unwrap_err();
        // Only our own constant is shown, never the spelling from the file.
        let constant = key.to_ascii_lowercase();
        assert_eq!(error.setting.as_deref(), Some(constant.as_str()));
        assert!(error.fix.contains("must not hold a token"), "{}", error.fix);
        assert!(
            error.fix.contains(&format!("`{constant}`")),
            "{}",
            error.fix
        );
        let shown = format!("{error:?} {error}");
        common::assert_clean(&shown);
    }
}

#[test]
fn a_value_of_the_wrong_type_is_never_repeated() {
    // A token pasted into the wrong setting must not come back in the error.
    for text in [
        format!(
            "site = \"https://example.atlassian.net\"\nemail = \"{t}\"\nprojects = \"{t}\"\n",
            t = common::FAKE_TOKEN
        ),
        format!(
            "site = 7\nemail = \"a@b.c\"\nprojects = [\"{}\"]\n",
            common::FAKE_TOKEN
        ),
        format!(
            "site = \"https://x.net\"\nemail = \"a@b.c\"\nprojects = [\"APP\"]\ntoken_command = \"{}\"\n",
            common::FAKE_TOKEN
        ),
        format!(
            "site = \"https://x.net\"\nemail = \"a@b.c\"\nprojects = [\"APP\"]\nstart_date_field = \"{}\"\n",
            common::FAKE_TOKEN
        ),
        format!(
            "site = \"https://x.net\"\nemail = \"{}\"\nprojects = [\"APP\"]\n",
            common::FAKE_TOKEN
        ),
        format!(
            "site = \"{}\"\nemail = \"a@b.c\"\nprojects = [\"APP\"]\n",
            common::FAKE_TOKEN
        ),
        format!(
            "site = \"https://x.net\"\nemail = \"a@b.c\"\nprojects = [\"{}\"]\n",
            common::FAKE_TOKEN
        ),
    ] {
        let error = parse(&text).unwrap_err();
        let shown = format!("{error:?} {error}");
        common::assert_clean(&shown);
    }
}

#[test]
fn bad_toml_syntax_names_the_line_and_never_the_text() {
    let text = format!(
        "site = \"https://x.net\"\nemail = \"{}\n",
        common::FAKE_TOKEN
    );
    let error = parse(&text).unwrap_err();
    assert_eq!(error.kind, ConfigErrorKind::Invalid);
    assert!(error.fix.contains("line 2"), "{}", error.fix);
    common::assert_clean(&error.fix);
}

#[test]
fn only_an_https_site_is_accepted() {
    let with = |site: &str| format!("site = \"{site}\"\nemail = \"a@b.c\"\nprojects = [\"APP\"]\n");
    assert!(parse(&with("https://example.atlassian.net")).is_ok());
    for bad in [
        "http://example.atlassian.net",
        "example.atlassian.net",
        "ftp://example.atlassian.net",
        "https://user:pass@example.atlassian.net",
        "https://example.atlassian.net/jira",
        "https://example.atlassian.net/?a=1",
        "https://example.atlassian.net/#x",
        "https://",
        "",
    ] {
        let error = parse(&with(bad)).unwrap_err();
        assert_eq!(error.setting.as_deref(), Some("site"), "{bad}");
    }
}

#[test]
fn http_is_accepted_only_for_a_local_api_base() {
    let text = "site = \"http://127.0.0.1:8080\"\nemail = \"a@b.c\"\nprojects = [\"APP\"]\n";
    assert!(parse(text).is_err());
    let config = config::parse(text, Path::new("/cfg/config.toml"), true).unwrap();
    assert_eq!(config.site, "http://127.0.0.1:8080");
}

#[test]
fn project_keys_must_be_filled_valid_and_unique() {
    let with = |projects: &str| {
        format!("site = \"https://x.net\"\nemail = \"a@b.c\"\nprojects = {projects}\n")
    };
    for (bad, hint) in [
        ("[]", "at least one"),
        ("[\"APP\", \"\"]", "empty project key at position 2"),
        ("[\"APP\", \"app\"]", "duplicate project key at position 2"),
        ("[\"APP\", \"APP\"]", "duplicate"),
        ("[\"A P\"]", "Fix the project key at position 1"),
        ("[\"1APP\"]", "Fix the project key"),
        ("[\"APP\\\" OR 1=1\"]", "Fix the project key"),
        ("[\"A/../B\"]", "Fix the project key"),
        ("[1]", "list of texts"),
    ] {
        let error = parse(&with(bad)).unwrap_err();
        assert_eq!(error.setting.as_deref(), Some("projects"), "{bad}");
        assert!(error.fix.contains(hint), "{bad}: {}", error.fix);
    }
}

#[test]
fn the_email_must_look_like_an_address() {
    for bad in ["", "nobody", "@b.c", "a@", "a b@c.d", "a:b@c.d", "a@b\n.c"] {
        let text = format!("site = \"https://x.net\"\nemail = {bad:?}\nprojects = [\"APP\"]\n");
        let error = parse(&text).unwrap_err();
        assert_eq!(error.setting.as_deref(), Some("email"), "{bad:?}");
    }
}

#[test]
fn token_command_needs_a_program_first() {
    let with = |value: &str| {
        format!(
            "site = \"https://x.net\"\nemail = \"a@b.c\"\nprojects = [\"APP\"]\ntoken_command = {value}\n"
        )
    };
    for bad in ["[]", "[\"\"]", "\"op read\"", "[1]", "[\"a\", 2]"] {
        let error = parse(&with(bad)).unwrap_err();
        assert_eq!(error.setting.as_deref(), Some("token_command"), "{bad}");
    }
    assert!(parse(&with("[\"/usr/bin/true\"]")).is_ok());
}

#[test]
fn the_start_field_must_be_a_custom_field_id() {
    let with = |value: &str| {
        format!(
            "site = \"https://x.net\"\nemail = \"a@b.c\"\nprojects = [\"APP\"]\nstart_date_field = {value}\n"
        )
    };
    for bad in [
        "\"\"",
        "\"Start date\"",
        "\"customfield_\"",
        "\"customfield_1a\"",
        "\"duedate\"",
        "5",
    ] {
        let error = parse(&with(bad)).unwrap_err();
        assert_eq!(error.setting.as_deref(), Some("start_date_field"), "{bad}");
    }
}

#[test]
fn loading_reports_a_missing_unreadable_and_good_file() {
    let dir = tempfile::tempdir().unwrap();
    let missing = config::load(dir.path(), false).unwrap_err();
    assert_eq!(missing.kind, ConfigErrorKind::NotFound);
    assert!(missing.fix.contains("config.toml"));

    // A folder where the file should be.
    std::fs::create_dir(dir.path().join("config.toml")).unwrap();
    let unreadable = config::load(dir.path(), false).unwrap_err();
    assert_eq!(unreadable.kind, ConfigErrorKind::Unreadable);
    std::fs::remove_dir(dir.path().join("config.toml")).unwrap();

    // Not UTF-8.
    std::fs::write(dir.path().join("config.toml"), [0xff, 0xfe, 0x00]).unwrap();
    assert_eq!(
        config::load(dir.path(), false).unwrap_err().kind,
        ConfigErrorKind::Unreadable
    );

    // Too large.
    std::fs::write(dir.path().join("config.toml"), vec![b'#'; 70 * 1024]).unwrap();
    assert_eq!(
        config::load(dir.path(), false).unwrap_err().kind,
        ConfigErrorKind::Unreadable
    );

    common::write_config(dir.path(), &config_text(&["APP"]));
    assert_eq!(config::load(dir.path(), false).unwrap().projects, ["APP"]);
}

const PASTED: &str = "ATATTfake-proji-test-7f3a91c2";

#[test]
fn a_pasted_token_that_reads_as_a_key_is_never_repeated() {
    // Atlassian tokens contain `=`, so TOML reads `NAME=value` as a key and a
    // value. The name must never come back, in a top-level key, a dotted key, a
    // quoted key, a nested table or an array of tables.
    let top = config_text(&["APP"]);
    for (label, extra) in [
        ("key and value", format!("{PASTED}=12345678\n")),
        ("dotted key", format!("{PASTED}.inner = 1\n")),
        ("quoted key", format!("\"{PASTED}=more=12345678\" = 1\n")),
        ("table", format!("[{PASTED}]\ninner = 12345678\n")),
        (
            "array of tables",
            format!("[[{PASTED}]]\ninner = 12345678\n"),
        ),
        (
            "nested under a known key",
            format!("[projects]\n{PASTED} = 12345678\n"),
        ),
        ("under a token key", format!("token.{PASTED} = 12345678\n")),
        ("two unknown keys", format!("{PASTED}=1\nother{PASTED}=2\n")),
    ] {
        // A table header must come after the top-level keys, so the extra text
        // goes last. `projects` is already set above, so for that case replace it.
        let text = if label == "nested under a known key" {
            format!("site = \"https://x.net\"\nemail = \"a@b.c\"\n{extra}")
        } else {
            format!("{top}{extra}")
        };
        let error = parse(&text).unwrap_err();
        let shown = format!("{error:?} {error}");
        assert!(!shown.contains("ATATT"), "{label}: {shown}");
        assert!(!shown.contains("12345678"), "{label}: {shown}");
        assert!(!shown.contains("7f3a91c2"), "{label}: {shown}");
    }
}

#[test]
fn the_config_hides_token_command_in_debug_output() {
    let text = format!(
        "{}token_command = [\"op\", \"read\", \"{}\"]\n",
        config_text(&["APP"]),
        common::FAKE_TOKEN
    );
    let config = parse(&text).unwrap();
    assert_eq!(config.token_command.as_ref().unwrap().len(), 3);
    for shown in [format!("{config:?}"), format!("{config:#?}")] {
        common::assert_clean(&shown);
        assert!(!shown.contains("read"), "{shown}");
        assert!(shown.contains("token_command: true"), "{shown}");
    }
    let plain = parse(&config_text(&["APP"])).unwrap();
    assert!(format!("{plain:?}").contains("token_command: false"));
}

#[test]
fn at_most_fifty_projects_are_accepted() {
    let keys = |count: usize| -> String {
        (0..count)
            .map(|n| format!("P{n}"))
            .collect::<Vec<_>>()
            .join("\", \"")
    };
    let with = |count: usize| {
        format!(
            "site = \"https://x.net\"\nemail = \"a@b.c\"\nprojects = [\"{}\"]\n",
            keys(count)
        )
    };
    assert_eq!(parse(&with(50)).unwrap().projects.len(), 50);
    let error = parse(&with(51)).unwrap_err();
    assert_eq!(error.setting.as_deref(), Some("projects"));
    assert!(error.fix.contains("at most 50"), "{}", error.fix);
}

#[test]
fn sync_interval_seconds_is_optional_with_a_default_of_30() {
    let config = parse(&config_text(&["APP"])).unwrap();
    assert_eq!(config.sync_interval_seconds, None);
    assert_eq!(config.sync_interval(), 30);
}

#[test]
fn sync_interval_seconds_accepts_10_to_3600_and_nothing_else() {
    let with = |value: &str| {
        parse(&format!(
            "site = \"https://x.net\"\nemail = \"a@b.c\"\nprojects = [\"APP\"]\nsync_interval_seconds = {value}\n"
        ))
    };
    for good in ["10", "30", "3600"] {
        let config = with(good).unwrap();
        assert_eq!(config.sync_interval().to_string(), good);
    }
    for bad in [
        "9", "3601", "0", "-30", "30.0", "\"30\"", "true", "[30]", "1e2",
    ] {
        let error = with(bad).unwrap_err();
        assert_eq!(error.kind, ConfigErrorKind::Invalid, "{bad}");
        assert_eq!(
            error.setting.as_deref(),
            Some("sync_interval_seconds"),
            "{bad}"
        );
    }
}
