//! The epic of each issue (`docs/views.md`, "The epic is the nearest parent at
//! the epic level. If Jira does not provide levels, show the top-level parent
//! instead").
//!
//! - The walk goes up the saved parents, one step at a time, and stops at the
//!   nearest ancestor whose issue type level is `1`.
//! - A chain that cannot be followed to a known end is [`Epic::Unknown`], never
//!   "No epic": the missing part could hold an epic. That covers a parent that
//!   is not saved, a parent that Jira says is not available, a parent loop, and,
//!   when levels are provided for other issues, an ancestor whose level is not
//!   known.
//! - A chain that ends at an issue with no parent, and whose ancestors all have
//!   a level that is not `1`, has [`Epic::None`].
//! - When no issue has a level at all, the top-level parent takes the epic's
//!   place, and an issue with no parent has none.
//! - The epic is always a parent, never the issue itself: an epic's own epic is
//!   the nearest epic above it.
//!
//! Every result is worked out once and reused by the issues above it, so the
//! whole list costs linear time, and no step recurses.

use std::collections::{HashMap, HashSet};

use crate::agile::AgileIssue;

/// The epic of one issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Epic {
    /// The epic's issue ID.
    Named(String),
    /// The whole chain is known and has no epic above the issue.
    None,
    /// The chain is not known, so it is neither an epic nor "No epic".
    Unknown,
}

/// The answer for an index that is not an issue.
pub(crate) static UNKNOWN: Epic = Epic::Unknown;

