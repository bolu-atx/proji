//! Labels (story 8.5): the picker's choices, read from the saved issues, and the change of ONE
//! label. The change uses the same steps as every other change (`writes.rs`).

use std::sync::Arc;

use super::Engine;
use super::details::{Mode, on_blocking};
use super::writes::{Plan, answer};
use crate::pending::{ChangeKind, LabelChange, Words};
use crate::store::labels as saved;
use crate::store::outbox::Extra;
use crate::writes::labels::{change_problem, label_problem};
use crate::writes_view::{AnswerKind, LabelChoices, LabelRow, WriteAnswer, say};

/// The most rows the picker shows. A longer search narrows them.
pub const LABEL_ROWS: usize = 50;

/// The choices for one search. `current` is what the issue shows now, `all` every saved label.
/// Matching ignores case; the labels themselves are kept as spelled, because Jira tells them
/// apart. An exact match comes first, then the issue's labels, then the others, each in
/// alphabetical order.
pub fn choices(issue_id: &str, query: &str, current: &[String], all: &[String]) -> LabelChoices {
    let typed = query.trim();
    let wanted = typed.to_lowercase();
    let mut found: Vec<(bool, bool, String, &String)> = current
        .iter()
        .map(|label| (true, label))
        .chain(
            all.iter()
                .filter(|label| !current.contains(label))
                .map(|label| (false, label)),
        )
        .filter(|(_, label)| label.to_lowercase().contains(&wanted))
        .map(|(on, label)| (label != typed, !on, label.to_lowercase(), label))
        .collect();
    found.sort();
    found.dedup();
    let more = found.len() > LABEL_ROWS;
    let rows = found
        .into_iter()
        .take(LABEL_ROWS)
        .map(|(_, off, _, label)| LabelRow {
            label: label.clone(),
            on: !off,
            screen_name: if off {
                format!("Add the label {label}")
            } else {
                format!("Remove the label {label}")
            },
        })
        .collect();
    let known = current.iter().chain(all).any(|label| label == typed);
    let problem = (!typed.is_empty() && !known)
        .then(|| label_problem(typed))
        .flatten();
    LabelChoices {
        issue_id: issue_id.to_owned(),
        query: query.to_owned(),
        rows,
        more,
        new_label: (!typed.is_empty() && !known && problem.is_none()).then(|| typed.to_owned()),
        new_problem: problem.map(|problem| sentence(say::label_not_allowed(problem))),
        text: None,
    }
}

fn sentence(words: Words) -> String {
    format!(
        "{}. {}",
        words.title.trim_end_matches('.'),
        words.what_to_do
    )
}

impl Engine {
    /// The labels that can be chosen for an issue, with the open changes on top. No network.
    pub async fn label_choices(self: &Arc<Self>, issue_id: String, query: String) -> LabelChoices {
        let engine = self.clone();
        let (issue, search) = (issue_id.clone(), query.clone());
        let read = on_blocking(move || {
            let Some(mut current) = saved::of_issue(&engine.store, &issue)? else {
                return Ok(None);
            };
            if let Some(overlay) = engine.store.overlay() {
                overlay.labels_for(&issue, &mut current);
            }
            Ok(Some(choices(
                &issue,
                &search,
                &current,
                &saved::all(&engine.store)?,
            )))
        })
        .await
        .and_then(|read: Result<_, crate::store::StoreError>| read);
        match read {
            Ok(Some(found)) => found,
            _ => LabelChoices {
                issue_id,
                query,
                rows: Vec::new(),
                more: false,
                new_label: None,
                new_problem: None,
                text: Some("The saved labels of this issue could not be read.".to_owned()),
            },
        }
    }

    /// Adds or removes one label. The labels are read from Jira just before: if that read fails,
    /// or Jira already has what is asked for, nothing is sent.
    pub async fn change_label(
        self: &Arc<Self>,
        issue_id: String,
        label: String,
        add: bool,
    ) -> WriteAnswer {
        let ready = match self.ready(&issue_id, Mode::Explicit).await {
            Ok(ready) => ready,
            Err(no) => return *no,
        };
        let no = |words: Words| answer(AnswerKind::NotSent, None, &issue_id, words, false);
        if let Some(problem) = change_problem(&label, add) {
            return no(say::label_not_allowed(problem));
        }
        let current = match ready.client.issue_labels(&issue_id).await {
            Ok(current) => current,
            Err(error) => {
                self.read_failed_effects(error);
                return no(say::old_unknown());
            }
        };
        if current.contains(&label) == add {
            return no(say::nothing_to_change());
        }
        let plan = Plan {
            kind: ChangeKind::Label(LabelChange {
                issue_id: issue_id.clone(),
                label,
                add,
            }),
            extra: Extra::default(),
            draft_edit: None,
            warning: false,
        };
        self.run_change(ready, plan).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|w| (*w).to_owned()).collect()
    }

    fn shown(found: &LabelChoices) -> Vec<(&str, bool)> {
        found
            .rows
            .iter()
            .map(|r| (r.label.as_str(), r.on))
            .collect()
    }

    #[test]
    fn the_issues_labels_come_first_and_an_exact_match_before_them() {
        let (current, all) = (words(&["zeta", "Beta"]), words(&["alpha", "Beta", "gamma"]));
        let open = choices("1", "", &current, &all);
        assert_eq!(
            shown(&open),
            [
                ("Beta", true),
                ("zeta", true),
                ("alpha", false),
                ("gamma", false)
            ]
        );
        assert_eq!(open.rows[0].screen_name, "Remove the label Beta");
        assert_eq!(open.rows[2].screen_name, "Add the label alpha");
        assert!(open.new_label.is_none() && open.new_problem.is_none() && !open.more);
        // "a" is in every one of the four; the exact label "gamma" goes first when typed.
        let exact = choices("1", " gamma ", &current, &all);
        assert_eq!(shown(&exact), [("gamma", false)]);
        assert!(exact.new_label.is_none(), "it exists");
    }

    #[test]
    fn matching_ignores_case_but_labels_keep_their_spelling() {
        let found = choices("1", "BET", &words(&[]), &words(&["Beta"]));
        assert_eq!(shown(&found), [("Beta", false)]);
        assert_eq!(found.new_label.as_deref(), Some("BET"));
        // Another spelling is another label in Jira, so it can be added.
        let other = choices("1", "beta", &words(&[]), &words(&["Beta"]));
        assert_eq!(other.new_label.as_deref(), Some("beta"));
    }

    #[test]
    fn a_long_list_is_cut_and_the_exact_match_stays() {
        let all: Vec<String> = (0..80)
            .map(|n| format!("a{n:02}"))
            .chain(["a".to_owned()])
            .collect();
        let found = choices("1", "a", &[], &all);
        assert_eq!(found.rows.len(), LABEL_ROWS);
        assert!(found.more);
        assert_eq!(found.rows[0].label, "a");
    }
}
