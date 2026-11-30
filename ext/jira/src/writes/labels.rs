//! Jira's rules for one label, checked before anything is saved or sent. A label has no spaces and
//! at most 255 characters. Neither rule is in Jira's API spec: both come from Atlassian's own pages
//! and community answers (read 2026-11-30), so only a real site can confirm them. Control
//! characters are refused too. Everything else is left to Jira, which can still say no.

/// The most characters of one label, counted as UTF-16 units (the count that is never smaller
/// than the number of characters).
pub const MAX_LABEL: usize = 255;

/// Why a text cannot be a label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelProblem {
    /// There is no text.
    Empty,
    /// It has a space, a tab or a line break.
    Space,
    /// It has a control character.
    Control,
    /// It has more than [`MAX_LABEL`] characters.
    TooLong,
}

/// The first reason why `label` cannot be a label, or `None` if proji may send it.
pub fn label_problem(label: &str) -> Option<LabelProblem> {
    if label.is_empty() {
        Some(LabelProblem::Empty)
    } else if label.chars().any(char::is_whitespace) {
        Some(LabelProblem::Space)
    } else if label.chars().any(char::is_control) {
        Some(LabelProblem::Control)
    } else if label.encode_utf16().count() > MAX_LABEL {
        Some(LabelProblem::TooLong)
    } else {
        None
    }
}

/// The reason why a change of `label` cannot be sent. The rules are for a label that is added. A
/// label that is removed came from Jira, so it only has to be there: a person must be able to
/// remove a label that breaks the rules.
pub fn change_problem(label: &str, add: bool) -> Option<LabelProblem> {
    if add {
        label_problem(label)
    } else {
        label.is_empty().then_some(LabelProblem::Empty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_labels_pass() {
        for label in [
            "bug",
            "front-end",
            "Q3_2026",
            "v1.2",
            "überprüfen",
            "a,b",
            "\"q\"",
        ] {
            assert_eq!(label_problem(label), None, "{label:?}");
        }
        assert_eq!(label_problem(&"a".repeat(MAX_LABEL)), None);
    }

    #[test]
    fn a_label_that_breaks_the_rules_can_still_be_removed() {
        assert_eq!(change_problem("two words", false), None);
        assert_eq!(change_problem("two words", true), Some(LabelProblem::Space));
        assert_eq!(change_problem("", false), Some(LabelProblem::Empty));
    }

    #[test]
    fn each_refusal_has_its_reason() {
        assert_eq!(label_problem(""), Some(LabelProblem::Empty));
        for spaced in [
            "two words",
            " a",
            "a ",
            "a\tb",
            "a\nb",
            "a\u{a0}b",
            "a\u{3000}b",
        ] {
            assert_eq!(
                label_problem(spaced),
                Some(LabelProblem::Space),
                "{spaced:?}"
            );
        }
        assert_eq!(label_problem("a\u{0}b"), Some(LabelProblem::Control));
        assert_eq!(
            label_problem(&"a".repeat(MAX_LABEL + 1)),
            Some(LabelProblem::TooLong)
        );
        // Two UTF-16 units for each of these.
        assert_eq!(
            label_problem(&"\u{1F600}".repeat(128)),
            Some(LabelProblem::TooLong)
        );
    }
}
