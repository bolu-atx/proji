//! Parents (story 8.12): the picker's choices, read from the saved issues, and the change of ONE
//! issue's parent: set, moved to another parent, or cleared. The change uses the same steps as
//! every other change (`writes.rs`), and the queue reads the parent from Jira right before it is
//! sent (`queue_ask.rs`).
//!
//! A parent must be a saved issue exactly one level above the issue (an epic for a level-0 issue, a
//! level-2 issue for an epic), never the issue itself or a saved issue below it. A subtask and an
//! issue whose level is not known get no choices: Jira's edit does not move a subtask.

use std::sync::Arc;

use super::Engine;
use super::details::on_blocking;
use super::writes::{Plan, answer};
use crate::pending::{ChangeKind, ParentChange, Words};
use crate::permission::Action;
use crate::store::outbox::Extra;
use crate::store::parents::{self as saved, Candidate, Facts};
use crate::store::{Store, StoreError};
use crate::writes_view::{AnswerKind, ParentChoices, ParentRow, WriteAnswer, say};

/// The most parents that the picker shows. A longer search narrows them.
pub const PARENT_ROWS: usize = 50;

/// What the picker and a change start from: the issue, the parent it shows now (the synced one
/// with the open change on top), and the issues that can be its parent.
struct Seen {
    facts: Facts,
    parent: Option<String>,
    candidates: Vec<Candidate>,
}

/// Why an issue cannot get another parent here, or `None`.
fn blocked(facts: &Facts) -> Option<Words> {
    if facts.subtask {
        Some(say::parent_subtask())
    } else if facts.level.is_none() {
        Some(say::parent_level_unknown())
    } else {
        None
    }
}

fn sentence(words: Words) -> String {
    format!(
        "{}. {}",
        words.title.trim_end_matches('.'),
        words.what_to_do
    )
}

/// Reads what the issue shows. `None` if it is not saved. A blocked issue has no candidates.
fn seen(store: &Store, issue_id: &str) -> Result<Option<Seen>, StoreError> {
    let Some(facts) = saved::facts(store, issue_id)? else {
        return Ok(None);
    };
    let mut parent = facts.parent_id.clone();
    if let Some(overlay) = store.overlay() {
        overlay.parent_for(issue_id, &mut parent, &mut false);
    }
    let candidates = match (blocked(&facts), facts.level) {
        (None, Some(level)) => saved::candidates(store, issue_id, level + 1)?,
        _ => Vec::new(),
    };
    Ok(Some(Seen {
        facts,
        parent,
        candidates,
    }))
}

fn row(candidate: &Candidate, current: bool) -> ParentRow {
    let screen_name = if current {
        format!("{} is the parent now", candidate.key)
    } else {
        format!("Set the parent to {}", candidate.key)
    };
    ParentRow {
        parent_id: Some(candidate.id.clone()),
        key: candidate.key.clone(),
        summary: candidate.summary.clone(),
        current,
        screen_name,
    }
}

/// The choices for one search. Matching ignores case and looks at the key and the title. The order
/// is in [`ParentChoices::rows`].
fn choices(issue_id: &str, query: &str, seen: &Seen) -> ParentChoices {
    let mut found = ParentChoices {
        issue_id: issue_id.to_owned(),
        query: query.to_owned(),
        rows: Vec::new(),
        more: false,
        blocked: blocked(&seen.facts).map(sentence),
        text: None,
    };
    if found.blocked.is_some() {
        return found;
    }
    let wanted = query.trim().to_lowercase();
    if seen.parent.is_some() && (wanted.is_empty() || "no parent".contains(&wanted)) {
        found.rows.push(ParentRow {
            parent_id: None,
            key: "No parent".to_owned(),
            summary: None,
            current: false,
            screen_name: format!("Remove the parent of {}", seen.facts.key),
        });
    }
    let matching: Vec<&Candidate> = seen
        .candidates
        .iter()
        .filter(|c| {
            wanted.is_empty()
                || c.key.to_lowercase().contains(&wanted)
                || c.summary
                    .as_deref()
                    .is_some_and(|s| s.to_lowercase().contains(&wanted))
        })
        .collect();
    found.more = matching.len() > PARENT_ROWS;
    found.rows.extend(
        matching
            .into_iter()
            .take(PARENT_ROWS)
            .map(|c| row(c, seen.parent.as_deref() == Some(c.id.as_str()))),
    );
    found
}

impl Engine {
    fn seen_now(self: &Arc<Self>, issue_id: String) -> impl Future<Output = Option<Seen>> {
        let engine = self.clone();
        async move {
            on_blocking(move || seen(&engine.store, &issue_id))
                .await
                .ok()
                .and_then(Result::ok)
                .flatten()
        }
    }

