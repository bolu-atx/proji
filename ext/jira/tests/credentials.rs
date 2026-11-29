//! `credentials.json`: the file rules, the strict format, and that nothing from the file is ever
//! repeated. Every file here is made by the test in its own temporary folder, with a fake token.
//! Permissions are set directly. The process umask is never changed.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, Instant};

use jira::credentials::{
    CredentialsFailure as F, Facts, MAX_FILE_BYTES, PLACEHOLDER, check_file, check_folder, parse,
    read,
};

use common::{EMAIL, FAKE_TOKEN, SITE, credentials_text, write_credentials};

fn read_in(dir: &Path) -> Result<Option<String>, F> {
    read(dir, SITE, EMAIL).map(|found| found.map(|secret| secret.expose().to_owned()))
}

fn mode(path: &Path, bits: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(bits)).unwrap();
}

fn valid() -> String {
    credentials_text(FAKE_TOKEN)
}

fn parsed(text: &str) -> Result<String, F> {
    parse(text.as_bytes(), SITE, EMAIL)
}

// --- the file ------------------------------------------------------------------------

#[test]
fn a_missing_file_is_no_token_and_a_good_file_gives_its_token() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(read_in(dir.path()), Ok(None));
    write_credentials(dir.path(), &valid());
    assert_eq!(read_in(dir.path()), Ok(Some(FAKE_TOKEN.to_owned())));
    // A folder that does not exist has no file either.
    assert_eq!(read_in(&dir.path().join("not-there")), Ok(None));
}

#[test]
fn a_symbolic_link_is_refused_even_to_a_good_file() {
    let dir = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    write_credentials(elsewhere.path(), &valid());
    std::os::unix::fs::symlink(
        elsewhere.path().join("credentials.json"),
        dir.path().join("credentials.json"),
    )
    .unwrap();
    assert_eq!(read_in(dir.path()), Err(F::Symlink));
    // A link that points nowhere is refused the same way, not reported as "missing".
    let broken = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(
        "/nonexistent/target",
        broken.path().join("credentials.json"),
    )
    .unwrap();
    assert_eq!(read_in(broken.path()), Err(F::Symlink));
}

#[test]
fn a_linked_config_folder_is_refused_with_or_without_a_slash() {
    let real = tempfile::tempdir().unwrap();
    write_credentials(real.path(), &valid());
    let parent = tempfile::tempdir().unwrap();
    let link = parent.path().join("config");
    std::os::unix::fs::symlink(real.path(), &link).unwrap();
    assert_eq!(read_in(&link), Err(F::FolderLink));
    let with_slash = format!("{}/", link.display());
    assert_eq!(read_in(Path::new(&with_slash)), Err(F::FolderLink));
    // A link earlier in the path is followed.
    let inner = parent.path().join("inner");
    std::fs::create_dir(&inner).unwrap();
    mode(&inner, 0o700);
    write_credentials(&inner, &valid());
    let outer = tempfile::tempdir().unwrap();
    let up = outer.path().join("up");
    std::os::unix::fs::symlink(parent.path(), &up).unwrap();
    assert_eq!(read_in(&up.join("inner")), Ok(Some(FAKE_TOKEN.to_owned())));
}

#[test]
fn a_fifo_does_not_block_and_is_not_a_regular_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("credentials.json");
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    let started = Instant::now();
    // With a blocking open, this call would never return: no writer opens the FIFO.
    assert_eq!(read_in(dir.path()), Err(F::NotRegular));
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_folder_with_that_name_is_not_a_regular_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("credentials.json")).unwrap();
    assert_eq!(read_in(dir.path()), Err(F::NotRegular));
}

#[test]
fn a_second_hard_link_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    write_credentials(dir.path(), &valid());
    std::fs::hard_link(
        dir.path().join("credentials.json"),
        dir.path().join("other-name"),
    )
    .unwrap();
    assert_eq!(read_in(dir.path()), Err(F::Links));
}

#[test]
fn any_group_or_other_permission_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    write_credentials(dir.path(), &valid());
    let path = dir.path().join("credentials.json");
    for bits in [
        0o640,
        0o604,
        0o660,
        0o606,
        0o644,
        0o666,
        0o610,
        0o601,
        0o700 | 0o010,
        0o777,
        0o700,
        0o500,
        0o4600,
        0o2600,
        0o1600,
    ] {
        mode(&path, bits);
        assert_eq!(read_in(dir.path()), Err(F::Permissions), "{bits:o}");
    }
    for bits in [0o600, 0o400] {
        mode(&path, bits);
        assert_eq!(
            read_in(dir.path()),
            Ok(Some(FAKE_TOKEN.to_owned())),
            "{bits:o}"
        );
    }
}

