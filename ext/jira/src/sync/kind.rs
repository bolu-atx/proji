//! Which kind of sync runs: a full sync or a delta. Pure rules, no network and no SQL.
//!
//! A full sync is needed if (a) no sync has succeeded, (b) the start field changed, (c) the configured
//! project keys (as a set, as written in the settings) differ from the keys of the last full sync
//! (the saved list, never the `projects` table: Jira can return a renamed key), or (d) the file has no
//! such list (a version 1 file). A delta also gives way to a full sync if the last sync is more than
//! 24 hours old or is in the future, or if the last full sync is 30 minutes old or older (a saved time
//! in the future counts as old).

use std::collections::BTreeSet;
use std::time::{Duration, SystemTime};

use nsh_core::prelude::PropEnum;

use crate::store::read::StoredState;
use crate::sync::clock::parse_stamp;

/// What a sync reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum Kind {
    /// Every page of every project. The only kind that removes issues.
    Full,
    /// Only the issues that changed since the last sync. It removes nothing.
    Delta,
}

/// The longest time since the last successful sync for which a delta is still allowed.
pub const DELTA_LIMIT: Duration = Duration::from_secs(24 * 3600);
/// The time between full syncs.
pub const FULL_EVERY: Duration = Duration::from_secs(30 * 60);

/// The settings that decide the kind and the schedule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// The start date field.
    pub start_field: Option<String>,
    /// The project keys, as written.
    pub projects: Vec<String>,
    /// The seconds between delta syncs (`sync_interval_seconds`, 30 if not set).
    pub interval_seconds: u32,
    /// A hash of the site and the email: a client made for other ones is not this one's. It holds
    /// neither (a `Debug` print shows only the number), and no token.
    pub identity: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            start_field: None,
            projects: Vec::new(),
            interval_seconds: crate::config::DEFAULT_SYNC_INTERVAL,
            identity: 0,
        }
    }
}

impl Settings {
    /// What the sync needs from checked settings.
    pub fn of(config: &crate::config::Config) -> Self {
        Self {
            start_field: config.start_date_field.clone(),
            projects: config.projects.clone(),
            interval_seconds: config.sync_interval(),
            identity: {
                use std::hash::{Hash, Hasher};
                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                (&config.site, &config.email).hash(&mut hasher);
                hasher.finish()
            },
        }
    }
}

fn key_set(keys: &[String]) -> BTreeSet<&str> {
    keys.iter().map(String::as_str).collect()
}

/// True if a full sync is needed whatever the time is: see the module text.
pub fn needs_full(saved: &StoredState, settings: &Settings) -> bool {
    saved.last_started_at.is_none()
        || saved.start_field != settings.start_field
        || saved
            .full_projects
            .as_ref()
            .is_none_or(|saved| key_set(saved) != key_set(&settings.projects))
}

/// True if the last full sync ended 30 minutes ago or more, or at a time in the future, or never.
pub fn full_overdue(saved: &StoredState, now: SystemTime) -> bool {
    match saved.last_full_finished_at.as_deref().and_then(parse_stamp) {
        None => true,
        Some(at) => at > now || now.duration_since(at).is_ok_and(|age| age >= FULL_EVERY),
    }
}

/// The kind of an automatic sync that starts at `now`.
pub fn choose(saved: &StoredState, settings: &Settings, now: SystemTime) -> Kind {
    if needs_full(saved, settings) || full_overdue(saved, now) {
        return Kind::Full;
    }
    match saved.last_started_at.as_deref().and_then(parse_stamp) {
        Some(last)
            if last <= now && now.duration_since(last).is_ok_and(|age| age <= DELTA_LIMIT) =>
        {
            Kind::Delta
        }
        _ => Kind::Full,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::clock::stamp;

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
    }

    const NOW: u64 = 1_800_000_000;

    fn saved(last: u64, full: u64) -> StoredState {
        StoredState {
            revision: 3,
            account_id: Some("acc".to_owned()),
            account_name: None,
            start_field: None,
            last_started_at: Some(stamp(at(last))),
            last_finished_at: Some(stamp(at(last))),
            issue_count: Some(1),
            context_count: Some(0),
            project_count: Some(1),
            unreadable_links: 0,
            incomplete_link_lists: 0,
            last_full_finished_at: Some(stamp(at(full))),
            full_projects: Some(vec!["APP".to_owned(), "OPS".to_owned()]),
        }
    }

    fn settings(projects: &[&str]) -> Settings {
        Settings {
            projects: projects.iter().map(|k| (*k).to_owned()).collect(),
            ..Settings::default()
        }
    }

    #[test]
    fn a_recent_sync_with_the_same_settings_gives_a_delta() {
        let state = saved(NOW - 30, NOW - 600);
        assert_eq!(
            choose(&state, &settings(&["OPS", "APP"]), at(NOW)),
            Kind::Delta
        );
    }

    #[test]
    fn each_full_sync_reason_gives_a_full_sync() {
        let fresh = saved(NOW - 30, NOW - 600);
        let same = settings(&["APP", "OPS"]);
        let mut none = fresh.clone();
        none.last_started_at = None;
        let mut field = fresh.clone();
        field.start_field = Some("customfield_1".to_owned());
        let mut old_file = fresh.clone();
        old_file.full_projects = None;
        for (why, state, settings) in [
            ("no sync yet", &none, &same),
            ("the start field changed", &field, &same),
            ("an old file has no project list", &old_file, &same),
            (
                "a project was added",
                &fresh,
                &settings(&["APP", "OPS", "WEB"]),
            ),
            ("a project was removed", &fresh, &settings(&["APP"])),
            (
                "a key is written in another case",
                &fresh,
                &settings(&["app", "OPS"]),
            ),
        ] {
            assert!(needs_full(state, settings), "{why}");
            assert_eq!(choose(state, settings, at(NOW)), Kind::Full, "{why}");
        }
    }

    #[test]
    fn the_time_rules_give_a_full_sync() {
        let same = settings(&["APP", "OPS"]);
        // The last full sync is 30 minutes old: due. 29 minutes 59 seconds: not due.
        assert_eq!(
            choose(&saved(NOW - 30, NOW - 1800), &same, at(NOW)),
            Kind::Full
        );
        assert_eq!(
            choose(&saved(NOW - 30, NOW - 1799), &same, at(NOW)),
            Kind::Delta
        );
        // A saved time in the future is overdue.
        assert_eq!(
            choose(&saved(NOW - 30, NOW + 5), &same, at(NOW)),
            Kind::Full
        );
        // The last sync is in the future, or more than 24 hours old.
        assert_eq!(
            choose(&saved(NOW + 5, NOW - 600), &same, at(NOW)),
            Kind::Full
        );
        let day = 24 * 3600;
        assert_eq!(
            choose(&saved(NOW - day - 1, NOW - 600), &same, at(NOW)),
            Kind::Full
        );
        assert_eq!(
            choose(&saved(NOW - day, NOW - 600), &same, at(NOW)),
            Kind::Delta
        );
    }
}
