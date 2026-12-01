//! The JQL of a sync, as the fake Jira reads it.
#![allow(dead_code)]

/// The least minutes that a full sync sends: the shortest period (7 days) plus the margin of 60
/// minutes. Tests that check the exact minutes of a period say so themselves.
pub const MIN_MINUTES: u64 = 7 * 24 * 60 + 60;

/// What the JQL of a sync says.
pub struct Parsed {
    pub project: String,
    /// The minutes of the 90-day rule.
    pub minutes: u64,
    /// The minutes of the `updated` filter, in a delta.
    pub delta: Option<u64>,
}

/// The two JQL forms that a sync sends: a full sync's, and a delta's, which adds
/// `AND updated >= "-Dm"`. The window must hold the shortest period and the margin: fewer minutes is not the
/// sync's JQL.
pub fn parse_jql(jql: &str) -> Option<Parsed> {
    let rest = jql.strip_prefix("project = \"")?;
    let (key, rest) = rest.split_once('"')?;
    let rest =
        rest.strip_prefix(" AND (statusCategory != Done OR statusCategoryChangedDate >= \"-")?;
    let (minutes, rest) = rest.split_once("m\")")?;
    let minutes: u64 = minutes.parse().ok()?;
    if minutes < MIN_MINUTES {
        return None;
    }
    let delta = if rest == " ORDER BY created ASC, key ASC" {
        None
    } else {
        let rest = rest.strip_prefix(" AND updated >= \"-")?;
        let (delta, rest) = rest.split_once("m\"")?;
        if rest != " ORDER BY created ASC, key ASC" {
            return None;
        }
        Some(delta.parse().ok()?)
    };
    Some(Parsed {
        project: key.to_owned(),
        minutes,
        delta,
    })
}