#[test]
fn a_file_that_cannot_be_read_is_unreadable_not_missing() {
    let dir = tempfile::tempdir().unwrap();
    write_credentials(dir.path(), &valid());
    mode(&dir.path().join("credentials.json"), 0o000);
    assert_eq!(read_in(dir.path()), Err(F::Unreadable));
}

#[test]
fn the_size_limit_is_8_kib() {
    let dir = tempfile::tempdir().unwrap();
    let base = valid();
    let at_limit = format!("{base}{}", " ".repeat(MAX_FILE_BYTES as usize - base.len()));
    assert_eq!(at_limit.len() as u64, MAX_FILE_BYTES);
    write_credentials(dir.path(), &at_limit);
    assert_eq!(read_in(dir.path()), Ok(Some(FAKE_TOKEN.to_owned())));
    write_credentials(dir.path(), &format!("{at_limit} "));
    assert_eq!(read_in(dir.path()), Err(F::TooLarge));
    write_credentials(dir.path(), &format!("{base}{}", " ".repeat(1 << 20)));
    assert_eq!(read_in(dir.path()), Err(F::TooLarge));
}

#[test]
fn the_config_folder_must_not_be_writable_by_group_or_others() {
    let dir = tempfile::tempdir().unwrap();
    write_credentials(dir.path(), &valid());
    for bits in [0o775, 0o757, 0o777, 0o770, 0o707] {
        mode(dir.path(), bits);
        assert_eq!(read_in(dir.path()), Err(F::FolderWritable), "{bits:o}");
    }
    for bits in [0o700, 0o755, 0o750] {
        mode(dir.path(), bits);
        assert_eq!(
            read_in(dir.path()),
            Ok(Some(FAKE_TOKEN.to_owned())),
            "{bits:o}"
        );
    }
    // Without a file, the folder is not looked at: a folder that no token depends on is fine.
    let other = tempfile::tempdir().unwrap();
    mode(other.path(), 0o777);
    assert_eq!(read_in(other.path()), Ok(None));
    mode(other.path(), 0o700);
}

#[test]
fn the_owner_rules_work_on_the_facts_of_a_file_and_a_folder() {
    // A test cannot change an owner without root, so the rules are a function of the facts.
    let good = Facts {
        is_file: true,
        uid: 501,
        links: 1,
        mode: 0o600,
        size: 10,
    };
    assert_eq!(check_file(&good, 501), Ok(()));
    assert_eq!(check_file(&good, 502), Err(F::WrongOwner));
    assert_eq!(
        check_file(
            &Facts {
                is_file: false,
                ..good
            },
            501
        ),
        Err(F::NotRegular)
    );
    assert_eq!(check_file(&Facts { links: 2, ..good }, 501), Err(F::Links));
    assert_eq!(check_file(&Facts { links: 0, ..good }, 501), Err(F::Links));
    assert_eq!(
        check_file(
            &Facts {
                mode: 0o640,
                ..good
            },
            501
        ),
        Err(F::Permissions)
    );
    assert_eq!(
        check_file(
            &Facts {
                size: MAX_FILE_BYTES + 1,
                ..good
            },
            501
        ),
        Err(F::TooLarge)
    );
    // A file that is a regular file, owned by someone else and group-readable: the owner is
    // reported first (either is a reason to refuse).
    let other = Facts {
        uid: 0,
        mode: 0o644,
        ..good
    };
    assert!(check_file(&other, 501).is_err());

    let folder = Facts {
        is_file: false,
        uid: 501,
        links: 5,
        mode: 0o755,
        size: 0,
    };
    assert_eq!(check_folder(&folder, 501), Ok(()));
    assert_eq!(check_folder(&folder, 502), Err(F::FolderOwner));
    assert_eq!(
        check_folder(
            &Facts {
                mode: 0o775,
                ..folder
            },
            501
        ),
        Err(F::FolderWritable)
    );
    assert_eq!(
        check_folder(
            &Facts {
                mode: 0o757,
                ..folder
            },
            501
        ),
        Err(F::FolderWritable)
    );
    assert_eq!(
        check_folder(
            &Facts {
                mode: 0o1777,
                ..folder
            },
            501
        ),
        Err(F::FolderWritable)
    );
}

// --- the format ----------------------------------------------------------------------

#[test]
fn a_good_file_is_read_and_white_space_around_it_is_fine() {
    assert_eq!(parsed(&valid()), Ok(FAKE_TOKEN.to_owned()));
    assert_eq!(
        parsed(&format!("\n  {}  \n\n", valid())),
        Ok(FAKE_TOKEN.to_owned())
    );
    // Key order does not matter, and escapes in text are read.
    let text =
        format!("{{\"token\": \"a\\u0062c\", \"email\": \"{EMAIL}\", \"site\": \"{SITE}\"}}");
    assert_eq!(parsed(&text), Ok("abc".to_owned()));
}

