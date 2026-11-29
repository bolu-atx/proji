//! Batching for moves and ranks: splitting, rank order, and 207 replies.
//!
//! At most [`MAX_BATCH`] issues go in one request. Splitting is the caller's
//! job: [`split_groups`] cuts a list into ordered groups of at most
//! `MAX_BATCH`, keeping the caller's order inside each group and across
//! groups. Ranking must then be done GROUP BY GROUP to keep the order: rank
//! the first group against the anchor, then each later group against the
//! LAST issue of the group before it ([`rank_plan`] says exactly how).
//!
//! A 207 means only some worked. NEVER call the whole request done on a 207:
//! read each issue's entry ([`parse_207`]) as done (200), rejected (a clear
//! 4xx), or unclear (anything else, missing, repeated, or naming an issue
//! that was not asked for).

use std::collections::HashSet;

/// The most issues in one move or rank request. From the spec: sprint, backlog,
/// board and rank endpoints all cap at 50.
pub const MAX_BATCH: usize = 50;

/// Cuts `ids` into ordered groups of at most [`MAX_BATCH`], keeping the order.
/// Empty input gives no groups. The caller sends one request per group.
pub fn split_groups(ids: &[String], max: usize) -> Vec<Vec<String>> {
    let max = max.max(1);
    ids.chunks(max).map(|group| group.to_vec()).collect()
}

/// One rank request: the issues to rank and where to put them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RankStep {
    /// The issues of this step, in order.
    pub issues: Vec<String>,
    /// Rank before this issue ID, if set.
    pub before: Option<String>,
    /// Rank after this issue ID, if set. Never set together with `before`.
    pub after: Option<String>,
}

/// Plans rank requests that keep the order of `ids`, group by group.
/// `anchor_before` ranks the FIRST group before the anchor issue; when `None`
/// and `anchor_after` is set, the first group goes after it; with neither,
/// the groups go first with no anchor. Every later group goes after the last
/// issue of the group before it, so the full list ends up in order. At most
/// one of the anchors may be set; the other must be `None`.
pub fn rank_plan(
    ids: &[String],
    anchor_before: Option<&str>,
    anchor_after: Option<&str>,
) -> Vec<RankStep> {
    let groups = split_groups(ids, MAX_BATCH);
    let mut steps = Vec::with_capacity(groups.len());
    let mut previous_last: Option<String> = None;
    for (index, group) in groups.into_iter().enumerate() {
        let (before, after) = if index == 0 {
            (
                anchor_before.map(str::to_owned),
                anchor_after.map(str::to_owned),
            )
        } else {
            (None, previous_last.clone())
        };
        previous_last = group.last().cloned();
        steps.push(RankStep {
            issues: group,
            before,
            after,
        });
    }
    steps
}

/// One issue's result inside a 207 reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueEntry {
    /// The issue ID, as named in the reply.
    pub issue_id: String,
    /// Done (200), rejected with its status (a clear 4xx), or unclear.
    pub entry: EntryOutcome,
}

/// One issue's outcome inside a 207 reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryOutcome {
    /// The reply names 200 for this issue.
    Done,
    /// The reply names a clear rejection status for this issue.
    Rejected(u16),
    /// Any other status, or the entry cannot be trusted.
    Unclear,
}

/// The parsed 207 reply: each asked issue's result, in the asked order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchEntries {
    /// One entry per asked issue, in the asked order.
    pub entries: Vec<IssueEntry>,
}

