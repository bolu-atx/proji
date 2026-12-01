//! Labels (story 8.5): the picker's choices, read from the saved issues, and the change of ONE
//! label. The change uses the same steps as every other change (`writes.rs`).

use std::sync::Arc;

use super::Engine;
use super::details::{Mode, on_blocking};
use super::writes::{Need, Plan, answer};
use crate::pending::{ChangeKind, LabelChange, Words};
use crate::permission::Action;
use crate::store::labels as saved;
use crate::store::outbox::Extra;
use crate::writes::labels::{change_problem, label_problem};
use crate::writes_view::{AnswerKind, LabelChoices, LabelRow, WriteAnswer, say};

/// The most labels to add that the picker shows. A longer search narrows them. The issue's own
/// labels are never cut off.
pub const LABEL_ROWS: usize = 50;

fn row(label: &str, on: bool, new: bool) -> LabelRow {
    let (action, screen_name) = match (on, new) {
        (true, _) => ("Remove", format!("Remove the label {label}")),
        (false, false) => ("Add", format!("Add the label {label}")),
        (false, true) => ("Add as a new label", format!("Add the new label {label}")),
    };
    LabelRow {
        label: label.to_owned(),
        on,
        new,
        action: action.to_owned(),
        screen_name,
    }
}

/// The labels of `list` that hold `wanted` (ignoring case), each once, in alphabetical order.
fn matching<'a>(list: impl Iterator<Item = &'a String>, wanted: &str) -> Vec<&'a String> {
    let mut found: Vec<(String, &String)> = list
        .map(|label| (label.to_lowercase(), label))
        .filter(|(lower, _)| lower.contains(wanted))
        .collect();
    found.sort();
    found.dedup();
    found.into_iter().map(|(_, label)| label).collect()
}

/// The choices for one search. `current` is what the issue shows now, `all` every saved label.
/// Matching ignores case; the labels themselves are kept as spelled, because Jira tells them
/// apart. The order is in [`LabelChoices::rows`].
pub fn choices(issue_id: &str, query: &str, current: &[String], all: &[String]) -> LabelChoices {
    let typed = query.trim();
    let wanted = typed.to_lowercase();
    let on = matching(current.iter(), &wanted);
    let mut off = matching(all.iter().filter(|label| !current.contains(label)), &wanted);
    // The exact text goes first, so a cut never loses it.
    off.sort_by_key(|label| label.as_str() != typed);
    let more = off.len() > LABEL_ROWS;
    off.truncate(LABEL_ROWS);
    let known = current.iter().chain(all).any(|label| label == typed);
    let problem = (!typed.is_empty() && !known)
        .then(|| label_problem(typed))
        .flatten();
    let new = (!typed.is_empty() && !known && problem.is_none()).then(|| row(typed, false, true));
    let exact = |label: &&&String| label.as_str() == typed;
    let adds = off.iter().map(|label| row(label, false, false));
    let removes = |keep: bool| {
        on.iter()
            .filter(move |label| exact(label) == keep)
            .map(|label| row(label, true, false))
    };
    let rows = if typed.is_empty() {
        removes(false).chain(adds).collect()
    } else {
        removes(true)
            .chain(adds)
            .chain(new)
            .chain(removes(false))
            .collect()
    };
    LabelChoices {
        issue_id: issue_id.to_owned(),
        query: query.to_owned(),
        rows,
        more,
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
        let need = Need::Write(Action::Labels);
        let ready = match self.ready(&issue_id, Mode::Explicit, need).await {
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

    fn shown(found: &LabelChoices) -> Vec<(&str, &str)> {
        found
            .rows
            .iter()
            .map(|r| (r.label.as_str(), r.action.as_str()))
            .collect()
    }

    #[test]
    fn with_no_text_the_issues_labels_come_first() {
        let (current, all) = (words(&["zeta", "Beta"]), words(&["gamma", "Beta", "alpha"]));
        let open = choices("1", "", &current, &all);
        assert_eq!(
            shown(&open),
            [
                ("Beta", "Remove"),
                ("zeta", "Remove"),
                ("alpha", "Add"),
                ("gamma", "Add")
            ]
        );
        assert_eq!(open.rows[0].screen_name, "Remove the label Beta");
        assert_eq!(open.rows[2].screen_name, "Add the label alpha");
        assert!(open.new_problem.is_none() && !open.more);
    }

    #[test]
    fn a_partly_typed_label_of_the_issue_is_never_the_first_row() {
        let (current, all) = (words(&["frontend"]), words(&["frontend", "front-page"]));
        let found = choices("1", "front", &current, &all);
        assert_eq!(
            shown(&found),
            [
                ("front-page", "Add"),
                ("front", "Add as a new label"),
                ("frontend", "Remove")
            ]
        );
        // The whole name of the issue's label: removing it is what was typed.
        let exact = choices("1", " frontend ", &current, &all);
        assert_eq!(shown(&exact), [("frontend", "Remove")]);
    }

    #[test]
    fn matching_ignores_case_but_labels_keep_their_spelling() {
        let found = choices("1", "BET", &[], &words(&["Beta"]));
        assert_eq!(
            shown(&found),
            [("Beta", "Add"), ("BET", "Add as a new label")]
        );
        // Another spelling is another label in Jira, so it can be added.
        let other = choices("1", "beta", &[], &words(&["Beta"]));
        assert_eq!(
            shown(&other),
            [("Beta", "Add"), ("beta", "Add as a new label")]
        );
    }

    #[test]
    fn a_long_list_is_cut_but_not_the_exact_match_or_the_issues_labels() {
        let all: Vec<String> = (0..80)
            .map(|n| format!("a{n:02}"))
            .chain(["za".to_owned(), "a".to_owned()])
            .collect();
        let current = words(&["za"]);
        let found = choices("1", "a", &current, &all);
        assert!(found.more);
        assert_eq!(found.rows.len(), LABEL_ROWS + 1);
        assert_eq!(shown(&found)[0], ("a", "Add"));
        assert_eq!(shown(&found)[LABEL_ROWS], ("za", "Remove"));
    }
}