#[test]
fn a_repeated_key_is_refused_even_when_serde_json_would_keep_the_last_one() {
    for text in [
        format!(
            "{{\"site\": \"{SITE}\", \"site\": \"https://other.example.net\", \"email\": \"{EMAIL}\", \"token\": \"t\"}}"
        ),
        format!(
            "{{\"site\": \"{SITE}\", \"email\": \"{EMAIL}\", \"email\": \"{EMAIL}\", \"token\": \"t\"}}"
        ),
        format!(
            "{{\"site\": \"{SITE}\", \"email\": \"{EMAIL}\", \"token\": \"t\", \"token\": \"t\"}}"
        ),
        format!(
            "{{\"site\": \"{SITE}\", \"email\": \"{EMAIL}\", \"token\": \"t\", \"extra\": 1, \"extra\": 2}}"
        ),
    ] {
        // The plain `Value` reader accepts the first three (and keeps the last).
        assert_eq!(parsed(&text), Err(F::Format), "{text}");
    }
}

#[test]
fn an_unknown_missing_or_misplaced_key_is_refused() {
    let with = |extra: &str| {
        format!("{{\"site\": \"{SITE}\", \"email\": \"{EMAIL}\", \"token\": \"t\"{extra}}}")
    };
    for extra in [
        ", \"user\": \"x\"",
        ", \"Token\": \"x\"",
        ", \"\": \"x\"",
        ", \"x\": {\"a\": [1,2]}",
    ] {
        assert_eq!(parsed(&with(extra)), Err(F::Format), "{extra}");
    }
    for missing in ["site", "email", "token"] {
        let mut fields = vec![
            ("site", SITE.to_owned()),
            ("email", EMAIL.to_owned()),
            ("token", "t".to_owned()),
        ];
        fields.retain(|(name, _)| *name != missing);
        let body: Vec<String> = fields
            .iter()
            .map(|(k, v)| format!("\"{k}\": \"{v}\""))
            .collect();
        assert_eq!(
            parsed(&format!("{{{}}}", body.join(", "))),
            Err(F::Format),
            "{missing}"
        );
    }
    assert_eq!(parsed("{}"), Err(F::Format));
}

#[test]
fn a_field_that_is_not_text_is_refused() {
    for bad in ["null", "5", "true", "[]", "{}", "[\"a\"]", "1.5"] {
        for field in ["site", "email", "token"] {
            let mut parts = vec![
                ("site", format!("\"{SITE}\"")),
                ("email", format!("\"{EMAIL}\"")),
                ("token", "\"t\"".to_owned()),
            ];
            for part in &mut parts {
                if part.0 == field {
                    part.1 = bad.to_owned();
                }
            }
            let body: Vec<String> = parts.iter().map(|(k, v)| format!("\"{k}\": {v}")).collect();
            assert_eq!(
                parsed(&format!("{{{}}}", body.join(", "))),
                Err(F::Format),
                "{field} {bad}"
            );
        }
    }
}

#[test]
fn anything_that_is_not_one_object_is_refused() {
    for text in [
        "".to_owned(),
        " ".to_owned(),
        "[]".to_owned(),
        "\"text\"".to_owned(),
        "5".to_owned(),
        "null".to_owned(),
        "{".to_owned(),
        format!("{} {}", valid().trim(), valid().trim()),
        format!("{}x", valid().trim()),
        format!("{} // comment", valid().trim()),
        format!("{},", valid().trim()),
        format!("\u{feff}{}", valid()),
        "{\"site\": }".to_owned(),
        format!("[{}]", valid().trim()),
        // Very deep nesting inside an unknown key must not crash or pass.
        format!("{{\"x\": {}1{}}}", "[".repeat(500), "]".repeat(500)),
    ] {
        assert_eq!(
            parsed(&text),
            Err(F::Format),
            "{}",
            &text[..text.len().min(40)]
        );
    }
    assert_eq!(parse(&[0xff, 0xfe], SITE, EMAIL), Err(F::Format));
    assert_eq!(parse(b"{\"site\": \"\xff\"}", SITE, EMAIL), Err(F::Format));
}

#[test]
fn the_site_and_email_follow_the_rules_of_config_toml() {
    let with = |site: &str, email: &str| {
        format!("{{\"site\": \"{site}\", \"email\": \"{email}\", \"token\": \"t\"}}")
    };
    // The site is normalized as in config.toml: a trailing slash and capitals are fine.
    assert_eq!(
        parsed(&with("https://EXAMPLE.atlassian.net/", EMAIL)),
        Ok("t".into())
    );
    for bad in [
        "http://example.atlassian.net",
        "example.atlassian.net",
        "https://u:p@example.atlassian.net",
        "https://example.atlassian.net/jira",
        "https://example.atlassian.net/?a=1",
        "",
    ] {
        assert_eq!(parsed(&with(bad, EMAIL)), Err(F::Format), "{bad}");
    }
    for bad in ["", "nobody", "a b@c.d", "a:b@c.d"] {
        assert_eq!(parsed(&with(SITE, bad)), Err(F::Format), "{bad}");
    }
}

