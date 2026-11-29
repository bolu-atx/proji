// Shared by the save tests (save_tests.rs and save_steps_tests.rs): fake values, a session whose
// state is set directly (no network), and small file helpers. NONE OF THE TESTS HAVE BEEN RUN.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use crate::api::Timeouts;
use crate::secret::Secret;

use super::projects::{Listed, Project};
use super::session::{Conn, Session};

pub(super) const TOKEN: &str = "FAKE-onboarding-token-9d41=?";
pub(super) const NEW_SITE: &str = "https://acme.atlassian.net";
pub(super) const EMAIL: &str = "new@example.com";
pub(super) const OLD_SITE: &str = "https://old.atlassian.net";
pub(super) const OLD_EMAIL: &str = "old@example.com";

pub(super) fn env(vars: &[(&str, &str)]) -> super::session::EnvFn {
    let map: std::collections::HashMap<String, std::ffi::OsString> = vars
        .iter()
        .map(|(k, v)| ((*k).to_owned(), std::ffi::OsString::from(*v)))
        .collect();
    Arc::new(move |name| map.get(name).cloned())
}

pub(super) fn timeouts() -> Timeouts {
    Timeouts {
        connect: Duration::from_secs(1),
        total: Duration::from_secs(1),
    }
}

/// A session in `dir`, already connected to `NEW_SITE` with `projects` selected. No request is
/// made: the state is set directly.
pub(super) fn primed(dir: &Path, vars: &[(&str, &str)], projects: &[&str]) -> Arc<Session> {
    let mut all = vec![("PROJI_CONFIG_DIR", dir.to_str().unwrap())];
    all.extend_from_slice(vars);
    let session = Arc::new(Session::new(env(&all), None, timeouts()));
    {
        let mut inner = session.lock();
        inner.conn = Some(Conn {
            address: NEW_SITE.to_owned(),
            email: EMAIL.to_owned(),
        });
        inner.held = Some(Secret::new(TOKEN.to_owned()));
        inner.listed = Some(Listed {
            projects: ["APP", "OPS", "WEB"]
                .iter()
                .map(|k| Project {
                    key: (*k).to_owned(),
                    name: String::new(),
                })
                .collect(),
            truncated: false,
            skipped: 0,
        });
        inner.selected = projects.iter().map(|k| (*k).to_owned()).collect();
    }
    session
}

pub(super) fn write(dir: &Path, name: &str, content: &str, mode: u32) {
    std::fs::write(dir.join(name), content).unwrap();
    std::fs::set_permissions(dir.join(name), std::fs::Permissions::from_mode(mode)).unwrap();
}

pub(super) fn old_config() -> String {
    format!(
        "site = \"{OLD_SITE}\"\nemail = \"{OLD_EMAIL}\"\nprojects = [\"OLD\"]\ntoken_command = [\"/bin/echo\", \"MARKERARG\"]\nstart_date_field = \"customfield_10015\"\n"
    )
}

pub(super) fn old_credentials() -> String {
    format!(
        "{{\"site\": \"{OLD_SITE}\", \"email\": \"{OLD_EMAIL}\", \"token\": \"OLDTOKENMARKER\"}}\n"
    )
}

pub(super) fn names(dir: &Path) -> Vec<String> {
    let mut found: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    found.sort();
    found
}

pub(super) fn read_all(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap()
}

pub(super) fn mode_of(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

pub(super) fn clean(text: &str) {
    for marker in [
        "MARKERARG",
        "OLDTOKENMARKER",
        "FAKE-onboarding-token",
        "customfield_10015",
    ] {
        assert!(!text.contains(marker), "{marker} in {text}");
    }
}