    /// The parents that can be chosen for an issue, with the open changes on top. No network.
    pub async fn parent_choices(
        self: &Arc<Self>,
        issue_id: String,
        query: String,
    ) -> ParentChoices {
        match self.seen_now(issue_id.clone()).await {
            Some(seen) => choices(&issue_id, &query, &seen),
            None => ParentChoices {
                issue_id,
                query,
                rows: Vec::new(),
                more: false,
                blocked: None,
                text: Some(
                    "The saved issues could not be read, or this issue is not saved.".to_owned(),
                ),
            },
        }
    }

    /// Puts the change of one issue's parent in the queue: `to` is the new parent's issue ID, or
    /// `None` to clear it. The parent is read from Jira right before it is sent: if Jira does not
    /// show the parent that the person saw, nothing is sent.
    pub async fn change_parent(
        self: &Arc<Self>,
        issue_id: String,
        to: Option<String>,
    ) -> WriteAnswer {
        let begun = match self.queue_begin(&issue_id, Action::Parent).await {
            Ok(begun) => begun,
            Err(no) => return *no,
        };
        let no = |words: Words| answer(AnswerKind::NotSent, None, &issue_id, words, false);
        let Some(seen) = self.seen_now(issue_id.clone()).await else {
            return no(say::parent_issue_unknown());
        };
        if let Some(words) = blocked(&seen.facts) {
            return no(words);
        }
        let target = match &to {
            None => None,
            Some(id) => match seen.candidates.iter().find(|c| &c.id == id) {
                Some(found) => Some(found.key.clone()),
                None => return no(say::parent_not_allowed()),
            },
        };
        if seen.parent == to {
            return no(say::nothing_to_change());
        }
        let plan = Plan {
            kind: ChangeKind::Parent(ParentChange {
                issue_id: issue_id.clone(),
                from: seen.parent,
                to,
            }),
            extra: Extra {
                to_name: target,
                to_category: None,
            },
            draft_edit: None,
            warning: false,
        };
        self.queue_add(begun, plan).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(id: &str, key: &str, summary: &str) -> Candidate {
        Candidate {
            id: id.to_owned(),
            key: key.to_owned(),
            summary: Some(summary.to_owned()),
        }
    }

    fn seen_with(level: Option<i64>, subtask: bool, parent: Option<&str>, count: usize) -> Seen {
        Seen {
            facts: Facts {
                key: "APP-1".to_owned(),
                level,
                subtask,
                parent_id: parent.map(str::to_owned),
            },
            parent: parent.map(str::to_owned),
            candidates: (0..count)
                .map(|n| {
                    candidate(
                        &format!("{}", 5000 + n),
                        &format!("APP-{}", 100 + n),
                        &format!("Epic {n}"),
                    )
                })
                .collect(),
        }
    }

    #[test]
    fn no_parent_comes_first_and_the_current_parent_is_marked() {
        let found = choices("1", "", &seen_with(Some(0), false, Some("5001"), 3));
        let keys: Vec<&str> = found.rows.iter().map(|r| r.key.as_str()).collect();
        assert_eq!(keys, ["No parent", "APP-100", "APP-101", "APP-102"]);
        assert!(found.rows[0].parent_id.is_none());
        assert!(found.rows[2].current && !found.rows[1].current);
        assert_eq!(found.rows[2].screen_name, "APP-101 is the parent now");
        // An issue with no parent has no "No parent" row.
        let none = choices("1", "", &seen_with(Some(0), false, None, 1));
        assert_eq!(none.rows.len(), 1);
    }

    #[test]
    fn a_search_matches_the_key_or_the_title_and_a_long_list_is_cut() {
        let seen = seen_with(Some(0), false, None, 80);
        let found = choices("1", "epic 7", &seen);
        let keys: Vec<&str> = found.rows.iter().map(|r| r.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "APP-107", "APP-170", "APP-171", "APP-172", "APP-173", "APP-174", "APP-175",
                "APP-176", "APP-177", "APP-178", "APP-179"
            ]
        );
        assert_eq!(choices("1", "app-10", &seen).rows.len(), 10);
        let all = choices("1", "", &seen);
        assert!(all.more);
        assert_eq!(all.rows.len(), PARENT_ROWS);
    }

    #[test]
    fn a_subtask_or_an_unknown_level_gets_words_and_no_rows() {
        let subtask = choices("1", "", &seen_with(Some(-1), true, Some("5000"), 2));
        assert!(subtask.rows.is_empty());
        assert!(subtask.blocked.unwrap().contains("Move screen"));
        let unknown = choices("1", "", &seen_with(None, false, None, 2));
        assert!(unknown.rows.is_empty());
        assert!(unknown.blocked.is_some());
    }
}
