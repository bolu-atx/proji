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
    /// It has a control character, or one that cannot be seen: the label would look like another.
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
    } else if label.chars().any(|c| c.is_control() || is_invisible(c)) {
        Some(LabelProblem::Control)
    } else if label.encode_utf16().count() > MAX_LABEL {
        Some(LabelProblem::TooLong)
    } else {
        None
    }
}

/// Common characters that draw nothing or turn the text round: soft hyphen, zero-width space and direction marks. The zero-width joiners
/// stay allowed, because emoji and some scripts need them. This is not every invisible character.
fn is_invisible(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{61c}' | '\u{200b}' | '\u{200e}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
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
    fn joiners_that_a_script_or_an_emoji_needs_are_allowed() {
        for label in ["\u{1F469}\u{200d}\u{1F4BB}", "می\u{200c}شود"] {
            assert_eq!(label_problem(label), None, "{label:?}");
        }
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
        for hidden in [
            "bug\u{200b}",
            "\u{feff}bug",
            "b\u{ad}ug",
            "\u{202e}gub",
            "a\u{2066}b",
        ] {
            assert_eq!(
                label_problem(hidden),
                Some(LabelProblem::Control),
                "{hidden:?}"
            );
        }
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