/// Finds the epic of every issue, in the input's order. An issue ID that appears
/// twice is reached through its first entry; both entries get the same epic.
pub fn find(issues: &[AgileIssue]) -> Vec<Epic> {
    let mut by_id: HashMap<&str, usize> = HashMap::with_capacity(issues.len());
    for (at, issue) in issues.iter().enumerate() {
        by_id.entry(issue.id.as_str()).or_insert(at);
    }
    let levels = issues.iter().any(|issue| issue.type_level.is_some());
    let mut found: Vec<Option<Epic>> = vec![None; issues.len()];
    for start in 0..issues.len() {
        if found[start].is_some() {
            continue;
        }
        let mut path: Vec<usize> = Vec::new();
        let mut on_path: HashSet<usize> = HashSet::new();
        let mut at = Some(start);
        let mut result = Epic::Unknown;
        while let Some(current) = at {
            let issue = &issues[current];
            // An ancestor at level 1 IS the epic, even when its own epic is
            // already known. The issue itself is never its own epic, so the
            // start's own level says nothing here.
            if levels && current != start {
                match issue.type_level {
                    Some(1) => {
                        result = Epic::Named(issue.id.clone());
                        break;
                    }
                    None => {
                        // It might be the epic itself.
                        result = Epic::Unknown;
                        break;
                    }
                    _ => {}
                }
            }
            // An entry is the epic ABOVE its own issue, so it is also the answer for the path that
            // reached it. The one exception: with no levels, only a top-level issue has no epic,
            // and it is itself the stand-in epic of the issues below it.
            if let Some(done) = &found[current] {
                result = if !levels && current != start && *done == Epic::None {
                    Epic::Named(issue.id.clone())
                } else {
                    done.clone()
                };
                break;
            }
            if !on_path.insert(current) {
                // A loop: the part that is missing could hold an epic.
                result = Epic::Unknown;
                break;
            }
            path.push(current);
            if issue.parent_unavailable {
                result = Epic::Unknown;
                break;
            }
            let Some(parent) = issue.parent.as_deref() else {
                // No parent: no ancestor at all, whatever this issue's own level.
                if !levels && current != start {
                    // The top-level parent stands in for the epic of the issues
                    // below it, but it has no epic of its own.
                    result = Epic::Named(issue.id.clone());
                    found[current] = Some(Epic::None);
                    path.pop();
                } else {
                    result = Epic::None;
                }
                break;
            };
            match by_id.get(parent) {
                Some(&above) => at = Some(above),
                None => {
                    result = Epic::Unknown;
                    break;
                }
            }
        }
        for index in path {
            found[index] = Some(result.clone());
        }
    }
    found
        .into_iter()
        .map(|epic| epic.unwrap_or(Epic::Unknown))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::agile::test_data::issue;

    fn parent(mut issue: AgileIssue, parent: &str) -> AgileIssue {
        issue.parent = Some(parent.to_owned());
        issue
    }

    fn level(mut issue: AgileIssue, level: i32) -> AgileIssue {
        issue.type_level = Some(level);
        issue
    }

    fn ids(epics: &[Epic]) -> Vec<Option<&str>> {
        epics
            .iter()
            .map(|epic| match epic {
                Epic::Named(id) => Some(id.as_str()),
                Epic::None => None,
                Epic::Unknown => Some("?"),
            })
            .collect()
    }

    #[test]
    fn the_nearest_parent_at_level_one_is_the_epic() {
        let issues = vec![
            level(issue("1"), 1),
            level(parent(issue("2"), "1"), 0),
            level(parent(issue("3"), "2"), -1),
        ];
        // The epic's own epic is above it: none.
        assert_eq!(ids(&find(&issues)), vec![None, Some("1"), Some("1")]);
    }

    #[test]
    fn a_level_above_one_still_finds_the_epic_above_it() {
        let issues = vec![
            level(issue("1"), 1),
            level(parent(issue("2"), "1"), 0),
            level(parent(issue("3"), "2"), 2),
            level(parent(issue("4"), "3"), 3),
        ];
        assert_eq!(
            ids(&find(&issues)),
            vec![None, Some("1"), Some("1"), Some("1")]
        );
    }

    #[test]
    fn with_no_levels_anywhere_the_top_level_parent_is_the_epic() {
        let mut issues = vec![parent(issue("1"), "2"), parent(issue("2"), "3"), issue("3")];
        for issue in &mut issues {
            issue.type_level = None;
        }
        assert_eq!(ids(&find(&issues)), vec![Some("3"), Some("3"), None]);
    }

    #[test]
    fn with_no_levels_the_order_of_the_list_does_not_change_the_epic() {
        // 4 and 2 are children of 1, and 3 is a child of 2.
        let all = [
            issue("1"),
            parent(issue("2"), "1"),
            parent(issue("3"), "2"),
            parent(issue("4"), "1"),
        ];
        for a in 0..4 {
            for b in (0..4).filter(|&b| b != a) {
                for c in (0..4).filter(|&c| c != a && c != b) {
                    let d = 6 - a - b - c;
                    let mut issues: Vec<AgileIssue> =
                        [a, b, c, d].iter().map(|&at| all[at].clone()).collect();
                    for issue in &mut issues {
                        issue.type_level = None;
                    }
                    let epics = find(&issues);
                    for (issue, epic) in issues.iter().zip(&epics) {
                        let expected = if issue.id == "1" {
                            Epic::None
                        } else {
                            Epic::Named("1".to_owned())
                        };
                        assert_eq!(*epic, expected, "issue {} in {a}{b}{c}{d}", issue.id);
                    }
                }
            }
        }
    }

    #[test]
    fn a_chain_that_cannot_be_followed_is_unknown_not_no_epic() {
        // A parent that is not saved.
        let missing = vec![parent(issue("1"), "404"), issue("2")];
        assert_eq!(ids(&find(&missing))[0], Some("?"));
        // A parent that Jira says is not available.
        let mut unavailable = parent(issue("1"), "2");
        unavailable.parent_unavailable = true;
        assert_eq!(ids(&find(&[unavailable, issue("2")]))[0], Some("?"));
        // A loop.
        let looped = vec![parent(issue("1"), "2"), parent(issue("2"), "1")];
        assert_eq!(ids(&find(&looped)), vec![Some("?"), Some("?")]);
        // A parent that points at itself.
        let myself = vec![parent(issue("1"), "1")];
        assert_eq!(ids(&find(&myself))[0], Some("?"));
    }

    #[test]
    fn an_ancestor_with_no_level_makes_the_chain_unknown_when_others_have_levels() {
        let mut above = parent(issue("2"), "3");
        above.type_level = None;
        let issues = vec![
            level(parent(issue("1"), "2"), 0),
            above,
            level(issue("3"), 0),
        ];
        assert_eq!(ids(&find(&issues))[0], Some("?"));
    }

    #[test]
    fn a_root_with_no_level_and_no_parent_has_no_epic() {
        let mut root = issue("1");
        root.type_level = None;
        assert_eq!(ids(&find(&[root])), vec![None]);
    }

    #[test]
    fn an_issue_that_appears_twice_is_found_through_the_first_entry() {
        let issues = vec![
            level(parent(issue("1"), "2"), 0),
            level(issue("2"), 1),
            level(parent(issue("1"), "2"), 0),
        ];
        assert_eq!(ids(&find(&issues)), vec![Some("2"), None, Some("2")]);
    }

    #[test]
    fn an_empty_list_has_no_epics() {
        assert!(find(&[]).is_empty());
    }
}
