//! Story 8.6: the permission file is read strictly and saved privately. Nothing here makes a request.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use super::*;
use crate::folders::Located;

const SITE: &str = "https://proji-test.invalid";

fn permission() -> Permission {
    Permission {
        site: SITE.to_owned(),
        account_id: "acc-1".to_owned(),
        project: Project {
            id: "10".to_owned(),
            key: "APP".to_owned(),
        },
        actions: ACTIONS.to_vec(),
    }
}

fn write_text(dir: &Path, text: &str, mode: u32) {
    let path = dir.join(file::FILE_NAME);
    let _ = std::fs::remove_file(&path);
    std::fs::write(&path, text).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
}

fn good_text() -> String {
    String::from_utf8(file::bytes(&permission())).unwrap()
}

#[test]
fn the_file_holds_exactly_the_five_keys() {
    assert_eq!(file::parse(good_text().as_bytes()), Ok(permission()));
    let good = good_text();
    let without = |key: &str| {
        good.lines()
            .filter(|line| !line.starts_with(key))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let mut bad: Vec<String> = ["site", "account", "project_id", "project_key", "actions"]
        .iter()
        .map(|key| without(key))
        .collect();
    bad.push(format!("{good}\nextra = \"1\""));
    bad.push(format!("{good}\nsite = \"{SITE}\""));
    bad.push(format!("{good}\n[more]\na = 1"));
    bad.push(good.replace("\"10\"", "10"));
    bad.push(good.replace(SITE, "http://proji-test.invalid"));
    // A word that this build does not know. An older build reads a file that allows moves like this.
    bad.push(good.replace("\"comment\"", "\"rank\""));
    bad.push(good.replace("\"move\"", "\"later\""));
    bad.push(good.replace("\"comment\"", "\"status\""));
    bad.push(good.replace("\"comment\"", "1"));
    bad.push(format!("{}\nactions = []", without("actions")));
    bad.push(format!("{}\nactions = \"status\"", without("actions")));
    bad.push(String::new());
    bad.push("not toml {".to_owned());
    for text in bad {
        assert_eq!(
            file::parse(text.as_bytes()),
            Err(file::Failure::Format),
            "{text}"
        );
    }
}

#[test]
fn the_file_is_read_only_if_it_is_private_and_none_means_none() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(file::read(dir.path()), Ok(None));
    write_text(dir.path(), &good_text(), 0o600);
    assert_eq!(file::read(dir.path()), Ok(Some(permission())));
    for mode in [0o644, 0o640, 0o660, 0o700] {
        write_text(dir.path(), &good_text(), mode);
        assert!(
            matches!(file::read(dir.path()), Err(file::Failure::File(_))),
            "{mode:o}"
        );
    }
    write_text(dir.path(), &good_text(), 0o600);
    std::fs::hard_link(dir.path().join(file::FILE_NAME), dir.path().join("second")).unwrap();
    assert!(matches!(
        file::read(dir.path()),
        Err(file::Failure::File(_))
    ));
    std::fs::remove_file(dir.path().join(file::FILE_NAME)).unwrap();
    std::os::unix::fs::symlink(dir.path().join("second"), dir.path().join(file::FILE_NAME))
        .unwrap();
    assert!(matches!(
        file::read(dir.path()),
        Err(file::Failure::File(_))
    ));
    write_text(dir.path(), &"#".repeat(9000), 0o600);
    assert!(matches!(
        file::read(dir.path()),
        Err(file::Failure::File(_))
    ));
}

#[test]
fn saving_makes_a_private_file_that_reads_back_and_clearing_removes_it() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    let folder = Located {
        path: dir.path().to_owned(),
        overridden: true,
    };
    assert_eq!(file::clear(&folder), Ok(()));
    file::write(&folder, &permission()).unwrap();
    let mut second = permission();
    second.actions = vec![Action::Labels];
    file::write(&folder, &second).unwrap();
    assert_eq!(file::read(dir.path()), Ok(Some(second)));
    let mode = std::fs::metadata(dir.path().join(file::FILE_NAME))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o7777, 0o600);
    let names: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, [file::FILE_NAME], "no temporary file is left");
    let mut broken = permission();
    broken.actions.clear();
    assert_eq!(file::write(&folder, &broken), Err(file::Failure::Format));
    file::clear(&folder).unwrap();
    assert_eq!(file::read(dir.path()), Ok(None));
}
