//! No test, script or build may call the real keychain. The real keychain type
//! is built in one place, `src/setup.rs`, and defined in `src/keychain.rs`.
//! This test fails if any other source, test or script names it.

use std::fs;
use std::path::{Path, PathBuf};

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if path.is_dir() {
            if name != "target" && name != "node_modules" && name != ".nsh" && name != ".git" {
                files(&path, out);
            }
        } else {
            out.push(path);
        }
    }
}

#[test]
fn only_setup_and_keychain_name_the_real_keychain() {
    // The name is built here so that this file does not contain it whole.
    let real = format!("{}{}", "System", "Keychain");
    let crate_path = format!("{}{}", "keyring", "::");
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = manifest.join("..").join("..");
    let mut all = Vec::new();
    files(manifest, &mut all);
    files(&root.join("scripts"), &mut all);
    files(&root.join("tests"), &mut all);
    assert!(
        all.len() > 10,
        "found only {} files: the walk is broken",
        all.len()
    );
    let allowed = [
        manifest.join("src").join("setup.rs"),
        manifest.join("src").join("keychain.rs"),
    ];
    let mut offenders = Vec::new();
    for path in all {
        if allowed.contains(&path) {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        if text.contains(&real) || text.contains(&crate_path) {
            offenders.push(path.display().to_string());
        }
    }
    assert!(
        offenders.is_empty(),
        "these files use the real keychain: {offenders:?}"
    );
    // And the real one is built in setup.rs.
    let setup = fs::read_to_string(manifest.join("src").join("setup.rs")).unwrap();
    assert!(setup.contains(&real));
}