#[test]
fn a_different_site_or_email_is_an_error_in_both_directions() {
    let with = |site: &str, email: &str| {
        format!("{{\"site\": \"{site}\", \"email\": \"{email}\", \"token\": \"t\"}}")
    };
    // The file names another site than config.toml, and the other way round.
    assert_eq!(
        parse(
            with("https://a.atlassian.net", EMAIL).as_bytes(),
            "https://b.atlassian.net",
            EMAIL
        ),
        Err(F::SiteDiffers)
    );
    assert_eq!(
        parse(
            with("https://b.atlassian.net", EMAIL).as_bytes(),
            "https://a.atlassian.net",
            EMAIL
        ),
        Err(F::SiteDiffers)
    );
    // Same host, another port or scheme-less variants are other sites.
    assert_eq!(
        parse(
            with("https://a.atlassian.net:8443", EMAIL).as_bytes(),
            "https://a.atlassian.net",
            EMAIL
        ),
        Err(F::SiteDiffers)
    );
    // The email is compared exactly: another letter case is another email.
    assert_eq!(
        parse(
            with(SITE, "Tester@example.com").as_bytes(),
            SITE,
            "tester@example.com"
        ),
        Err(F::EmailDiffers)
    );
    assert_eq!(
        parse(
            with(SITE, "tester@example.com").as_bytes(),
            SITE,
            "Tester@example.com"
        ),
        Err(F::EmailDiffers)
    );
    assert_eq!(
        parse(
            with(SITE, "other@example.com").as_bytes(),
            SITE,
            "tester@example.com"
        ),
        Err(F::EmailDiffers)
    );
}

#[test]
fn the_placeholder_is_never_a_token() {
    for token in [
        PLACEHOLDER.to_owned(),
        PLACEHOLDER.to_lowercase(),
        format!("  {PLACEHOLDER}\n"),
    ] {
        let text = format!(
            "{{\"site\": \"{SITE}\", \"email\": \"{EMAIL}\", \"token\": \"{}\"}}",
            token.replace('\n', "\\n")
        );
        assert_eq!(parsed(&text), Err(F::Placeholder), "{token:?}");
    }
    // It wins over a different site: the example in the message has another site.
    let example = format!(
        "{{\"site\": \"https://example.atlassian.net\", \"email\": \"you@example.com\", \"token\": \"{PLACEHOLDER}\"}}"
    );
    assert_eq!(
        parse(
            example.as_bytes(),
            "https://real.atlassian.net",
            "me@real.com"
        ),
        Err(F::Placeholder)
    );
}

// --- nothing from the file is repeated -----------------------------------------------

#[test]
fn no_error_repeats_a_key_a_value_or_a_piece_of_the_file() {
    const PIECES: [&str; 6] = [
        "SECRETKEY",
        "SECRETVALUE",
        "secret-host",
        "secret@mail",
        "TOKENPIECE",
        "quux",
    ];
    let cases = [
        // unknown key and value
        "{\"SECRETKEY\": \"SECRETVALUE\"}".to_owned(),
        // a pasted token that reads as a key
        "{\"TOKENPIECE=quux\": 1, \"site\": \"https://secret-host.example\"}".to_owned(),
        // a bad type
        "{\"site\": \"https://secret-host.example\", \"email\": \"secret@mail.example\", \"token\": [\"TOKENPIECE\"]}".to_owned(),
        // a repeated key
        "{\"site\": \"https://secret-host.example\", \"site\": \"https://secret-host.example\", \"email\": \"secret@mail.example\", \"token\": \"TOKENPIECE\"}".to_owned(),
        // a different site and email
        "{\"site\": \"https://secret-host.example\", \"email\": \"secret@mail.example\", \"token\": \"TOKENPIECE\"}".to_owned(),
        "{\"site\": \"https://example.atlassian.net\", \"email\": \"secret@mail.example\", \"token\": \"TOKENPIECE\"}".to_owned(),
        // syntax error with text
        "{\"site\": \"https://secret-host.example\", TOKENPIECE quux".to_owned(),
        // data after the object
        format!("{} SECRETVALUE", valid().trim()),
    ];
    for text in cases {
        let error = parsed(&text).unwrap_err();
        let shown = format!("{error:?}");
        for piece in PIECES {
            assert!(!shown.contains(piece), "{piece} in {shown}");
        }
    }
}
