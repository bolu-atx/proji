//! The assignee, due date and labels of a Planning row or a Sprint card (story 7.4), as the screen
//! draws them and as it says them. The screen shows the ones that a person chose, and adds their
//! spoken words to the row's name. Not known never looks like none.

use nsh_core::prelude::*;

use super::{AgileIssue, text};
use crate::timeline::date_text;

/// The words for the fields that a person can show.
#[derive(Debug, Clone, Default, PartialEq, Eq, JsObject)]
pub struct BoardFields {
    /// The assignee: a name, `Unassigned` or `Assignee not known`, with the words of an open
    /// change. Empty for an issue that is not available.
    pub assignee: String,
    /// The assignee for screen readers.
    pub assignee_spoken: String,
    /// The due date as `Due Nov 28`, `Due unknown`, or empty if there is none.
    pub due: String,
    /// The due date for screen readers.
    pub due_spoken: String,
    /// The labels in one line, `Labels unknown`, or empty if there are none, with the words of an
    /// open change.
    pub labels: String,
    /// The labels for screen readers.
    pub labels_spoken: String,
}

/// The words for one saved issue. `year` is the year that a date leaves out.
pub(crate) fn of(issue: &AgileIssue, year: i32) -> BoardFields {
    let assignee = text::assignee_of(issue);
    let assignee_spoken = format!("Assignee: {assignee}.");
    let (due, due_spoken) = match issue.due {
        Some(day) => {
            let due = format!("Due {}", date_text(day, year));
            (due.clone(), format!("{due}."))
        }
        None if issue.due_known => (String::new(), "No due date.".to_owned()),
        None => ("Due unknown".to_owned(), "Due date not known.".to_owned()),
    };
    // A list that is not known is empty, or holds only what an open change adds.
    let list = issue.labels.join(", ");
    let (mut labels, mut labels_spoken) = match (list.is_empty(), issue.labels_known) {
        (true, true) => (String::new(), "No labels.".to_owned()),
        (false, true) => (list.clone(), format!("Labels: {list}.")),
        (true, false) => ("Labels unknown".to_owned(), "Labels not known.".to_owned()),
        (false, false) => (
            format!("{list}, others unknown"),
            format!("Labels: {list}. Other labels not known."),
        ),
    };
    if let Some(note) = &issue.labels_note {
        let shown = if labels.is_empty() {
            "No labels"
        } else {
            labels.as_str()
        };
        labels = format!("{shown} ({note})");
        labels_spoken = format!("{labels_spoken} {note}.");
    }
    BoardFields {
        assignee,
        assignee_spoken,
        due,
        due_spoken,
        labels,
        labels_spoken,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agile::test_data::issue;
    use crate::day::Day;

    #[test]
    fn none_and_not_known_say_different_things() {
        let mut one = issue("1");
        let none = of(&one, 2026);
        assert_eq!((none.due.as_str(), none.labels.as_str()), ("", ""));
        assert_eq!(none.assignee, "Unassigned");
        assert_eq!(none.due_spoken, "No due date.");
        one.due_known = false;
        one.labels_known = false;
        let unknown = of(&one, 2026);
        assert_eq!(unknown.due, "Due unknown");
        assert_eq!(unknown.labels, "Labels unknown");
        assert_eq!(unknown.labels_spoken, "Labels not known.");
    }

    #[test]
    fn values_are_shown_with_the_words_of_an_open_change() {
        let mut one = issue("1");
        one.due = Day::parse("2025-03-04");
        one.labels = vec!["a".to_owned(), "b".to_owned()];
        one.labels_note = Some("pending".to_owned());
        let shown = of(&one, 2026);
        assert_eq!(shown.due, "Due Mar 4, 2025");
        assert_eq!(shown.due_spoken, "Due Mar 4, 2025.");
        assert_eq!(shown.labels, "a, b (pending)");
        assert_eq!(shown.labels_spoken, "Labels: a, b. pending.");
        one.labels.clear();
        assert_eq!(of(&one, 2026).labels, "No labels (pending)");
        one.labels_known = false;
        assert_eq!(of(&one, 2026).labels, "Labels unknown (pending)");
        one.labels = vec!["x".to_owned()];
        let part = of(&one, 2026);
        assert_eq!(part.labels, "x, others unknown (pending)");
        assert_eq!(
            part.labels_spoken,
            "Labels: x. Other labels not known. pending."
        );
    }
}