/// Parses a 207 body (`{"entries":[{"issueId":..,"status":..}, ..]}`) against
/// the asked IDs. A status of 200 is done; 400, 401, 403 or 404 is rejected
/// with its status; anything else is unclear. An issue missing from the reply,
/// named twice, or naming an ID that was not asked for makes that issue
/// unclear (an unknown entry poisons nothing else, but the reply is not
/// clean). `None` means the body cannot be read at all: every issue is unclear.
pub fn parse_207(body: &[u8], asked: &[String]) -> Option<BatchEntries> {
    let reply: serde_json::Value = serde_json::from_slice(body).ok()?;
    let list = reply
        .get("entries")
        .and_then(|entries| entries.as_array())?;
    let asked_set: HashSet<&str> = asked.iter().map(String::as_str).collect();
    let mut seen: HashSet<String> = HashSet::new();
    let mut by_id: std::collections::HashMap<String, u16> = std::collections::HashMap::new();
    let mut poisoned: HashSet<String> = HashSet::new();
    for item in list {
        let id = match item.get("issueId") {
            Some(serde_json::Value::Number(number)) => number.to_string(),
            Some(serde_json::Value::String(text)) if !text.is_empty() => text.clone(),
            _ => return None,
        };
        let status = match item.get("status").and_then(|status| status.as_u64()) {
            Some(status) if status <= u64::from(u16::MAX) => status as u16,
            _ => return None,
        };
        if !asked_set.contains(id.as_str()) {
            // An entry for an issue nobody asked for: the reply is not clean,
            // but it poisons nothing asked. Overall stays unclear (a 207 is
            // never done as a whole), and every asked issue keeps its entry.
            continue;
        }
        if !seen.insert(id.clone()) {
            // Named twice: that issue is unclear.
            poisoned.insert(id);
            continue;
        }
        by_id.insert(id, status);
    }
    let mut entries = Vec::with_capacity(asked.len());
    for id in asked {
        let entry = if poisoned.contains(id.as_str()) || !by_id.contains_key(id.as_str()) {
            EntryOutcome::Unclear
        } else {
            match by_id[id.as_str()] {
                200 => EntryOutcome::Done,
                400 | 401 | 403 | 404 => EntryOutcome::Rejected(by_id[id.as_str()]),
                _ => EntryOutcome::Unclear,
            }
        };
        entries.push(IssueEntry {
            issue_id: id.clone(),
            entry,
        });
    }
    Some(BatchEntries { entries })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(count: usize) -> Vec<String> {
        (0..count).map(|n| n.to_string()).collect()
    }

    #[test]
    fn splitting_keeps_order_at_the_edges() {
        assert!(split_groups(&[], MAX_BATCH).is_empty());
        assert_eq!(split_groups(&names(1), MAX_BATCH).len(), 1);
        assert_eq!(split_groups(&names(50), MAX_BATCH).len(), 1);
        let groups = split_groups(&names(51), MAX_BATCH);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].len(), 50);
        assert_eq!(groups[1].len(), 1);
        let groups = split_groups(&names(120), MAX_BATCH);
        assert_eq!(groups.len(), 3);
        assert_eq!(
            [groups[0].len(), groups[1].len(), groups[2].len()],
            [50, 50, 20]
        );
        let flat: Vec<String> = groups.into_iter().flatten().collect();
        assert_eq!(flat, names(120));
    }

    #[test]
    fn rank_steps_chain_after_the_previous_group() {
        let ids = names(51);
        let steps = rank_plan(&ids, None, Some("9"));
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].after.as_deref(), Some("9"));
        assert_eq!(steps[0].before, None);
        // The second group goes after the last issue of the first group.
        assert_eq!(steps[1].after, Some("49".to_owned()));
        assert_eq!(steps[1].before, None);
        let flat: Vec<String> = steps.into_iter().flat_map(|step| step.issues).collect();
        assert_eq!(flat, ids);
    }

    #[test]
    fn partial_missing_repeated_and_unknown_207_entries() {
        let asked = vec![
            "1".to_owned(),
            "2".to_owned(),
            "3".to_owned(),
            "4".to_owned(),
        ];
        let body = br#"{"entries":[{"issueId":1,"status":200},{"issueId":2,"status":400},{"issueId":3,"status":503}]}"#;
        let parsed = parse_207(body, &asked).unwrap();
        assert_eq!(parsed.entries[0].entry, EntryOutcome::Done);
        assert_eq!(parsed.entries[1].entry, EntryOutcome::Rejected(400));
        assert_eq!(parsed.entries[2].entry, EntryOutcome::Unclear);
        // Missing from the reply is unclear.
        assert_eq!(parsed.entries[3].entry, EntryOutcome::Unclear);
        // Repeated entries poison that issue.
        let body = br#"{"entries":[{"issueId":1,"status":200},{"issueId":1,"status":200},{"issueId":2,"status":200},{"issueId":3,"status":200},{"issueId":4,"status":200}]}"#;
        let parsed = parse_207(body, &asked).unwrap();
        assert_eq!(parsed.entries[0].entry, EntryOutcome::Unclear);
        assert_eq!(parsed.entries[1].entry, EntryOutcome::Done);
        // Unknown entries do not fail the parse, and poison nothing asked.
        let body = br#"{"entries":[{"issueId":1,"status":200},{"issueId":2,"status":200},{"issueId":3,"status":200},{"issueId":4,"status":200},{"issueId":99,"status":200}]}"#;
        let parsed = parse_207(body, &asked).unwrap();
        assert!(
            parsed
                .entries
                .iter()
                .all(|entry| entry.entry == EntryOutcome::Done)
        );
        // Unreadable bodies fail the parse: every issue is unclear.
        assert!(parse_207(b"not json", &asked).is_none());
        assert!(parse_207(br#"{"entries":[]}"#, &asked).is_some());
    }
}
